use super::action::{MoveReason, PendingMove};
use super::depth::SquadSize;
use crate::club::player::squad::plan::{PlanMilestone, PlanReason};
use crate::club::staff::perception::AbilityEstimator;
use crate::transfers::pipeline::LoanOutReason;
use crate::transfers::pipeline::LoanOutStatus;
use crate::{Club, Person, Player, PlayerPositionType, RoleLevels, Team, TeamType};
use crate::{PathwayStage, PlayerPlanRole, PlayerStatusType};
use chrono::Duration;
use chrono::NaiveDate;
use rustc_hash::FxHashSet;
use std::cmp::Reverse;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Programme {
    Inactive,
    AwaitingDates,
    Playing(u16),
}

impl Programme {
    pub(crate) fn of(team: &Team, date: NaiveDate) -> Self {
        let w = &team.fixture_window;
        let fixtures = [&w.development, &w.domestic, &w.continental]
            .into_iter()
            .flat_map(|r| &r.upcoming)
            .filter(|f| f.date >= date)
            .count();
        if fixtures > 0 {
            Self::Playing(fixtures as u16)
        } else if team.league_id.is_some() {
            Self::AwaitingDates
        } else {
            Self::Inactive
        }
    }
}

#[derive(Default, Debug)]
pub(crate) struct Opportunity {
    pub eligible: u16,
    pub starts: u16,
    pub minutes: u32,
    pub unused_guests: u16,
    pub last_guest: Option<NaiveDate>,
    pub share: f32,
}

impl Opportunity {
    pub(crate) fn read(team: &Team, p: &Player, date: NaiveDate) -> Self {
        let coach = team.staffs.head_coach();
        let planned = team
            .staffs
            .keeper_plan()
            .and_then(|k| k.glove_share(p.id))
            .or_else(|| coach.squad_plan.entry(p.id).map(|e| e.share));
        let mut view = Self {
            share: planned.unwrap_or(if p.positions.is_goalkeeper() {
                0.6
            } else {
                0.4
            }),
            ..Default::default()
        };
        for game in p.development_games.iter().flatten().filter(|g| {
            g.club == team.club_id
                && (0..=90).contains(&(date - g.date).num_days())
                && p.last_transfer_date.is_none_or(|d| d <= g.date)
        }) {
            view.eligible += 1;
            view.starts += u16::from(game.started);
            view.minutes += u32::from(game.minutes);
            if game.guest {
                view.last_guest = view.last_guest.max(Some(game.date));
                view.unused_guests += u16::from(game.minutes == 0);
            }
        }
        view
    }

    pub(crate) fn shortfall(&self) -> f32 {
        let due = f32::from(self.eligible) * 90.0 * self.share;
        if due <= 0.0 {
            return 0.0;
        }
        (1.0 - self.minutes as f32 / due).max(0.0)
    }

    pub(crate) fn blocked(&self, programme: Programme) -> bool {
        self.unused_guests >= 3 && self.minutes == 0
            || self.eligible >= 3
                && self.starts == 0
                && (self.minutes == 0 || self.shortfall() >= 0.5)
            || (programme == Programme::Inactive && self.minutes == 0)
    }
}

#[cfg(test)]
mod tests;

impl Club {
    pub(super) fn placement_committed(&self, p: &Player) -> bool {
        p.move_is_agreed()
            || self.transfer_plan.loan_out_candidates.iter().any(|c| {
                c.player_id == p.id
                    && matches!(
                        c.status,
                        LoanOutStatus::Negotiating | LoanOutStatus::Completed
                    )
            })
    }

    /// The coach's existing shirts have first claim. Each remaining shirt can
    /// be filled once, even if several players are coming from the same side.
    pub(super) fn development_moves(
        &self,
        date: NaiveDate,
        moving: &mut FxHashSet<u32>,
    ) -> Vec<PendingMove> {
        let teams = &self.teams.teams;
        let keepers = self.senior_keeper_roles(date);
        let mut moves = Vec::new();
        let mut sides = teams
            .iter()
            .enumerate()
            .filter_map(|(i, t)| {
                let Programme::Playing(n) = Programme::of(t, date) else {
                    return None;
                };
                (t.team_type != TeamType::Main).then_some((Reverse(n), t.id, i))
            })
            .collect::<Vec<_>>();
        sides.sort_unstable();
        for (_, _, to) in sides {
            let home = &teams[to];
            let mut used = FxHashSet::default();
            let tactics = home.tactics();
            for &slot in tactics.positions() {
                let fits = |p: &Player| {
                    let roles = RoleLevels::of(&p.positions);
                    roles.can_play(slot)
                        && (p.position() == slot || !tactics.positions().contains(&p.position()))
                };
                let resident = home
                    .players
                    .iter()
                    .filter(|p| !used.contains(&p.id) && fits(p))
                    .min_by_key(|p| (p.position() != slot, p.id));
                if let Some(p) = resident {
                    used.insert(p.id);
                    continue;
                }
                let candidate = teams
                    .iter()
                    .enumerate()
                    .filter(|(i, t)| *i != to && t.team_type != TeamType::Main)
                    .flat_map(|(i, t)| t.players.iter().map(move |p| (i, p)))
                    .filter(|(_, p)| {
                        !moving.contains(&p.id)
                            && fits(p)
                            && p.age(date) <= 23
                            && !p.is_force_match_selection
                            && !keepers.contains(p.id)
                            && keepers.emergency != Some(p.id)
                            && !self.placement_committed(p)
                            && !p.player_attributes.is_injured
                            && !p.statuses.is_on_international_duty()
                            && home.team_type.accepts_development_age(p.birth_date, date)
                    })
                    .filter_map(|(i, p)| {
                        let donor = &teams[i];
                        let programme = Programme::of(donor, date);
                        let view = Opportunity::read(donor, p, date);
                        if !view.blocked(programme)
                            || !Self::can_spare(donor, p.position(), moving, programme)
                        {
                            return None;
                        }
                        let level = AbilityEstimator::level_on(p, date);
                        if home.team_type.is_senior_reserve() && level == 0 {
                            return None;
                        }
                        Some(((Reverse(level), Reverse(view.unused_guests), p.id), i, p))
                    })
                    .min_by_key(|(key, _, _)| *key);
                if let Some((_, from, p)) = candidate {
                    moving.insert(p.id);
                    moves.push(PendingMove {
                        from,
                        to,
                        player_id: p.id,
                        reason: MoveReason::DevelopmentMinutes,
                        clears_by_margin: false,
                        withdraws_loan: false,
                    });
                }
            }
        }
        moves
    }

    fn can_spare(
        team: &Team,
        slot: PlayerPositionType,
        moving: &FxHashSet<u32>,
        programme: Programme,
    ) -> bool {
        let remaining = team
            .players
            .iter()
            .filter(|p| !moving.contains(&p.id) && !p.player_attributes.is_injured);
        let cover = remaining.clone().filter(|p| p.position() == slot).count();
        if programme == Programme::Inactive {
            return !matches!(slot, PlayerPositionType::Goalkeeper) || cover > 1;
        }
        cover > 1 && remaining.count() > SquadSize::YOUTH_MATCHDAY
    }
}

impl Club {
    pub(super) fn restore_home_role(&mut self, player: &mut Player, date: NaiveDate) {
        if player.is_on_loan() || self.placement_committed(player) {
            return;
        }
        if player.statuses.has(PlayerStatusType::Loa)
            || player.pathway_stage() == PathwayStage::LoanOut
            || self
                .transfer_plan
                .loan_out_candidates
                .iter()
                .any(|c| c.player_id == player.id)
        {
            player.statuses.remove(PlayerStatusType::Loa);
            self.transfer_plan
                .loan_out_candidates
                .retain(|c| c.player_id != player.id);
            self.transfer_plan.loan_broadcasts.remove(&player.id);
            self.transfer_plan.placement_searches.remove(&player.id);
            if !self.transfer_plan.loan_withdrawals.contains(&player.id) {
                self.transfer_plan.loan_withdrawals.push(player.id);
            }
            player.on_pathway_advanced(self.id, PathwayStage::Prospect, 28, date);
        }
    }

    pub(super) fn review_development(&mut self, date: NaiveDate) {
        let roles = self.senior_keeper_roles(date);
        let mut decisions = Vec::new();
        let mut reserved = FxHashSet::default();
        for (i, t) in self
            .teams
            .iter()
            .enumerate()
            .filter(|(_, t)| t.team_type != TeamType::Main)
        {
            let programme = Programme::of(t, date);
            for p in t.players.iter().filter(|p| {
                p.age(date) <= 23
                    && p.contract.is_some()
                    && !p.is_force_match_selection
                    && !roles.contains(p.id)
                    && roles.emergency != Some(p.id)
                    && !self.placement_committed(p)
                    && !p.statuses.has(PlayerStatusType::Lst)
            }) {
                let view = Opportunity::read(t, p, date);
                let unavailable =
                    p.player_attributes.is_injured || p.statuses.is_on_international_duty();
                let blocked = !unavailable && view.blocked(programme);
                if !blocked && !unavailable && programme != Programme::AwaitingDates {
                    continue;
                }
                let seek = blocked
                    && !p.is_on_loan()
                    && p.age(date) >= 17
                    && Self::can_spare(t, p.position(), &reserved, programme);
                if seek {
                    reserved.insert(p.id);
                }
                decisions.push((i, p.id, blocked, seek));
            }
        }
        for (i, id, blocked, seek) in decisions {
            if seek
                && !self
                    .transfer_plan
                    .loan_out_candidates
                    .iter()
                    .any(|c| c.player_id == id)
            {
                self.on_pathway_loan_staged(id, LoanOutReason::NeedsGameTime, date);
            }
            let Some(p) = self.teams.teams[i].players.find_mut(id) else {
                continue;
            };
            if p.is_on_loan() {
                if blocked && let Some(spell) = p.placement_mut() {
                    spell.review_on = spell.review_on.min(date + Duration::days(7));
                }
                continue;
            }
            if p.plan.is_none() {
                let plan =
                    p.default_plan(PlayerPlanRole::Development, PathwayStage::Prospect, date);
                p.assign_pathway(self.id, plan, date);
            }
            if let Some(plan) = &mut p.plan
                && !plan.stage.is_terminal()
            {
                if blocked {
                    let mut next = plan.intention;
                    next.reason = PlanReason::MissedOpportunity;
                    next.milestone = PlanMilestone::CompetitiveMinutes;
                    plan.revise_intention(next, date);
                }
                if plan.review_due(date) || plan.review_on > date + Duration::days(28) {
                    plan.defer_review(date, 28);
                }
            }
        }
    }
}
