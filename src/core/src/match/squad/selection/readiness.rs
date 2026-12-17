use super::model::{EligibilityDecision, EligibilityEvaluator, SeniorTrial};
use super::{DEFAULT_SQUAD_SIZE, PitchLine, ScoringEngine, SelectionContext, TacticalDuty};
use crate::club::staff::perception::{SeniorRole, SeniorStandard};
use crate::club::team::tactics::coverage::ShirtAssignments;
use crate::transfers::pipeline::TransferTrace;
use crate::{ClubLevelAnchor, Player, PlayerPositionType, RoleLevels, Tactics, Team, TeamType};
use rustc_hash::FxHashMap;

pub(super) struct FixtureCandidates<'a> {
    ordinary: Vec<&'a Player>,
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
        let band = (25.0 - 15.0 * ctx.pressure()).round() as u8;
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
        let threshold = i16::from(level) + i16::from(band);
        if threshold < floor {
            return false;
        }
        let slots = tactics.positions().iter().filter(|&&s| s == shirt).count();
        let stronger = readings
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
            })
            .filter(|&peer| i16::from(peer) > threshold)
            .take(slots)
            .count();
        stronger < slots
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
            let shirt = agreed.unwrap_or_else(|| player.position());
            if engine.forced(player) || !slots.contains(&shirt) || shirt.is_goalkeeper() {
                continue;
            }
            let duty = TacticalDuty::for_shirt(shirt, Some(tactics));
            let assessment = engine.reading_for(player, shirt, duty);
            // Reserve football can earn a trial even in a senior league.
            // Eligibility comes from the actual run for this club below.
            if agreed.is_none()
                && team.players.contains(player.id)
                && assessment.development_share <= 0.0
            {
                continue;
            }
            let mut priority = policy.priority(player, team, ctx.date);
            if agreed.is_some() {
                priority = priority.max(0.65);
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
        let (shirt, _) = player.accepted_trial(ctx.date)?;
        (!player.positions.is_goalkeeper()
            && !shirt.is_goalkeeper()
            && player.positions.has_position(shirt)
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
        let mut open = slots.iter().filter(|&&slot| slot == shirt).count();
        let mut regular = None::<f32>;
        for &p in &self.ordinary {
            if engine.forced(p) && p.position() == shirt {
                open = open.saturating_sub(1);
                continue;
            }
            if p.id == challenger.id || !engine.owns_player(p) || !p.positions.has_position(shirt) {
                continue;
            }
            if let Some(read) = engine.reading_for(p, shirt, duty).for_shirt()
                && read.confidence >= 0.20
            {
                regular = Some(regular.map_or(read.level, |level| level.max(read.level)));
            }
        }
        regular.filter(|_| open > 0)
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
