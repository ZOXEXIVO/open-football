//! The manager answers a personal enquiry only once the player's club is known.
use super::ManagerTalkResult;
use crate::club::player::mind::access::{CareerAnswer, Obstacle, RoleTrial};
use crate::club::player::mind::objective::{Action, Measure};
use crate::transfers::loan::guard::LoanAssetGuard;
use crate::transfers::loan::observation::LoanLook;
use crate::transfers::pipeline::{LoanOutReason, LoanOutStatus};
use crate::{Club, Player, PlayerStatusType, PrivateTalkReason};
use chrono::{Duration, NaiveDate};

#[cfg(test)]
mod tests;

impl Player {
    pub(super) fn career_discussion_due(&self, date: NaiveDate) -> bool {
        let h = &self.mind.career.history;
        h.unresolved.is_some()
            && h.home.available
            && self.can_seek_football_move(date)
            && self.objective_request(date) == Some(PrivateTalkReason::TransferStatus)
            && self.mind.career.objective.is_some_and(|aim| {
                aim.club == h.owner && matches!(aim.measure, Measure::Minutes | Measure::Starts(_))
            })
    }
}

impl Club {
    fn career_reply(
        &self,
        player: &Player,
        date: NaiveDate,
        trial: Option<RoleTrial>,
    ) -> Option<CareerAnswer> {
        let history = &player.mind.career.history;
        if history.owner != self.id
            || !player.career_discussion_due(date)
            || self
                .transfer_plan
                .loan_out_candidates
                .iter()
                .any(|c| c.player_id == player.id && c.status == LoanOutStatus::Negotiating)
        {
            return None;
        }
        let aim = player.mind.career.objective?;
        let contract = player.contract.as_ref()?;
        if history.missed_trial.is_none()
            && let Some(t) = trial
        {
            return Some(CareerAnswer::Trial(t.position));
        }
        if history.home.cover
            || self.transfer_plan.keeps_in_the_side(player, date)
            || player.held_for_campaign(date)
        {
            return Some(CareerAnswer::NeedCover);
        }
        if aim.action == Action::Move && !aim.accepts_placement() {
            return Some(CareerAnswer::ConsiderSale);
        }
        if contract.expiration <= date + Duration::days(90)
            || !player.open_to_placement(date)
            || !LoanAssetGuard::willingness_for(self, player, date).entertains()
        {
            return Some(if aim.action == Action::Move {
                CareerAnswer::ConsiderSale
            } else {
                CareerAnswer::Retain
            });
        }
        Some(CareerAnswer::FindLoan)
    }

    pub(super) fn answer_career_request(&mut self, talk: &ManagerTalkResult, date: NaiveDate) {
        let id = talk.player_id;
        let Some(player) = self
            .teams
            .find_team_with_player(id)
            .and_then(|t| t.players.find(id))
        else {
            return;
        };
        let trial = self.manager_trial(player, date);
        let Some(answer) = self.career_reply(player, date, trial) else {
            return;
        };
        if matches!(answer, CareerAnswer::Trial(_)) {
            self.transfer_plan.hold_placement(id);
        }
        if answer == CareerAnswer::FindLoan
            && !self
                .transfer_plan
                .loan_out_candidates
                .iter()
                .any(|c| c.player_id == id)
        {
            self.on_pathway_loan_staged(id, LoanOutReason::NeedsFirstTeamMinutes, date);
        }
        let Some(team) = self.teams.teams.iter_mut().find(|t| t.players.contains(id)) else {
            return;
        };
        let Some(p) = team.players.find_mut(id) else {
            return;
        };
        let issue = p.mind.career.history.outreach.map(|r| r.obstacle);
        let days = match (answer, issue) {
            (CareerAnswer::NeedCover, _) => 21,
            (CareerAnswer::FindLoan, Some(Obstacle::Cost | Obstacle::Evidence)) => 14,
            (CareerAnswer::FindLoan, Some(_)) => 21,
            _ => 42,
        };
        let next = trial
            .filter(|_| matches!(answer, CareerAnswer::Trial(_)))
            .map_or(date + Duration::days(days), |t| {
                t.last_fixture.unwrap_or(t.until)
            });
        let mut reply = talk.clone();
        reply.success = !matches!(answer, CareerAnswer::Retain | CareerAnswer::NeedCover);
        reply.honest_framing = true;
        (reply.morale_change, reply.relationship_change) = if reply.success {
            (2.0, 0.1)
        } else {
            (-1.0, -0.05)
        };
        let mind = &mut p.mind.career;
        mind.history.answer = Some((date, answer, next));
        if let Some(review) = &mut mind.history.outreach {
            review.due = if matches!(answer, CareerAnswer::Trial(_) | CareerAnswer::NeedCover) {
                review.due.min(next)
            } else {
                next
            };
        }
        if let Some(aim) = &mut mind.objective {
            aim.review = next;
            match answer {
                CareerAnswer::Trial(position) => {
                    p.statuses.remove(PlayerStatusType::Loa);
                    mind.football.role_trial = trial.map(|t| (position, t.until));
                    mind.history.home.trial = trial;
                    mind.history.pending_window = None;
                    aim.action = Action::TryRole(position);
                    aim.measure = Measure::Starts(position);
                    aim.target = 2;
                    aim.progress = 0;
                    aim.fallback = Some(Action::SeekPlacement);
                }
                CareerAnswer::FindLoan if !p.statuses.has(PlayerStatusType::Loa) => {
                    p.statuses.add(date, PlayerStatusType::Loa)
                }
                _ => {}
            }
        }
        let (decision, grounds) = match answer {
            CareerAnswer::NeedCover => ("retain", "cover"),
            CareerAnswer::Retain => ("retain", "manager"),
            CareerAnswer::Trial(_) => ("trial", "home_role"),
            CareerAnswer::FindLoan => ("approve", "manager"),
            CareerAnswer::ConsiderSale => ("consider_sale", "manager"),
        };
        LoanLook::review(
            date,
            self.id,
            team.team_type,
            p,
            decision,
            grounds,
            Some(next),
        );
        p.apply_manager_talk(&reply, date, Some(self.id));
    }
}
