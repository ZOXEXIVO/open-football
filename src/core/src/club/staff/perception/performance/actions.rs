use super::{MatchPerformance, PlayerFieldPositionGroup, TacticalDuty};

/// Opportunity-adjusted contribution in points on the staff scale.
#[derive(Default)]
pub(super) struct Actions {
    points: f32,
    weight: f32,
}

impl Actions {
    fn rate(&mut self, [won, attempts]: [u16; 2], average: f32, scale: f32, importance: f32) {
        if attempts == 0 {
            return;
        }
        let n = f32::from(attempts);
        let delta = (f32::from(won.min(attempts)) - average * n) / (n + 3.0);
        self.add(scale * delta, importance * n / (n + 3.0));
    }

    fn add(&mut self, points: f32, weight: f32) {
        self.points += points.clamp(-55.0, 60.0) * weight;
        self.weight += weight;
    }

    fn result(self) -> Option<(f32, f32)> {
        (self.weight > 0.0).then(|| (self.points / self.weight, self.weight.min(1.0)))
    }

    pub(super) fn evaluate(
        line: &MatchPerformance,
        duty: TacticalDuty,
        minutes: f32,
    ) -> Option<(f32, f32)> {
        let mut a = Self::default();
        let minutes = minutes.clamp(0.35, 1.0);
        let keeper = line.group == PlayerFieldPositionGroup::Goalkeeper;
        if keeper || duty == TacticalDuty::Defend {
            if keeper {
                a.rate(line.saves, 0.70, 205.0, 1.7);
            } else {
                a.rate(line.pressures, 0.35, 125.0, 1.0);
                let stops = f32::from(line.recoveries)
                    + f32::from(line.blocks)
                    + 0.5 * f32::from(line.box_defences);
                if stops > 0.0 {
                    a.add((stops / minutes - 4.0) * 7.0, 0.6);
                }
            }
            if let Some(duels) = line.aerial_duels {
                a.rate([duels.wins, duels.attempts], 0.5, 135.0, 0.8);
            }
            if line.errors > 0 {
                a.add(-40.0 * f32::from(line.errors), 0.85);
            }
        } else {
            let creation = f32::from(line.progression)
                + f32::from(line.chances_created) * 2.5
                + f32::from(line.assists) * 3.0
                + f32::from(line.central_box_passes);
            if duty == TacticalDuty::Support {
                a.rate(line.passes, 0.78, 195.0, 0.85);
                if creation > 0.0 || line.passes[1] >= 12 {
                    a.add((creation / minutes - 5.0) * 5.5, 0.8);
                }
            } else {
                let goals = line.goals.saturating_sub(line.penalties[0]);
                let attempts = line.shots[1].saturating_sub(line.penalties[1]);
                let on_target = line.shots[0].saturating_sub(line.penalties[0]);
                a.rate([on_target, attempts], 0.37, 140.0, 1.0);
                a.rate([goals, attempts], 0.12, 255.0, 1.2);
                if goals > 0 && attempts == 0 {
                    a.add(25.0, 0.35);
                }
                a.rate(line.crosses, 0.26, 155.0, 0.7);
                if creation > 0.0 {
                    a.add((creation / minutes - 3.0) * 5.0, 0.65);
                }
            }
        }
        a.result()
    }
}
