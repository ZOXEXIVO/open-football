//! The manager answers a personal enquiry only once the player's club is known.
use super::ManagerTalkResult;
use crate::club::player::mind::access::CareerAnswer;
use crate::club::player::mind::objective::{Action, Measure};
use crate::transfers::loan::guard::LoanAssetGuard;
use crate::transfers::pipeline::{LoanOutReason, LoanOutStatus};
use crate::{Club, Person, Player, PlayerStatusType, PrivateTalkReason};
use chrono::{Duration, NaiveDate};

#[cfg(test)]
mod tests;

impl Player {
    pub(super) fn career_discussion_due(&self, date: NaiveDate) -> bool {
        let h = &self.mind.career.history;
        h.unresolved.is_some()
            && h.home.available
            && self.age(date) >= 16
            && self.objective_request(date) == Some(PrivateTalkReason::TransferStatus)
            && self.mind.career.objective.is_some_and(|aim| {
                aim.club == h.owner && matches!(aim.measure, Measure::Minutes | Measure::Starts(_))
            })
    }
}

impl Club {
    fn career_reply(&self, player: &Player, date: NaiveDate) -> Option<CareerAnswer> {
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
        let until = date + Duration::days(42);
        if history.missed_trial.is_none()
            && !player.statuses.has(PlayerStatusType::Loa)
            && let Some(team) = self.teams.main().filter(|t| t.players.contains(player.id))
            && let Some(entry) = team.staffs.head_coach().squad_plan.entry(player.id)
            && entry.share >= 0.35
            && entry.unmet_floor.is_none()
            && let Some(shirt) = entry.shirt
            && player.positions().contains(&shirt)
            && team
                .fixture_window
                .next_after(date)
                .is_some_and(|d| d <= until)
        {
            return Some(CareerAnswer::Trial(shirt));
        }
        if history.home.cover
            || self.transfer_plan.keeps_in_the_side(player, date)
            || player.held_for_campaign(date)
        {
            return Some(CareerAnswer::NeedCover);
        }
        if aim.action == Action::Move {
            return Some(CareerAnswer::ConsiderSale);
        }
        if contract.expiration <= date + Duration::days(90)
            || contract.is_transfer_listed
            || player.statuses.has(PlayerStatusType::Lst)
            || !LoanAssetGuard::willingness_for(self, player, date).entertains()
        {
            return Some(CareerAnswer::Retain);
        }
        Some(CareerAnswer::FindLoan)
    }

    pub(super) fn answer_career_request(&mut self, talk: &ManagerTalkResult, date: NaiveDate) {
        let id = talk.player_id;
        let Some(answer) = self
            .teams
            .find_team_with_player(id)
            .and_then(|t| t.players.find(id))
            .and_then(|p| self.career_reply(p, date))
        else {
            return;
        };
        if answer == CareerAnswer::FindLoan
            && !self
                .transfer_plan
                .loan_out_candidates
                .iter()
                .any(|c| c.player_id == id)
        {
            self.on_pathway_loan_staged(id, LoanOutReason::NeedsFirstTeamMinutes, date);
        }
        let Some(p) = self
            .teams
            .teams
            .iter_mut()
            .find_map(|t| t.players.find_mut(id))
        else {
            return;
        };
        let next = date
            + Duration::days(if answer == CareerAnswer::NeedCover {
                21
            } else {
                42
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
        if let Some(aim) = &mut mind.objective {
            aim.review = next;
            match answer {
                CareerAnswer::Trial(position) => {
                    mind.football.role_trial = Some((position, next));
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
        p.apply_manager_talk(&reply, date, Some(self.id));
    }
}
