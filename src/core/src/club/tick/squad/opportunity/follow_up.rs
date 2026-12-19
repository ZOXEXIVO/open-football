//! A debut is a reason to compare the next duty, even after a squad change.
use crate::club::player::mind::access::campaign::{Decision, NextAction};
use crate::club::player::statistics::AppearanceEvidence;
use crate::club::tick::squad::SeniorKeeperRoles;
#[cfg(feature = "career-census")]
use crate::transfers::loan::observation::LoanLook;
use crate::{Club, Person, Player, Team};
use chrono::{Duration, NaiveDate};
use rustc_hash::FxHashSet;

impl Club {
    pub(super) fn review_follow_ups(&mut self, day: NaiveDate) {
        let closing = self
            .placement_deadline(day)
            .is_some_and(|d| d <= day + Duration::days(7));
        let mut due = Vec::new();
        let mut booked = FxHashSet::default();
        for (i, team) in self.teams.iter().enumerate() {
            for p in team.players.iter() {
                let h = &p.mind.career.history;
                if p.is_on_loan() || h.owner != self.id {
                    continue;
                }
                if let Some(t) = h.home.trial {
                    booked.extend(t.fixture);
                    booked.extend(t.last_fixture);
                }
                let performance = p.unreviewed_goals(day).and_then(|r| r.context.date);
                let awaiting = p.awaiting_debut(team, day);
                if performance.is_some()
                    || awaiting
                    || h.follow_up
                        .is_some_and(|r| r.due(day, h.home.available, closing))
                {
                    due.push((i, p.id, performance, awaiting));
                }
            }
        }
        if due.is_empty() {
            return;
        }
        let roles = self.senior_keeper_roles(day);
        let mut reserved = self
            .transfer_plan
            .loan_out_candidates
            .iter()
            .filter(|c| c.placement.is_some())
            .map(|c| c.player_id)
            .collect();
        for (i, id, performance, awaiting) in due {
            let team = &self.teams.teams[i];
            let p = team.players.find(id).unwrap();
            let h = &p.mind.career.history;
            let gap = h.follow_up.map_or(0, |r| r.gap);
            let mut action = self.follow_up_action(team, p, &roles, &reserved, day);
            if matches!(
                action,
                NextAction::ReviewChoice | NextAction::SeekLoan | NextAction::Cover(..)
            ) && (performance.is_some()
                || awaiting
                || h.follow_up.is_some_and(|r| r.starts == 0)
                || gap >= 3)
                && let Some(t) = self.trial_opportunity(team, p, day, &booked)
            {
                action = NextAction::Trial(t.position);
                booked.extend(t.fixture);
                booked.extend(t.last_fixture);
                self.teams.teams[i]
                    .players
                    .find_mut(id)
                    .unwrap()
                    .update_trial(day, Some(t));
            } else if action == NextAction::SeekLoan {
                if (awaiting
                    || h.follow_up.is_some() && (gap >= 3 || closing || h.home.fixtures == Some(0)))
                    && self.stage_reviewed_loan(i, id, day)
                {
                    reserved.insert(id);
                } else {
                    action = NextAction::ReviewChoice;
                }
            }
            if matches!(action, NextAction::Trial(_)) {
                self.transfer_plan.hold_placement(id);
            }
            let p = self.teams.teams[i].players.find_mut(id).unwrap();
            p.record_follow_up(day, action, performance);
        }
    }

    fn follow_up_action(
        &self,
        team: &Team,
        p: &Player,
        roles: &SeniorKeeperRoles,
        reserved: &FxHashSet<u32>,
        day: NaiveDate,
    ) -> NextAction {
        use NextAction::*;
        let h = &p.mind.career.history;
        if !h.home.available {
            return Recover;
        }
        if self.placement_committed(p) || p.move_is_agreed() {
            return InTalks;
        }
        if h.home.trial.is_some_and(|t| t.delivered())
            || p.established_home_role(self.id, day - Duration::days(43), day)
        {
            return Played;
        }
        if p.contract
            .as_ref()
            .is_none_or(|c| c.expiration <= day + Duration::days(90))
        {
            return ReviewContract;
        }
        if let Some(t) = h
            .home
            .trial
            .filter(|t| t.until > day && t.fixture.is_some())
        {
            return Trial(t.position);
        }
        self.home_or_loan(team, p, h.home.starts >= 6, roles, reserved, day)
    }
}

impl Player {
    pub(super) fn unreviewed_goals(&self, day: NaiveDate) -> Option<&AppearanceEvidence> {
        let h = &self.mind.career.history;
        if self.age(day) > 24 {
            return None;
        }
        self.public_appearances(day)
            .filter(|r| {
                r.context.club_id == Some(h.owner)
                    && h.youth_review
                        .is_none_or(|(last, _, _)| r.context.date > Some(last))
                    && r.exceptional_youth_game(day)
            })
            .max_by_key(|r| r.context.date)
    }

    fn record_follow_up(
        &mut self,
        day: NaiveDate,
        action: NextAction,
        performance: Option<NaiveDate>,
    ) {
        let mut due = day + Duration::days(7);
        if let NextAction::Trial(shirt) = action
            && let Some(t) = self.mind.career.history.home.trial
        {
            self.mind.career.football.role_trial = Some((shirt, t.until));
            due = t.fixture.unwrap_or(t.until);
        } else if action == NextAction::Played && self.mind.career.history.home.trial.is_some() {
            self.update_trial(day, None);
        }
        if let Some(played) = performance {
            #[cfg(feature = "career-census")]
            if let Some(game) = self.unreviewed_goals(day) {
                LoanLook::detail(format_args!(
                    "standout {day} {} {} {} staff {played} {} {action:?}",
                    self.id,
                    self.mind.career.history.owner,
                    game.context.fixture_id.as_deref().unwrap_or("-"),
                    game.performance.unwrap().credited_goals
                ));
            }
            self.mind.career.history.youth_review = Some((played, day, Decision { action, due }));
        }
        let h = &mut self.mind.career.history;
        let Some(r) = h.follow_up.as_mut() else {
            return;
        };
        r.reviewed = Some(day);
        r.decision = Some(Decision { action, due });
        #[cfg(feature = "career-census")]
        LoanLook::detail(format_args!(
            "followup {day} {} {} {} {:?} {} {} {} {} {action:?} {due}",
            self.id, h.owner, r.first, r.outcome, r.appearances, r.starts, r.minutes, r.gap
        ));
    }
}
