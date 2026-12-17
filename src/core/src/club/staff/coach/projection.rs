use super::{
    PlanFloor, PlanFloorKind, ShareClimate, ShirtCandidate, ShirtDepth, ShirtShares,
    SquadDepthChart,
};
use crate::club::staff::goalkeeping::KeeperRoomPlan;
use crate::club::staff::perception::{AbilityEstimator, CoachProfile, FootballObserver};
use crate::club::staff::perception::{RoleAssessment, SeniorStandard};
use crate::club::team::squad_life::SquadLadder;
use crate::r#match::squad::selection::TacticalDuty;
use crate::r#match::squad::selection::scoring::{
    ScoringEngine, SelectionRecord, SlotScoreBreakdown,
};
use crate::{
    ClubLevelAnchor, Person, Player, PlayerPositionType, PlayerSquadStatus, RoleFamiliarity,
    RoleLevels, Team,
};
use chrono::NaiveDate;
use std::cell::OnceCell;
use std::ops::Range;

/// What the staff know about a prospective arrival, including every role he covers.
#[derive(Debug, Clone, Copy)]
pub struct ArrivalCandidate {
    pub id: u32,
    pub(crate) registration: u32,
    pub(crate) evidence: Option<[RoleAssessment; 3]>,
    pub(crate) record: SelectionRecord,
    pub position: PlayerPositionType,
    pub roles: RoleLevels,
    pub level: u8,
    pub age: u8,
    pub nationality: u32,
}

impl ArrivalCandidate {
    pub fn observed(player: &Player, date: NaiveDate) -> Self {
        Self {
            id: player.id,
            registration: player.registration,
            record: SelectionRecord::of(player),
            evidence: AbilityEstimator::roles(player, date).and_then(|r| {
                r.iter()
                    .find(|(g, _)| *g == player.position().position_group())
                    .map(|(_, a)| *a)
            }),
            position: player.position(),
            roles: RoleLevels::of(&player.positions),
            level: AbilityEstimator::level_on(player, date),
            age: player.age(date),
            nationality: player.country_id,
        }
    }
}

/// One shirt and its share of the team's competitive minutes while eligible.
#[derive(Debug, Clone, PartialEq)]
pub struct BorrowerPlayingTime {
    pub position: PlayerPositionType,
    /// Which shirt at this position, when the formation uses it twice.
    pub position_slot: usize,
    pub share: f32,
    pub status: PlayerSquadStatus,
}

/// Days from the squad reading during which the promised share is already occupied.
pub(crate) struct ShirtReservation<'a> {
    pub role: &'a BorrowerPlayingTime,
    pub days: Range<u16>,
}

impl BorrowerPlayingTime {
    pub(super) fn shirt_in(&self, slots: &[PlayerPositionType]) -> Option<usize> {
        slots
            .iter()
            .enumerate()
            .filter(|(_, slot)| **slot == self.position)
            .nth(self.position_slot)
            .map(|(index, _)| index)
    }

    #[cfg(test)]
    pub(crate) fn for_arrival(
        team: &Team,
        candidate: ArrivalCandidate,
        brief: PlayerSquadStatus,
        date: NaiveDate,
        climate: &ShareClimate,
        term_days: u16,
        reserved: &[&Self],
    ) -> Option<Self> {
        let bookings: Vec<_> = reserved
            .iter()
            .map(|role| ShirtReservation {
                role,
                days: 0..term_days,
            })
            .collect();
        Self::during(
            team,
            candidate,
            brief,
            date,
            climate,
            0..term_days,
            &bookings,
            false,
            None,
        )
    }

    pub(crate) fn during(
        team: &Team,
        candidate: ArrivalCandidate,
        brief: PlayerSquadStatus,
        date: NaiveDate,
        climate: &ShareClimate,
        days: Range<u16>,
        reserved: &[ShirtReservation<'_>],
        temporary: bool,
        incumbents: Option<&OnceCell<Box<BorrowerShirts>>>,
    ) -> Option<Self> {
        // A club weighing several outsiders has the same incumbents for
        // every one. A player already on this team must vacate his own
        // place before competing for the projected role.
        let individual;
        let shirts = if let Some(cache) = incumbents
            && !team.players.contains(candidate.id)
        {
            cache
                .get_or_init(|| Box::new(BorrowerShirts::for_coach(team, climate, date, None)))
                .as_ref()
        } else {
            individual = BorrowerShirts::for_coach(team, climate, date, Some(&candidate));
            &individual
        };
        shirts.project(
            candidate,
            brief,
            days,
            reserved,
            temporary,
            team.staffs.keeper_plan(),
        )
    }
}

/// Incumbent assessments during an immutable pass over one club's candidates.
/// A changed roster, coach or date gets a new reading. Terms and incoming offers
/// can vary between projections.
pub(crate) struct BorrowerShirts {
    shirts: Vec<ProjectedShirt>,
    profile: CoachProfile,
    ladder: SquadLadder,
    climate: ShareClimate,
}

impl BorrowerShirts {
    fn for_coach(
        team: &Team,
        climate: &ShareClimate,
        date: NaiveDate,
        except: Option<&ArrivalCandidate>,
    ) -> Self {
        let squad: Vec<_> = team
            .players
            .iter()
            .filter(|p| except.is_none_or(|candidate| p.id != candidate.id))
            .collect();
        let chart = SquadDepthChart::for_observer(
            &squad,
            &team.tactics(),
            team.staffs.keeper_plan(),
            Some(&team.staffs.head_coach().coach_memory),
            climate.side,
            date,
            FootballObserver::Coach {
                staff: team.staffs.head_coach(),
                profile: &CoachProfile::from_staff(team.staffs.head_coach()),
                club: Some(team.club_id),
                team: Some(team.id),
            },
        );
        Self::read(
            team,
            &chart,
            climate,
            date,
            except.map(|candidate| &candidate.roles),
        )
    }

    pub(crate) fn read(
        team: &Team,
        chart: &SquadDepthChart,
        climate: &ShareClimate,
        date: NaiveDate,
        roles: Option<&RoleLevels>,
    ) -> Self {
        let standard = SeniorStandard::projected(
            team,
            chart.shirts().iter().flat_map(|depth| {
                depth
                    .men
                    .iter()
                    .filter_map(move |&(id, _)| Some((depth.slot, depth.reading(id).for_shirt()?)))
            }),
        );
        let shirts = chart
            .shirts()
            .iter()
            .enumerate()
            .filter(|(_, depth)| roles.is_none_or(|roles| roles.can_play(depth.slot)))
            .map(|(i, depth)| {
                let slot = chart.shirts()[..i]
                    .iter()
                    .filter(|s| s.slot == depth.slot)
                    .count();
                let mut shirt = ProjectedShirt::read(team, depth, slot, climate, date);
                if !depth.slot.is_goalkeeper() {
                    shirt.standard = shirt.standard.min(i16::from(standard.at(depth.slot)));
                    shirt.competition = ShirtCompetition::read(team, chart, i, date);
                }
                shirt
            })
            .collect();
        Self {
            shirts,
            profile: CoachProfile::from_staff(team.staffs.head_coach()),
            ladder: SquadLadder::on(team, date),
            climate: *climate,
        }
    }

    pub(crate) fn project(
        &self,
        candidate: ArrivalCandidate,
        brief: PlayerSquadStatus,
        days: Range<u16>,
        reserved: &[ShirtReservation<'_>],
        temporary: bool,
        keepers: Option<&KeeperRoomPlan>,
    ) -> Option<BorrowerPlayingTime> {
        if temporary && candidate.level == 0 {
            return None;
        }
        let (position, position_slot, share) = self
            .shirts
            .iter()
            .filter(|shirt| candidate.roles.can_play(shirt.position))
            .filter_map(|shirt| {
                let share = shirt.available(
                    candidate,
                    &self.profile,
                    &self.climate,
                    &days,
                    reserved,
                    keepers,
                );
                let share = if temporary && share > 0.0 && !shirt.position.is_goalkeeper() {
                    share.min(shirt.selection_share(candidate, &self.profile, &self.climate, &days))
                } else {
                    share
                };
                (share > 0.0).then_some((shirt.position, shirt.slot, share))
            })
            .max_by(|a, b| {
                a.2.total_cmp(&b.2)
                    .then_with(|| {
                        candidate
                            .roles
                            .level(a.0)
                            .total_cmp(&candidate.roles.level(b.0))
                    })
                    .then_with(|| (a.0 == candidate.position).cmp(&(b.0 == candidate.position)))
            })?;
        let arrival = self.ladder.arrival_status(
            candidate.level,
            candidate.age,
            candidate.position.position_group(),
        );
        let job = if share >= 0.60 {
            // With a starting shirt available, the squad ladder distinguishes a key player from a regular.
            PlayerSquadStatus::KeyPlayer
        } else if share
            >= ShirtShares::rotation(&self.climate, position == PlayerPositionType::Goalkeeper)
        {
            PlayerSquadStatus::FirstTeamSquadRotation
        } else {
            PlayerSquadStatus::MainBackupPlayer
        };
        // The depth chart has already ranked this specialist against the men
        // who can actually play here. Keep the club's standard for the job,
        // without demoting a starting full-back for the number of centre-backs.
        let arrival = if temporary
            && share >= 0.60
            && candidate.position == position
            && position != PlayerPositionType::Goalkeeper
        {
            self.ladder
                .for_vacancy(candidate.level, candidate.age, position.position_group())
        } else {
            arrival
        };
        let status = brief.capped_at(&job).capped_at(&arrival);
        let maximum: f32 = match status {
            PlayerSquadStatus::KeyPlayer | PlayerSquadStatus::FirstTeamRegular => 1.0,
            PlayerSquadStatus::FirstTeamSquadRotation => 0.60,
            PlayerSquadStatus::MainBackupPlayer => 0.25,
            PlayerSquadStatus::HotProspectForTheFuture => 0.20,
            _ => return None,
        };
        Some(BorrowerPlayingTime {
            position,
            position_slot,
            share: share.min(maximum).min(PlanFloor::MOST),
            status,
        })
    }
}

/// The chart after each injured incumbent comes back, in the coach's original order.
struct RecoveredLineup {
    from_day: u16,
    men: Vec<ShirtCandidate>,
    floors: Vec<Option<PlanFloor>>,
    committed: f32,
    declared: [Option<u32>; 3],
    undeclared_gloves: f32,
}

struct ProjectedShirt {
    standard: i16,
    competition: Vec<ShirtCompetition>,
    duty: TacticalDuty,
    position: PlayerPositionType,
    slot: usize,
    lineups: Vec<RecoveredLineup>,
}

struct ShirtCompetition {
    id: u32,
    available: Range<u16>,
    score: f32,
}

impl ShirtCompetition {
    fn read(team: &Team, chart: &SquadDepthChart, index: usize, date: NaiveDate) -> Vec<Self> {
        let target = chart.shirts()[index].slot;
        let coach = team.staffs.head_coach();
        let profile = CoachProfile::from_staff(coach);
        team.players
            .iter()
            .filter_map(|p| {
                let place = chart.place_of(p.id)?;
                // First choices elsewhere already occupy another place in the XI.
                if place.shirt != index && place.place == 0 {
                    return None;
                }
                let fit = RoleFamiliarity::level_for_slot(&p.positions, target);
                if !p.positions.has_position(target) {
                    return None;
                }
                let reading = chart.shirts()[place.shirt].reading(p.id);
                let quality = reading
                    .for_shirt()
                    .map_or(9.0, |r| r.level / 10.0 - (1.0 - r.confidence) * 0.45);
                let score = SlotScoreBreakdown::for_role(&profile, quality, fit).total()
                    + SelectionRecord::of(p).reputation(&profile);
                let departure = p.committed_departure().map_or(u16::MAX, |end| {
                    (end - date).num_days().clamp(0, i64::from(u16::MAX)) as u16
                });
                Some(Self {
                    id: p.id,
                    available: p.player_attributes.days_until_available()..departure,
                    score,
                })
            })
            .collect()
    }
}

struct ShirtIncumbent {
    id: u32,
    man: ShirtCandidate,
    floors: Vec<PlanFloor>,
    back: u16,
    departure: u16,
    loan_end: u16,
}

impl ShirtIncumbent {
    fn floor(&self, day: u16) -> Option<PlanFloor> {
        self.floors
            .iter()
            .copied()
            .filter(|f| f.kind != PlanFloorKind::LoanAgreement || day < self.loan_end)
            .max_by(|a, b| a.share.total_cmp(&b.share))
    }
}

impl ProjectedShirt {
    /// Rehearse the regular XI before promising starts. A close contest can
    /// support rotation. A player well behind needs a different destination.
    fn selection_share(
        &self,
        candidate: ArrivalCandidate,
        profile: &CoachProfile,
        climate: &ShareClimate,
        days: &Range<u16>,
    ) -> f32 {
        let reading = self.assessment(candidate, profile);
        let level = reading
            .for_shirt()
            .map_or(candidate.level, |r| r.level.round() as u8);
        // A vacancy cannot turn an emergency option into a regular. Allow
        // rotation when only the lower-pressure fixtures would admit him.
        let limit = if candidate.age > 21 || i16::from(level) + 15 >= self.standard {
            1.0
        } else if i16::from(level) + 25 >= self.standard {
            0.25
        } else {
            return 0.0;
        };
        let quality = reading
            .for_shirt()
            .map_or(f32::from(candidate.level) / 10.0 - 0.25, |r| {
                r.level / 10.0 - (1.0 - r.confidence) * 0.45
            });
        let fit = candidate.roles.level(self.position);
        let length = f32::from(days.end.saturating_sub(days.start)).max(1.0);
        let settling = ScoringEngine::integration_cost(
            candidate.record.world,
            (length * 0.5).min(42.0),
            (length * climate.fixtures_per_week / 28.0).min(5.0),
            profile,
        );
        let score = SlotScoreBreakdown::for_role(profile, quality, fit).total()
            + candidate.record.reputation(profile)
            - settling;
        let mut start = days.start;
        let mut total = 0.0;
        while start < days.end {
            let mut end = days.end;
            let mut best = f32::NEG_INFINITY;
            for rival in self.competition.iter().filter(|r| r.id != candidate.id) {
                if rival.available.contains(&start) {
                    end = end.min(rival.available.end);
                    best = best.max(rival.score);
                } else if rival.available.start > start {
                    end = end.min(rival.available.start);
                }
            }
            let margin = score - best;
            let share = if margin >= 0.4 {
                1.0
            } else if margin >= -0.8 {
                (0.32 + 0.16 * (climate.rotation - 0.5) + 0.12 * margin).clamp(0.15, 0.40)
            } else {
                0.10
            };
            total += share * f32::from(end - start);
            start = end;
        }
        (total / length).min(limit)
    }

    fn assessment(&self, candidate: ArrivalCandidate, profile: &CoachProfile) -> RoleAssessment {
        candidate
            .evidence
            .filter(|_| candidate.position.position_group() == self.position.position_group())
            .map(|r| {
                r[self.duty.index()].observed_by(FootballObserver::External(profile), candidate.id)
            })
            .unwrap_or_default()
    }

    fn read(
        team: &Team,
        depth: &ShirtDepth,
        slot: usize,
        climate: &ShareClimate,
        date: NaiveDate,
    ) -> Self {
        let coach = team.staffs.head_coach();
        let room = team
            .staffs
            .keeper_plan()
            .filter(|_| depth.slot == PlayerPositionType::Goalkeeper);
        let mut incumbents = Vec::with_capacity(depth.men.len());
        let mut recoveries = vec![0];
        for &(id, standing) in &depth.men {
            let Some(player) = team.players.find(id) else {
                continue;
            };
            let attributes = &player.player_attributes;
            let back = attributes.days_until_available();
            if back > 0 {
                recoveries.push(back);
            }
            let man = ShirtCandidate {
                standing,
                belief: depth.belief(id),
            };
            let offset =
                |end: NaiveDate| (end - date).num_days().clamp(0, i64::from(u16::MAX)) as u16;
            let departure = player.committed_departure().map_or(u16::MAX, offset);
            let loan_end = player
                .contract_loan
                .as_ref()
                .map_or(u16::MAX, |c| offset(c.expiration));
            if departure < u16::MAX {
                recoveries.push(departure);
            }
            if loan_end < departure {
                recoveries.push(loan_end);
            }
            incumbents.push(ShirtIncumbent {
                id,
                man,
                back,
                departure,
                loan_end,
                floors: PlanFloor::of(player, coach.id, climate, date),
            });
        }
        recoveries.sort_unstable();
        recoveries.dedup();
        let lineups = recoveries
            .into_iter()
            .map(|from_day| {
                let mut undeclared_gloves = 0.0;
                let declared = room.map_or([None; 3], |plan| {
                    plan.available_order(|id| {
                        team.players.find(id).is_some_and(|keeper| {
                            let health = &keeper.player_attributes;
                            health.days_until_available() <= from_day
                                && keeper
                                    .committed_departure()
                                    .is_none_or(|end| (end - date).num_days() > i64::from(from_day))
                        })
                    })
                });
                let (men, mut floors): (Vec<_>, Vec<_>) = incumbents
                    .iter()
                    .filter(|p| p.back <= from_day && from_day < p.departure)
                    .map(|player| {
                        let floor = player.floor(from_day);
                        if room.is_some() && !declared.contains(&Some(player.id)) {
                            undeclared_gloves += floor.map_or(0.0, |f| f.share);
                        }
                        (player.man, floor)
                    })
                    .unzip();
                let committed = floors.iter().flatten().map(|f| f.share).sum();
                if floors.iter().all(Option::is_none) {
                    floors.clear();
                }
                RecoveredLineup {
                    from_day,
                    men,
                    floors,
                    committed,
                    declared,
                    undeclared_gloves,
                }
            })
            .collect();
        Self {
            standard: ClubLevelAnchor::for_reputation(team.reputation.overall_score())
                .regular_floor(depth.slot.position_group()),
            competition: Vec::new(),
            position: depth.slot,
            duty: TacticalDuty::for_shirt(depth.slot, team.tactics.as_ref()),
            slot,
            lineups,
        }
    }

    fn available(
        &self,
        candidate: ArrivalCandidate,
        profile: &CoachProfile,
        climate: &ShareClimate,
        days: &Range<u16>,
        reserved: &[ShirtReservation<'_>],
        keepers: Option<&KeeperRoomPlan>,
    ) -> f32 {
        let assessment = self.assessment(candidate, profile);
        let challenger = ShirtCandidate {
            standing: assessment
                .for_shirt()
                .map_or(f32::from(candidate.level), |r| {
                    r.level - 4.0 * (1.0 - r.confidence)
                })
                * RoleFamiliarity::credit_at(candidate.roles.level(self.position)),
            belief: (assessment.supported_growth() / 25.0).clamp(0.0, 1.0),
        };
        let mut from = days.start;
        let mut share = 0.0;
        while from < days.end {
            let mut until = days.end;
            let mut held = 0.0;
            for booking in reserved
                .iter()
                .filter(|b| b.role.position == self.position && b.role.position_slot == self.slot)
            {
                if booking.days.contains(&from) {
                    held += booking.role.share;
                    until = until.min(booking.days.end);
                } else if booking.days.start > from {
                    until = until.min(booking.days.start);
                }
            }
            let available = self.share(candidate, challenger, climate, from..until, held, keepers);
            share += available * f32::from(until - from) / f32::from(days.end - days.start);
            from = until;
        }
        share
    }

    fn share(
        &self,
        candidate: ArrivalCandidate,
        challenger: ShirtCandidate,
        climate: &ShareClimate,
        days: Range<u16>,
        held: f32,
        keepers: Option<&KeeperRoomPlan>,
    ) -> f32 {
        let keeper = self.position == PlayerPositionType::Goalkeeper;
        self.lineups
            .iter()
            .enumerate()
            .take_while(|(_, lineup)| lineup.from_day < days.end)
            .map(|(i, lineup)| {
                let end = self
                    .lineups
                    .get(i + 1)
                    .map_or(days.end, |next| next.from_day.min(days.end));
                let start = lineup.from_day.max(days.start);
                if end <= start {
                    return 0.0;
                }
                let mut share = lineup.available_share(challenger, climate, keeper, held);
                if keeper
                    && let Some(declared) =
                        keepers.and_then(|room| room.arrival_share(candidate.id, lineup.declared))
                {
                    share = share.min((declared - held - lineup.undeclared_gloves).max(0.0));
                }
                share * f32::from(end - start) / f32::from(days.end - days.start)
            })
            .sum()
    }
}

impl RecoveredLineup {
    fn available_share(
        &self,
        challenger: ShirtCandidate,
        climate: &ShareClimate,
        keeper: bool,
        held: f32,
    ) -> f32 {
        let remaining = (1.0 - held - self.committed).max(0.0);
        if self.men.is_empty() {
            return 1.0_f32.min(remaining);
        }
        let place = self
            .men
            .iter()
            .position(|m| m.standing < challenger.standing)
            .unwrap_or(self.men.len());
        let mut men = Vec::with_capacity(self.men.len() + 1);
        men.extend_from_slice(&self.men[..place]);
        men.push(challenger);
        men.extend_from_slice(&self.men[place..]);
        let mut shares = ShirtShares::divide(climate, &men, keeper);
        if !self.floors.is_empty() {
            let mut floors = Vec::with_capacity(self.floors.len() + 1);
            floors.extend_from_slice(&self.floors[..place]);
            floors.push(None);
            floors.extend_from_slice(&self.floors[place..]);
            PlanFloor::apply(&mut shares, &floors);
        }
        shares[place].min(remaining)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::PlayerPosition;
    use crate::transfers::tests::kit::{TestDate, TestPlayer, TestTeam};

    #[test]
    fn an_outfield_promise_needs_a_selection_advantage_after_recovery() {
        let date = TestDate::today();
        let position = PlayerPositionType::DefenderRight;
        let man = |id| {
            TestPlayer::new(id)
                .position(position)
                .position_level(20)
                .ability(130)
                .skills_match_ability()
                .proven()
                .build()
        };
        let team = TestTeam::new(1).players(vec![man(1)]).build();
        let climate = ShareClimate::ONE_COMPETITION;
        let board = BorrowerShirts::for_coach(&team, &climate, date, None);
        let mut recruit = ArrivalCandidate::observed(&man(2), date);
        recruit.evidence = None;
        recruit.level = 0;
        assert!(
            board
                .project(
                    recruit,
                    PlayerSquadStatus::FirstTeamRegular,
                    0..180,
                    &[],
                    true,
                    None
                )
                .is_none()
        );
        let sheet = board
            .shirts
            .iter()
            .find(|s| s.position == position)
            .unwrap();
        let mut shirt = ProjectedShirt {
            standard: 90,
            position,
            duty: sheet.duty,
            slot: 0,
            lineups: Vec::new(),
            competition: vec![ShirtCompetition {
                id: 1,
                available: 30..200,
                score: 9.0,
            }],
        };
        let read = |s: &ProjectedShirt, level, days| {
            s.selection_share(
                ArrivalCandidate { level, ..recruit },
                &board.profile,
                &climate,
                &days,
            )
        };
        assert_eq!(read(&shirt, 90, 0..30), 1.0);
        let inexperienced = |level| {
            shirt.selection_share(
                ArrivalCandidate {
                    age: 19,
                    level,
                    ..recruit
                },
                &board.profile,
                &climate,
                &(0..30),
            )
        };
        assert_eq!(inexperienced(60), 0.0);
        assert_eq!(inexperienced(70), 0.25);
        assert_eq!(inexperienced(85), 1.0);
        assert!(read(&shirt, 90, 0..180) < 0.30);
        assert!(read(&shirt, 190, 0..180) >= 0.5);
        recruit.level = 145;
        let role = SlotScoreBreakdown::for_role(&board.profile, 14.25, 20.0).total()
            + recruit.record.reputation(&board.profile)
            - ScoringEngine::integration_cost(recruit.record.world, 42.0, 5.0, &board.profile);
        shirt.competition[0].score = role;
        let close = shirt.selection_share(recruit, &board.profile, &climate, &(30..210));
        assert!((0.25..0.5).contains(&close));
    }

    #[test]
    fn a_shared_squad_reading_respects_the_candidate_and_current_reservations() {
        let date = TestDate::today();
        let keeper = PlayerPositionType::Goalkeeper;
        let back = PlayerPositionType::DefenderRight;
        let player = |id, position| {
            TestPlayer::new(id)
                .position(position)
                .position_level(20)
                .ability(130)
                .skills_match_ability()
                .proven()
                .build()
        };
        let team = TestTeam::new(1).players(vec![player(1, keeper)]).build();
        let cache = OnceCell::new();
        let project = |candidate, reserved: &[ShirtReservation<'_>]| {
            let read = |cache| {
                BorrowerPlayingTime::during(
                    &team,
                    candidate,
                    PlayerSquadStatus::FirstTeamRegular,
                    date,
                    &ShareClimate::ONE_COMPETITION,
                    0..180,
                    reserved,
                    false,
                    cache,
                )
            };
            let result = read(Some(&cache));
            assert_eq!(result, read(None));
            result
        };
        let recruit = ArrivalCandidate::observed(&player(2, keeper), date);
        let open = project(recruit, &[]).unwrap();
        assert!(cache.get().is_some());
        let held = BorrowerPlayingTime {
            share: 1.0,
            ..open.clone()
        };
        let booking = ShirtReservation {
            role: &held,
            days: 0..180,
        };
        assert_ne!(project(recruit, &[booking]), Some(open));
        assert!(project(ArrivalCandidate::observed(&player(3, back), date), &[]).is_some());
        project(
            ArrivalCandidate::observed(team.players.find(1).unwrap(), date),
            &[],
        );
    }

    #[test]
    fn an_alternate_shirt_respects_the_players_arrival_status() {
        let date = TestDate::today();
        let main = PlayerPositionType::MidfielderCenter;
        let alternative = PlayerPositionType::DefenderRight;
        let incumbents = (1..=15)
            .map(|id| {
                TestPlayer::new(id)
                    .position(main)
                    .position_level(20)
                    .ability(155)
                    .skills_match_ability()
                    .proven()
                    .build()
            })
            .collect();
        let team = TestTeam::new(1).players(incumbents).build();
        let mut recruit = TestPlayer::new(99)
            .age(26)
            .position(main)
            .position_level(20)
            .ability(130)
            .skills_match_ability()
            .proven()
            .build();
        recruit.positions.positions.push(PlayerPosition {
            position: alternative,
            level: 18,
        });
        let candidate = ArrivalCandidate::observed(&recruit, date);
        assert!(candidate.roles.can_play(alternative));
        assert_eq!(
            team.squad_ladder().arrival_status(
                candidate.level,
                candidate.age,
                candidate.position.position_group()
            ),
            PlayerSquadStatus::NotNeeded
        );
        assert!(
            BorrowerPlayingTime::for_arrival(
                &team,
                candidate,
                PlayerSquadStatus::FirstTeamRegular,
                date,
                &ShareClimate::ONE_COMPETITION,
                180,
                &[]
            )
            .is_none()
        );
    }

    #[test]
    fn cover_projects_only_until_the_incumbent_recovers() {
        let date = TestDate::today();
        let keeper = PlayerPositionType::Goalkeeper;
        let build = |id, level| {
            TestPlayer::new(id)
                .age(26)
                .position(keeper)
                .position_level(20)
                .ability(level)
                .skills_match_ability()
                .proven()
                .build()
        };
        let mut incumbent = build(1, 160);
        incumbent.player_attributes.is_injured = true;
        incumbent.player_attributes.injury_days_remaining = 21;
        incumbent.player_attributes.recovery_days_remaining = 7;
        let team = TestTeam::new(1).players(vec![incumbent]).build();
        let candidate = ArrivalCandidate::observed(&build(2, 125), date);
        let project = |term_days| {
            BorrowerPlayingTime::for_arrival(
                &team,
                candidate,
                PlayerSquadStatus::FirstTeamRegular,
                date,
                &ShareClimate::ONE_COMPETITION,
                term_days,
                &[],
            )
            .unwrap()
        };
        let short = project(28);
        let long = project(300);
        assert_eq!(short.status, PlayerSquadStatus::MainBackupPlayer);
        assert!(short.share > long.share, "{short:?} versus {long:?}");
    }

    #[test]
    fn cached_recoveries_match_fresh_shirt_divisions_for_each_term_and_hold() {
        let date = TestDate::today();
        let position = PlayerPositionType::Goalkeeper;
        let mut incumbents = Vec::new();
        for (id, age, level, injury, recovery) in
            [(1, 27, 145, 5, 2), (2, 20, 141, 5, 2), (3, 24, 130, 0, 20)]
        {
            let mut player = TestPlayer::new(id)
                .age(age)
                .position(position)
                .position_level(20)
                .ability(level)
                .skills_match_ability()
                .proven()
                .build();
            player.player_attributes.injury_days_remaining = injury;
            player.player_attributes.recovery_days_remaining = recovery;
            incumbents.push(player);
        }
        let team = TestTeam::new(1).players(incumbents).build();
        let depth = ShirtDepth {
            assessments: Default::default(),
            slot: position,
            men: vec![(1, 145.0), (2, 141.0), (3, 130.0)],
        };
        let climate = ShareClimate::ONE_COMPETITION;
        let sheet = ProjectedShirt::read(&team, &depth, 0, &climate, date);
        let recruit = ArrivalCandidate {
            record: SelectionRecord::default(),
            id: 99,
            registration: 0,
            evidence: None,
            roles: RoleLevels::natural(position),
            level: 143,
            age: 26,
            position,
            nationality: 1,
        };

        // Divide the shirt directly for the available squad over each distinct
        // period, including the day on which two different players return together.
        for days in [1u16, 7, 8, 20, 21, 60, u16::MAX] {
            for held in [0.0, 0.27, 0.75] {
                let mut expected = 0.0;
                for (from, until) in [(0, 7u16), (7, 20), (20, u16::MAX)] {
                    if days <= from {
                        break;
                    }
                    let mut men = Vec::new();
                    let mut floors = Vec::new();
                    for &(id, standing) in &depth.men {
                        let player = team.players.find(id).unwrap();
                        let health = &player.player_attributes;
                        if health.injury_days_remaining + health.recovery_days_remaining > from {
                            continue;
                        }
                        men.push(ShirtCandidate {
                            standing,
                            belief: depth.belief(id),
                        });
                        floors.push(
                            PlanFloor::of(player, team.staffs.head_coach().id, &climate, date)
                                .into_iter()
                                .max_by(|a, b| a.share.total_cmp(&b.share)),
                        );
                    }
                    let standing = f32::from(recruit.level)
                        * RoleFamiliarity::credit_at(recruit.roles.level(position));
                    let index = men
                        .iter()
                        .position(|m| m.standing < standing)
                        .unwrap_or(men.len());
                    men.insert(
                        index,
                        ShirtCandidate {
                            standing,
                            belief: 0.0,
                        },
                    );
                    floors.insert(index, None);
                    let mut shares = ShirtShares::divide(&climate, &men, true);
                    PlanFloor::apply(&mut shares, &floors);
                    let committed = floors.iter().flatten().map(|f| f.share).sum::<f32>();
                    let available = shares[index].min((1.0 - held - committed).max(0.0));
                    expected += available * f32::from(until.min(days) - from) / f32::from(days);
                }
                assert_eq!(
                    sheet
                        .share(
                            recruit,
                            ShirtCandidate {
                                standing: f32::from(recruit.level)
                                    * RoleFamiliarity::credit_at(recruit.roles.level(position)),
                                belief: 0.0
                            },
                            &climate,
                            0..days,
                            held,
                            None
                        )
                        .to_bits(),
                    expected.to_bits()
                );
            }
        }
    }

    #[test]
    fn a_versatile_arrival_takes_one_shirt_and_prefers_the_vacancy() {
        let left = PlayerPositionType::DefenderLeft;
        let right = PlayerPositionType::DefenderRight;
        let date = TestDate::today();
        let mut player = TestPlayer::new(50)
            .age(25)
            .position(left)
            .position_level(20)
            .ability(135)
            .skills_match_ability()
            .proven()
            .build();
        player.positions.positions.push(PlayerPosition {
            position: right,
            level: 20,
        });
        let formation = TestTeam::new(1).build().tactics().into_owned();
        let incumbents = formation
            .positions()
            .iter()
            .copied()
            .filter(|p| *p != right)
            .enumerate()
            .map(|(id, position)| {
                TestPlayer::new(id as u32 + 1)
                    .position(position)
                    .position_level(20)
                    .ability(138)
                    .skills_match_ability()
                    .proven()
                    .build()
            })
            .collect();
        let team = TestTeam::new(1).players(incumbents).build();
        let candidate = ArrivalCandidate::observed(&player, date);
        let project = |team: &Team, candidate, reserved: &[&BorrowerPlayingTime]| {
            BorrowerPlayingTime::for_arrival(
                team,
                candidate,
                PlayerSquadStatus::FirstTeamRegular,
                date,
                &ShareClimate::ONE_COMPETITION,
                180,
                reserved,
            )
        };
        let open = project(&team, candidate, &[]).unwrap();
        assert_eq!(open.position, right);
        let incumbents = formation
            .positions()
            .iter()
            .cycle()
            .take(33)
            .enumerate()
            .map(|(id, &position)| {
                TestPlayer::new(id as u32 + 1)
                    .position(position)
                    .position_level(20)
                    .ability(155)
                    .skills_match_ability()
                    .proven()
                    .build()
            })
            .collect();
        let full = TestTeam::new(2).players(incumbents).build();
        let crowded = project(&full, candidate, &[]);
        assert!(
            open.share > crowded.as_ref().map_or(0.0, |p| p.share),
            "open {open:?}, crowded {crowded:?}"
        );
        let same_shirt = ArrivalCandidate {
            roles: RoleLevels::natural(right),
            ..candidate
        };
        let second = project(&team, same_shirt, &[&open]);
        if let Some(second) = second
            && second.position == open.position
            && second.position_slot == open.position_slot
        {
            assert!(open.share + second.share <= 1.0);
        }
    }
}
