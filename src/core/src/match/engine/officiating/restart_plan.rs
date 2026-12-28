//! One entry on the team's restart sheet, carried by the named player.
use super::set_pieces::{FreeKickBand, SetPieces};
use crate::r#match::{MatchPlayer, PlayerSide};
use crate::{Player, TrainingType};
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct RestartPlan {
    pub left: u8,
    pub right: u8,
    pub confidence: f32,
    pub attack: u8,
    pub defence: u8,
    ranks: [u8; 7],
}

#[derive(Clone, Copy)]
pub enum RestartDuty {
    Penalty,
    LeftCorner,
    RightCorner,
    Close,
    Mid,
    Long,
    Far,
}

impl From<FreeKickBand> for RestartDuty {
    fn from(band: FreeKickBand) -> Self {
        match band {
            FreeKickBand::Close => Self::Close,
            FreeKickBand::Mid => Self::Mid,
            FreeKickBand::Long => Self::Long,
            FreeKickBand::Far => Self::Far,
        }
    }
}

impl RestartPlan {
    pub fn prepare(player: &Player, date: NaiveDate, confidence: f32) -> Self {
        let mut plan = Self {
            left: player.foots.left,
            right: player.foots.right,
            confidence: confidence.clamp(-1.0, 1.0),
            ..Self::default()
        };
        for report in player
            .training_history
            .session_reports()
            .rev()
            .take(24)
            .filter(|s| (0..=28).contains(&(date - s.date).num_days()))
        {
            match report.session {
                TrainingType::SetPieces => plan.attack += 1,
                TrainingType::SetPiecesDefensive => plan.defence += 1,
                _ => {}
            }
        }
        plan
    }

    pub fn rank(starters: &mut [MatchPlayer], bench: &mut [MatchPlayer]) {
        use RestartDuty::*;
        for duty in [Penalty, LeftCorner, RightCorner, Close, Mid, Long, Far] {
            let mut list: Vec<_> = starters.iter_mut().chain(bench.iter_mut()).collect();
            list.sort_by(|a, b| {
                Self::score(b, duty)
                    .total_cmp(&Self::score(a, duty))
                    .then(a.id.cmp(&b.id))
            });
            for (index, player) in list.into_iter().enumerate() {
                player.restarts.ranks[duty as usize] = 1 + index as u8;
            }
        }
    }

    pub fn short_weight(self) -> f32 {
        1.0 + f32::from(self.attack.min(4)) * 0.15
    }

    pub fn priority(self, duty: RestartDuty) -> u8 {
        self.ranks[duty as usize].wrapping_sub(1)
    }

    pub fn choose(
        players: &[MatchPlayer],
        side: PlayerSide,
        duty: RestartDuty,
    ) -> Option<&MatchPlayer> {
        players
            .iter()
            .filter(|p| {
                p.side == Some(side)
                    && !p.off_pitch
                    && (!p.tactical_position.current_position.is_goalkeeper()
                        || matches!(duty, RestartDuty::Penalty))
            })
            .min_by(|a, b| {
                a.restarts
                    .priority(duty)
                    .cmp(&b.restarts.priority(duty))
                    .then_with(|| Self::score(b, duty).total_cmp(&Self::score(a, duty)))
                    .then(a.id.cmp(&b.id))
            })
    }

    fn score(p: &MatchPlayer, duty: RestartDuty) -> f32 {
        use RestartDuty::*;
        let t = &p.skills.technical;
        let m = &p.skills.mental;
        let plan = p.restarts;
        let score = match duty {
            Penalty => SetPieces::score_penalty_taker(
                t.penalty_taking,
                t.finishing,
                m.composure,
                p.attributes.pressure,
                t.technique,
                plan.confidence,
            ),
            LeftCorner | RightCorner => {
                let foot = if matches!(duty, LeftCorner) {
                    plan.right
                } else {
                    plan.left
                };
                SetPieces::score_corner_taker(t.corners, t.crossing, t.technique, m.vision)
                    + f32::from(foot) * 0.001
            }
            _ => {
                let delivery = match duty {
                    Close => (t.finishing + t.technique) * 0.5,
                    Mid => t.free_kicks,
                    Long => t.long_shots,
                    _ => (t.crossing + m.vision) * 0.5,
                };
                SetPieces::score_free_kick_taker(
                    t.free_kicks,
                    t.technique,
                    t.long_shots,
                    t.crossing,
                    m.vision,
                    m.composure,
                    p.attributes.pressure,
                ) * 0.70
                    + delivery * 0.015
            }
        };
        score + 0.03 * plan.confidence + 0.01 * f32::from(plan.attack.min(3))
    }
}
