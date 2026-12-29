//! The day before a fixture: which of the club's players go with which of
//! its sides tomorrow.
//!
//! The matchday itself only reads. Squads for a whole country are picked
//! side by side, so who is lent where has to be settled before the day
//! starts, and the club is the one owner that sees every roster.

use crate::club::tick::squad::opportunity::Opportunity;
use chrono::{Duration, NaiveDate};
use rustc_hash::FxHashSet;
use std::cmp::Reverse;

use crate::club::player::events::discipline::CompetitionFamily;
use crate::club::staff::AbilityEstimator;
use crate::club::staff::CoachSquadPlan;
use crate::continent::ContinentalRegulations;
use crate::league::LeagueRegulations;
use crate::r#match::squad::selection::helpers::DEFAULT_SQUAD_SIZE;
use crate::{Club, Player, Team, TeamType};

pub(crate) struct SideAssignment {
    pub(crate) player_id: u32,
    pub(crate) team_id: u32,
    pub(crate) ordinary: Option<u32>,
}

pub(crate) struct MatchdayAssignmentPass<'a> {
    club: &'a Club,
    day: NaiveDate,
    /// The club's sides with a fixture on the day, most senior first.
    sides: Vec<&'a Team>,
    /// The men the first team would name on the day or the day after it.
    held: FxHashSet<u32>,
    taken: FxHashSet<u32>,
    /// Sides already sent a goalkeeper for the day.
    sent_a_keeper: FxHashSet<u32>,
    pinned_keepers: usize,
    assignments: Vec<SideAssignment>,
}

impl<'a> MatchdayAssignmentPass<'a> {
    /// The most first-team players one fixture of another side takes, so
    /// the side's own players keep most of its shirts.
    pub(crate) const RELEASED_PER_FIXTURE: usize = 3;
    /// Days without a match from any side before a man is short of football:
    /// he was not used in his side's last fixture.
    const IDLE_DAYS: u16 = 7;
    /// Match sharpness, 0..20, below which a man back from an absence
    /// still needs a game.
    const SHARP: f32 = 15.0;
    /// The part of his planned football a man has missed before he counts
    /// as short of it.
    const SHORT: f32 = 0.5;
    /// The shortest bench that names a second goalkeeper.
    const SECOND_KEEPER_BENCH: u8 = 12;

    pub(crate) fn new(club: &'a Club, day: NaiveDate) -> Self {
        let mut sides: Vec<&Team> = club
            .teams
            .iter()
            .filter(|t| t.fixture_window.plays_on(day))
            .collect();
        sides.sort_by_key(|t| (t.team_type.seniority(), t.id));
        MatchdayAssignmentPass {
            club,
            day,
            sides,
            held: FxHashSet::default(),
            taken: FxHashSet::default(),
            sent_a_keeper: FxHashSet::default(),
            pinned_keepers: 0,
            assignments: Vec::new(),
        }
    }

    pub(crate) fn run(self) -> Vec<SideAssignment> {
        let (club, day) = (self.club, self.day);
        let mut decisions = self.allocate(true);
        // Only clubs with pins need the fallback decisions. A later edit
        // can remove the pin without cancelling an independent call-up.
        if decisions.iter().any(|d| d.ordinary.is_none()) {
            let ordinary = Self::new(club, day).allocate(false);
            for claim in decisions.iter_mut().filter(|d| d.ordinary.is_none()) {
                claim.ordinary = ordinary
                    .iter()
                    .find(|d| d.player_id == claim.player_id)
                    .map(|d| d.team_id);
            }
        }
        decisions
    }

    fn allocate(mut self, pins: bool) -> Vec<SideAssignment> {
        if self.sides.is_empty() {
            return self.assignments;
        }
        self.held = self.held_by_the_first_team();
        if pins {
            self.pin_force_selected();
        }
        self.assign_senior_keepers();
        self.find_keepers();
        self.offer_trial();
        self.cover_senior_outfield_shortfall();
        self.release_from_the_first_team();
        self.assign_guests();
        self.assignments
    }

    /// A manager's pin is a first-team pin: on a day the first team has a
    /// competitive fixture, every flagged player at the club goes with it,
    /// whatever side he is registered with and whatever those sides play.
    /// The pin is marked taken like any other assignment, so keeper
    /// allocation, shortfall cover and release leave him where he is.
    fn pin_force_selected(&mut self) {
        let Some(main) = self.club.teams.main() else {
            return;
        };
        let Some(family) = main.fixture_window.competes_on(self.day) else {
            return;
        };
        for (_, player) in self
            .club
            .teams
            .players_by_side()
            .filter(|(_, p)| p.is_force_match_selection)
        {
            // A claim prevents a second sheet. It grants no clearance
            // and an unavailable keeper cannot count as keeper cover.
            self.taken.insert(player.id);
            if player.positions.is_goalkeeper() && Self::can_play(player, Some(family)) {
                self.pinned_keepers += 1;
                self.sent_a_keeper.insert(main.id);
            }
            self.assignments.push(SideAssignment {
                player_id: player.id,
                team_id: main.id,
                ordinary: None,
            });
        }
    }

    fn offer_trial(&mut self) {
        let Some(main) = self.club.teams.main() else {
            return;
        };
        let Some(family) = main.fixture_window.competes_on(self.day) else {
            return;
        };
        let next = self
            .club
            .teams
            .iter()
            .filter(|t| t.id == main.id || !t.fixture_window.plays_on(self.day))
            .flat_map(|t| t.players.iter())
            .filter(|p| {
                !self.taken.contains(&p.id)
                    && !p.positions.is_goalkeeper()
                    && Self::can_play(p, Some(family))
            })
            .filter_map(|p| {
                let trial = p.mind.career.history.home.trial?;
                (trial.holds(self.day)
                    && (trial.fixture.is_none() || trial.scheduled(self.day))
                    && main.tactics().positions().contains(&trial.position)
                    && p.can_trial_at(trial.position))
                .then_some((
                    p,
                    (
                        trial.fixture.is_none(),
                        trial.starts,
                        trial.minutes,
                        trial.until,
                        p.id,
                    ),
                ))
            })
            .min_by_key(|(_, key)| *key);
        if let Some((player, _)) = next {
            self.assign(player, main);
        }
    }

    fn cover_senior_outfield_shortfall(&mut self) {
        let Some(main) = self.club.teams.main() else {
            return;
        };
        let Some(family) = main.fixture_window.competes_on(self.day) else {
            return;
        };
        let fit = |p: &Player| !p.positions.is_goalkeeper() && Self::can_play(p, Some(family));
        let senior: Vec<_> = main.players.iter().filter(|p| fit(p)).collect();
        let short = (DEFAULT_SQUAD_SIZE - 1).saturating_sub(senior.len());
        if short == 0 {
            return;
        }
        let mut candidates = Vec::new();
        for donor in self.club.teams.other_sides(main.id) {
            let donor_family = donor.fixture_window.competes_on(self.day);
            let mut available: Vec<_> = donor
                .players
                .iter()
                .filter(|p| {
                    fit(p) && Self::can_play(p, donor_family) && !self.taken.contains(&p.id)
                })
                .collect();
            let spare = if donor.fixture_window.plays_on(self.day) {
                available.len().saturating_sub(DEFAULT_SQUAD_SIZE - 1)
            } else {
                available.len()
            };
            available.sort_by_key(|p| {
                (
                    senior
                        .iter()
                        .filter(|other| other.position() == p.position())
                        .count(),
                    Reverse(AbilityEstimator::observable_level(p)),
                    p.id,
                )
            });
            candidates.extend(available.into_iter().take(spare));
        }
        let mut cover = senior;
        for _ in 0..short {
            let Some((index, _)) = candidates.iter().enumerate().min_by_key(|(_, p)| {
                (
                    cover
                        .iter()
                        .filter(|other| other.position() == p.position())
                        .count(),
                    Reverse(AbilityEstimator::observable_level(p)),
                    p.id,
                )
            }) else {
                break;
            };
            let player = candidates.swap_remove(index);
            self.assign(player, main);
            cover.push(player);
        }
    }

    fn assign_guests(&mut self) {
        for side in self.sides.clone() {
            if !matches!(side.team_type, TeamType::U18 | TeamType::U19) {
                continue;
            }
            let mut excluded = self.held.clone();
            excluded.extend(&self.taken);
            let assigned = self
                .assignments
                .iter()
                .filter(|a| a.team_id == side.id)
                .filter_map(|a| {
                    self.club
                        .teams
                        .find_team_with_player(a.player_id)?
                        .players
                        .find(a.player_id)
                });
            for p in self
                .club
                .development_guests(side, self.day, &excluded, assigned)
            {
                self.assign(p, side);
            }
        }
    }

    fn assign(&mut self, player: &Player, side: &Team) {
        self.taken.insert(player.id);
        if player.positions.is_goalkeeper() {
            self.sent_a_keeper.insert(side.id);
        }
        self.assignments.push(SideAssignment {
            player_id: player.id,
            team_id: side.id,
            ordinary: Some(side.id),
        });
    }

    /// Whether a man can be named in a fixture of `family`, a development
    /// fixture when there is none.
    fn can_play(player: &Player, family: Option<CompetitionFamily>) -> bool {
        !player.player_attributes.is_injured
            && !player.statuses.is_on_international_duty()
            && !player.immediate_departure()
            && family.is_none_or(|family| !player.banned_for(family))
    }

    fn free_keepers(&self, team: &'a Team, family: Option<CompetitionFamily>) -> Vec<&'a Player> {
        team.players
            .iter()
            .filter(|p| p.positions.is_goalkeeper())
            .filter(|p| !self.taken.contains(&p.id) && Self::can_play(p, family))
            .collect()
    }

    fn assign_senior_keepers(&mut self) {
        let Some(main) = self.club.teams.main() else {
            return;
        };
        let Some(family) = main.fixture_window.competes_on(self.day) else {
            return;
        };
        let brief = self
            .club
            .keeper_selection_brief(self.day)
            .unwrap_or_default();
        let mut have = self.free_keepers(main, Some(family)).len() + self.pinned_keepers;
        let desired = [brief.nominated, brief.number_one, brief.deputy, brief.third];
        for id in desired.into_iter().flatten() {
            if self.taken.contains(&id) || !self.held.contains(&id) {
                continue;
            }
            let Some(donor) = self
                .club
                .teams
                .find_team_with_player(id)
                .filter(|t| t.id != main.id)
            else {
                continue;
            };
            let keeper = donor.players.find(id).expect("keeper's home squad");
            if donor.fixture_window.plays_on(self.day)
                && self
                    .free_keepers(donor, donor.fixture_window.competes_on(self.day))
                    .iter()
                    .all(|other| other.id == id)
            {
                continue;
            }
            if Self::can_play(keeper, Some(family)) {
                self.assign(keeper, main);
                have += 1;
            }
        }
        // A suspension can leave a starter but no substitute. Use one spare
        // from a playing donor if the declared men cannot fill both shirts.
        while have < 2 {
            let Some(keeper) = self.spare_keeper(main, Some(family)) else {
                break;
            };
            self.assign(keeper, main);
            have += 1;
        }
    }

    /// A side with no goalkeeper for the day takes one from the nearest
    /// side that can spare him. A side with a fixture of its own keeps
    /// one, and the first team keeps the men it would name. Of the two
    /// sides the more senior has the better keeper.
    fn find_keepers(&mut self) {
        for side in self.sides.clone() {
            let family = side.fixture_window.competes_on(self.day);
            if self.sent_a_keeper.contains(&side.id) || !self.free_keepers(side, family).is_empty()
            {
                continue;
            }
            if let Some(keeper) = self.spare_keeper(side, family) {
                self.assign(keeper, side);
            }
        }
    }

    fn spare_keeper(&self, side: &Team, family: Option<CompetitionFamily>) -> Option<&'a Player> {
        let rank = side.team_type.seniority();
        self.club
            .teams
            .other_sides(side.id)
            .flat_map(|donor| {
                let needs_one = donor.fixture_window.plays_on(self.day);
                let kept = if needs_one {
                    self.free_keepers(donor, donor.fixture_window.competes_on(self.day))
                } else {
                    Vec::new()
                };
                self.free_keepers(donor, family)
                    .into_iter()
                    .filter(|p| side.team_type == TeamType::Main || !self.held.contains(&p.id))
                    .filter(move |p| !needs_one || kept.iter().any(|other| other.id != p.id))
                    .map(move |p| (donor, p))
            })
            .filter(|(_, p)| side.team_type.can_register_guest(p.birth_date, self.day))
            .min_by_key(|(donor, p)| {
                let level = AbilityEstimator::observable_level(p);
                let donor_rank = donor.team_type.seniority();
                (
                    donor_rank.abs_diff(rank),
                    if rank < donor_rank {
                        u8::MAX - level
                    } else {
                        level
                    },
                    p.id,
                )
            })
            .map(|(_, p)| p)
    }

    /// The first team's manager lets the men he has no use for that day go
    /// and play for the club's next side, when they are short of football.
    fn release_from_the_first_team(&mut self) {
        let Some(main) = self.club.teams.main() else {
            return;
        };
        let plan = &main.staffs.head_coach().squad_plan;
        let mut short: Vec<(&Player, f32)> = main
            .players
            .iter()
            .filter(|p| !self.taken.contains(&p.id) && !self.held.contains(&p.id))
            .filter(|p| p.player_attributes.days_since_last_match >= Self::IDLE_DAYS)
            .filter_map(|p| Self::football_needed(p, plan).map(|need| (p, need)))
            .collect();
        short.sort_by(|a, b| {
            let idle = |p: &Player| p.player_attributes.days_since_last_match;
            b.1.total_cmp(&a.1)
                .then_with(|| idle(b.0).cmp(&idle(a.0)))
                .then_with(|| a.0.id.cmp(&b.0.id))
        });

        for side in self.sides.clone() {
            if side.team_type == TeamType::Main {
                continue;
            }
            let family = side.fixture_window.competes_on(self.day);
            let mut released = 0usize;
            for (player, _) in &short {
                if released == Self::RELEASED_PER_FIXTURE {
                    break;
                }
                if self.taken.contains(&player.id)
                    || (player.positions.is_goalkeeper() && self.sent_a_keeper.contains(&side.id))
                    || !Self::can_play(player, family)
                    || !side
                        .team_type
                        .can_register_guest(player.birth_date, self.day)
                {
                    continue;
                }
                self.assign(player, side);
                released += 1;
            }
        }
    }

    /// How short of football a first-team player is, when he is: he has
    /// had less than half of what the plan gave him, or he is back from an
    /// absence and not yet sharp.
    fn football_needed(player: &Player, plan: &CoachSquadPlan) -> Option<f32> {
        let shortfall = plan
            .entry(player.id)
            .map_or(0.0, |entry| entry.shortfall(player));
        let returning = player.player_attributes.is_in_recovery()
            && player.skills.physical.match_readiness < Self::SHARP;
        (shortfall >= Self::SHORT || returning)
            .then_some(shortfall + f32::from(u8::from(returning)))
    }

    /// The men the first team would name on the day or the day after it,
    /// when it has a fixture on either: a full matchday squad of its fit
    /// players, its goalkeepers among them, in the order the plan ranks
    /// them.
    pub(crate) fn held_by_the_first_team(&self) -> FxHashSet<u32> {
        let Some(main) = self.club.teams.main() else {
            return FxHashSet::default();
        };
        let mut held = FxHashSet::default();
        for day in [self.day, self.day + Duration::days(1)] {
            if let Some(family) = main.fixture_window.competes_on(day) {
                held.extend(self.senior_sheet(main, family, day));
                // A new loanee can arrive between squad-plan reviews. Keep
                // him available for the senior duty his borrower signed for.
                for p in main.players.iter() {
                    if p.contract_loan.as_ref().is_some_and(|c| {
                        c.loan_to_club_id == Some(self.club.id)
                            && c.started.is_none_or(|d| d <= day)
                            && day <= c.expiration
                            && c.loan_min_appearances.is_some_and(|n| n > 0)
                            && c.loan_playing_time.is_some()
                    }) && Self::can_play(p, Some(family))
                    {
                        held.insert(p.id);
                    }
                }
            }
        }
        held
    }

    fn senior_sheet(
        &self,
        main: &Team,
        family: CompetitionFamily,
        day: NaiveDate,
    ) -> FxHashSet<u32> {
        let bench = match family {
            CompetitionFamily::Continental => ContinentalRegulations::BENCH_SIZE,
            CompetitionFamily::Domestic => LeagueRegulations::BENCH_TOP_DIVISIONS,
        };
        let keepers = 2 + usize::from(bench >= Self::SECOND_KEEPER_BENCH);
        let outfield = DEFAULT_SQUAD_SIZE + usize::from(bench) - keepers;

        let plan = &main.staffs.head_coach().squad_plan;
        let mut fit: Vec<&Player> = main
            .players
            .iter()
            .filter(|p| Self::can_play(p, Some(family)))
            .collect();
        fit.sort_by(|a, b| {
            let rank = |p: &Player| {
                plan.entry(p.id)
                    .map_or((u8::MAX, 0.0), |entry| (entry.place, entry.share))
            };
            let (place_a, share_a) = rank(a);
            let (place_b, share_b) = rank(b);
            place_a
                .cmp(&place_b)
                .then_with(|| share_b.total_cmp(&share_a))
                .then_with(|| a.id.cmp(&b.id))
        });
        let named = |keeper: bool, seats: usize| {
            fit.iter()
                .filter(move |p| p.positions.is_goalkeeper() == keeper)
                .take(seats)
                .map(|p| p.id)
        };
        let brief = self.club.keeper_selection_brief(day).unwrap_or_default();
        let ordered = [brief.number_one, brief.deputy, brief.third];
        let available = |id: &u32| {
            self.club
                .teams
                .find_team_with_player(*id)
                .and_then(|t| t.players.find(*id))
                .is_some_and(|p| Self::can_play(p, Some(family)))
        };
        let mut gloves = Vec::new();
        for id in ordered
            .into_iter()
            .flatten()
            .filter(available)
            .chain(named(true, keepers))
        {
            if gloves.len() >= keepers {
                break;
            }
            if !gloves.contains(&id) {
                gloves.push(id);
            }
        }
        gloves.extend(brief.nominated.filter(available));
        gloves.into_iter().chain(named(false, outfield)).collect()
    }
}

impl Club {
    /// Count assignments and matchday offers against the same one-keeper,
    /// three-outfielder allowance. An unused invitation takes its turn in the queue.
    pub(crate) fn development_guests<'a>(
        &'a self,
        side: &Team,
        date: NaiveDate,
        excluded: &FxHashSet<u32>,
        assigned: impl Iterator<Item = &'a Player>,
    ) -> Vec<&'a Player> {
        let mut left = [3_u8, 1];
        for p in assigned {
            let slot = usize::from(p.positions.is_goalkeeper());
            left[slot] = left[slot].saturating_sub(1);
        }
        let mut queue = Vec::new();
        for donor in self.teams.iter().filter(|t| {
            matches!(t.team_type, TeamType::U20 | TeamType::U21 | TeamType::U23)
                && !t.fixture_window.plays_on(date)
        }) {
            for p in donor.players.iter().filter(|p| {
                !excluded.contains(&p.id)
                    && !p.banned_for(CompetitionFamily::Domestic)
                    && p.player_attributes.days_since_last_match >= 21
                    && MatchdayAssignmentPass::can_play(p, None)
                    && side.team_type.can_register_guest(p.birth_date, date)
            }) {
                let need = Opportunity::read(donor, p, date);
                let key = (
                    need.last_guest,
                    Reverse((need.shortfall() * 100.0) as u16),
                    Reverse(p.player_attributes.days_since_last_match),
                    p.id,
                );
                queue.push((key, p));
            }
        }
        queue.sort_by_key(|(key, _)| *key);
        let mut selected = Vec::new();
        for (_, p) in queue {
            let slot = &mut left[usize::from(p.positions.is_goalkeeper())];
            if *slot > 0 {
                *slot -= 1;
                selected.push(p);
            }
        }
        selected
    }

    pub(crate) fn protected_for_matchday(&self, date: NaiveDate) -> FxHashSet<u32> {
        MatchdayAssignmentPass::new(self, date).held_by_the_first_team()
    }
}
