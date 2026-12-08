use crate::club::academy::ClubAcademy;
use crate::shared::{Currency, CurrencyValue};
use crate::transfers::deal::reason::TransferReason;
use crate::transfers::{CompletedTransfer, TransferType};
use crate::{Club, Player, TeamType};
use chrono::NaiveDate;
use log::debug;

impl Club {
    /// Each week a club can promote fit academy players to a youth side with
    /// fixtures. A squad below eleven can fill its bench up to fourteen.
    /// A side without a registered keeper of borrowing age can take one
    /// academy goalkeeper. All brackets share the academy's monthly allowance.
    pub(crate) fn process_youth_emergency_callups(
        &mut self,
        date: NaiveDate,
    ) -> Vec<CompletedTransfer> {
        let mut budget = self.academy.emergency_allowance(date);
        if budget == 0 {
            return Vec::new();
        }

        let mut transfers = Vec::new();
        let main_team_name = self
            .teams
            .main()
            .map(|t| t.name.clone())
            .unwrap_or_else(|| self.name.clone());

        // Lowest bracket first: an academy boy belongs in the youngest
        // squad he is eligible for, and older brackets are fed by the boys
        // who outgrow it. Only a squad with fixtures is in an emergency —
        // ranking by the size of the hole sent fourteen-year-olds into a
        // league-less U21 that never plays while the U19 next to it
        // forfeited.
        for &team_type in TeamType::YOUTH_PROGRESSION {
            if budget == 0 {
                break;
            }
            let Some(idx) = self.teams.index_of_type(team_type) else {
                continue;
            };
            let squad = self.teams.teams[idx].players.len();
            let called_up = self.emergency_youth_players(idx, date, budget);
            if called_up.is_empty() {
                continue;
            }
            budget = budget.saturating_sub(called_up.len());
            // Career history files youth squads under the main team.
            let career_home = self
                .teams
                .main()
                .unwrap_or(&self.teams.teams[idx])
                .history_info();

            debug!(
                "academy {}: {} emergency call-ups into {:?} (squad was {})",
                self.name,
                called_up.len(),
                team_type,
                squad
            );

            for mut player in called_up {
                self.register_academy_graduate(&mut player, &career_home, date);
                transfers.push(
                    CompletedTransfer::new(
                        player.id,
                        player.full_name.to_string(),
                        0,
                        0,
                        "Academy".to_string(),
                        self.id,
                        main_team_name.clone(),
                        date,
                        CurrencyValue::new(0.0, Currency::Usd),
                        TransferType::Free,
                    )
                    .with_reason(TransferReason::key(
                        "signing_reason_academy_emergency_callup",
                    )),
                );
                self.teams.teams[idx].players.add(player);
            }
        }

        if !transfers.is_empty() {
            self.academy.record_emergency_call_up(date);
        }
        transfers
    }

    fn emergency_youth_players(
        &mut self,
        idx: usize,
        date: NaiveDate,
        budget: usize,
    ) -> Vec<Player> {
        let team = &self.teams.teams[idx];
        let size = team.players.len();
        if team.league_id.is_none() || size >= ClubAcademy::SOFT_MAX_YOUTH_SIZE {
            return Vec::new();
        }
        // A registered keeper's temporary absence is a matchday selection decision.
        // A permanent academy place is justified when the club has nobody of borrowing age.
        let has_keeper = self.teams.teams.iter().any(|squad| {
            squad.players.players.iter().any(|p| {
                p.positions.is_goalkeeper() && team.team_type.can_register_guest(p.birth_date, date)
            })
        });
        let mut players = Vec::new();
        if !has_keeper && let Some(keeper) = self.academy.emergency_goalkeeper(date) {
            players.push(keeper);
        }
        if size < ClubAcademy::EMERGENCY_YOUTH_SIZE {
            let wanted = (ClubAcademy::EMERGENCY_YOUTH_TARGET - size).min(budget);
            players.extend(self.academy.emergency_call_up(date, wanted - players.len()));
        }
        players
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::academy::ClubAcademy;
    use crate::r#match::SelectionContext;
    use crate::shared::Location;
    use crate::{
        ClubColors, ClubFacilities, ClubFinances, ClubStatus, PeopleNameGeneratorData,
        PlayerCollection, PlayerGenerator, PlayerPositionType, StaffCollection, TeamBuilder,
        TeamCollection, TeamReputation, TrainingSchedule,
    };
    use chrono::Datelike;

    struct Fixture;

    impl Fixture {
        fn date() -> NaiveDate {
            // A Monday well away from any season boundary, so nothing but
            // the weekly emergency pass could be moving players.
            NaiveDate::from_ymd_opt(2026, 9, 7).unwrap()
        }

        fn names() -> PeopleNameGeneratorData {
            PeopleNameGeneratorData {
                first_names: vec!["Test".into()],
                last_names: vec!["Prospect".into()],
                nicknames: vec![],
            }
        }

        fn prospect(age: u8) -> Player {
            let date = Self::date();
            let mut player = PlayerGenerator::generate(
                1,
                date,
                PlayerPositionType::MidfielderCenter,
                10,
                &Self::names(),
            );
            player.birth_date = NaiveDate::from_ymd_opt(date.year() - age as i32, 1, 1).unwrap();
            player.player_attributes.condition = 8500;
            player.player_attributes.jadedness = 0;
            player.player_attributes.is_injured = false;
            player
        }

        fn keeper(id: u32, age: u8) -> Player {
            let mut player = Self::prospect(age);
            player.id = id;
            player.positions = crate::PlayerPositions {
                positions: vec![crate::PlayerPosition {
                    position: PlayerPositionType::Goalkeeper,
                    level: 20,
                }],
            };
            player
        }

        fn training_schedule() -> TrainingSchedule {
            use chrono::NaiveTime;
            TrainingSchedule::new(
                NaiveTime::from_hms_opt(9, 0, 0).unwrap(),
                NaiveTime::from_hms_opt(15, 0, 0).unwrap(),
            )
        }

        fn team(id: u32, name: &str, team_type: TeamType, players: Vec<Player>) -> crate::Team {
            TeamBuilder::new()
                .id(id)
                .league_id(Some(1))
                .club_id(100)
                .name(name.to_string())
                .slug(name.to_lowercase())
                .team_type(team_type)
                .players(PlayerCollection::new(players))
                .staffs(StaffCollection::new(Vec::new()))
                .reputation(TeamReputation::new(500, 500, 500))
                .training_schedule(Self::training_schedule())
                .build()
                .unwrap()
        }

        /// Main + U18 + U20 — the commonest shape in the shipped world,
        /// and the one the annual round only ever feeds at one end.
        fn club(u18: usize, u20: usize, academy_ages: &[u8]) -> Club {
            let mut academy = ClubAcademy::new(8);
            for age in academy_ages {
                academy.players.add(Self::prospect(*age));
            }
            let teams = vec![
                Self::team(10, "Main", TeamType::Main, Vec::new()),
                Self::team(
                    11,
                    "U18",
                    TeamType::U18,
                    (0..u18).map(|_| Self::prospect(17)).collect(),
                ),
                Self::team(
                    12,
                    "U20",
                    TeamType::U20,
                    (0..u20).map(|_| Self::prospect(19)).collect(),
                ),
            ];
            Club::new(
                100,
                "Club".to_string(),
                Location::new(1),
                ClubFinances::new(10_000_000, Vec::new()),
                academy,
                ClubStatus::Professional,
                ClubColors::default(),
                TeamCollection::new(teams),
                ClubFacilities::default(),
            )
        }

        fn squad(club: &Club, team_type: TeamType) -> usize {
            club.teams
                .teams
                .iter()
                .find(|t| t.team_type == team_type)
                .map(|t| t.players.len())
                .unwrap_or(0)
        }
    }

    #[test]
    fn empty_youth_squad_is_filled_from_the_academy_the_same_week() {
        // The bug this exists for: a new world whose U18 has no players
        // and whose country's season started three weeks before the
        // simulation did, leaving a full academy and an empty team sheet
        // for eleven months.
        let date = Fixture::date();
        let mut club = Fixture::club(0, 12, &[15; 40]);

        let transfers = club.process_youth_emergency_callups(date);

        assert_eq!(
            Fixture::squad(&club, TeamType::U18),
            ClubAcademy::EMERGENCY_YOUTH_TARGET,
            "an empty U18 is topped up to a fielding eleven plus subs"
        );
        assert_eq!(transfers.len(), ClubAcademy::EMERGENCY_YOUTH_TARGET);
        assert!(
            transfers
                .iter()
                .all(|t| t.reason.key == "signing_reason_academy_emergency_callup"),
            "the history line must read as an emergency call-up, not graduation day"
        );
        assert_eq!(
            Fixture::squad(&club, TeamType::U20),
            12,
            "a U20 that can already field a team is left alone"
        );
    }

    #[test]
    fn a_called_up_boy_starts_his_career_under_the_main_team() {
        let date = Fixture::date();
        let mut club = Fixture::club(0, 12, &[15; 40]);

        club.process_youth_emergency_callups(date);

        let u18 = club
            .teams
            .teams
            .iter()
            .find(|t| t.team_type == TeamType::U18)
            .unwrap();
        assert!(!u18.players.players.is_empty());
        for player in &u18.players.players {
            let spell = player
                .statistics_history
                .current
                .iter()
                .find(|e| e.departed_date.is_none())
                .expect("a called-up boy must have an open career spell");
            assert_eq!(spell.team_slug, "main");
            assert_eq!(spell.joined_date, date);
        }
    }

    #[test]
    fn emergency_graduates_receive_their_development_plans_on_registration() {
        let date = Fixture::date();
        let mut club = Fixture::club(10, 14, &[16; 30]);
        club.academy.players.add(Fixture::keeper(810, 16));
        let moves = club.process_youth_emergency_callups(date);
        assert_eq!(moves.len(), 4);
        for moved in moves {
            let graduate = club.teams.teams[1].players.find(moved.player_id).unwrap();
            let plan = graduate
                .plan()
                .expect("a graduated player has a club development plan from his registration day");
            let expected =
                crate::PlayerPlan::from_graduation(graduate.position().position_group(), date);
            assert_eq!(plan.stage, expected.stage);
            assert_eq!(plan.role, expected.role);
            assert_eq!(plan.mandate, expected.mandate);
            assert_eq!(plan.stage_since, date);
            assert_eq!(plan.review_on, expected.review_on);
        }
        assert!(
            club.academy
                .players
                .players
                .iter()
                .all(|p| p.plan().is_none())
        );
    }

    #[test]
    fn a_keeperless_youth_squad_can_call_up_one_academy_keeper() {
        let date = Fixture::date();
        let mut club = Fixture::club(22, 4, &[15; 27]);
        let mut keeper = Fixture::keeper(2001052498, 16);
        keeper.birth_date = NaiveDate::from_ymd_opt(2010, 5, 14).unwrap();
        club.academy.players.add(keeper);
        // The older side has no fixtures to staff.
        club.teams.teams[2].league_id = None;
        assert!(club.academy.emergency_allowance(date) > 0);
        let transfers = club.process_youth_emergency_callups(date);
        assert_eq!(
            transfers.len(),
            1,
            "22 outfielders, no registered keeper within the borrowing age, one fit academy keeper"
        );
        let youth = &club.teams.teams[1];
        assert_eq!(youth.players.len(), 23);
        assert_eq!(club.academy.players.len(), 27);
        let ctx = SelectionContext {
            date,
            is_friendly: true,
            ..Default::default()
        };
        let sheet = youth.get_rotation_match_squad_with_reserves(&[], &ctx);
        let starter = sheet
            .main_squad
            .iter()
            .find(|p| p.tactical_position.current_position == PlayerPositionType::Goalkeeper)
            .unwrap();
        assert_eq!(starter.id, 2001052498);
        assert!(
            club.process_youth_emergency_callups(date + chrono::Duration::days(35))
                .is_empty()
        );
    }

    #[test]
    fn a_youth_squad_can_borrow_a_registered_keeper_until_his_birthday() {
        let date = Fixture::date();
        let mut club = Fixture::club(22, 14, &[15; 27]);
        let mut senior = Fixture::keeper(801, 23);
        senior.birth_date = NaiveDate::from_ymd_opt(2002, 9, 8).unwrap();
        senior.player_attributes.is_injured = true;
        club.teams.teams[0].players.add(senior);
        club.academy.players.add(Fixture::keeper(802, 16));
        club.academy.players.add(Fixture::keeper(803, 16));
        assert!(club.process_youth_emergency_callups(date).is_empty());
        let moves = club.process_youth_emergency_callups(date.succ_opt().unwrap());
        assert_eq!(moves.len(), 1);
        assert_eq!(Fixture::squad(&club, TeamType::U18), 23);
        assert_eq!(Fixture::squad(&club, TeamType::U20), 14);
        assert!(
            club.teams.teams[1]
                .players
                .players
                .iter()
                .any(|p| p.positions.is_goalkeeper())
        );
    }

    #[test]
    fn a_short_squad_keeps_one_place_for_a_ready_goalkeeper() {
        let date = Fixture::date();
        let mut club = Fixture::club(10, 14, &[17; 30]);
        let mut keeper = Fixture::keeper(804, 14);
        keeper.player_attributes.current_ability = 1;
        club.academy.players.add(keeper);
        let count = club.academy.players.len();
        let moves = club.process_youth_emergency_callups(date);
        assert_eq!(moves.len(), 4);
        assert_eq!(Fixture::squad(&club, TeamType::U18), 14);
        assert_eq!(club.academy.players.len(), count - 4);
        assert!(
            club.teams.teams[1]
                .players
                .players
                .iter()
                .any(|p| p.id == 804)
        );
    }

    #[test]
    fn a_goalkeeping_vacancy_respects_player_welfare_and_squad_capacity() {
        let date = Fixture::date();
        let mut club = Fixture::club(22, 14, &[15; 27]);
        club.teams.teams[2].league_id = None;
        club.academy.players.add(Fixture::keeper(805, 13));
        let mut injured = Fixture::keeper(806, 17);
        injured.player_attributes.is_injured = true;
        club.academy.players.add(injured);
        let mut tired = Fixture::keeper(807, 16);
        tired.player_attributes.jadedness = 7501;
        club.academy.players.add(tired);
        let mut unfit = Fixture::keeper(808, 16);
        unfit.player_attributes.condition = 4999;
        club.academy.players.add(unfit);
        assert!(club.process_youth_emergency_callups(date).is_empty());
        club.academy.players.add(Fixture::keeper(809, 16));
        while club.teams.teams[1].players.len() < ClubAcademy::SOFT_MAX_YOUTH_SIZE {
            club.teams.teams[1].players.add(Fixture::prospect(17));
        }
        assert!(club.process_youth_emergency_callups(date).is_empty());
    }

    #[test]
    fn academy_age_limits_follow_the_players_birthday() {
        use crate::academy::AcademyCallUpMode;
        let date = Fixture::date();
        let birthday = date.succ_opt().unwrap();
        let mut academy = Fixture::club(11, 12, &[15; 27]).academy;
        let mut young = Fixture::keeper(901, 14);
        young.birth_date = NaiveDate::from_ymd_opt(2012, 9, 8).unwrap();
        assert!(
            !academy.is_call_up_eligible(&young, date, AcademyCallUpMode::Emergency),
            "still thirteen"
        );
        assert!(academy.is_call_up_eligible(&young, birthday, AcademyCallUpMode::Emergency));
        let mut overdue = Fixture::prospect(17);
        overdue.id = 902;
        overdue.birth_date = NaiveDate::from_ymd_opt(2009, 9, 8).unwrap();
        academy.players.add(overdue);
        assert!(academy.graduate_age_overdue(date, 17, 1).is_empty());
        assert_eq!(academy.graduate_age_overdue(birthday, 17, 1)[0].id, 902);
        let mut senior = Fixture::keeper(903, 18);
        senior.birth_date = NaiveDate::from_ymd_opt(2008, 9, 8).unwrap();
        assert!(academy.is_graduation_eligible(&senior, date));
        assert!(!academy.is_graduation_eligible(&senior, birthday));
        academy.players.add(senior);
        assert!(academy.release_aged_out_players(date).is_empty());
        assert_eq!(academy.release_aged_out_players(birthday)[0].id, 903);
    }

    #[test]
    fn a_healthy_youth_squad_is_left_alone() {
        let date = Fixture::date();
        let mut club = Fixture::club(11, 14, &[15; 40]);
        let before = club.academy.players.players.len();

        let transfers = club.process_youth_emergency_callups(date);

        assert!(transfers.is_empty(), "eleven players can field a team");
        assert_eq!(club.academy.players.players.len(), before);
    }

    #[test]
    fn both_short_squads_are_fed_lowest_bracket_first() {
        let date = Fixture::date();
        let mut club = Fixture::club(0, 0, &[15; 60]);

        club.process_youth_emergency_callups(date);

        assert_eq!(
            Fixture::squad(&club, TeamType::U18),
            ClubAcademy::EMERGENCY_YOUTH_TARGET
        );
        assert_eq!(
            Fixture::squad(&club, TeamType::U20),
            ClubAcademy::EMERGENCY_YOUTH_TARGET,
            "the U20 gets the rest of the month's budget"
        );
    }

    /// A squad with no fixtures is not in an emergency: academy boys go to
    /// the side that plays, not to a league-less older bracket.
    #[test]
    fn a_squad_without_fixtures_is_not_fed_from_the_academy() {
        let date = Fixture::date();
        let mut club = Fixture::club(0, 0, &[15; 60]);
        club.teams.teams[2].league_id = None;

        club.process_youth_emergency_callups(date);

        assert_eq!(
            Fixture::squad(&club, TeamType::U18),
            ClubAcademy::EMERGENCY_YOUTH_TARGET
        );
        assert_eq!(Fixture::squad(&club, TeamType::U20), 0);
    }

    #[test]
    fn the_rescue_runs_once_a_month_however_often_it_is_asked() {
        let date = Fixture::date();
        let mut club = Fixture::club(0, 12, &[15; 40]);

        assert!(!club.process_youth_emergency_callups(date).is_empty());
        let after_first = club.academy.players.players.len();

        // Next Monday, and the one after: even a squad pushed straight
        // back under the line waits for the new month rather than
        // draining the academy every week.
        club.teams.teams[1].players.players.clear();
        for next in [
            NaiveDate::from_ymd_opt(2026, 9, 14).unwrap(),
            NaiveDate::from_ymd_opt(2026, 9, 21).unwrap(),
        ] {
            assert!(
                club.process_youth_emergency_callups(next).is_empty(),
                "the academy answers one emergency a month"
            );
            assert_eq!(club.academy.players.players.len(), after_first);
        }

        let next_month = NaiveDate::from_ymd_opt(2026, 10, 5).unwrap();
        assert!(
            !club.process_youth_emergency_callups(next_month).is_empty(),
            "the budget reopens the following month"
        );
    }

    #[test]
    fn a_club_with_nothing_left_to_give_does_not_invent_players() {
        // Academy already at its bootstrap line: the rescue must decline
        // rather than drain it and let the backfill mint a year group.
        let date = Fixture::date();
        let mut club = Fixture::club(0, 0, &[15; 8]);
        let before = club.academy.players.players.len();

        let transfers = club.process_youth_emergency_callups(date);

        assert!(transfers.is_empty());
        assert_eq!(club.academy.players.players.len(), before);
        assert_eq!(Fixture::squad(&club, TeamType::U18), 0);
    }
}
