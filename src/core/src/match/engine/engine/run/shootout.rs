//! The same eligible players and kick sequence govern both engines.
//! Side indices stay in fixture order even when the visitors kick first.

use crate::r#match::MatchRng;
use crate::r#match::engine::engine::*;
use crate::r#match::engine::officiating::restart_plan::RestartDuty;
use crate::r#match::engine::result::KickOutcome;
use crate::r#match::engine::set_pieces::SetPieces;

impl<const W: usize, const H: usize> FootballEngine<W, H> {
    pub(crate) fn run_penalty_shootout(field: &mut MatchField, context: &mut MatchContext) {
        let sides = [field.home_team_id, field.away_team_id].map(|team| {
            let priority = field.penalty_takers[usize::from(team != field.home_team_id)];
            ShootoutSide::from_players(
                team,
                priority,
                field
                    .players
                    .iter()
                    .filter(|p| p.team_id == team && !p.off_pitch)
                    .map(|p| (p, p.tactical_position.current_position.is_goalkeeper())),
            )
        });
        let (home, away, kicks) = Shootout::play(sides, &context.rng);
        context.score.home_shootout = home;
        context.score.away_shootout = away;
        context.penalty_shootout_kicks = kicks;
    }
}

#[derive(Clone, Copy)]
struct Kicker {
    id: u32,
    taking: f32,
    keeping: f32,
    keeper: bool,
}

impl Kicker {
    fn new(p: &MatchPlayer, keeper: bool) -> Self {
        let t = &p.skills.technical;
        let m = &p.skills.mental;
        let g = &p.skills.goalkeeping;
        let pressure = p.attributes.pressure;
        Self {
            id: p.id,
            taking: SetPieces::score_penalty_taker(
                t.penalty_taking,
                t.finishing,
                m.composure,
                pressure,
                t.technique,
                0.0,
            )
            .clamp(0.05, 1.0),
            keeping: SetPieces::score_keeper_save(
                g.reflexes,
                p.skills.physical.agility,
                g.handling,
                m.anticipation,
                pressure,
                m.concentration,
            )
            .clamp(0.05, 1.0),
            keeper,
        }
    }
}

pub(super) struct ShootoutSide {
    team: u32,
    order: Vec<Kicker>,
}

impl ShootoutSide {
    pub(super) fn from_players<'a>(
        team: u32,
        priority: Option<u32>,
        eligible: impl Iterator<Item = (&'a MatchPlayer, bool)>,
    ) -> Self {
        let mut ranked: Vec<_> = eligible
            .map(|(p, keeper)| {
                (
                    p.restarts.priority(RestartDuty::Penalty),
                    Kicker::new(p, keeper),
                )
            })
            .collect();
        ranked.sort_by(|(ai, a), (bi, b)| {
            (Some(b.id) == priority)
                .cmp(&(Some(a.id) == priority))
                .then(ai.cmp(bi))
                .then_with(|| b.taking.total_cmp(&a.taking))
                .then_with(|| a.id.cmp(&b.id))
        });
        Self {
            team,
            order: ranked.into_iter().map(|(_, k)| k).collect(),
        }
    }

    fn keeper(&self) -> Option<Kicker> {
        self.order.iter().copied().max_by(|a, b| {
            a.keeper
                .cmp(&b.keeper)
                .then_with(|| a.keeping.total_cmp(&b.keeping))
        })
    }

    fn reduce_to(&mut self, n: usize) {
        let keeper = self.keeper().map(|p| p.id);
        while self.order.len() > n {
            let index = self
                .order
                .iter()
                .rposition(|p| Some(p.id) != keeper)
                .unwrap_or(0);
            self.order.remove(index);
        }
    }
}

pub(super) struct Shootout;

impl Shootout {
    pub(super) fn play(
        sides: [ShootoutSide; 2],
        rng: &MatchRng,
    ) -> (u8, u8, Vec<PenaltyShootoutKick>) {
        let toss = usize::from(rng.bernoulli(0.5));
        let take_first = rng.bernoulli(0.5);
        let first = if take_first { toss } else { 1 - toss };
        Self::contest(sides, first, |taker, keeper, round| {
            let pressure = if round > 5 {
                1.0
            } else {
                0.35 + f32::from(round) * 0.04
            };
            let probability =
                SetPieces::penalty_conversion_prob(taker.taking, keeper.keeping, pressure, true);
            if rng.bernoulli(probability) {
                KickOutcome::Goal
            } else if rng.bernoulli(0.5 + 0.3 * keeper.keeping) {
                KickOutcome::Saved
            } else if rng.bernoulli(0.25) {
                KickOutcome::Woodwork
            } else {
                KickOutcome::Wide
            }
        })
    }

    fn contest(
        mut sides: [ShootoutSide; 2],
        first: usize,
        mut attempt: impl FnMut(Kicker, Kicker, u8) -> KickOutcome,
    ) -> (u8, u8, Vec<PenaltyShootoutKick>) {
        let size = sides[0].order.len().min(sides[1].order.len());
        if size == 0 {
            return (0, 0, Vec::new());
        }
        for side in &mut sides {
            side.reduce_to(size);
        }
        let keepers = sides
            .each_ref()
            .map(|side| side.keeper().expect("nonempty pool"));
        let mut score = [0u8; 2];
        let mut kicks = Vec::with_capacity(10);
        let mut remaining = [5u8; 2];
        for round in 1..=u8::MAX {
            for i in [first, 1 - first] {
                let taker = sides[i].order[usize::from(round - 1) % size];
                let keeper = keepers[1 - i];
                let outcome = attempt(taker, keeper, round);
                let scored = outcome == KickOutcome::Goal;
                kicks.push(PenaltyShootoutKick {
                    team_id: sides[i].team,
                    taker_id: taker.id,
                    goalkeeper_id: Some(keeper.id),
                    round,
                    scored,
                    outcome: Some(outcome),
                    sudden_death: round > 5,
                });
                score[i] += u8::from(scored);
                remaining[i] = remaining[i].saturating_sub(1);
                if round <= 5
                    && (score[0] > score[1] + remaining[1] || score[1] > score[0] + remaining[0])
                {
                    return (score[0], score[1], kicks);
                }
            }
            if round >= 5 && score[0] != score[1] {
                break;
            }
        }
        (score[0], score[1], kicks)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    fn side(team: u32, size: u32) -> ShootoutSide {
        let order = (1..=size)
            .map(|id| Kicker {
                id: team * 100 + id,
                taking: 0.5,
                keeping: 0.5,
                keeper: id == size,
            })
            .collect();
        ShootoutSide { team, order }
    }

    #[test]
    fn contest_ends_as_soon_as_the_loser_cannot_draw_level() {
        for script in ["101010", "0101110", "111111111110"] {
            let mut kicks = script.bytes();
            let (_, _, record) = Shootout::contest([side(1, 11), side(2, 11)], 0, |_, _, _| {
                if kicks.next().expect("too many attempts") == b'1' {
                    KickOutcome::Goal
                } else {
                    KickOutcome::Saved
                }
            });
            assert_eq!(record.len(), script.len());
        }
    }

    #[test]
    fn visitors_first_keep_the_keeper_and_exhaust_each_equalised_pool() {
        let (home, away, record) =
            Shootout::contest([side(1, 11), side(2, 10)], 1, |taker, _, round| {
                if round == 11 && taker.id < 200 {
                    KickOutcome::Wide
                } else {
                    KickOutcome::Goal
                }
            });
        assert_eq!((home, away, record.len()), (10, 11, 22));
        assert_eq!(record[0].team_id, 2);
        for (i, keeper) in [210, 111].into_iter().enumerate() {
            let ids: BTreeSet<_> = record
                .iter()
                .skip(i)
                .step_by(2)
                .take(10)
                .map(|k| k.taker_id)
                .collect();
            assert_eq!(ids.len(), 10);
            assert!(ids.contains(&keeper));
            assert_eq!(record[i].taker_id, record[20 + i].taker_id);
        }
    }
}
