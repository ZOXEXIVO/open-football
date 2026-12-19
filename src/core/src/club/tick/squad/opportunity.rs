use super::action::{MoveReason, PendingMove};
mod campaign;
mod follow_up;
mod trial;
use super::depth::SquadSize;
use crate::club::player::squad::plan::{PlanMilestone, PlanReason};
use crate::club::staff::perception::AbilityEstimator;
use crate::transfers::loan::observation::LoanLook;
use crate::transfers::loan::release::ReleaseGround;
use crate::transfers::pipeline::LoanOutReason;
use crate::transfers::pipeline::LoanOutStatus;
use crate::{Club, Person, Player, PlayerPositionType, RoleLevels, Team, TeamType};
use crate::{PathwayStage, PlayerPlanRole, PlayerStatusType};
use chrono::Duration;
use chrono::NaiveDate;
use rustc_hash::FxHashSet;
use std::cmp::Reverse;

use crate::club::player::mind::MindSituation;
use crate::club::player::mind::access::{Blockage, CareerAccess, RoleTrial};
use crate::club::player::statistics::StuckCareerScan;
use crate::club::staff::coach::PlannedRole;
use crate::club::team::squad::MainSquadMoveGuard;

impl Team {
    fn senior_fixture_since(
        &self,
        date: NaiveDate,
        reviewed: Option<NaiveDate>,
        since: NaiveDate,
    ) -> bool {
        let last_week = date - Duration::days(7);
        let after = reviewed.unwrap_or(last_week).max(last_week);
        self.fixture_window
            .previous_before(date)
            .is_some_and(|day| day > after && day >= since)
    }

    #[cfg(feature = "career-census")]
    pub fn observed_blockage(
        &self,
        p: &Player,
        date: NaiveDate,
        since: NaiveDate,
    ) -> Option<&'static str> {
        self.career_access(p, date, since)
            .cause
            .map(|cause| match cause {
                Blockage::NoProgramme => "no_programme",
                Blockage::SeniorOmissions => "senior_omissions",
                Blockage::DevelopmentOmissions => "development_omissions",
                Blockage::TrialMissed => "trial_missed",
            })
    }

    fn career_access(&self, p: &Player, date: NaiveDate, since: NaiveDate) -> CareerAccess {
        let tenure = StuckCareerScan::club_tenure_days(p, date)
            .unwrap_or_default()
            .max((date - since).num_days());
        let programme = Programme::of(self, date);
        let senior = self.team_type == TeamType::Main;
        let view = if senior {
            let h = &p.happiness;
            Opportunity {
                eligible: h.eligible_official_matches_since_join,
                starts: h.starts_since_join,
                minutes: h.official_minutes_since_join,
                ..Default::default()
            }
        } else {
            Opportunity::read(self, p, date)
        };
        let available = !p.player_attributes.is_injured
            && !p.player_attributes.is_banned
            && !p.is_suspended_in(self.fixture_window.next_family(date))
            && !p.statuses.is_on_international_duty()
            && !p.is_retired();
        let settled = tenure >= i64::from(MindSituation::SETTLING_DAYS);
        let cause = if p.contract.is_none() || !available || !settled {
            None
        } else if senior
            && view.eligible >= u16::from(MindSituation::TRACKED_APPS)
            && p.happiness.appearances_tracked >= MindSituation::TRACKED_APPS
            && p.happiness.starter_ratio < 0.1
        {
            Some(Blockage::SeniorOmissions)
        } else if programme == Programme::Inactive && !view.regular_guests() {
            Some(Blockage::NoProgramme)
        } else if !senior && view.blocked(programme) {
            Some(Blockage::DevelopmentOmissions)
        } else {
            None
        };
        let cover = senior
            && matches!(programme, Programme::Playing(_))
            && if p.position().is_goalkeeper() {
                self.staffs
                    .keeper_plan()
                    .is_some_and(|k| k.credible_deputy() == Some(p.id))
            } else {
                self.staffs
                    .head_coach()
                    .squad_plan
                    .entry(p.id)
                    .is_some_and(|r| {
                        r.role == PlannedRole::Cover
                            && r.shirt.is_some()
                            && r.share > 0.0
                            && r.unmet_floor.is_none()
                    })
            };
        CareerAccess {
            club: self.club_id,
            team: self.id,
            available,
            settled,
            cause,
            cover,
            eligible: view.eligible,
            starts: view.starts,
            minutes: view.minutes,
            fixtures: match programme {
                Programme::Inactive => Some(0),
                Programme::AwaitingDates => None,
                Programme::Playing(n) => Some(n),
            },
            ..Default::default()
        }
    }
}

impl Club {
    /// Gather once after the weekly assignments. A new shirt only offers a
    /// route if that side actually has games and the player can take part.
    pub(super) fn review_career_access(&mut self, date: NaiveDate) {
        let mut readings = Vec::new();
        let main = self.teams.main();
        let depth = main.map(|team| MainSquadMoveGuard::new(team, date));
        for team in self.teams.iter() {
            for p in team.players.iter() {
                let owner = p
                    .contract_loan
                    .as_ref()
                    .map_or(self.id, |l| l.loan_from_club_id.unwrap_or(0));
                let history = &p.mind.career.history;
                let since = history
                    .since
                    .filter(|_| history.owner == owner)
                    .unwrap_or(date);
                let mut access = team.career_access(p, date, since);
                access.senior_fixture = main.is_some_and(|team| {
                    team.senior_fixture_since(date, history.reviewed_on, since)
                });
                // Recheck the actual alternatives each week. A deputy's title
                // cannot block a move once a fit replacement is available.
                if team.team_type == TeamType::Main
                    && access.available
                    && access.fixtures.is_some_and(|n| n > 0)
                    && (access.cover
                        || access.cause.is_some()
                        || history.unresolved.is_some()
                        || history.campaign.is_some_and(|c| c.needs_games()))
                {
                    access.cover = depth.as_ref().is_some_and(|d| !d.has_required_cover(p));
                }
                let old = history.at(p.is_on_loan());
                access.internal = access.available
                    && (p
                        .assigned_side_on(date)
                        .and_then(|id| self.teams.find(id))
                        .is_some_and(|side| {
                            side.id != team.id
                                && side.fixture_window.plays_on(date)
                                && (side.team_type == TeamType::Main
                                    || side.team_type.accepts_development_age(p.birth_date, date))
                        })
                        || old.team != 0
                            && old.team != team.id
                            && access.fixtures.is_some_and(|n| n > 0));
                access.trial = history.trial_for_review(old.trial, date);
                if let Some((position, until)) = p.accepted_trial(date)
                    && main.is_some_and(|t| {
                        t.fixture_window
                            .next_after(date)
                            .is_some_and(|d| d <= until)
                    })
                    && old.trial.is_none_or(|t| {
                        !t.delivered() && (t.until != until || t.position != position)
                    })
                {
                    access.trial = Some(RoleTrial::new(
                        position,
                        until,
                        p.happiness.eligible_official_matches_since_join,
                    ));
                }
                if access.available
                    && access.settled
                    && let Some(trial) = old.trial
                    && trial.missed(date, p.happiness.eligible_official_matches_since_join)
                {
                    access.cause = Some(Blockage::TrialMissed);
                }
                let succession = main.and_then(|senior| {
                    let entry = senior.staffs.head_coach().squad_plan.entry(p.id)?;
                    let incumbent = entry.succeeds?;
                    (entry.role == PlannedRole::SuccessionHeir
                        && entry.unmet_floor.is_none()
                        && entry.shirt.is_some()
                        && senior.players.contains(incumbent)
                        && senior.fixture_window.next_after(date).is_some())
                    .then_some((date, incumbent))
                });
                readings.push((owner, access, succession));
            }
        }
        let players = self
            .teams
            .teams
            .iter_mut()
            .flat_map(|t| &mut t.players.players);
        for (p, (owner, access, succession)) in players.zip(readings) {
            p.mind.career.history.observe(owner, date, access);
            if p.career_age(date) < MindSituation::SENIOR_AMBITION_AGE {
                p.mind.career.history.clear_wait();
            }
            if owner == self.id
                && let Some(plan) = &mut p.plan
            {
                plan.succession = succession;
            }
        }
        self.review_campaigns(date);
        self.review_follow_ups(date);
        self.review_return_searches(date);
        #[cfg(feature = "career-census")]
        LoanLook::campaigns(self, date);
    }
}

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
    recent_guest_starts: u16,
    recent_guest_minutes: u32,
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
                if (date - game.date).num_days() <= 28 {
                    view.recent_guest_starts += u16::from(game.started);
                    view.recent_guest_minutes += u32::from(game.minutes);
                }
                view.last_guest = view.last_guest.max(Some(game.date));
                view.unused_guests += u16::from(game.minutes == 0);
            }
        }
        view
    }

    fn regular_guests(&self) -> bool {
        self.recent_guest_starts >= 2 || self.recent_guest_minutes >= 180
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
            || (programme == Programme::Inactive && !self.regular_guests())
    }
}

#[cfg(test)]
mod tests;

impl Club {
    pub(crate) fn placement_committed(&self, p: &Player) -> bool {
        p.statuses.has(PlayerStatusType::Trn)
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
            // No match sheet needs a reserve here. The club checks first-team
            // duties, including its emergency keeper, before releasing anyone.
            return true;
        }
        cover > 1 && remaining.count() > SquadSize::YOUTH_MATCHDAY
    }
}

impl Club {
    pub(super) fn restore_home_role(&mut self, player: &mut Player, date: NaiveDate) {
        if player.is_on_loan() || self.placement_committed(player) {
            return;
        }
        // A reserve assignment supplies games while an advertised search
        // runs. Keep the owner's existing permission and expiry. Visitors
        // still need a new appointment with the receiving squad.
        if player.pathway_stage() == PathwayStage::LoanOut
            && player.statuses.has(PlayerStatusType::Loa)
            && player
                .release_decision(self.id, date)
                .is_some_and(ReleaseGround::approved)
            && self.transfer_plan.loan_out_candidates.iter().any(|c| {
                c.player_id == player.id
                    && c.status == LoanOutStatus::Listed
                    && c.placement.is_some()
                    && Some(c.reason) == player.loan_purpose()
            })
        {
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

    fn review_development_plan(club_id: u32, p: &mut Player, blocked: bool, date: NaiveDate) {
        if p.plan.is_none() {
            let plan = p.default_plan(PlayerPlanRole::Development, PathwayStage::Prospect, date);
            p.assign_pathway(club_id, plan, date);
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
            }) {
                let view = Opportunity::read(t, p, date);
                let unavailable =
                    p.player_attributes.is_injured || p.statuses.is_on_international_duty();
                let blocked = !unavailable && view.blocked(programme);
                if !blocked && !unavailable && programme != Programme::AwaitingDates {
                    continue;
                }
                let seek = blocked
                    && p.placement_term_available(date)
                    && p.age(date) >= 17
                    && Self::can_spare(t, p.position(), &reserved, programme);
                if seek {
                    reserved.insert(p.id);
                }
                decisions.push((i, p.id, blocked, seek));
            }
        }
        for (i, id, blocked, seek) in decisions {
            let renew = self.active_loan_search(id);
            let seek = if blocked {
                let reason = if seek {
                    ReleaseGround::Blocked
                } else {
                    ReleaseGround::Cover
                };
                self.decide_release(i, id, date, reason)
            } else {
                false
            };
            if seek && !renew {
                self.on_pathway_loan_staged(id, LoanOutReason::NeedsGameTime, date);
            }
            let squad = self.teams.teams[i].team_type;
            let Some(p) = self.teams.teams[i].players.find_mut(id) else {
                continue;
            };
            if p.is_on_loan() {
                if blocked && let Some(spell) = p.placement_mut() {
                    spell.review_on = spell.review_on.min(date + Duration::days(7));
                }
                continue;
            }
            Self::review_development_plan(self.id, p, blocked, date);
            let (decision, grounds) = if seek
                && self
                    .transfer_plan
                    .loan_out_candidates
                    .iter()
                    .any(|c| c.player_id == id)
            {
                (if renew { "renew" } else { "approve" }, "blocked")
            } else if !blocked {
                ("defer", "unavailable_or_awaiting_dates")
            } else if !p.open_to_placement(date) && !p.mind.career.history.home.cover {
                ("defer", "player_or_home_role")
            } else if p
                .contract
                .as_ref()
                .is_some_and(|c| c.expiration <= date + Duration::days(90))
            {
                ("retain", "contract")
            } else if p.age(date) < 17 {
                ("defer", "age")
            } else {
                ("retain", "cover")
            };
            LoanLook::review(
                date,
                self.id,
                squad,
                p,
                decision,
                grounds,
                p.plan.as_ref().map(|plan| plan.review_on),
            );
        }
    }
}
