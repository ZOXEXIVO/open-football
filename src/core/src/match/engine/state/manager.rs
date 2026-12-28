use crate::r#match::engine::flow::field::ResetReason;
use crate::r#match::engine::goal::GoalSequence;
use crate::r#match::engine::substitutions::Substitutions;
use crate::r#match::{
    MatchContext, MatchField, MatchState, MatchTie, PlayerSide, Score, TeamsTactics,
};

pub struct StateManager {
    current_state: MatchState,
}

impl Default for StateManager {
    fn default() -> Self {
        Self::new()
    }
}

impl StateManager {
    pub fn new() -> Self {
        StateManager {
            current_state: MatchState::Initial,
        }
    }

    pub fn current(&self) -> MatchState {
        self.current_state
    }

    pub fn next(&mut self, score: &Score, is_knockout: bool) -> Option<MatchState> {
        self.next_period(
            score,
            is_knockout.then_some(MatchTie::Single { extra_time: true }),
        )
    }

    pub fn next_period(&mut self, score: &Score, tie: Option<MatchTie>) -> Option<MatchState> {
        let next_state = Self::get_next_state(self.current_state, score, tie);

        match next_state {
            MatchState::End => None,
            _ => {
                self.current_state = next_state;
                Some(self.current_state)
            }
        }
    }

    fn get_next_state(
        current_state: MatchState,
        score: &Score,
        tie: Option<MatchTie>,
    ) -> MatchState {
        match current_state {
            MatchState::Initial => MatchState::FirstHalf,
            MatchState::FirstHalf => MatchState::HalfTime,
            MatchState::HalfTime => MatchState::SecondHalf,
            MatchState::SecondHalf => match tie {
                Some(tie) if tie.deciding() && tie.level(score) => {
                    if tie.extra_time() {
                        MatchState::ExtraTimeFirst
                    } else {
                        MatchState::PenaltyShootout
                    }
                }
                _ => MatchState::End,
            },
            MatchState::ExtraTimeFirst => MatchState::ExtraTimeInterval,
            MatchState::ExtraTimeInterval => MatchState::ExtraTimeSecond,
            MatchState::ExtraTimeSecond => {
                // Still level after 120 min → penalty shootout.
                if tie.is_some_and(|tie| tie.level(score)) {
                    MatchState::PenaltyShootout
                } else {
                    MatchState::End
                }
            }
            MatchState::PenaltyShootout => MatchState::End,
            MatchState::End => MatchState::End,
        }
    }

    pub fn handle_state_finish(context: &mut MatchContext, field: &mut MatchField) {
        if context.state.match_state.need_swap_squads() {
            field.swap_squads();
            context.players.change_ends();
            context.tactics = TeamsTactics::from_field(field);
            // Side swap rebinds positional roles per side, so the
            // cached per-team composites must be recomputed before
            // the next tactical refresh.
            context.invalidate_skill_aggregates();
        }

        match context.state.match_state {
            MatchState::FirstHalf | MatchState::ExtraTimeFirst => {
                if context.state.match_state == MatchState::FirstHalf {
                    Self::play_rest_time(field);
                }

                // ⚠ Overwritten ten milliseconds later by the interval arm
                // below, after `swap_squads`, and never sampled in between —
                // see [`ResetReason::PeriodDead`].
                field.reset_players_positions(ResetReason::PeriodDead);
                field.ball.reset();
            }
            MatchState::HalfTime | MatchState::ExtraTimeInterval => {
                context.reset_period_time();
                field.reset_players_positions(ResetReason::Period);
                field.ball.reset();
                Self::kick_off_period(context, field);
            }
            MatchState::SecondHalf => {
                // Second half finished. If the tie rolls to extra time the
                // engine loop will call this state next; rest the squad a bit.
                if context
                    .environment
                    .tie_policy(context.is_knockout)
                    .is_some_and(|tie| tie.extra_time() && tie.level(&context.score))
                {
                    Self::play_rest_time(field);
                    context.reset_period_time();
                    context.grant_extra_time_allowance();
                    context.coach_home.begin_extra_time();
                    context.coach_away.begin_extra_time();
                    Substitutions::interval(field, context);
                    field.ball.reset();
                    Self::opening_toss(context, field);
                }
            }
            MatchState::ExtraTimeSecond => {
                // ET complete — positions reset only matters if shootout follows,
                // but the shootout resolver rebuilds everything it needs.
                context.reset_period_time();
            }
            MatchState::Initial | MatchState::PenaltyShootout | MatchState::End => {}
        }
    }

    /// A new toss before each pair of periods. The winning captain chooses
    /// either the ball or an end. The other captain gets the remaining choice.
    pub(crate) fn opening_toss(context: &mut MatchContext, field: &mut MatchField) {
        let home_wins = context.rng.bernoulli(0.5);
        let ball = context.rng.bernoulli(0.5);
        let choose_left = context.rng.bernoulli(0.5);
        let home_kicks = home_wins == ball;
        let home_left = home_kicks != choose_left;
        if (field.side_of(field.home_team_id) == PlayerSide::Left) != home_left {
            field.swap_squads();
            context.players.change_ends();
            context.tactics = TeamsTactics::from_field(field);
            context.sync_roles(field);
        }
        field.reset_players_positions(ResetReason::Period);
        context.period_kickoff_team = Some(if home_kicks {
            field.away_team_id
        } else {
            field.home_team_id
        });
        Self::kick_off_period(context, field);
    }

    /// The other team takes the kick after a change of ends.
    pub fn kick_off_period(context: &mut MatchContext, field: &mut MatchField) {
        let team = match context.period_kickoff_team {
            Some(last) if last == field.home_team_id => field.away_team_id,
            _ => field.home_team_id,
        };
        context.period_kickoff_team = Some(team);
        let side = field.side_of(team);
        GoalSequence::assign_kickoff(field, side, None);
    }

    fn play_rest_time(field: &mut MatchField) {
        field.players.iter_mut().for_each(|p| {
            p.player_attributes.rest(1000);
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::r#match::MatchState;

    fn tied_score() -> Score {
        Score::new(1, 2)
    }

    fn decided_score() -> Score {
        use crate::r#match::engine::result::TeamScore;
        Score {
            home_team: TeamScore::new_with_score(1, 1),
            away_team: TeamScore::new_with_score(2, 0),
            details: Vec::new(),
            home_shootout: 0,
            away_shootout: 0,
        }
    }

    #[test]
    fn periods_observe_aggregate_and_the_decision_policy() {
        let score = Score::new(22, 7);
        let after_normal =
            |tie| StateManager::get_next_state(MatchState::SecondHalf, &score, Some(tie));
        let leg = |extra_time, goals| MatchTie::ReturnLeg {
            first_home: 7,
            first_away: 22,
            goals,
            extra_time,
        };
        assert_eq!(after_normal(MatchTie::FirstLeg), MatchState::End);
        score.increment_home_goals();
        assert_eq!(after_normal(leg(true, (1, 0))), MatchState::ExtraTimeFirst);
        assert_eq!(
            after_normal(leg(false, (1, 0))),
            MatchState::PenaltyShootout
        );
        assert_eq!(after_normal(leg(true, (3, 0))), MatchState::End);
        score.increment_away_goals();
        assert_eq!(after_normal(leg(true, (2, 0))), MatchState::End);
        assert_eq!(
            StateManager::get_next_state(
                MatchState::ExtraTimeSecond,
                &score,
                Some(leg(true, (1, 0)))
            ),
            MatchState::End
        );
    }

    #[test]
    fn test_state_manager_new() {
        let state_manager = StateManager::new();
        assert_eq!(state_manager.current(), MatchState::Initial);
    }

    #[test]
    fn league_match_ends_after_second_half_even_when_tied() {
        let mut state_manager = StateManager::new();
        let score = tied_score();
        assert_eq!(
            state_manager.next(&score, false),
            Some(MatchState::FirstHalf)
        );
        assert_eq!(
            state_manager.next(&score, false),
            Some(MatchState::HalfTime)
        );
        assert_eq!(
            state_manager.next(&score, false),
            Some(MatchState::SecondHalf)
        );
        assert_eq!(state_manager.next(&score, false), None);
    }

    #[test]
    fn knockout_tie_triggers_extra_time_then_shootout() {
        let mut state_manager = StateManager::new();
        let score = tied_score();
        assert_eq!(
            state_manager.next(&score, true),
            Some(MatchState::FirstHalf)
        );
        assert_eq!(state_manager.next(&score, true), Some(MatchState::HalfTime));
        assert_eq!(
            state_manager.next(&score, true),
            Some(MatchState::SecondHalf)
        );
        assert_eq!(
            state_manager.next(&score, true),
            Some(MatchState::ExtraTimeFirst)
        );
        assert_eq!(
            state_manager.next(&score, true),
            Some(MatchState::ExtraTimeInterval)
        );
        assert_eq!(
            state_manager.next(&score, true),
            Some(MatchState::ExtraTimeSecond)
        );
        assert_eq!(
            state_manager.next(&score, true),
            Some(MatchState::PenaltyShootout)
        );
        assert_eq!(state_manager.next(&score, true), None);
    }

    #[test]
    fn knockout_decided_in_regulation_ends_early() {
        let mut state_manager = StateManager::new();
        let score = decided_score();
        assert_eq!(
            state_manager.next(&score, true),
            Some(MatchState::FirstHalf)
        );
        assert_eq!(state_manager.next(&score, true), Some(MatchState::HalfTime));
        assert_eq!(
            state_manager.next(&score, true),
            Some(MatchState::SecondHalf)
        );
        assert_eq!(state_manager.next(&score, true), None);
    }
}
