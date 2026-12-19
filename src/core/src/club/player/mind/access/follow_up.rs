//! An owner's first-team opportunities outlive the squad and season in
//! which the player was first used. A borrower accounts for its own games.
use super::CareerHistory;
use super::campaign::{Decision, NextAction};
use crate::{Player, PlayerPositionType};
use chrono::NaiveDate;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Selection {
    OutsidePool,
    Omitted,
    Bench,
    Substitute,
    Starter,
    Unavailable,
}

#[derive(Clone, Copy, Debug)]
pub struct FollowUp {
    pub first: NaiveDate,
    pub last: NaiveDate,
    pub outcome: Selection,
    pub shirt: Option<PlayerPositionType>,
    pub appearances: u16,
    pub starts: u16,
    pub minutes: u32,
    /// Eligible fixtures since the first appearance or last meaningful use.
    pub gap: u16,
    pub reviewed: Option<NaiveDate>,
    pub decision: Option<Decision>,
}

impl FollowUp {
    pub(crate) fn due(self, day: NaiveDate, available: bool, closing: bool) -> bool {
        if self.reviewed == Some(day) {
            return false;
        }
        let Some(decision) = self.decision else {
            return true;
        };
        match decision.action {
            NextAction::Played => self.gap >= 3 || (self.gap > 0 && closing),
            NextAction::Recover => available,
            NextAction::Trial(_) => true,
            _ => day >= decision.due || self.gap >= 3 || closing,
        }
    }

    pub(super) fn returned(&mut self, day: NaiveDate) {
        self.last = day;
        self.decision = None;
        self.gap = 0;
    }
}

impl Player {
    /// A short introduction can earn another look in the same role while
    /// the owner is deciding between cover and a move. A booked trial has
    /// its own fixture, and a borrower has its own plan.
    pub(crate) fn follow_up_shirt(&self, owner: u32, day: NaiveDate) -> Option<PlayerPositionType> {
        let history = &self.mind.career.history;
        let review = history.follow_up?;
        let shirt = review.shirt?;
        (history.owner == owner
            && review.starts == 0
            && review.minutes < 45
            && day > review.last
            && (1..=42).contains(&(day - review.first).num_days())
            && review.reviewed.is_some_and(|date| date <= day)
            && matches!(
                review.decision?.action,
                NextAction::ReviewChoice | NextAction::SeekLoan | NextAction::Cover(..)
            )
            && history.home.available
            && !history.home.trial.is_some_and(|t| t.holds(day))
            && !self.move_is_agreed()
            && !self.is_on_loan()
            && !self.positions.is_goalkeeper()
            && !shirt.is_goalkeeper()
            && self.can_trial_at(shirt))
        .then_some(shirt)
    }
}

impl CareerHistory {
    pub(crate) fn senior_selection(
        &mut self,
        owner: u32,
        day: NaiveDate,
        outcome: Selection,
        shirt: Option<PlayerPositionType>,
        minutes: u16,
    ) {
        let start = outcome == Selection::Starter;
        let played = start || outcome == Selection::Substitute;
        if self.owner != owner {
            if !played {
                return;
            }
            *self = Self {
                owner,
                since: Some(day),
                ..Default::default()
            };
        }
        if self.follow_up.is_none() && !played {
            return;
        }
        let review = self.follow_up.get_or_insert(FollowUp {
            first: day,
            last: day,
            outcome,
            shirt,
            appearances: 0,
            starts: 0,
            minutes: 0,
            gap: 0,
            reviewed: None,
            decision: None,
        });
        // The club can field a player for only one side on a match day.
        if review.appearances > 0 && day <= review.last {
            return;
        }
        review.last = day;
        review.outcome = outcome;
        if start || minutes >= 45 {
            review.gap = 0;
        } else if review.appearances > 0 && outcome != Selection::Unavailable {
            review.gap = review.gap.saturating_add(1);
        }
        if played {
            review.appearances = review.appearances.saturating_add(1);
            review.starts = review.starts.saturating_add(u16::from(start));
            review.minutes = review.minutes.saturating_add(u32::from(minutes));
            review.shirt = shirt.or(review.shirt);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::PlayerPositionType::MidfielderRight;
    use chrono::Duration;

    #[test]
    fn a_disrupted_role_is_due_on_recovery_or_before_the_deadline() {
        let day = NaiveDate::from_ymd_opt(2026, 10, 2).unwrap();
        let mut h = CareerHistory::default();
        h.senior_selection(2, day, Selection::Starter, None, 90);
        h.senior_selection(2, day + Duration::days(4), Selection::Starter, None, 90);
        let review = h.follow_up.as_mut().unwrap();
        review.decision = Some(Decision {
            action: NextAction::Played,
            due: day,
        });
        assert!(!review.due(day + Duration::days(7), true, false));
        review.gap = 1;
        assert!(review.due(day + Duration::days(7), true, true));
        review.gap = 3;
        assert!(review.due(day + Duration::days(7), true, false));
        review.decision.as_mut().unwrap().action = NextAction::Recover;
        assert!(!review.due(day + Duration::days(35), false, true));
        assert!(review.due(day + Duration::days(35), true, false));
    }

    #[test]
    fn one_entry_is_preserved_across_eligible_omissions_and_a_return() {
        let mut h = CareerHistory::default();
        let day = NaiveDate::from_ymd_opt(2026, 12, 27).unwrap();
        for (i, s, m) in [
            (0, Selection::Substitute, 0),
            (0, Selection::Substitute, 0),
            (1, Selection::Unavailable, 0),
            (4, Selection::Bench, 0),
            (8, Selection::Substitute, 5),
            (12, Selection::OutsidePool, 0),
        ] {
            h.senior_selection(2, day + Duration::days(i), s, Some(MidfielderRight), m);
        }
        let r = h.follow_up.as_mut().unwrap();
        assert_eq!((r.first, r.appearances, r.minutes, r.gap), (day, 2, 5, 3));
        r.returned(day + Duration::days(170));
        assert_eq!((r.first, r.gap, r.decision), (day, 0, None));
        h.senior_selection(3, day + Duration::days(171), Selection::Starter, None, 90);
        let fresh = h.follow_up.unwrap();
        assert_eq!((h.owner, fresh.appearances, fresh.minutes), (3, 1, 90));
    }
}
