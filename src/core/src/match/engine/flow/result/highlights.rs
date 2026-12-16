//! Goals and chances are timestamped during play. At full time the
//! selector compares attempts from both teams and keeps the same
//! moments on the match sheet and in the recording.

use crate::r#match::engine::ball::ball::GoalOrigin;
use crate::r#match::player::statistics::MatchStatisticType;
use crate::r#match::result::{GOAL_CLIP_POST_ROLL_MS, GOAL_CLIP_PRE_ROLL_MS};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GoalDetail {
    pub player_id: u32,
    pub stat_type: MatchStatisticType,
    pub is_auto_goal: bool,
    pub time: u64,
    #[serde(default)]
    pub origin: GoalOrigin,
}

/// A goal-scoring situation that did not end in a goal — the save, the post,
/// the one dragged wide from six yards.
///
/// The recorder provisionally keeps every strike meeting
/// [`HighlightSelector::MIN_XG`] until the shortlist is available.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChanceDetail {
    pub player_id: u32,
    /// The side that created it — the shooter's, always. There is no own-goal
    /// case here: a strike at your own net is not a chance anybody wants to
    /// watch twice.
    pub team_id: u32,
    /// Milliseconds into the match, taken the instant the ball was struck. The
    /// same clock a [`GoalDetail`] is stamped with, and the same one the
    /// recorder cuts its clips against — the two have to agree exactly or a
    /// marker points at footage that was never kept.
    pub time: u64,
    /// Recorded (Opta-scale) expected goals of the strike. Population mean is
    /// around 0.11, so anything past 0.25 is a genuinely big chance.
    pub xg: f32,
    /// Whether the strike was aimed between the posts and under the bar, as
    /// judged the moment it left the boot — NOT where it finished. A shot
    /// aimed on target and blocked by a defender still reads `true`.
    pub on_target: bool,
}

/// Keep the strongest distinct chances from each side. The same shortlist
/// drives the markers and the recorder's provisional clips.
pub struct HighlightSelector;

impl HighlightSelector {
    /// Five protected places per side and one shared place for the best
    /// remaining chance. A busy match can therefore carry eleven near misses.
    const RESERVED: usize = 5;
    pub const PER_TEAM: usize = Self::RESERVED + 1;
    pub const PER_MATCH: usize = 2 * Self::RESERVED + 1;

    /// Also used at the strike to avoid recording speculative footage for
    /// attempts that can never qualify. This is the engine's reported xG.
    pub const MIN_XG: f32 = 0.075;

    /// A shot aimed on target wins a close comparison. It can still be
    /// blocked, so the preference is small and never changes reported xG.
    const ON_TARGET_BONUS: f32 = 0.015;

    /// The chance pin is 15 px wide. Two percent of the rail leaves room
    /// for it and separates independent attacks 108 s apart in a 90 min game.
    const SPACING_DIVISOR: u64 = 50;

    fn priority(chance: &ChanceDetail) -> f32 {
        chance.xg
            + if chance.on_target {
                Self::ON_TARGET_BONUS
            } else {
                0.0
            }
    }

    /// Keep goals and their build-up intact. Short games still need a gap of
    /// at least one clip so a rebound cannot earn a second marker.
    pub fn select(
        chances: &mut Vec<ChanceDetail>,
        goals: &[GoalDetail],
        total_match_time: u64,
    ) -> Vec<u64> {
        let spacing = (total_match_time / Self::SPACING_DIVISOR)
            .max(GOAL_CLIP_PRE_ROLL_MS + GOAL_CLIP_POST_ROLL_MS);
        let mut taken: Vec<u64> = goals
            .iter()
            .filter(|goal| goal.stat_type == MatchStatisticType::Goal)
            .map(|goal| goal.time)
            .collect();

        chances.retain(|c| c.time <= total_match_time && c.xg.is_finite() && c.xg >= Self::MIN_XG);
        chances.sort_by(|a, b| {
            Self::priority(b)
                .total_cmp(&Self::priority(a))
                .then(a.time.cmp(&b.time))
                .then(a.player_id.cmp(&b.player_id))
        });

        let mut kept = Vec::<ChanceDetail>::with_capacity(chances.len().min(Self::PER_MATCH));
        // Award the shared place last. An extra shot from a dominant side
        // must never push a nearby chance out of the other side's five.
        for limit in [Self::RESERVED, Self::PER_TEAM] {
            for chance in chances.iter() {
                if kept.len() == Self::PER_MATCH {
                    break;
                }
                let count = kept.iter().filter(|c| c.team_id == chance.team_id).count();
                if count >= limit || taken.iter().any(|t| t.abs_diff(chance.time) < spacing) {
                    continue;
                }
                taken.push(chance.time);
                kept.push(chance.clone());
                if limit == Self::PER_TEAM {
                    break;
                }
            }
        }

        kept.sort_by_key(|chance| chance.time);
        *chances = kept;
        chances.iter().map(|chance| chance.time).collect()
    }
}

/// What reaches the match sheet after ranking and spacing.
#[cfg(test)]
mod highlight_selector_tests {
    use super::*;

    const HOME: u32 = 1;
    const AWAY: u32 = 2;
    /// Ninety minutes gives 108 seconds between markers.
    const FULL_TIME: u64 = 90 * 60_000;

    fn chance(team_id: u32, minute: u64, xg: f32) -> ChanceDetail {
        ChanceDetail {
            player_id: team_id * 100 + minute as u32,
            team_id,
            time: minute * 60_000,
            xg,
            on_target: true,
        }
    }

    fn goal(minute: u64) -> GoalDetail {
        GoalDetail {
            player_id: 999,
            stat_type: MatchStatisticType::Goal,
            is_auto_goal: false,
            time: minute * 60_000,
            origin: GoalOrigin::OpenPlay,
        }
    }

    fn minutes(chances: &[ChanceDetail]) -> Vec<u64> {
        chances.iter().map(|c| c.time / 60_000).collect()
    }

    #[test]
    fn the_best_chances_are_the_ones_kept() {
        // Seven independent chances for one side, including the shared slot.
        let mut chances = vec![
            chance(HOME, 10, 0.10),
            chance(HOME, 25, 0.40),
            chance(HOME, 40, 0.15),
            chance(HOME, 55, 0.30),
            chance(HOME, 70, 0.22),
            chance(HOME, 80, 0.16),
            chance(HOME, 85, 0.12),
        ];
        let kept = HighlightSelector::select(&mut chances, &[], FULL_TIME);

        assert_eq!(
            minutes(&chances),
            vec![25, 40, 55, 70, 80, 85],
            "the shortlist missed one of the six best chances"
        );
        // …and chronological, because that is the order the timeline draws
        // them in and the order the recorder walks its clips.
        assert_eq!(
            kept,
            vec![
                25 * 60_000,
                40 * 60_000,
                55 * 60_000,
                70 * 60_000,
                80 * 60_000,
                85 * 60_000
            ]
        );
    }

    #[test]
    fn one_extra_place_goes_to_the_better_sixth_chance() {
        let mut chances: Vec<_> = (0..5)
            .flat_map(|i| {
                [
                    chance(HOME, 5 + i * 10, 0.30),
                    chance(AWAY, 10 + i * 10, 0.25),
                ]
            })
            .collect();
        chances.extend([chance(HOME, 60, 0.11), chance(AWAY, 70, 0.16)]);
        let kept = HighlightSelector::select(&mut chances, &[], FULL_TIME);
        assert_eq!(kept.len(), 11);
        assert_eq!(kept.last(), Some(&(70 * 60_000)));
        assert!(!kept.contains(&(60 * 60_000)));
    }

    #[test]
    fn an_extra_chance_cannot_displace_the_other_sides_only_chance() {
        let mut chances: Vec<_> = (1..=6).map(|i| chance(HOME, i * 10, 0.30)).collect();
        chances.extend([chance(AWAY, 61, 0.12), chance(HOME, 75, 0.10)]);
        HighlightSelector::select(&mut chances, &[], FULL_TIME);
        assert_eq!(minutes(&chances), [10, 20, 30, 40, 50, 61, 75]);
    }

    #[test]
    fn aim_only_breaks_close_calls_and_never_qualifies_a_weak_shot() {
        let mut chances = vec![
            ChanceDetail {
                on_target: false,
                ..chance(HOME, 10, 0.15)
            },
            chance(HOME, 11, 0.14),
            ChanceDetail {
                on_target: false,
                ..chance(AWAY, 30, 0.30)
            },
            chance(AWAY, 31, 0.15),
            chance(HOME, 60, 0.074),
            chance(AWAY, 92, 0.50),
        ];
        HighlightSelector::select(&mut chances, &[], FULL_TIME);
        assert_eq!(minutes(&chances), [11, 30]);
        assert_eq!(chances[0].xg, 0.14);
    }

    #[test]
    fn separate_attacks_survive_while_a_goals_build_up_stays_with_it() {
        let mut chances = vec![
            ChanceDetail {
                time: 600_000 - 108_000,
                ..chance(HOME, 0, 0.17)
            },
            ChanceDetail {
                time: 600_000 + 107_999,
                ..chance(AWAY, 0, 0.20)
            },
            ChanceDetail {
                time: 600_000 + 108_000,
                ..chance(AWAY, 0, 0.18)
            },
        ];
        let kept = HighlightSelector::select(&mut chances, &[goal(10)], FULL_TIME);
        assert_eq!(kept, [492_000, 708_000]);
    }

    #[test]
    fn each_side_gets_its_own_quota() {
        // Everything the home side had is better than anything the away side
        // did — and the away side still gets its best moments. A team that
        // spent the match defending has near misses too, and a reel that only
        // shows the better team's is a highlight package of half a match.
        let mut chances = vec![
            chance(HOME, 5, 0.50),
            chance(HOME, 12, 0.48),
            chance(HOME, 19, 0.46),
            chance(HOME, 26, 0.44),
            chance(HOME, 33, 0.42),
            chance(HOME, 40, 0.40),
            chance(AWAY, 60, 0.12),
            chance(AWAY, 75, 0.11),
        ];
        HighlightSelector::select(&mut chances, &[], FULL_TIME);

        let home_kept = chances.iter().filter(|c| c.team_id == HOME).count();
        let away_kept = chances.iter().filter(|c| c.team_id == AWAY).count();
        assert_eq!(home_kept, HighlightSelector::PER_TEAM);
        assert_eq!(away_kept, 2, "the away side's own chances were crowded out");
    }

    #[test]
    fn one_passage_of_play_is_marked_once() {
        // A shot, the rebound, and the follow-up: three chances inside twenty
        // seconds. They are one moment, they would share one clip, and three
        // markers on top of each other is three seeks to the same footage.
        let mut chances = vec![
            ChanceDetail {
                time: 30 * 60_000,
                ..chance(HOME, 30, 0.30)
            },
            ChanceDetail {
                time: 30 * 60_000 + 8_000,
                ..chance(HOME, 30, 0.45)
            },
            ChanceDetail {
                time: 30 * 60_000 + 19_000,
                ..chance(HOME, 30, 0.28)
            },
        ];
        HighlightSelector::select(&mut chances, &[], FULL_TIME);

        assert_eq!(chances.len(), 1, "the same scramble was marked three times");
        assert_eq!(
            chances[0].time,
            30 * 60_000 + 8_000,
            "the moment kept was not the best of the three"
        );
    }

    #[test]
    fn the_shot_a_goal_came_from_is_not_a_separate_moment() {
        // The save at 69:58 and the goal off the rebound two seconds later are
        // one passage of play, and the goal is the part of it worth a marker.
        // The chance an hour earlier is untouched by the goal and survives.
        let mut chances = vec![
            chance(HOME, 10, 0.20),
            ChanceDetail {
                time: 70 * 60_000 - 2_000,
                ..chance(HOME, 70, 0.55)
            },
        ];
        HighlightSelector::select(&mut chances, &[goal(70)], FULL_TIME);

        assert_eq!(
            minutes(&chances),
            vec![10],
            "the build-up to a goal was marked as a chance of its own"
        );
    }

    #[test]
    fn a_hopeful_effort_is_not_a_chance() {
        // Under the bar it is not a goal-scoring situation, it is a shot. A
        // match of nothing but these gets no markers rather than three bad
        // ones — the reel says "nobody threatened", which is the truth.
        let mut chances = vec![
            chance(HOME, 10, HighlightSelector::MIN_XG - 0.01),
            chance(HOME, 30, 0.02),
            chance(AWAY, 50, 0.01),
        ];
        let kept = HighlightSelector::select(&mut chances, &[], FULL_TIME);

        assert!(chances.is_empty());
        assert!(kept.is_empty());
    }

    #[test]
    fn spacing_scales_with_the_match_rather_than_the_clock() {
        // A debug build plays five-minute halves. A fixed two-minute gap would
        // allow one marker per half there and the reel would be empty; the rule
        // is a fraction of the match, so a ten-minute match spaces its markers
        // twelve seconds apart and keeps all three.
        const SHORT: u64 = 10 * 60_000;
        let mut chances = vec![
            ChanceDetail {
                time: 60_000,
                ..chance(HOME, 1, 0.30)
            },
            ChanceDetail {
                time: 120_000,
                ..chance(HOME, 2, 0.35)
            },
            ChanceDetail {
                time: 180_000,
                ..chance(HOME, 3, 0.25)
            },
        ];
        HighlightSelector::select(&mut chances, &[], SHORT);

        assert_eq!(chances.len(), 3, "a short match lost its whole reel");
    }

    #[test]
    fn markers_never_land_closer_than_a_clip_apart() {
        // The floor under the spacing rule. However short the match, two clips
        // that overlap are one segment, and two markers over one segment are a
        // lie about how many moments it holds.
        const VERY_SHORT: u64 = 60_000;
        let mut chances = vec![
            ChanceDetail {
                time: 20_000,
                ..chance(HOME, 0, 0.30)
            },
            ChanceDetail {
                time: 25_000,
                ..chance(HOME, 0, 0.35)
            },
        ];
        HighlightSelector::select(&mut chances, &[], VERY_SHORT);

        assert_eq!(chances.len(), 1);
        assert_eq!(chances[0].time, 25_000);
    }
}
