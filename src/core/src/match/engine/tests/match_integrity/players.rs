use super::Monitor;
use crate::r#match::defenders::states::DefenderState;
use crate::r#match::engine::ball::ball::frame::GoalFrame;
use crate::r#match::engine::ball::ball::{AerialReach, GRAVITY_PER_TICK, RunOff};
use crate::r#match::forwarders::states::ForwardState;
use crate::r#match::midfielders::states::MidfielderState;
use crate::r#match::player::state::PlayerState;
use crate::r#match::{MatchField, MatchPlayer};
use nalgebra::Vector3;

#[derive(Clone, Copy)]
pub(super) struct Pose {
    id: u32,
    position: Vector3<f32>,
    height: f32,
    rise: f32,
    hop: bool,
    heading: bool,
}

impl Pose {
    pub(super) fn of(p: &MatchPlayer) -> Self {
        Self {
            id: p.id,
            position: p.position,
            height: p.height,
            rise: p.vertical_speed,
            hop: p.hop_apex > 0.0,
            heading: Self::heading(p),
        }
    }

    fn heading(p: &MatchPlayer) -> bool {
        matches!(
            p.state,
            PlayerState::Defender(DefenderState::Heading)
                | PlayerState::Midfielder(MidfielderState::Heading)
                | PlayerState::Forward(ForwardState::Heading)
        )
    }
}

impl Monitor {
    pub(super) fn check_players(&mut self, field: &MatchField, live: bool) {
        let (left, right, top, bottom) = RunOff::player_bounds(840., 545.);
        for (i, p) in field
            .players
            .iter()
            .enumerate()
            .filter(|(_, p)| !p.off_pitch)
        {
            self.player_ticks += 1;
            let speed = p.velocity.xy().norm() * 12.5;
            self.fastest_run = self.fastest_run.max(speed);
            self.max_lift = self.max_lift.max(p.height);
            if !(left..=right).contains(&p.position.x)
                || !(top..=bottom).contains(&p.position.y)
                || !p.position.z.is_finite()
                || !(0.0..=2.0).contains(&p.height)
                || !(-0.08..=0.08).contains(&p.vertical_speed)
                || !(0.0..=16.0).contains(&speed)
                || !p.velocity.z.is_finite()
            {
                self.fail("player bounds", || {
                    format!(
                        "{} {:?} pos={:?} height={} rise={} speed={speed}",
                        p.id, p.state, p.position, p.height, p.vertical_speed
                    )
                });
            }
            if !(0..=10000).contains(&p.player_attributes.condition)
                || !(0.0..=1.0).contains(&p.buy_in)
                || !(0.90..=1.0).contains(&p.settledness)
                || !p.start_position.iter().all(|v| v.is_finite())
                || p.set_piece_station
                    .is_some_and(|s| !s.iter().all(|v| v.is_finite()))
                || ![
                    p.starting_recovery_debt,
                    p.fatigue_accumulator,
                    p.crowd_arousal,
                    p.matchday_form,
                    p.hop_apex,
                    p.strike_speed,
                    p.statistics.xg_chain,
                    p.statistics.xg_buildup,
                    p.statistics.xg_faced,
                    p.statistics.xg_prevented,
                ]
                .iter()
                .all(|v| v.is_finite())
            {
                self.fail("condition", || {
                    format!("{} energy={}", p.id, p.player_attributes.condition)
                });
            }
            if live
                && let Some(&pose) = self.poses.get(i)
                && p.id == pose.id
            {
                self.check_step(p, pose, field);
            }
        }
    }

    fn check_step(&mut self, p: &MatchPlayer, pose: Pose, field: &MatchField) {
        if pose.height == 0. && p.height > 0. {
            self.jumps += 1;
        }
        if self.restarting
            || self.flight.stopped
            || field.ball.awaiting_restart.is_some()
            || field.ball.in_net.is_some()
        {
            return;
        }
        let step = (p.position - pose.position).xy().norm();
        if step > 2.0 {
            self.fail("player relocation", || {
                format!(
                    "{} {:?} {:?} -> {:?}",
                    p.id, p.state, pose.position, p.position
                )
            });
        }
        // Check the decision to jump independently of the contact test.
        // A missing leap can also cause a complete miss with no deflection.
        if !pose.heading
            && Pose::heading(p)
            && self.flight.at.z > AerialReach::HEAD + GoalFrame::BALL_RADIUS
        {
            self.header_entries += 1;
            if pose.height == 0. && p.height == 0. && p.vertical_speed <= 0. {
                self.fail("missing jump", || {
                    format!("{} {:?} ball={:?}", p.id, p.state, field.ball.position)
                });
            }
        }
        if p.keeper_motion.is_some() || pose.hop {
            return;
        }
        if pose.height > 0. || pose.rise > 0. {
            let expected = (pose.height + pose.rise - GRAVITY_PER_TICK).max(0.);
            if (p.height - expected).abs() > 1e-5 {
                self.fail("jump arc", || {
                    format!(
                        "{} {:?} before={} rise={} actual={}",
                        p.id, p.state, pose.height, pose.rise, p.height
                    )
                });
            }
        }
    }
}
