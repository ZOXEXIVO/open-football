use super::{DEFAULT_SQUAD_SIZE, PitchLine, ScoringEngine, SelectionContext, TacticalDuty};
use crate::club::staff::perception::{SeniorRole, SeniorStandard};
use crate::club::team::tactics::coverage::ShirtAssignments;
use crate::transfers::pipeline::TransferTrace;
use crate::{Player, Tactics, Team, TeamType};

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
        for (p, evidence) in readings {
            let established =
                team.players.contains(p.id) && !SeniorRole::developmental(p, ctx.date);
            if p.positions.is_goalkeeper()
                || p.is_force_match_selection
                || established
                || standard.admits(team, p, evidence, band)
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
