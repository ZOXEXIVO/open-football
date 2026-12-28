use super::chart::SquadReadings;
use super::{
    PlanFloor, PlanFloorKind, ShareClimate, ShirtCandidate, ShirtDepth, ShirtShares,
    SquadDepthChart,
};
use crate::club::staff::goalkeeping::KeeperRoomPlan;
use crate::club::staff::perception::{AbilityEstimator, CoachProfile, FootballObserver};
use crate::club::staff::perception::{RoleAssessment, SeniorStandard};
use crate::club::team::squad_life::SquadLadder;
use crate::r#match::squad::selection::scoring::{
    ScoringEngine, SelectionRecord, SlotScoreBreakdown,
};
use crate::r#match::squad::selection::{ShirtAdmission, TacticalDuty};
use crate::{
    ClubLevelAnchor, Person, Player, PlayerPositionType, PlayerSquadStatus, RoleFamiliarity,
    RoleLevels, Team,
};
use chrono::NaiveDate;
use std::cell::OnceCell;
use std::ops::Range;
mod programme;
pub(crate) use programme::{LoanAccess, LoanProgramme};

/// What the staff know about a prospective arrival, including every role he covers.
#[derive(Debug, Clone, Copy)]
pub struct ArrivalCandidate {
    pub(crate) access: LoanAccess,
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
            access: LoanAccess::read(player, date),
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
pub(crate) struct ShirtReservation {
    pub role: BorrowerPlayingTime,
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
                role: (*role).clone(),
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
            None,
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
        reserved: &[ShirtReservation],
        programme: Option<&LoanProgramme>,
        incumbents: Option<&ProjectionSquad>,
    ) -> Option<Self> {
        // A club weighing several outsiders has the same incumbents for
        // every one. A player already on this team must vacate his own
        // place before competing for the projected role.
        let individual;
        let shirts = if let Some(cache) = incumbents
            && !team.players.contains(candidate.id)
        {
            cache
                .outsiders
                .get_or_init(|| Box::new(cache.for_coach(team, climate, date, None, true)))
                .as_ref()
        } else {
            let fresh = ProjectionSquad::default();
            individual = incumbents.unwrap_or(&fresh).for_coach(
                team,
                climate,
                date,
                Some(&candidate),
                programme.is_some(),
            );
            &individual
        };
        shirts.project(
            candidate,
            brief,
            days,
            reserved,
            programme,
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

/// Scoped to a single immutable team and day. Even when the player being
/// considered must be left out, the coach's readings of his teammates
/// stay the same. Their assignments and his share still have to be solved.
#[derive(Default)]
pub(crate) struct ProjectionSquad {
    readings: OnceCell<SquadReadings>,
    outsiders: OnceCell<Box<BorrowerShirts>>,
}

impl ProjectionSquad {
    fn for_coach(
        &self,
        team: &Team,
        climate: &ShareClimate,
        date: NaiveDate,
        except: Option<&ArrivalCandidate>,
        fixtures: bool,
    ) -> BorrowerShirts {
        let squad: Vec<_> = team
            .players
            .iter()
            .filter(|p| except.is_none_or(|candidate| p.id != candidate.id))
            .collect();
        let readings = self.readings.get_or_init(|| {
            SquadDepthChart::observe(
                team.players.iter(),
                date,
                FootballObserver::Coach {
                    staff: team.staffs.head_coach(),
                    profile: &CoachProfile::from_staff(team.staffs.head_coach()),
                    club: Some(team.club_id),
                    team: Some(team.id),
                },
            )
        });
        let chart = SquadDepthChart::from_readings(
            &squad,
            &team.tactics(),
            team.staffs.keeper_plan(),
            Some(&team.staffs.head_coach().coach_memory),
            climate.side,
            readings,
        );
        BorrowerShirts::read(
            team,
            &chart,
            climate,
            date,
            except.map(|candidate| &candidate.roles),
            fixtures,
        )
    }
}

impl BorrowerShirts {
    pub(crate) fn read(
        team: &Team,
        chart: &SquadDepthChart,
        climate: &ShareClimate,
        date: NaiveDate,
        roles: Option<&RoleLevels>,
        fixtures: bool,
    ) -> Self {
        // A permanent role reads capacity over a term. Only a dated loan
        // needs opponents for every shirt and the admission standard.
        let standard = fixtures.then(|| {
            SeniorStandard::projected(
                team,
                chart.shirts().iter().flat_map(|depth| {
                    depth.men.iter().filter_map(move |&(id, _)| {
                        Some((depth.slot, depth.reading(id).for_shirt()?))
                    })
                }),
            )
        });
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
                if let Some(standard) = &standard
                    && !depth.slot.is_goalkeeper()
                {
                    shirt.standard = standard.at(depth.slot);
                    shirt.slots = chart
                        .shirts()
                        .iter()
                        .filter(|s| s.slot == depth.slot)
                        .count();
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
        reserved: &[ShirtReservation],
        programme: Option<&LoanProgramme>,
        keepers: Option<&KeeperRoomPlan>,
    ) -> Option<BorrowerPlayingTime> {
        let temporary = programme.is_some();
        if temporary && candidate.level == 0 {
            return None;
        }
        let (position, position_slot, share) = self
            .shirts
            .iter()
            .filter(|shirt| candidate.roles.can_play(shirt.position))
            .filter_map(|shirt| {
                let share = match programme {
                    Some(games) => shirt.selection_share(
                        candidate,
                        &self.profile,
                        &self.climate,
                        &days,
                        games,
                        reserved,
                        keepers,
                    ),
                    None => shirt.available(
                        candidate,
                        &self.profile,
                        &self.climate,
                        &days,
                        reserved,
                        keepers,
                    ),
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
    standard: u8,
    floor: i16,
    slots: usize,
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
    level: Option<u8>,
    assigned: bool,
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
                let fit = RoleFamiliarity::level_for_slot(&p.positions, target);
                if !p.positions.has_position(target) {
                    return None;
                }
                let reading = if place.slot == target {
                    chart.shirts()[place.shirt].reading(p.id)
                } else {
                    RoleAssessment::read(
                        p,
                        target,
                        TacticalDuty::for_shirt(target, team.tactics.as_ref()),
                        FootballObserver::Coach {
                            staff: coach,
                            profile: &profile,
                            club: Some(team.club_id),
                            team: Some(team.id),
                        },
                        date,
                    )
                };
                let (quality, form) = ScoringEngine::role_quality(reading);
                let score = SlotScoreBreakdown::for_role(&profile, quality, fit).total()
                    + form * 0.43
                    + SelectionRecord::of(p).reputation(&profile);
                let departure = p.committed_departure().map_or(u16::MAX, |end| {
                    (end - date).num_days().clamp(0, i64::from(u16::MAX)) as u16
                });
                Some(Self {
                    id: p.id,
                    available: p.player_attributes.days_until_available()..departure,
                    score: if p.is_force_match_selection {
                        f32::INFINITY
                    } else {
                        score
                    },
                    level: reading
                        .for_shirt()
                        .filter(|r| r.confidence >= 0.20)
                        .map(|r| r.level.round() as u8),
                    // Everyone with this role informs the admission standard.
                    // Only the chart's single assignment consumes a place.
                    assigned: place.shirt == index,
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

/// A bench place alone earns no minutes. A succession of cameos can
/// support rotation but cannot turn a handful of starts into a regular job.
#[derive(Default)]
struct ProjectedUse {
    starts: u16,
    // Sum in double precision so thirty identical 30% allocations
    // cannot round up beyond the 30% left on the shirt.
    equivalents: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Contest {
    Start,
    Rotate(f32),
    Cover,
}

/// One candidate in one shirt. Only integration, opposition and the
/// pressure of the fixture change during a projected spell.
struct ShirtChallenge {
    id: u32,
    world: i16,
    developmental: bool,
    level: Option<u8>,
    score: f32,
    settled: Option<(Range<u16>, u8, Contest)>,
}

impl ProjectedUse {
    fn record(&mut self, capacity: f32, role: Contest, games: u16) {
        let minutes = match role {
            Contest::Start => {
                if capacity >= 0.5 {
                    self.starts += games;
                }
                capacity
            }
            Contest::Rotate(share) => share.min(capacity),
            Contest::Cover => 0.0,
        };
        self.equivalents += f64::from(minutes) * f64::from(games);
    }

    fn share(self, games: u16) -> f32 {
        let share = (self.equivalents / f64::from(games)) as f32;
        if self.starts < games.div_ceil(2) {
            share.min(0.40)
        } else {
            share
        }
    }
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
    /// Evaluate admission and uncommitted minutes on the same fixtures.
    /// Recoveries, departures and offers affect no games during a break.
    fn selection_share(
        &self,
        candidate: ArrivalCandidate,
        profile: &CoachProfile,
        climate: &ShareClimate,
        days: &Range<u16>,
        games: &LoanProgramme,
        reserved: &[ShirtReservation],
        keepers: Option<&KeeperRoomPlan>,
    ) -> f32 {
        if days.is_empty()
            || games.published && games.count() == 0
            || candidate.access.assessed > games.today
        {
            return 0.0;
        }
        let reading = self.assessment(candidate, profile);
        let private_only =
            candidate.access.private && reading.for_shirt().is_none_or(|r| r.confidence < 0.20);
        let reading = if private_only {
            RoleAssessment::default()
        } else {
            reading
        };
        let challenger = self.challenger(candidate, reading);
        let mut challenge = self.challenge(&candidate, profile, reading);
        let mut usage = ProjectedUse::default();
        let eligible = candidate.access.eligibility(games);
        let mut valid = 0..0;
        let mut available = 0.0;
        for (index, game) in games.dates.iter().enumerate() {
            if !days.contains(&game.day)
                || !eligible(game, index)
                || private_only && !candidate.access.supported(games.today, game.day)
            {
                continue;
            }
            if !valid.contains(&game.day) {
                let lineup = self.lineups.partition_point(|l| l.from_day <= game.day);
                let change = self.lineups.get(lineup).map_or(days.end, |l| l.from_day);
                let (held, until) = self.reserved_until(game.day, change, reserved);
                available = self.capacity(candidate, challenger, climate, lineup, held, keepers);
                valid = game.day..until;
            }
            if available == 0.0 {
                continue;
            }
            let selection = self.contest(
                &mut challenge,
                profile,
                climate,
                Some(game.day),
                game.day - days.start,
                index as f32,
                game.pressure,
            );
            usage.record(available, selection, 1);
        }
        if games.undated > 0 || games.dates.is_empty() {
            // No date is evidence of an injury vacancy. Expect recovering
            // incumbents back and do not assume future departures have left.
            let fit = (candidate.access.fit - games.today).num_days() <= i64::from(days.start);
            if fit
                && (!private_only
                    || candidate
                        .access
                        .supported(games.today, days.end.saturating_sub(1)))
            {
                let undated = games.undated.max(1);
                let capacity = self.undated_capacity(
                    candidate,
                    challenger,
                    climate,
                    days,
                    reserved,
                    keepers,
                    games.undated > 0,
                );
                let selection = self.contest(
                    &mut challenge,
                    profile,
                    climate,
                    None,
                    days.end - days.start,
                    f32::from(undated),
                    0.7,
                );
                usage.record(capacity, selection, undated);
            }
        }
        usage.share(games.count().max(1))
    }

    fn undated_capacity(
        &self,
        candidate: ArrivalCandidate,
        challenger: ShirtCandidate,
        climate: &ShareClimate,
        days: &Range<u16>,
        reserved: &[ShirtReservation],
        keepers: Option<&KeeperRoomPlan>,
        supported: bool,
    ) -> f32 {
        // A full programme with no dates has to survive the busiest overlap.
        // For a provisional workload keep the fraction already booked, but
        // never count a recovering rival as an opening.
        let holds = || {
            reserved.iter().filter(|b| {
                b.role.position == self.position
                    && b.role.position_slot == self.slot
                    && b.days.start < days.end
                    && b.days.end > days.start
            })
        };
        let held = if supported {
            holds()
                .map(|b| {
                    let at = b.days.start.max(days.start);
                    holds()
                        .filter(|h| h.days.contains(&at))
                        .map(|h| h.role.share)
                        .sum::<f32>()
                })
                .fold(0.0, f32::max)
        } else {
            holds()
                .map(|b| {
                    let overlap = b.days.end.min(days.end) - b.days.start.max(days.start);
                    b.role.share * f32::from(overlap) / f32::from(days.end - days.start)
                })
                .sum()
        };
        let first = self.lineups.partition_point(|l| l.from_day <= days.start);
        (first..=self.lineups.len())
            .map(|i| self.capacity(candidate, challenger, climate, i, held, keepers))
            .fold(1.0, f32::min)
    }

    fn capacity(
        &self,
        candidate: ArrivalCandidate,
        challenger: ShirtCandidate,
        climate: &ShareClimate,
        lineup: usize,
        held: f32,
        keepers: Option<&KeeperRoomPlan>,
    ) -> f32 {
        let Some(lineup) = lineup.checked_sub(1).map(|i| &self.lineups[i]) else {
            return (1.0 - held).max(0.0);
        };
        let keeper = self.position.is_goalkeeper();
        let mut share = lineup.available_share(challenger, climate, keeper, held);
        if keeper
            && let Some(declared) =
                keepers.and_then(|room| room.arrival_share(candidate.id, lineup.declared))
        {
            share = share.min((declared - held - lineup.undeclared_gloves).max(0.0));
        }
        share
    }

    fn challenge(
        &self,
        candidate: &ArrivalCandidate,
        profile: &CoachProfile,
        reading: RoleAssessment,
    ) -> ShirtChallenge {
        let assessment = reading.for_shirt();
        let level = match assessment {
            Some(r) if r.confidence >= 0.20 => Some(r.level.round() as u8),
            None if candidate.level > 0
                && candidate.position.position_group() == self.position.position_group() =>
            {
                Some(candidate.level)
            }
            _ => None,
        };
        let (quality, form) = if assessment.is_some() {
            ScoringEngine::role_quality(reading)
        } else {
            (f32::from(candidate.level) / 10.0 - 0.25, 0.0)
        };
        let fit = candidate.roles.level(self.position);
        ShirtChallenge {
            id: candidate.id,
            world: candidate.record.world,
            developmental: candidate.access.developmental,
            level,
            score: SlotScoreBreakdown::for_role(profile, quality, fit).total()
                + form * 0.43
                + candidate.record.reputation(profile),
            settled: None,
        }
    }

    fn contest(
        &self,
        challenge: &mut ShirtChallenge,
        profile: &CoachProfile,
        climate: &ShareClimate,
        day: Option<u16>,
        elapsed: u16,
        fixtures: f32,
        pressure: f32,
    ) -> Contest {
        if self.position.is_goalkeeper() {
            return Contest::Start;
        }
        let band = if challenge.developmental {
            ShirtAdmission::band(pressure)
        } else {
            0
        };
        // After both integration inputs reach their caps, a new verdict
        // is needed only for a different pressure band or a roster change.
        // Eligibility and reserved minutes are still checked per fixture.
        let settled = day.filter(|_| elapsed >= 42 && fixtures >= 5.0);
        if let Some(d) = settled
            && let Some((range, old_band, role)) = &challenge.settled
            && *old_band == band
            && range.contains(&d)
        {
            return *role;
        }
        let role = self.verdict(challenge, profile, climate, day, elapsed, fixtures, band);
        if let Some(d) = settled {
            let until = self
                .competition
                .iter()
                .flat_map(|r| [r.available.start, r.available.end])
                .filter(|&boundary| boundary > d)
                .min()
                .unwrap_or(u16::MAX);
            challenge.settled = Some((d..until, band, role));
        }
        role
    }

    fn verdict(
        &self,
        challenge: &ShirtChallenge,
        profile: &CoachProfile,
        climate: &ShareClimate,
        day: Option<u16>,
        elapsed: u16,
        fixtures: f32,
        band: u8,
    ) -> Contest {
        let rivals = || {
            self.competition
                .iter()
                .filter(|r| r.id != challenge.id && day.is_none_or(|d| r.available.contains(&d)))
        };
        let level = challenge.level;
        if challenge.developmental
            && !SeniorStandard::meets_standard(level, band, self.standard)
            && !level.is_some_and(|v| {
                ShirtAdmission::competitive(
                    v,
                    band,
                    self.floor,
                    self.slots,
                    rivals().filter_map(|r| r.level),
                )
            })
        {
            return Contest::Cover;
        }
        let settling = ScoringEngine::integration_cost(
            challenge.world,
            f32::from(elapsed).min(42.0),
            fixtures.min(5.0),
            profile,
        );
        let score = challenge.score - settling;
        let best = rivals()
            .filter(|r| r.assigned)
            .map(|r| r.score)
            .fold(f32::NEG_INFINITY, f32::max);
        let margin = score - best;
        if best == f32::INFINITY {
            Contest::Cover
        } else if margin >= 0.4 && level.is_some() {
            Contest::Start
        } else if margin >= -0.8 {
            Contest::Rotate(
                (0.32 + 0.16 * (climate.rotation - 0.5) + 0.12 * margin).clamp(0.15, 0.40),
            )
        } else {
            Contest::Cover
        }
    }

    fn assessment(&self, candidate: ArrivalCandidate, profile: &CoachProfile) -> RoleAssessment {
        candidate
            .evidence
            .filter(|roles| {
                roles[self.duty.index()]
                    .group
                    .unwrap_or(candidate.position.position_group())
                    == self.position.position_group()
            })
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
            standard: 0,
            slots: 1,
            floor: ClubLevelAnchor::for_reputation(team.reputation.overall_score())
                .regular_floor(depth.slot.position_group()),
            competition: Vec::new(),
            position: depth.slot,
            duty: TacticalDuty::for_shirt(depth.slot, team.tactics.as_ref()),
            slot,
            lineups,
        }
    }

    fn challenger(
        &self,
        candidate: ArrivalCandidate,
        assessment: RoleAssessment,
    ) -> ShirtCandidate {
        ShirtCandidate {
            standing: assessment
                .for_shirt()
                .map_or(f32::from(candidate.level), |r| {
                    r.level - 4.0 * (1.0 - r.confidence)
                })
                * RoleFamiliarity::credit_at(candidate.roles.level(self.position)),
            belief: (assessment.supported_growth() / 25.0).clamp(0.0, 1.0),
        }
    }

    fn available(
        &self,
        candidate: ArrivalCandidate,
        profile: &CoachProfile,
        climate: &ShareClimate,
        days: &Range<u16>,
        reserved: &[ShirtReservation],
        keepers: Option<&KeeperRoomPlan>,
    ) -> f32 {
        let assessment = self.assessment(candidate, profile);
        let challenger = self.challenger(candidate, assessment);
        let mut from = days.start;
        let mut share = 0.0;
        while from < days.end {
            let (held, until) = self.reserved_until(from, days.end, reserved);
            let available = self.share(candidate, challenger, climate, from..until, held, keepers);
            share += available * f32::from(until - from) / f32::from(days.end - days.start);
            from = until;
        }
        share
    }

    /// Capacity is constant until the next recovery, departure, or change
    /// in an offer for this particular shirt. Admission still varies by game.
    fn reserved_until(
        &self,
        from: u16,
        mut until: u16,
        reserved: &[ShirtReservation],
    ) -> (f32, u16) {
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
        (held, until)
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
                let share = self.capacity(candidate, challenger, climate, i + 1, held, keepers);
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
        if self.men.is_empty() || remaining == 0.0 {
            return 1.0_f32.min(remaining);
        }
        // The same club tries thousands of arrivals against these lineups.
        // A normal depth chart fits on the stack, with no limit on squad size.
        const INLINE: usize = 16;
        let n = self.men.len() + 1;
        let share = if n <= INLINE {
            self.insert_challenger(
                challenger,
                climate,
                keeper,
                &mut [challenger; INLINE][..n],
                &mut [0.0; INLINE][..n],
                &mut [None; INLINE][..n],
            )
        } else {
            self.insert_challenger(
                challenger,
                climate,
                keeper,
                &mut vec![challenger; n],
                &mut vec![0.0; n],
                &mut vec![None; n],
            )
        };
        share.min(remaining)
    }

    fn insert_challenger(
        &self,
        challenger: ShirtCandidate,
        climate: &ShareClimate,
        keeper: bool,
        men: &mut [ShirtCandidate],
        shares: &mut [f32],
        floors: &mut [Option<PlanFloor>],
    ) -> f32 {
        let place = self
            .men
            .iter()
            .position(|m| m.standing < challenger.standing)
            .unwrap_or(self.men.len());
        men[..place].copy_from_slice(&self.men[..place]);
        men[place] = challenger;
        men[place + 1..].copy_from_slice(&self.men[place..]);
        ShirtShares::divide_into(climate, men, keeper, shares);
        if !self.floors.is_empty() {
            floors[..place].copy_from_slice(&self.floors[..place]);
            floors[place + 1..].copy_from_slice(&self.floors[place..]);
            PlanFloor::distribute(shares, floors, |_| {});
        }
        shares[place]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::PlayerPosition;
    use crate::transfers::tests::kit::{TestDate, TestPlayer, TestTeam};

    #[test]
    fn settled_contests_still_follow_pressure_recoveries_and_departures() {
        let team = TestTeam::new(1).build();
        let climate = ShareClimate::ONE_COMPETITION;
        let profile = CoachProfile::from_staff(team.staffs.head_coach());
        let shirt = ProjectedShirt {
            position: PlayerPositionType::DefenderRight,
            duty: TacticalDuty::Defend,
            slot: 0,
            slots: 1,
            standard: 120,
            floor: 121,
            competition: vec![ShirtCompetition {
                id: 2,
                available: 70..90,
                score: f32::INFINITY,
                level: Some(140),
                assigned: true,
            }],
            lineups: Vec::new(),
        };
        let mut challenge = ShirtChallenge {
            id: 1,
            world: 1200,
            developmental: true,
            level: Some(105),
            score: 10.0,
            settled: None,
        };
        let games = [
            (41, 5., 0.4),
            (42, 4., 0.4),
            (49, 5., 0.4),
            (56, 6., 0.4),
            (63, 7., 1.0),
            (69, 8., 0.4),
            (70, 9., 0.4),
            (89, 10., 0.4),
            (90, 11., 0.4),
        ];
        let roles = games.map(|(day, fixtures, pressure)| {
            let fresh = shirt.verdict(
                &challenge,
                &profile,
                &climate,
                Some(day),
                day,
                fixtures,
                ShirtAdmission::band(pressure),
            );
            let role = shirt.contest(
                &mut challenge,
                &profile,
                &climate,
                Some(day),
                day,
                fixtures,
                pressure,
            );
            assert_eq!(role, fresh);
            role
        });
        assert_eq!(roles[3], Contest::Start);
        assert_eq!(roles[4], Contest::Cover);
        assert_eq!(roles[5], Contest::Start);
        assert_eq!(roles[6], Contest::Cover);
        assert_eq!(roles[8], Contest::Start);
        // Undated games assume that all rivals are available.
        assert_eq!(
            shirt.contest(&mut challenge, &profile, &climate, None, 100, 8., 0.4),
            Contest::Cover
        );
    }

    #[test]
    fn admission_requires_evidence_at_the_actual_pressure_even_with_a_vacancy() {
        use super::programme::Opportunity;
        use crate::PlayerPlan;
        use crate::club::staff::perception::RoleReading;
        use chrono::Duration;
        let date = TestDate::today();
        let left = PlayerPositionType::DefenderLeft;
        let right = PlayerPositionType::DefenderRight;
        let mut p = TestPlayer::new(44)
            .position(left)
            .position_level(20)
            .age(19)
            .fit()
            .build();
        p.positions.positions.push(PlayerPosition {
            position: right,
            level: 20,
        });
        let mut recruit = ArrivalCandidate::observed(&p, date);
        recruit.level = 105;
        let team = TestTeam::new(1).build();
        let climate = ShareClimate::ONE_COMPETITION;
        let profile = CoachProfile::from_staff(team.staffs.head_coach());
        let shirt = ProjectedShirt {
            position: right,
            slot: 0,
            standard: 120,
            floor: 121,
            slots: 1,
            competition: Vec::new(),
            lineups: Vec::new(),
            duty: TacticalDuty::Defend,
        };
        let project = |candidate, pressure| {
            let games = LoanProgramme {
                today: date,
                dates: [5, 12, 41, 43, 61]
                    .map(|day| Opportunity {
                        day,
                        pressure,
                        opponent: None,
                    })
                    .to_vec(),
                ..Default::default()
            };
            shirt.selection_share(candidate, &profile, &climate, &(0..90), &games, &[], None)
        };
        let grade = |confidence| {
            [RoleAssessment {
                established: Some(RoleReading {
                    level: 105.0,
                    confidence,
                }),
                ..Default::default()
            }; 3]
        };
        recruit.evidence = Some(grade(0.1));
        assert_eq!(project(recruit, 0.4), 0.0);
        recruit.evidence = Some(grade(0.6));
        assert_eq!(project(recruit, 0.4), 1.0);
        assert_eq!(project(recruit, 1.0), 0.0);
        recruit.evidence = None;
        recruit.access.private = true;
        assert_eq!(project(recruit, 0.4), 0.6);
        recruit.access.assessed = date - Duration::days(43);
        assert_eq!(project(recruit, 0.4), 0.0);

        let mut older = TestPlayer::new(45)
            .age(23)
            .position(right)
            .position_level(20)
            .fit()
            .build();
        let read = |player: &Player| ArrivalCandidate {
            evidence: Some(grade(0.6)),
            level: 105,
            ..ArrivalCandidate::observed(player, date)
        };
        older.plan = None;
        assert_eq!(project(read(&older), 1.0), 1.0);
        older.plan = Some(PlayerPlan::from_graduation(right.position_group(), date));
        assert_eq!(project(read(&older), 1.0), 0.0);
        assert_eq!(project(read(&older), 0.4), 1.0);
    }

    #[test]
    fn a_pinned_versatile_regular_and_two_pending_jobs_leave_only_the_free_minutes() {
        use super::programme::Opportunity;
        let date = TestDate::today();
        let left = PlayerPositionType::DefenderLeft;
        let right = PlayerPositionType::DefenderRight;
        let versatile = |id| {
            let mut p = TestPlayer::new(id)
                .position(left)
                .position_level(20)
                .age(23)
                .ability(138)
                .skills_match_ability()
                .proven()
                .fit()
                .build();
            p.positions.positions.push(PlayerPosition {
                position: right,
                level: 20,
            });
            p
        };
        let mut regular = versatile(1);
        regular.is_force_match_selection = true;
        let team = TestTeam::new(1).players(vec![regular]).build();
        let board = ProjectionSquad::default().for_coach(
            &team,
            &ShareClimate::ONE_COMPETITION,
            date,
            None,
            true,
        );
        let assigned: Vec<_> = board
            .shirts
            .iter()
            .filter(|s| s.competition.iter().any(|r| r.id == 1 && r.assigned))
            .collect();
        assert_eq!(assigned.len(), 1);
        let position = if assigned[0].position == left {
            right
        } else {
            left
        };
        let claim = BorrowerPlayingTime {
            position,
            position_slot: 0,
            share: 0.4,
            status: PlayerSquadStatus::FirstTeamSquadRotation,
        };
        let holds = [
            ShirtReservation {
                role: claim.clone(),
                days: 0..60,
            },
            ShirtReservation {
                role: claim,
                days: 0..30,
            },
        ];
        let games = LoanProgramme {
            today: date,
            dates: [7, 14, 35, 42]
                .map(|day| Opportunity {
                    day,
                    pressure: 0.5,
                    opponent: None,
                })
                .to_vec(),
            ..Default::default()
        };
        let mut recruit = ArrivalCandidate::observed(&versatile(2), date);
        recruit.roles.retain(|p| p == left || p == right);
        let role = board
            .project(
                recruit,
                PlayerSquadStatus::FirstTeamRegular,
                0..60,
                &holds,
                Some(&games),
                None,
            )
            .unwrap();
        assert_eq!(role.position, position);
        assert!((role.share - 0.4).abs() < 0.001);
    }

    #[test]
    fn bench_and_emergency_duties_do_not_add_up_to_a_starter() {
        let mut usage = ProjectedUse::default();
        usage.record(1., Contest::Start, 2);
        usage.record(1., Contest::Rotate(0.4), 3);
        assert_eq!(usage.share(5), 0.4);
        let mut usage = ProjectedUse::default();
        usage.record(1., Contest::Cover, 12);
        assert_eq!(usage.share(12), 0.);
    }

    #[test]
    fn only_dated_competitive_games_support_short_cover_and_late_arrivals() {
        use super::programme::Opportunity;
        use chrono::Days;
        let date = TestDate::today();
        let position = PlayerPositionType::DefenderRight;
        let recruit = TestPlayer::new(2)
            .age(26)
            .position(position)
            .position_level(20)
            .ability(130)
            .skills_match_ability()
            .fit()
            .proven()
            .build();
        let mut candidate = ArrivalCandidate::observed(&recruit, date);
        let team = TestTeam::new(1).build();
        let profile = CoachProfile::from_staff(team.staffs.head_coach());
        let mut shirt = ProjectedShirt {
            standard: 90,
            floor: 90,
            slots: 1,
            position,
            slot: 0,
            duty: TacticalDuty::Defend,
            lineups: Vec::new(),
            competition: vec![ShirtCompetition {
                level: Some(130),
                assigned: true,
                id: 1,
                available: 30..100,
                score: 100.0,
            }],
        };
        let games = |days: &[u16]| LoanProgramme {
            today: date,
            dates: days
                .iter()
                .map(|&day| Opportunity {
                    day,
                    pressure: 0.7,
                    opponent: None,
                })
                .collect(),
            published: true,
            undated: 0,
        };
        let read = |s: &ProjectedShirt, p, dates: &LoanProgramme| {
            s.selection_share(
                p,
                &profile,
                &ShareClimate::ONE_COMPETITION,
                &(0..120),
                dates,
                &[],
                None,
            )
        };
        let after_break = games(&[32, 39, 46, 53, 60]);
        let mut congested = games(&[2, 5, 9, 12, 16]);
        assert!(read(&shirt, candidate, &after_break) < 0.15);
        assert_eq!(read(&shirt, candidate, &congested), 1.0);
        candidate.access.misses_opener = true;
        assert_eq!(read(&shirt, candidate, &congested), 0.8);
        candidate.access.misses_opener = false;
        candidate.access.fit = date + Days::new(9);
        assert_eq!(read(&shirt, candidate, &congested), 0.6);
        congested.dates[3].opponent = Some(42);
        candidate.access.parent_team = Some(42);
        assert_eq!(read(&shirt, candidate, &congested), 0.4);
        shirt.competition[0].available = 0..31;
        assert_eq!(read(&shirt, candidate, &after_break), 1.0);
        assert_eq!(read(&shirt, candidate, &games(&[])), 0.0);
    }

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
                .fit()
                .proven()
                .build()
        };
        let team = TestTeam::new(1).players(vec![man(1)]).build();
        let climate = ShareClimate::ONE_COMPETITION;
        let board = ProjectionSquad::default().for_coach(&team, &climate, date, None, true);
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
                    Some(&LoanProgramme::default()),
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
            floor: 90,
            slots: 1,
            position,
            duty: sheet.duty,
            slot: 0,
            lineups: Vec::new(),
            competition: vec![ShirtCompetition {
                level: Some(130),
                assigned: true,
                id: 1,
                available: 30..200,
                score: 9.0,
            }],
        };
        let fixture_list = |days: &Range<u16>| LoanProgramme {
            today: date,
            dates: days
                .clone()
                .step_by(7)
                .map(|day| programme::Opportunity {
                    day,
                    pressure: 0.7,
                    opponent: None,
                })
                .collect(),
            ..Default::default()
        };
        let read = |s: &ProjectedShirt, level, days| {
            s.selection_share(
                ArrivalCandidate { level, ..recruit },
                &board.profile,
                &climate,
                &days,
                &fixture_list(&days),
                &[],
                None,
            )
        };
        assert_eq!(read(&shirt, 90, 0..30), 1.0);
        let inexperienced = |level| {
            shirt.selection_share(
                ArrivalCandidate {
                    age: 19,
                    access: LoanAccess {
                        developmental: true,
                        ..recruit.access
                    },
                    level,
                    ..recruit
                },
                &board.profile,
                &climate,
                &(0..30),
                &fixture_list(&(0..30)),
                &[],
                None,
            )
        };
        assert_eq!(inexperienced(60), 0.0);
        assert_eq!(inexperienced(70), 0.0);
        assert_eq!(inexperienced(85), 1.0);
        assert!(read(&shirt, 90, 0..180) < 0.30);
        assert!(read(&shirt, 190, 0..180) >= 0.5);
        let role = SlotScoreBreakdown::for_role(&board.profile, 14.25, 20.0).total()
            + recruit.record.reputation(&board.profile)
            - ScoringEngine::integration_cost(recruit.record.world, 42.0, 5.0, &board.profile);
        shirt.competition[0].score = role;
        let close = read(&shirt, 145, 30..210);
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
        let cache = ProjectionSquad::default();
        let project = |candidate, reserved: &[ShirtReservation]| {
            let read = |cache| {
                BorrowerPlayingTime::during(
                    &team,
                    candidate,
                    PlayerSquadStatus::FirstTeamRegular,
                    date,
                    &ShareClimate::ONE_COMPETITION,
                    0..180,
                    reserved,
                    None,
                    cache,
                )
            };
            let result = read(Some(&cache));
            assert_eq!(result, read(None));
            result
        };
        let recruit = ArrivalCandidate::observed(&player(2, keeper), date);
        let open = project(recruit, &[]).unwrap();
        assert!(cache.outsiders.get().is_some());
        let held = BorrowerPlayingTime {
            share: 1.0,
            ..open.clone()
        };
        let booking = ShirtReservation {
            role: held,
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
    fn challenger_shares_match_direct_insertion_across_the_stack_limit() {
        let climate = ShareClimate::ONE_COMPETITION;
        for count in [1, 4, 15, 16, 25] {
            let lineup = RecoveredLineup {
                from_day: 0,
                men: (0..count)
                    .map(|i| ShirtCandidate {
                        standing: 140.0 - i as f32,
                        belief: 0.3,
                    })
                    .collect(),
                floors: (0..count)
                    .map(|i| {
                        (i == 0).then_some(PlanFloor {
                            kind: PlanFloorKind::LoanAgreement,
                            share: 0.35,
                        })
                    })
                    .collect(),
                committed: 0.35,
                declared: [None; 3],
                undeclared_gloves: 0.0,
            };
            for standing in [160.0, 140.0, 137.5, 95.0] {
                let challenger = ShirtCandidate {
                    standing,
                    belief: 0.7,
                };
                let mut men = lineup.men.clone();
                let mut floors = lineup.floors.clone();
                let place = men.partition_point(|m| m.standing >= standing);
                men.insert(place, challenger);
                floors.insert(place, None);
                for keeper in [false, true] {
                    let mut shares = ShirtShares::divide(&climate, &men, keeper);
                    PlanFloor::apply(&mut shares, &floors);
                    let expected = shares[place].min(1.0 - 0.1 - lineup.committed);
                    assert_eq!(
                        lineup
                            .available_share(challenger, &climate, keeper, 0.1)
                            .to_bits(),
                        expected.to_bits()
                    );
                    assert_eq!(
                        lineup.available_share(challenger, &climate, keeper, 1.0),
                        0.0
                    );
                }
            }
        }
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
            access: Default::default(),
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
