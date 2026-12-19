use super::model::{
    CoachSelectionTendencies, EligibilityDecision, EligibilityEvaluator, FixtureEligibility,
    SeniorTrial,
};
use super::{DEFAULT_SQUAD_SIZE, PitchLine, ScoringEngine, SelectionContext, TacticalDuty};
use super::{FixtureRoom, SquadSelector};
use crate::club::ClubPhilosophy;
use crate::club::player::events::discipline::CompetitionFamily;
use crate::club::staff::CoachProfile;
use crate::club::staff::perception::{SeniorRole, SeniorStandard};
use crate::club::team::UpcomingFixture;
use crate::club::team::tactics::coverage::ShirtAssignments;
use crate::transfers::pipeline::TransferTrace;
use crate::{ClubLevelAnchor, Player, PlayerPositionType, RoleLevels, Tactics, Team, TeamType};
use chrono::NaiveDate;
use rustc_hash::FxHashMap;

/// Shared by the team sheet and the borrower's read-only projection.
pub(crate) struct ShirtAdmission;

impl ShirtAdmission {
    pub fn band(pressure: f32) -> u8 {
        (25.0 - 15.0 * pressure).round() as u8
    }

    pub fn competitive(
        level: u8,
        band: u8,
        floor: i16,
        slots: usize,
        peers: impl Iterator<Item = u8>,
    ) -> bool {
        let threshold = i16::from(level) + i16::from(band);
        threshold >= floor
            && peers
                .filter(|&peer| i16::from(peer) > threshold)
                .take(slots)
                .count()
                < slots
    }
}

impl SquadSelector {
    /// Assess a possible rotation without picking a team or consuming a draw.
    /// Use the coach's current evidence and the competition's known restrictions.
    pub(crate) fn supports_trial(
        team: &Team,
        p: &Player,
        shirt: PlayerPositionType,
        day: NaiveDate,
        game: &UpcomingFixture,
        family: CompetitionFamily,
        philosophy: ClubPhilosophy,
    ) -> bool {
        let coach = team.staffs.head_coach();
        let profile = CoachProfile::from_staff(coach);
        let tendencies = CoachSelectionTendencies::from_profile(&profile, Some(&philosophy));
        // A future game's previous fixture may still be in the upcoming list.
        let window = &team.fixture_window;
        let mut week = window.week(game.date);
        week.since_last = window
            .domestic
            .upcoming
            .iter()
            .chain(&window.continental.upcoming)
            .filter(|f| f.date < game.date)
            .map(|f| (game.date - f.date).num_days())
            .chain(week.since_last)
            .min();
        let room = FixtureRoom::of(game.importance, &week, &tendencies);
        let ctx = SelectionContext {
            date: game.date,
            match_importance: game.importance,
            week,
            room: Some(room),
            philosophy: Some(philosophy),
            eligibility: FixtureEligibility {
                team_id: team.id,
                club_id: Some(team.club_id),
                family,
                ..Default::default()
            },
            ..Default::default()
        };
        if room == 0.0
            || p.player_attributes.is_banned
            || !Self::is_selectable(p, &ctx)
            || !matches!(
                EligibilityEvaluator::evaluate(p, &ctx.eligibility, game.date, false),
                EligibilityDecision::Eligible
            )
            || !team.team_type.can_register_guest(p.birth_date, game.date)
        {
            return false;
        }
        let mut engine = ScoringEngine::for_fixture(coach, team, &ctx);
        if engine.match_readiness(p) <= 13.0 || tendencies.academy_trust == 0.0 {
            return false;
        }
        let tactics = team.tactics();
        let ordinary = team
            .players
            .iter()
            .filter(|q| Self::is_selectable(q, &ctx) && !q.player_attributes.is_banned)
            .chain((!team.players.contains(p.id)).then_some(p))
            .collect::<Vec<_>>();
        engine.prepare(&ordinary, coach, team.club_id, team.id, day);
        let duty = TacticalDuty::for_shirt(shirt, Some(&tactics));
        let Some(level) = engine
            .reading_for(p, shirt, duty)
            .for_shirt()
            .filter(|r| r.confidence >= 0.20)
        else {
            return false;
        };
        // Use the fixture's senior band. The coach can admit a full-back
        // on the actual full-back contest even in a strong central defence.
        let band = i16::from(ShirtAdmission::band(ctx.pressure()).min(14));
        let floor = ClubLevelAnchor::for_reputation(team.reputation.overall_score())
            .regular_floor(shirt.position_group());
        let ceiling = level.level.round() as i16 + band;
        if ceiling < floor && ceiling < i16::from(SeniorStandard::of(team, day).at(shirt)) {
            return false;
        }
        let pool = FixtureCandidates {
            ordinary,
            emergency: Vec::new(),
        };
        let Some(regular) = pool.regular_level(p, shirt, tactics.positions(), duty, &engine) else {
            // An empty shirt is still an opening. A pinned shirt never is.
            let pinned = pool
                .ordinary
                .iter()
                .filter(|q| engine.forced(q) && q.position() == shirt)
                .count();
            return pinned < tactics.positions().iter().filter(|&&s| s == shirt).count();
        };
        // A clear week at ordinary stakes needs a challenger already on
        // terms with the incumbent. A lighter game or a quick turnaround
        // can justify using the coach's ordinary rotation band.
        let rotation = game.importance <= 0.55 || week.since_last.is_some_and(|days| days <= 4);
        level.level >= regular || rotation && regular - level.level < 15.0
    }
}

pub(super) struct FixtureCandidates<'a> {
    pub(super) ordinary: Vec<&'a Player>,
    emergency: Vec<&'a Player>,
}

impl<'a> FixtureCandidates<'a> {
    pub fn read(
        team: &Team,
        available: &[&'a Player],
        ctx: &SelectionContext,
        tactics: &Tactics,
        engine: &ScoringEngine,
    ) -> Self {
        if team.team_type != TeamType::Main || ctx.is_friendly {
            return Self {
                ordinary: available.to_vec(),
                emergency: Vec::new(),
            };
        }
        let readings: Vec<_> = available
            .iter()
            .map(|&p| {
                let shirt = p.position();
                let duty = TacticalDuty::for_shirt(shirt, Some(tactics));
                (
                    p,
                    SeniorRole::from_assessment(
                        p,
                        shirt,
                        team,
                        ctx.date,
                        engine.reading_for(p, shirt, duty),
                    ),
                )
            })
            .collect();
        let standard = SeniorStandard::from_players(
            team,
            readings
                .iter()
                .copied()
                .filter(|(p, _)| team.players.contains(p.id)),
        );
        let band = ShirtAdmission::band(ctx.pressure());
        let mut ordinary = Vec::new();
        let mut emergency = Vec::new();
        for &(p, evidence) in &readings {
            if p.positions.is_goalkeeper()
                || engine.forced(p)
                || !SeniorRole::developmental(p, ctx.date)
                || standard.admits(team, p, evidence, band)
                || Self::competitive_role(
                    team,
                    (p, evidence),
                    &readings,
                    tactics,
                    engine,
                    ctx,
                    band,
                )
                || Self::trial_shirt(p, tactics, ctx).is_some_and(|shirt| {
                    let duty = TacticalDuty::for_shirt(shirt, Some(tactics));
                    SeniorRole::from_assessment(
                        p,
                        shirt,
                        team,
                        ctx.date,
                        engine.reading_for(p, shirt, duty),
                    )
                    .level(team, shirt)
                    .is_some_and(|level| level.saturating_add(band) >= standard.at(shirt))
                })
            {
                ordinary.push(p);
            } else {
                let score = evidence.reading.map_or(0.0, |r| r.level * r.confidence)
                    + evidence.involvement.min(20.0);
                emergency.push((p, score));
            }
        }
        emergency.sort_by(|(a, x), (b, y)| y.total_cmp(x).then_with(|| a.id.cmp(&b.id)));
        Self {
            ordinary,
            emergency: emergency.into_iter().map(|(p, _)| p).collect(),
        }
    }

    /// Two strong central midfielders need not bar a winger from contention.
    /// Compare the actual job with the players who could fill it, retaining
    /// the club standard even if nobody else is available for that position.
    fn competitive_role(
        team: &Team,
        (player, natural): (&Player, SeniorRole),
        readings: &[(&Player, SeniorRole)],
        tactics: &Tactics,
        engine: &ScoringEngine,
        ctx: &SelectionContext,
        band: u8,
    ) -> bool {
        let agreed = player
            .contract_loan
            .as_ref()
            .filter(|l| {
                l.loan_to_club_id == Some(team.club_id)
                    && l.started.is_none_or(|start| start <= ctx.date)
                    && ctx.date < l.expiration
            })
            .and_then(|l| l.loan_playing_time.as_ref())
            .filter(|r| r.share > 0.0)
            .map(|r| r.position);
        let shirt = Self::trial_shirt(player, tactics, ctx)
            .or(agreed)
            .or_else(|| player.follow_up_shirt(team.club_id, ctx.date))
            .filter(|role| tactics.positions().contains(role))
            .unwrap_or_else(|| player.position());
        if shirt.is_goalkeeper()
            || !tactics.positions().contains(&shirt)
            || !RoleLevels::of(&player.positions).can_play(shirt)
        {
            return false;
        }
        let duty = TacticalDuty::for_shirt(shirt, Some(tactics));
        let evidence = if shirt == player.position() {
            natural
        } else {
            let assessment = engine.reading_for(player, shirt, duty);
            SeniorRole::from_assessment(player, shirt, team, ctx.date, assessment)
        };
        let Some(level) = evidence.level(team, shirt) else {
            return false;
        };
        let floor = ClubLevelAnchor::for_reputation(team.reputation.overall_score())
            .regular_floor(shirt.position_group());
        let slots = tactics.positions().iter().filter(|&&s| s == shirt).count();
        let peers = readings
            .iter()
            .filter(|(q, _)| {
                q.id != player.id && engine.owns_player(q) && q.positions.has_position(shirt)
            })
            .filter_map(|(q, evidence)| {
                if q.position() == shirt {
                    return evidence.level(team, shirt);
                }
                engine
                    .reading_for(q, shirt, duty)
                    .for_shirt()
                    .filter(|r| r.confidence >= 0.20)
                    .map(|r| r.level.round() as u8)
            });
        ShirtAdmission::competitive(level, band, floor, slots, peers)
    }

    /// A trial is a possible use of rotation for a particular shirt. Only
    /// compare the ordinary candidates, before any emergency fills.
    pub fn trials(
        &self,
        team: &Team,
        ctx: &SelectionContext,
        tactics: &Tactics,
        engine: &ScoringEngine,
    ) -> FxHashMap<u32, f32> {
        let mut trials = FxHashMap::default();
        if team.team_type != TeamType::Main || ctx.is_friendly || ctx.room() == 0.0 {
            return trials;
        }
        let policy = SeniorTrial::for_fixture(&engine.profile, ctx);
        let slots = tactics.positions();
        for &player in &self.ordinary {
            let agreed = Self::trial_shirt(player, tactics, ctx);
            let reviewed = player.follow_up_shirt(team.club_id, ctx.date);
            let shirt = agreed.or(reviewed).unwrap_or_else(|| player.position());
            if engine.forced(player) || !slots.contains(&shirt) || shirt.is_goalkeeper() {
                continue;
            }
            let duty = TacticalDuty::for_shirt(shirt, Some(tactics));
            let assessment = engine.reading_for(player, shirt, duty);
            // Reserve football can earn a trial even in a senior league.
            // Eligibility comes from the actual run for this club below.
            if agreed.is_none()
                && reviewed.is_none()
                && team.players.contains(player.id)
                && assessment.development_share <= 0.0
            {
                continue;
            }
            let mut priority = policy.priority(player, team, ctx.date);
            if agreed.is_some() {
                priority = priority.max(0.65);
            } else if reviewed.is_some() {
                // A close contest can turn into a start. The bench remains
                // open to a returning substitute further behind the regular.
                priority = priority.max(0.5);
            }
            if priority <= 0.0
                || !matches!(
                    EligibilityEvaluator::evaluate(player, &ctx.eligibility, ctx.date, false),
                    EligibilityDecision::Eligible
                )
            {
                continue;
            }
            let Some(level) = assessment.for_shirt().filter(|r| r.confidence >= 0.20) else {
                continue;
            };
            let Some(regular) = self.regular_level(player, shirt, slots, duty, engine) else {
                continue;
            };
            // A gap of 15 points is the full ordinary call-up band. Reduce
            // the case proportionally well before that gap is reached.
            let close = (1.0 - (regular - level.level) / 15.0).clamp(0.0, 1.0);
            let ready = ((engine.match_readiness(player) - 13.0) / 5.0).clamp(0.0, 1.0);
            let opportunity = 2.0 * priority * close * ready;
            if opportunity > 0.0 {
                trials.insert(player.id, opportunity);
            }
        }
        trials
    }

    fn trial_shirt(
        player: &Player,
        tactics: &Tactics,
        ctx: &SelectionContext,
    ) -> Option<PlayerPositionType> {
        let booked = player
            .mind
            .career
            .history
            .home
            .trial
            .filter(|t| t.fixture.is_some());
        let shirt = match booked {
            Some(t) if t.scheduled(ctx.date) && t.holds(ctx.date) => t.position,
            Some(_) => return None,
            None => player.accepted_trial(ctx.date)?.0,
        };
        (!player.positions.is_goalkeeper()
            && !shirt.is_goalkeeper()
            && player.can_trial_at(shirt)
            && tactics.positions().contains(&shirt))
        .then_some(shirt)
    }

    /// Do not move a pinned regular out of his position to make room
    /// for a trial. A second identical shirt may still be open.
    fn regular_level(
        &self,
        challenger: &Player,
        shirt: PlayerPositionType,
        slots: &[PlayerPositionType],
        duty: TacticalDuty,
        engine: &ScoringEngine,
    ) -> Option<f32> {
        let natural = challenger.position();
        let interchangeable = |slot| {
            slot == shirt
                || duty.fits_shirt(natural, shirt)
                    && duty.fits_shirt(natural, slot)
                    && challenger.can_trial_at(slot)
        };
        let mut open = slots.iter().filter(|&&slot| interchangeable(slot)).count();
        let mut regulars = Vec::new();
        for &p in &self.ordinary {
            if engine.forced(p) && interchangeable(p.position()) {
                if p.position() == shirt {
                    return None;
                }
                open = open.saturating_sub(1);
                continue;
            }
            if p.id == challenger.id || !engine.owns_player(p) || !p.can_trial_at(shirt) {
                continue;
            }
            if let Some(read) = engine.reading_for(p, shirt, duty).for_shirt()
                && read.confidence >= 0.20
            {
                regulars.push(read.level);
            }
        }
        // When two shirts are available the first choice can still start.
        // Compare with the last incumbent who would actually take a place.
        let index = open.checked_sub(1)?;
        regulars.sort_unstable_by(|a, b| b.total_cmp(a));
        regulars.get(index).copied()
    }

    pub fn starters(&self, tactics: &Tactics) -> Vec<&'a Player> {
        let mut pool = self.ordinary.clone();
        if self.emergency.is_empty() {
            return pool;
        }
        let slots = tactics.positions();
        let all: Vec<_> = self
            .ordinary
            .iter()
            .chain(&self.emergency)
            .copied()
            .collect();
        let mut assignments = ShirtAssignments::new(all.len());
        let covers = |slot: usize, player: usize| {
            PitchLine::of(slots[slot]).is_some_and(|line| line.covered_in(all[player], tactics))
        };
        let short: Vec<_> = (0..slots.len())
            .filter(|&s| !slots[s].is_goalkeeper())
            .filter(|&s| !assignments.fill(s, |slot, p| p < self.ordinary.len() && covers(slot, p)))
            .collect();
        for shirt in short {
            assignments.fill(shirt, covers);
        }
        pool.extend(
            self.emergency
                .iter()
                .enumerate()
                .filter(|(i, _)| assignments.players[self.ordinary.len() + i].is_some())
                .map(|(_, p)| *p),
        );
        let keepers = pool.iter().filter(|p| p.positions.is_goalkeeper()).count();
        Self::complete(
            &mut pool,
            &self.emergency,
            DEFAULT_SQUAD_SIZE + keepers.saturating_sub(1),
        );
        pool
    }

    pub fn bench(
        &self,
        starters: &[super::MatchPlayer],
        tactics: &Tactics,
        size: usize,
    ) -> Vec<&'a Player> {
        let unused = |p: &&Player| !starters.iter().any(|s| s.id == p.id);
        let mut pool: Vec<_> = self.ordinary.iter().copied().filter(unused).collect();
        let emergency: Vec<_> = self.emergency.iter().copied().filter(unused).collect();
        if emergency.is_empty() {
            return pool;
        }
        for line in PitchLine::on_the_pitch(tactics) {
            if !pool.iter().any(|p| line.covered_in(p, tactics))
                && !self.can_switch(line, starters, &pool, tactics)
                && let Some(&p) = emergency.iter().find(|p| line.covered_in(p, tactics))
            {
                pool.push(p);
            }
        }
        let keepers = pool.iter().filter(|p| p.positions.is_goalkeeper()).count();
        let required = size + keepers.saturating_sub(if size >= 12 { 2 } else { 1 });
        let line_cover = pool.len();
        Self::complete(&mut pool, &emergency, required);
        if let Some(id) = TransferTrace::target()
            && emergency.iter().any(|p| p.id == id)
        {
            TransferTrace::line(
                id,
                "selection",
                format!(
                    "bench={} ordinary={} after_line_cover={line_cover} required={required} admitted={}",
                    size,
                    self.ordinary.iter().filter(|p| unused(p)).count(),
                    pool.iter().any(|p| p.id == id)
                ),
            );
        }
        pool
    }

    /// A versatile starter can move across when an ordinary substitute can take his shirt.
    fn can_switch(
        &self,
        line: PitchLine,
        starters: &[super::MatchPlayer],
        bench: &[&Player],
        tactics: &Tactics,
    ) -> bool {
        starters.iter().any(|starter| {
            let shirt = starter.tactical_position.current_position;
            let Some(current) = PitchLine::of(shirt) else {
                return false;
            };
            current != line
                && self
                    .ordinary
                    .iter()
                    .any(|p| p.id == starter.id && line.covered_in(p, tactics))
                && bench.iter().any(|p| current.covered_in(p, tactics))
        })
    }

    fn complete(pool: &mut Vec<&'a Player>, emergency: &[&'a Player], size: usize) {
        for &p in emergency {
            if pool.len() >= size {
                break;
            }
            if !pool.iter().any(|a| a.id == p.id) {
                pool.push(p);
            }
        }
    }
}
