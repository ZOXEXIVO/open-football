//! The match clock and credited side determine the post-goal window.
//! While the scorers celebrate, both sides stop tracking the ball in
//! the net. Each conceding player times his own reaction and turn from
//! the recording. Own goals use the same credit as the scoreboard.

use crate::app::config::ViewerConfig;
/// How the two sides are feeling at the playhead.
///
/// A resource rather than a per-player component because it is one fact
/// about the match clock; who it applies to is decided per actor by
/// [`Aftermath::despair`] / [`Aftermath::elation`], which take the only
/// thing that varies — which side he is on.
#[derive(Default)]
pub struct Aftermath {
    /// Which side put the ball in: `Some(true)` when the goal counts for the
    /// home team. `None` outside any goal's window.
    scored_by_home: Option<bool>,
    /// Strength of the reaction, 0..1, fading out at the end of the window.
    weight: f32,
    /// How long ago the ball crossed the line, in ms of match clock. `None`
    /// outside the window, like [`Self::scored_by_home`].
    ///
    /// The playhead against the goal list is this type's question and is
    /// answered here once a frame; the shot a goal gets
    /// ([`GoalShot`](crate::broadcast::goal::GoalShot)) needs the same number
    /// to know whether the ball is still the picture, and a second scan of the
    /// same list would be a second opinion about when a goal was scored.
    since: Option<f64>,
}

impl Aftermath {
    /// Match the scoring side's huddle in `GoalCelebration::HUDDLE_MS`.
    const HOLD_MS: f64 = 12_000.0;
    /// …and how long it takes to let go of it afterwards.
    const FADE_MS: f64 = 3_000.0;
    /// Below this there is nothing to draw and every consumer can
    /// short-circuit. Not zero, because the per-actor ramps in
    /// [`Actors::animate`](crate::players::actors::Actors::animate) trail the
    /// resource by a few frames.
    pub const NOTHING: f32 = 1e-3;

    pub fn at(config: &ViewerConfig, now: f64) -> Self {
        let mut latest: Option<(f64, bool)> = None;
        for goal in &config.goals {
            // Strictly after the goal: on the frame the ball crosses the line
            // nobody has reacted yet.
            if goal.time > now {
                continue;
            }
            let home = config.goal_belongs_to_home(goal);
            if latest.is_none_or(|(best, _)| goal.time > best) {
                latest = Some((goal.time, home));
            }
        }

        latest.map_or_else(Self::default, |(time, home)| Self::goal(home, now - time))
    }

    pub fn goal(home: bool, since: f64) -> Self {
        if since < 0. {
            return Self::default();
        }
        let weight = if since <= Self::HOLD_MS {
            1.0
        } else {
            (1.0 - (since - Self::HOLD_MS) / Self::FADE_MS).clamp(0.0, 1.0)
        };
        Self {
            scored_by_home: (weight > 0.).then_some(home),
            weight: weight as f32,
            since: (weight > 0.).then_some(since),
        }
    }

    /// How long ago the goal being reacted to went in, in ms of match clock.
    pub fn since(&self) -> Option<f64> {
        self.since
    }

    /// How sick this side is, 0..1.
    pub fn despair(&self, is_home: bool) -> f32 {
        match self.scored_by_home {
            Some(scored_by_home) if scored_by_home != is_home => self.weight,
            _ => 0.0,
        }
    }

    /// …and how delighted.
    pub fn elation(&self, is_home: bool) -> f32 {
        match self.scored_by_home {
            Some(scored_by_home) if scored_by_home == is_home => self.weight,
            _ => 0.0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(scored_by_home: Option<bool>, weight: f32) -> Aftermath {
        Aftermath {
            scored_by_home,
            weight,
            since: scored_by_home.map(|_| 0.0),
        }
    }

    /// The whole point: the two sides do OPPOSITE things, and the side that
    /// scored is the side the goal belongs to — which for an own goal is not
    /// the scorer's side. `ViewerConfig::goal_belongs_to_home` owns that
    /// rule; this owns the half that turns it into two moods.
    #[test]
    fn the_side_that_conceded_is_the_one_that_did_not_score() {
        let home_scored = at(Some(true), 1.0);
        assert_eq!(home_scored.elation(true), 1.0);
        assert_eq!(home_scored.despair(true), 0.0);
        assert_eq!(home_scored.despair(false), 1.0);
        assert_eq!(home_scored.elation(false), 0.0);
    }

    /// And with no goal behind the playhead, nobody is doing anything —
    /// which has to be the answer for the ninety minutes of a match that
    /// are not the ten seconds after a goal.
    #[test]
    fn nothing_is_happening_for_most_of_a_match() {
        let quiet = at(None, 0.0);
        for side in [true, false] {
            assert_eq!(quiet.despair(side), 0.0);
            assert_eq!(quiet.elation(side), 0.0);
        }
    }
}
