//! The club's goalkeeping department pass.
//!
//! The department reasons about every keeper the club owns, so the review
//! has to run above a single squad — the first team's succession problem is
//! routinely sitting in the under-eighteens, and the under-eighteens'
//! surplus keeper is routinely the reserve side's answer.
//!
//! Two phases, for one borrow reason and one modelling reason. The room is
//! assembled from the squads read-only; the plan is then written onto the
//! man who owns it. And that separation is the honest one: the census is a
//! fact about the club, the plan is somebody's opinion about it.

use crate::club::tick::tick::ClubTickResult;
use crate::club::tick::tick::{ClubSystem, ClubTickContext};
use crate::system::{Cadence, SystemId, SystemMeta, SystemOutcome};
use chrono::NaiveDate;
use std::borrow::Cow;
use std::cmp::Reverse;

use crate::club::academy::ClubAcademy;
use crate::club::staff::CoachProfile;
use crate::club::staff::goalkeeping::{
    GoalkeepingDepartment, KeeperCoachAuthority, KeeperRoom, KeeperRoomPlan, KeeperSelectionBrief,
    KeeperTier,
};
use crate::club::staff::perception::{FootballObserver, SeniorRole};
use crate::r#match::engine::teamplay::standard::MatchStandard;
use crate::{Club, Person, Player, PlayerFieldPositionGroup, Team, TeamType};

/// Jobs which justify a permanent senior registration. The emergency deputy,
/// academy nominees and heirs can also be called up for a single fixture.
#[derive(Default)]
pub(crate) struct SeniorKeeperRoles {
    pub(crate) first: Option<u32>,
    pub(crate) deputy: Option<u32>,
    pub(crate) emergency: Option<u32>,
    pub(crate) third: Option<u32>,
}

impl SeniorKeeperRoles {
    pub(crate) fn contains(&self, player: u32) -> bool {
        [self.first, self.deputy, self.third].contains(&Some(player))
    }

    /// Prefer regular football, then an adult reserve or the keeper's own age group.
    pub(crate) fn development_team(
        teams: &[Team],
        birth: NaiveDate,
        date: NaiveDate,
        occupancy: impl Fn(usize) -> (usize, usize),
    ) -> Option<usize> {
        teams
            .iter()
            .enumerate()
            .filter(|(_, t)| {
                t.team_type != TeamType::Main && t.team_type.accepts_development_age(birth, date)
            })
            .filter_map(|(i, t)| {
                let (count, squad_size) = occupancy(i);
                if t.team_type.is_youth() && squad_size >= ClubAcademy::SOFT_MAX_YOUTH_SIZE {
                    return None;
                }
                let minutes = t.has_playing_programme(date)
                    && count < PlayerFieldPositionGroup::Goalkeeper.minimum_viable_depth();
                Some((
                    (
                        !minutes,
                        !minutes && !t.team_type.is_senior_reserve(),
                        count,
                        t.team_type.development_age_cap().unwrap_or(u8::MAX),
                        t.id,
                    ),
                    i,
                ))
            })
            .min_by_key(|(rank, _)| *rank)
            .map(|(_, i)| i)
    }

    /// A registered third keeper rarely has competitive minutes. If two senior jobs
    /// are filled and only one other keeper is on the first team, he holds that job
    /// until the department can identify a replacement.
    fn incumbent_third(main: &Team, first: Option<u32>, deputy: Option<u32>) -> Option<u32> {
        let occupied = [first?, deputy?];
        if !occupied.iter().all(|&id| main.players.contains(id)) {
            return None;
        }
        let mut remaining = main
            .players
            .iter()
            .filter(|p| KeeperRoom::available_member(p) && !occupied.contains(&p.id));
        let incumbent = remaining.next()?;
        remaining.next().is_none().then_some(incumbent.id)
    }

    pub(crate) fn for_squads(teams: &[Team], main: &Team, date: NaiveDate) -> Self {
        let plan = KeeperRoom::usable_plan(teams, main, date);
        let member = |id| {
            teams
                .iter()
                .find_map(|team| team.players.find(id).map(|p| (team, p)))
        };
        let level =
            |p: &Player| SeniorRole::read(p, p.position(), main, date).level(main, p.position());
        let first = plan.number_one().filter(|&id| {
            member(id).is_some_and(|(team, p)| team.id == main.id || level(p).is_some())
        });
        // A senior can hold the backup job while the department searches for an upgrade.
        // Pulling an academy keeper up permanently still requires evidence of readiness.
        let established = |team: &Team, p: &Player| {
            (team.id == main.id || team.team_type.is_senior_reserve()) && p.age(date) > 21
        };
        let deputy = plan.deputy().filter(|&id| {
            plan.credible_deputy() == Some(id)
                || member(id).is_some_and(|(team, p)| established(team, p))
        });
        let third = plan
            .third()
            .filter(|&id| {
                let Some((team, p)) = member(id) else {
                    return false;
                };
                let Some((_, cover)) = deputy.and_then(member) else {
                    return false;
                };
                established(team, p)
                    || level(p)
                        .zip(level(cover))
                        .is_some_and(|(third, second)| third.saturating_add(16) >= second)
            })
            .or_else(|| Self::incumbent_third(main, first, deputy));
        Self {
            first,
            deputy,
            emergency: plan.deputy().filter(|_| deputy.is_none()),
            third,
        }
    }
}

impl KeeperRoom {
    pub(crate) fn usable_plan<'a>(
        teams: &[Team],
        main: &'a Team,
        date: NaiveDate,
    ) -> Cow<'a, KeeperRoomPlan> {
        let previous = main.staffs.keeper_plan();
        if let Some(plan) = previous {
            let members = || {
                teams
                    .iter()
                    .flat_map(|t| t.players.iter())
                    .filter(|p| Self::available_member(p))
            };
            let complete = members().all(|p| plan.tier_of(p.id).is_some());
            if complete && members().count() == plan.assignments().count() {
                return Cow::Borrowed(plan);
            }
        }
        let room = Self::at_club(teams, main, date);
        let mut plan = previous.cloned().unwrap_or_default();
        let authority = KeeperCoachAuthority::read(
            main.staffs.goalkeeper_coach(),
            main.staffs.head_coach(),
            plan.credibility(),
        );
        if let Some(outcome) = GoalkeepingDepartment::review(&room, &plan, authority, date) {
            plan.update_order(outcome, date);
        } else {
            plan.vacate_room();
        }
        Cow::Owned(plan)
    }

    fn at_club(teams: &[Team], main: &Team, date: NaiveDate) -> Self {
        let lead = main.staffs.goalkeeping_lead();
        let profile = lead.map(CoachProfile::from_staff);
        let observer = profile
            .as_ref()
            .map_or(FootballObserver::Public, |profile| {
                FootballObserver::Staff {
                    profile,
                    club: Some(main.club_id),
                    team: None,
                }
            });
        let mut room = KeeperRoom::for_observer(
            teams
                .iter()
                .flat_map(|t| t.players.iter().map(move |p| (t.id, t.team_type, p))),
            date,
            observer,
            Some(main),
        );
        if let Some(lead) = lead {
            room.perceive(
                lead,
                main.reputation.overall_score(),
                |team_id, player_id| {
                    let team = teams.iter().find(|t| t.id == team_id);
                    (
                        team.map_or(MatchStandard::CALIBRATION, |t| t.reputation.overall_score()),
                        team.and_then(|t| t.staffs.head_coach().coach_memory.get(player_id)),
                    )
                },
                date,
            );
        }
        room
    }
}
impl Club {
    pub fn keeper_room(&self, date: NaiveDate) -> KeeperRoom {
        self.teams.main().map_or_else(KeeperRoom::default, |main| {
            KeeperRoom::at_club(&self.teams.teams, main, date)
        })
    }

    pub(crate) fn senior_keeper_roles(&self, date: NaiveDate) -> SeniorKeeperRoles {
        self.teams
            .main()
            .map_or_else(SeniorKeeperRoles::default, |main| {
                SeniorKeeperRoles::for_squads(&self.teams.teams, main, date)
            })
    }

    /// The goalkeeping department's monthly review.
    ///
    /// Returns the keepers whose standing in the room changed, so the caller
    /// can tell them where they stand. A club with no keepers, or with no
    /// staff at all, is a no-op — and every consumer of the plan falls back
    /// to the behaviour it had before the department existed.
    pub fn review_goalkeeping_department(&mut self, date: NaiveDate) -> Vec<(u32, KeeperTier)> {
        let Some(main) = self.teams.main() else {
            return Vec::new();
        };
        if main.staffs.goalkeeping_lead().is_none() {
            return Vec::new();
        }
        {
            let plan = &main.staffs.goalkeeping_lead().expect("checked").keeper_plan;
            if !plan.due_for_review(date) {
                return Vec::new();
            }
        }

        let room = self.keeper_room(date);
        if room.is_empty() {
            if let Some(team) = self.teams.main_mut() {
                for member in team.staffs.iter_mut().filter(|s| !s.keeper_plan.is_empty()) {
                    member.keeper_plan.vacate_room();
                }
            }
            return Vec::new();
        }

        // Read the two men involved before taking the plan, so the borrow of
        // the staff list ends before the write.
        let main_idx = match self
            .teams
            .teams
            .iter()
            .position(|t| t.team_type == TeamType::Main)
        {
            Some(idx) => idx,
            None => return Vec::new(),
        };
        let (authority, previous) = {
            let staffs = &self.teams.teams[main_idx].staffs;
            let Some(lead) = staffs.goalkeeping_lead() else {
                return Vec::new();
            };
            // The standing plan, wherever it is currently held — the holder
            // changes when the club hires a specialist or replaces a
            // manager, and the club's pecking order must not reset because
            // the paperwork moved desks.
            let mut plan = staffs
                .keeper_plan()
                .or_else(|| lead.keeper_plan.last_reviewed().map(|_| &lead.keeper_plan))
                .cloned()
                .unwrap_or_default();

            // How his last request turned out, applied before his standing
            // is read: the manager weighs the man he has been listening to,
            // not the man he was a month ago.
            plan.credit(GoalkeepingDepartment::credibility_delta(&plan, &room, date));

            let head_coach = staffs.head_coach();
            let authority = KeeperCoachAuthority::read(
                staffs.goalkeeper_coach(),
                head_coach,
                plan.credibility(),
            );
            (authority, plan)
        };

        let Some(outcome) = GoalkeepingDepartment::review(&room, &previous, authority, date) else {
            return Vec::new();
        };

        let mut plan = previous;
        let changes = plan.commit(outcome, date);

        self.store_keeper_plan(plan);
        changes
    }

    /// Record the order the department actually chose on a loan's arrival.
    /// Otherwise every matchday challenges the pre-transfer incumbent again,
    /// even after the recruit has won the shirt and played in it.
    pub(crate) fn review_keeper_loan(&mut self, date: NaiveDate) {
        let Some(main) = self.teams.main() else {
            return;
        };
        if let Cow::Owned(plan) = KeeperRoom::usable_plan(&self.teams.teams, main, date) {
            self.store_keeper_plan(plan);
        }
    }

    fn store_keeper_plan(&mut self, plan: KeeperRoomPlan) {
        let Some(main) = self.teams.main_mut() else {
            return;
        };
        let Some(lead) = main.staffs.goalkeeping_lead_mut() else {
            return;
        };
        let lead_id = lead.id;
        lead.keeper_plan = plan;
        // Exactly one live plan. Without this, a plan left on a previous
        // holder would keep answering `keeper_plan()` after the desk moved.
        for staff in main.staffs.iter_mut() {
            if staff.id != lead_id && !staff.keeper_plan.is_empty() {
                staff.keeper_plan.clear();
            }
        }
    }

    /// The standing order when available, or a fresh reading of the current members.
    pub fn keeper_selection_brief(&self, date: NaiveDate) -> Option<KeeperSelectionBrief> {
        let plan = KeeperRoom::usable_plan(&self.teams.teams, self.teams.main()?, date);
        let brief = KeeperSelectionBrief::from_plan(&plan, date);
        if brief.is_silent() { None } else { Some(brief) }
    }

    /// The goalkeeping department's standing plan, wherever it is held.
    pub fn keeper_plan(&self) -> Option<&KeeperRoomPlan> {
        self.teams.main().and_then(|t| t.staffs.keeper_plan())
    }

    /// Academy keepers the department wants in the senior matchday pool.
    ///
    /// The first rung of the real introduction ladder, and the one the sim
    /// had no way of climbing: a young keeper trains and travels with the
    /// first team long before he plays for it, and until now the only route
    /// into a senior squad for a keeper was an injury crisis. Ordered with
    /// the nominated keeper first, and returned as players so the matchday
    /// caller can drop them straight into its reserve pool.
    pub fn keeper_call_ups(&self, main_team_id: u32, date: NaiveDate) -> Vec<&Player> {
        let Some(main) = self.teams.main() else {
            return Vec::new();
        };
        let plan = KeeperRoom::usable_plan(&self.teams.teams, main, date);
        let nominated = plan.nominated(date);

        let mut picks: Vec<(&Player, bool)> = Vec::new();
        for team in self.teams.teams.iter().filter(|t| t.id != main_team_id) {
            for player in team.players.iter() {
                if !KeeperRoom::available_member(player) {
                    continue;
                }
                let Some(tier) = plan.tier_of(player.id) else {
                    continue;
                };
                let declared = plan.number_one() == Some(player.id)
                    || plan.credible_deputy() == Some(player.id);
                let wanted =
                    declared || tier == KeeperTier::Pathway || nominated == Some(player.id);
                if wanted {
                    picks.push((player, nominated == Some(player.id)));
                }
            }
        }
        // The nominated keeper leads: he is the one the department has
        // actually asked for.
        picks.sort_by_key(|p| Reverse(p.1));
        picks.into_iter().map(|(p, _)| p).collect()
    }
}

/// Monthly goalkeeper-department review.
///
/// Cadence: monthly. Inputs: every keeper the club owns and the staff's
/// selection brief. Decisions: keeper roles and room plans; application is
/// `Club::review_goalkeeping_department`.
pub(crate) struct GoalkeepingSystem;

impl SystemMeta for GoalkeepingSystem {
    fn id(&self) -> SystemId {
        SystemId::new("squad.goalkeeping")
    }

    fn cadence(&self) -> Cadence {
        Cadence::Monthly
    }
}

impl ClubSystem for GoalkeepingSystem {
    fn run(
        &self,
        club: &mut Club,
        ctx: &ClubTickContext<'_>,
        _out: &mut ClubTickResult,
    ) -> SystemOutcome {
        club.review_goalkeeping_department(ctx.date());
        SystemOutcome::new(0, 1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::academy::ClubAcademy;
    use crate::club::player::model::builder::PlayerBuilder;
    use crate::club::player::statistics::TestDisplay;
    use crate::club::staff::goalkeeping::{KeeperAdvice, KeeperFixture, KeeperSuccession};
    use crate::shared::Location;
    use crate::shared::fullname::FullName;
    use crate::{
        ClubColors, ClubFacilities, ClubFinances, ClubStatus, PersonAttributes, PlayerAttributes,
        PlayerClubContract, PlayerCollection, PlayerPosition, PlayerPositionType, PlayerPositions,
        PlayerSkills, Staff, StaffClubContract, StaffCollection, StaffPosition, StaffStatus,
        StaffStub, Team, TeamBuilder, TeamCollection, TeamReputation, TrainingSchedule,
    };
    use chrono::NaiveTime;

    /// A club with a real keeper room spread across its squads.
    struct Gk;

    impl Gk {
        fn date() -> NaiveDate {
            NaiveDate::from_ymd_opt(2026, 8, 1).unwrap()
        }

        fn keeper(id: u32, age: u8, level: u8) -> Player {
            let attrs = PlayerAttributes {
                current_ability: level,
                condition: 9500,
                ..Default::default()
            };
            let person = PersonAttributes {
                professionalism: 15.0,
                ambition: 15.0,
                ..Default::default()
            };
            let birth = NaiveDate::from_ymd_opt(2026 - age as i32, 1, 1).unwrap();
            let mut player = PlayerBuilder::new()
                .id(id)
                .full_name(FullName::new("K".to_string(), format!("G{id}")))
                .birth_date(birth)
                .country_id(1)
                .attributes(person)
                .skills(PlayerSkills::flat_for_ability(level))
                .positions(PlayerPositions {
                    positions: vec![PlayerPosition {
                        position: PlayerPositionType::Goalkeeper,
                        level: 20,
                    }],
                })
                .player_attributes(attrs)
                .build()
                .unwrap();
            player.contract = Some(PlayerClubContract::new(
                10_000,
                NaiveDate::from_ymd_opt(2029, 6, 1).unwrap(),
            ));
            TestDisplay::at_level(&mut player, Self::date(), level);
            player
        }

        /// A goalkeeping coach who knows his job.
        fn specialist(id: u32) -> Staff {
            let mut staff = StaffStub::build();
            staff.id = id;
            staff.contract = Some(StaffClubContract::new(
                50_000,
                NaiveDate::from_ymd_opt(2029, 6, 1).unwrap(),
                StaffPosition::GoalkeeperCoach,
                StaffStatus::Active,
            ));
            let gk = &mut staff.staff_attributes.goalkeeping;
            gk.shot_stopping = 18;
            gk.handling = 18;
            gk.distribution = 16;
            let knowledge = &mut staff.staff_attributes.knowledge;
            knowledge.judging_player_ability = 17;
            knowledge.judging_player_potential = 17;
            let mental = &mut staff.staff_attributes.mental;
            mental.man_management = 15;
            mental.adaptability = 15;
            staff
        }

        /// A manager, so a club with no specialist still has somebody to
        /// hold the plan.
        fn manager_only(id: u32) -> Staff {
            let mut staff = StaffStub::build();
            staff.id = id;
            staff.contract = Some(StaffClubContract::new(
                80_000,
                NaiveDate::from_ymd_opt(2029, 6, 1).unwrap(),
                StaffPosition::Manager,
                StaffStatus::Active,
            ));
            let mental = &mut staff.staff_attributes.mental;
            mental.man_management = 16;
            mental.adaptability = 15;
            staff
        }

        fn team(id: u32, tt: TeamType, players: Vec<Player>, staffs: Vec<Staff>) -> Team {
            TeamBuilder::new()
                .id(id)
                .league_id(Some(1))
                .club_id(100)
                .name(format!("t{id}"))
                .slug(format!("t{id}"))
                .team_type(tt)
                .players(PlayerCollection::new(players))
                .staffs(StaffCollection::new(staffs))
                .reputation(TeamReputation::new(6000, 6000, 6000))
                .training_schedule(TrainingSchedule::new(
                    NaiveTime::from_hms_opt(9, 0, 0).unwrap(),
                    NaiveTime::from_hms_opt(15, 0, 0).unwrap(),
                ))
                .build()
                .unwrap()
        }

        /// An ageing number one, a deputy in his prime, a veteran third, and
        /// a boy in the under-eighteens: the room the department exists for.
        fn club(with_specialist: bool) -> Club {
            let mut staffs = vec![Gk::manager_only(800)];
            if with_specialist {
                staffs.push(Gk::specialist(900));
            }
            Club::new(
                100,
                "Club".to_string(),
                Location::new(1),
                ClubFinances::new(1_000_000, Vec::new()),
                ClubAcademy::new(3),
                ClubStatus::Professional,
                ClubColors::default(),
                TeamCollection::new(vec![
                    Gk::team(
                        10,
                        TeamType::Main,
                        vec![
                            Gk::keeper(1, 34, 150),
                            Gk::keeper(2, 28, 138),
                            Gk::keeper(3, 37, 118),
                        ],
                        staffs,
                    ),
                    Gk::team(11, TeamType::U18, vec![Gk::keeper(4, 18, 106)], Vec::new()),
                ]),
                ClubFacilities::default(),
            )
        }
    }

    #[test]
    fn the_review_reads_every_squad_and_writes_the_order_onto_the_specialist() {
        let mut club = Gk::club(true);
        assert!(club.keeper_plan().is_none(), "no opinion before the review");

        let changes = club.review_goalkeeping_department(Gk::date());
        assert!(!changes.is_empty(), "every standing is fresh news");

        let plan = club.keeper_plan().expect("the review wrote a plan");
        assert_eq!(plan.number_one(), Some(1));
        assert_eq!(plan.deputy(), Some(2));
        assert_eq!(plan.third(), Some(3));
        assert!(
            plan.tier_of(4).is_some(),
            "the under-eighteens keeper is in the plan too"
        );
        assert!(
            plan.authority() > 0.5,
            "a strong specialist under an open manager carries real weight: {}",
            plan.authority()
        );
    }

    #[test]
    fn a_borrowed_keeper_keeps_the_order_he_won_until_the_next_review() {
        use crate::country::result::transfers::execution::TransferExecution;
        use chrono::Duration;

        for (grade, confirmed, first) in [(195, true, 5), (195, false, 1), (102, true, 1)] {
            let mut club = Gk::club(true);
            let opening = Gk::date();
            club.review_goalkeeping_department(opening);
            let credit = club.keeper_plan().unwrap().credibility();
            let date = opening + Duration::days(12);
            let mut recruit = Gk::keeper(5, 19, 110);
            recruit.statistics = Default::default();
            let mut loan =
                PlayerClubContract::new_loan(0, date + Duration::days(120), 200, 20, club.id)
                    .starting_on(date);
            loan.loan_arrival_assessment = Some((date, grade));
            loan.loan_drills_confirmed = confirmed;
            recruit.contract_loan = Some(loan);
            TransferExecution::register_signing(&mut club, recruit, None, date);
            let plan = club.keeper_plan().unwrap();
            assert_eq!(plan.number_one(), Some(first));
            assert_eq!(plan.last_reviewed(), Some(opening));
            assert_eq!(plan.credibility(), credit);
            let recruit = club.teams.main_mut().unwrap().players.find_mut(5).unwrap();
            let loan = recruit.contract_loan.as_mut().unwrap();
            loan.loan_arrival_assessment = None;
            loan.loan_drills_confirmed = false;
            let next_week = date + Duration::weeks(1);
            assert_eq!(
                club.keeper_selection_brief(next_week).unwrap().number_one,
                Some(first)
            );

            let due = opening + Duration::days(KeeperRoomPlan::REVIEW_DAYS);
            TestDisplay::at_level(
                club.teams.main_mut().unwrap().players.find_mut(5).unwrap(),
                next_week,
                65,
            );
            club.review_goalkeeping_department(due);
            let plan = club.keeper_plan().unwrap();
            assert_eq!(plan.last_reviewed(), Some(due));
            assert_eq!(
                plan.number_one(),
                Some(1),
                "stronger incumbent can win the job back"
            );
        }
    }

    #[test]
    fn quiet_club_seasons_support_the_deputy_after_his_recent_stats_reset() {
        use std::sync::Arc;
        let mut club = Gk::club(true);
        for id in [1, 2] {
            let p = club.teams.teams[0].players.find_mut(id).unwrap();
            let mut row = p.statistics.appearance_evidence()[0].clone();
            let context = Arc::make_mut(&mut row.context);
            context.team_type = None;
            context.team_id = None;
            context.fixture_id = None;
            context.date = None;
            context.season = 2025;
            context.club_id = Some(100);
            row.appearances = if id == 1 { 38 } else { 23 };
            row.minutes = None;
            row.starts = None;
            row.performance = None;
            p.statistics = Default::default();
            p.statistics.add_appearance_evidence(row);
        }
        club.teams.teams[0].players.find_mut(3).unwrap().statistics = Default::default();
        club.teams.teams[1].players.find_mut(4).unwrap().statistics = Default::default();
        let date = Gk::date();
        let roles = club.senior_keeper_roles(date);
        assert_eq!((roles.first, roles.deputy), (Some(1), Some(2)));
        club.review_goalkeeping_department(date);
        assert_eq!(club.keeper_plan().unwrap().deputy(), Some(2));
    }

    #[test]
    fn loan_cover_uses_the_gloves_available_during_the_term() {
        use crate::club::team::fitness::fixture_window::FixtureRun;
        use crate::transfers::squad::arrival::LoanPromise;
        use crate::transfers::tests::kit::{TestClub, TestCountry};
        use chrono::Duration;

        let date = Gk::date();
        let mut buyer = Gk::club(true);
        buyer.review_goalkeeping_department(date);
        let fixtures: Vec<_> = (1..=21).map(|w| date + Duration::weeks(w)).collect();
        buyer.teams.main_mut().unwrap().fixture_window.domestic =
            FixtureRun::dated(&fixtures, &[], 0.6);
        let seller = TestClub::new(200)
            .players(vec![Gk::keeper(999, 25, 140)])
            .build();
        let share = |club: &Club, start, days| {
            let world = TestCountry::new(1)
                .clubs(vec![club.clone(), seller.clone()])
                .build();
            let end = start + Duration::days(days);
            LoanPromise::domestic(&world, 100, 200, 999, false, end, start)
                .and_then(|terms| terms.playing_time)
                .map_or(0.0, |role| role.share)
        };
        assert_eq!(share(&buyer, date, 30), 0.0);
        let mut without_starter = buyer.clone();
        without_starter
            .teams
            .main_mut()
            .unwrap()
            .players
            .players
            .retain(|p| p.id != 1);
        assert!(
            share(&without_starter, date, 30) > 0.04,
            "the departed starter's shirt is open"
        );
        for keeper in &mut buyer.teams.main_mut().unwrap().players.players {
            keeper.player_attributes.injury_days_remaining = 30;
        }
        let short = share(&buyer, date, 30);
        let longer = share(&buyer, date, 150);
        assert!(short > longer && longer > 0.0);
        let mut break_only = buyer.clone();
        break_only.teams.main_mut().unwrap().fixture_window.domestic =
            FixtureRun::dated(&fixtures[4..], &[], 0.6);
        assert_eq!(share(&break_only, date, 30), 0.0);
        assert!(share(&break_only, date, 150) < longer);
        buyer
            .teams
            .main_mut()
            .unwrap()
            .staffs
            .goalkeeping_lead_mut()
            .unwrap()
            .keeper_plan
            .credit(0.20);
        let credit = buyer.keeper_plan().unwrap().credibility();
        for team in &mut buyer.teams.teams {
            team.players.players.clear();
        }
        let vacant = share(&buyer, date, 150);
        assert!(vacant >= short);
        let next = date + Duration::days(60);
        buyer.review_goalkeeping_department(next);
        assert!(buyer.keeper_plan().is_none());
        assert_eq!(share(&buyer, next, 150), vacant);
        buyer
            .teams
            .main_mut()
            .unwrap()
            .players
            .players
            .push(Gk::keeper(8, 24, 135));
        buyer.review_goalkeeping_department(next);
        assert_eq!(buyer.keeper_plan().unwrap().credibility(), credit);
    }

    #[test]
    fn provisional_order_survives_the_first_week_and_replaces_departed_members() {
        let date = Gk::date();
        let mut club = Gk::club(false);
        assert!(club.senior_keeper_roles(date).contains(2));
        assert!(club.keeper_plan().is_none());
        let changes = club.review_goalkeeping_department(date);
        assert_eq!(changes.iter().filter(|(id, _)| *id == 2).count(), 1);
        assert!(club.review_goalkeeping_department(date).is_empty());
        club.teams.teams[0]
            .players
            .find_mut(1)
            .unwrap()
            .statuses
            .add(date, crate::PlayerStatusType::Trn);
        let brief = club.keeper_selection_brief(date).unwrap();
        assert_eq!(brief.number_one, Some(2));
        assert!(!club.senior_keeper_roles(date).contains(1));
        assert_eq!(club.keeper_plan().unwrap().number_one(), Some(1));
    }

    #[test]
    fn the_review_stands_for_a_month() {
        let mut club = Gk::club(true);
        club.review_goalkeeping_department(Gk::date());
        let again = club.review_goalkeeping_department(Gk::date());
        assert!(
            again.is_empty(),
            "a plan revised today is not revised again tomorrow"
        );
    }

    #[test]
    fn the_matchday_brief_carries_the_order_and_the_nomination() {
        let mut club = Gk::club(true);
        club.review_goalkeeping_department(Gk::date());

        let brief = club
            .keeper_selection_brief(Gk::date())
            .expect("a reviewed room has something to say");
        assert_eq!(brief.number_one, Some(1));
        assert_eq!(brief.deputy, Some(2));
        assert!(brief.authority > 0.0);
        assert_eq!(brief.nominated, Some(4));
        assert_eq!(
            brief.keeper_for(
                &KeeperFixture {
                    stakes: 0.20,
                    domestic_cup_progress: None,
                },
                &[1, 2, 3, 4]
            ),
            Some(4),
            "in a fixture the club can afford, the boy is the pick"
        );
    }

    #[test]
    fn the_nominated_academy_keeper_joins_the_senior_matchday_pool() {
        let mut club = Gk::club(true);
        club.review_goalkeeping_department(Gk::date());

        let called_up: Vec<u32> = club
            .keeper_call_ups(10, Gk::date())
            .iter()
            .map(|p| p.id)
            .collect();
        assert_eq!(called_up, vec![4], "he travels with the first team");
    }

    #[test]
    fn an_ageing_number_one_opens_a_succession_and_the_veteran_third_keeps_his_job() {
        let mut club = Gk::club(true);
        club.review_goalkeeping_department(Gk::date());
        let plan = club.keeper_plan().unwrap();

        assert!(plan.succession() >= KeeperSuccession::Watch);
        assert!(
            plan.advice_for(1)
                .any(|r| r.advice == KeeperAdvice::OpenTheSuccession),
            "a thirty-four-year-old number one is a question worth asking"
        );
        assert!(
            plan.advice_for(3)
                .any(|r| r.advice == KeeperAdvice::KeepHimAsTheSeniorVoice),
            "the veteran third keeper has a job, and it is not being sold"
        );
    }

    #[test]
    fn a_club_with_no_backroom_at_all_has_no_department() {
        let mut club = Gk::club(false);
        club.teams.teams[0].staffs = StaffCollection::new(Vec::new());
        let changes = club.review_goalkeeping_department(Gk::date());
        assert!(changes.is_empty());
        assert!(club.keeper_plan().is_none());
        assert_eq!(
            club.keeper_selection_brief(Gk::date()).unwrap().number_one,
            Some(1)
        );
        assert!(club.keeper_plan().is_none());
    }

    #[test]
    fn a_nomination_the_manager_acted_on_raises_the_department_standing() {
        let mut club = Gk::club(true);
        club.review_goalkeeping_department(Gk::date());
        let before = club.keeper_plan().unwrap().credibility();
        assert_eq!(club.keeper_plan().unwrap().nominated(Gk::date()), Some(4));

        // He played. A month later the department is reviewed again.
        for team in club.teams.teams.iter_mut() {
            if let Some(player) = team.players.players.iter_mut().find(|p| p.id == 4) {
                player.statistics.played = 2;
            }
        }
        let next = Gk::date() + chrono::Duration::days(31);
        club.review_goalkeeping_department(next);

        assert!(
            club.keeper_plan().unwrap().credibility() > before,
            "a request that turned into minutes is why he gets listened to next time"
        );
    }

    #[test]
    fn the_pecking_order_survives_the_plan_changing_hands() {
        // Reviewed by a manager with no specialist on the books.
        let mut club = Gk::club(false);
        club.review_goalkeeping_department(Gk::date());
        let order = club.keeper_plan().map(|p| p.number_one());
        assert_eq!(order, Some(Some(1)));

        // The club then hires a goalkeeping coach: the desk moves, the
        // club's number one does not.
        club.teams.teams[0].staffs.push(Gk::specialist(900));
        assert_eq!(
            club.keeper_plan().map(|p| p.number_one()),
            Some(Some(1)),
            "a change of holder is not a change of number one"
        );

        let next = Gk::date() + chrono::Duration::days(31);
        club.review_goalkeeping_department(next);
        assert_eq!(club.keeper_plan().map(|p| p.number_one()), Some(Some(1)));

        let holders = club.teams.teams[0]
            .staffs
            .iter()
            .filter(|s| !s.keeper_plan.is_empty())
            .count();
        assert_eq!(holders, 1, "exactly one live plan at the club");
    }
}
