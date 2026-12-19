use super::Programme;
use crate::club::player::mind::MindSituation;
use crate::club::player::mind::access::campaign::{
    CampaignRecord, CampaignUse, Coverage, Decision, NextAction,
};
use crate::club::player::mind::access::{Blockage, RoleTrial};
use crate::club::player::mind::objective::Action;
use crate::club::tick::squad::SeniorKeeperRoles;
use crate::transfers::loan::observation::LoanLook;
use crate::transfers::loan::release::ReleaseGround;
use crate::transfers::pipeline::LoanOutReason;
use crate::{Club, Person, Player, PlayerPlanRole, PlayerStatusType, Team, TeamType};
use chrono::{Duration, NaiveDate};
use rustc_hash::FxHashSet;

impl NextAction {
    fn grounds(self) -> (&'static str, &'static str) {
        use NextAction::*;
        match self {
            CheckRecord => ("check", "missing_history"),
            Recover => ("defer", "availability"),
            ReviewContract => ("defer", "contract"),
            ReviewSpell => ("review", "active_loan"),
            ReviewChoice => ("discuss", "preference"),
            Cover(..) => ("retain", "cover"),
            SeniorReserve => ("retain", "senior_reserve"),
            Trial(_) => ("trial", "home_role"),
            SeekLoan => ("approve", "unused_campaign"),
            InTalks => ("review", "talks"),
            Played => ("retain", "played"),
        }
    }
}

impl Player {
    fn blocked_signing(&self, owner: u32, day: NaiveDate) -> bool {
        self.needs_loan_minutes()
            && self.mind.career.history.owner == owner
            && self.plan.as_ref().is_some_and(|p| p.owner == Some(owner))
            && self.protected_acquisition(day)
    }

    /// An owner can revisit a development signing before his first senior
    /// appearance. Require actual omissions since joining this first team.
    pub(super) fn awaiting_debut(&self, team: &Team, day: NaiveDate) -> bool {
        let h = &self.mind.career.history;
        team.team_type == TeamType::Main
            && h.follow_up.is_none()
            && h.home.minutes == 0
            && h.home.eligible >= u16::from(MindSituation::TRACKED_APPS)
            && h.home.cause == Some(Blockage::SeniorOmissions)
            && self.blocked_signing(team.club_id, day)
            && (17..=23).contains(&self.age(day))
            && self.plan.as_ref().is_some_and(|p| {
                p.role == PlayerPlanRole::Development || p.mandate.prospect_appraisal.is_some()
            })
    }

    pub(super) fn established_home_role(
        &self,
        owner: u32,
        last: NaiveDate,
        day: NaiveDate,
    ) -> bool {
        let since = last.max(day - Duration::days(42));
        let usage = CampaignUse::read(self, owner, since.succ_opt().unwrap_or(day), day).home;
        usage.starts >= 2 || !self.position().is_goalkeeper() && usage.minutes >= 180
    }

    fn campaign_due(&self, day: NaiveDate, close: Option<NaiveDate>) -> Option<CampaignRecord> {
        let c = self.mind.career.history.campaign?;
        if day <= c.last
            || c.reviewed == Some(day)
            || c.coverage == Coverage::Partial
            || c.reviewed.is_some()
                && !c.needs_games()
                && c.coverage != Coverage::Unknown
                && !self.is_on_loan()
        {
            return None;
        }
        if let Some(d) = c.decision {
            use NextAction::*;
            let changed = match d.action {
                Played => self.mind.career.history.home.trial.is_some(),
                ReviewSpell => !self.is_on_loan(),
                Recover => self.mind.career.history.home.available,
                Trial(_) | Cover(..) | SeniorReserve => true,
                _ => self.is_on_loan(),
            };
            let final_review = matches!(d.action, ReviewChoice | ReviewContract)
                && close.is_some_and(|end| d.due > end && end <= day + Duration::days(7));
            if !changed
                && day < d.due
                && !final_review
                && self.mind.career.history.home.trial.is_none()
            {
                return None;
            }
        }
        Some(c)
    }

    pub(super) fn update_trial(&mut self, day: NaiveDate, offer: Option<RoleTrial>) {
        let history = &mut self.mind.career.history;
        let old = history.home.trial;
        let previously_offered = history
            .campaign
            .and_then(|c| c.decision)
            .is_some_and(|d| matches!(d.action, NextAction::Trial(_)));
        history.home.trial = offer;
        if offer.is_none()
            && (old.is_some()
                || previously_offered
                || self.mind.career.football.role_trial.is_some())
        {
            if let Some(t) = old {
                history.reviewed_fixture = history.reviewed_fixture.max(t.last_fixture);
                if !t.delivered()
                    && (previously_offered || t.fixture.is_some())
                    && (t.eligible || t.minutes > 0 || t.starts > 0)
                {
                    history.missed_trial = Some(day);
                }
            }
            self.mind.career.football.role_trial = None;
            if self
                .mind
                .career
                .objective
                .is_some_and(|o| matches!(o.action, Action::TryRole(_)))
            {
                self.mind.career.objective = None;
            }
        }
    }

    fn campaign_view(&mut self, owner: u32, day: NaiveDate, offer: Option<RoleTrial>) {
        if self
            .mind
            .career
            .history
            .home
            .trial
            .is_some_and(RoleTrial::delivered)
        {
            return;
        }
        self.update_trial(day, offer);
        let junior = self.career_age(day) < MindSituation::SENIOR_AMBITION_AGE;
        let history = &mut self.mind.career.history;
        if !history.home.settled {
            return;
        }
        history.unresolved.get_or_insert(day);
        history.first.get_or_insert(day);
        history.latest = Some(day);
        history.cause.get_or_insert(Blockage::SeniorOmissions);
        if history.home.available && !junior {
            history.home.cause.get_or_insert(Blockage::SeniorOmissions);
        }
        let fixed = self.mind.career.objective.is_some_and(|o| {
            o.review >= day
                && (matches!(
                    o.action,
                    Action::Settle | Action::Retire | Action::FinishCampaign
                ) || o.action == Action::Move && !o.accepts_placement())
        });
        if !fixed {
            self.review_objective(&self.mind_situation(day, 0, ""), day, owner);
        }
    }
}

impl Club {
    /// Closing a window ends the permission as well as the search. A new
    /// coach review can ask the owner again. Depth sweeps cannot do so.
    pub(super) fn stage_reviewed_loan(&mut self, index: usize, id: u32, day: NaiveDate) -> bool {
        let Some(p) = self.teams.teams[index].players.find(id) else {
            return false;
        };
        let purpose = p
            .loan_purpose()
            .unwrap_or(LoanOutReason::NeedsFirstTeamMinutes);
        if purpose.expects_guaranteed_minutes()
            && purpose != LoanOutReason::DevelopmentPathway
            && p.blocked_signing(self.id, day)
            && p.release_decision(self.id, day).is_none()
            && !self.decide_release(index, id, day, ReleaseGround::Blocked)
        {
            return false;
        }
        self.on_pathway_loan_staged(id, purpose, day);
        self.transfer_plan
            .loan_out_candidates
            .iter()
            .any(|c| c.player_id == id && c.placement.is_some())
    }

    pub(super) fn review_campaigns(&mut self, day: NaiveDate) {
        let close = self.placement_deadline(day);
        let mut booked = self.review_manager_trials(day);
        let mut due = Vec::new();
        for (i, team) in self.teams.teams.iter_mut().enumerate() {
            for p in &mut team.players.players {
                let Some(c) = p.campaign_due(day, close) else {
                    continue;
                };
                if !c.needs_games() && c.coverage != Coverage::Unknown && !p.is_on_loan() {
                    p.mind
                        .career
                        .history
                        .campaign
                        .as_mut()
                        .unwrap()
                        .reviewed
                        .get_or_insert(day);
                    continue;
                }
                due.push((i, p.id, c));
            }
        }
        if due.is_empty() {
            return;
        }
        let roles = self.senior_keeper_roles(day);
        let mut reserved = FxHashSet::default();
        // Keep existing invitations first. An outfield fixture has one guest
        // place across the whole club, as in the matchday assignment pass.
        due.sort_by_key(|&(index, id, _)| {
            let p = self.teams.teams[index].players.find(id).unwrap();
            let trial = p.mind.career.history.home.trial;
            (trial.is_none_or(|t| t.fixture.is_none()), trial.is_none())
        });
        for (index, id, record) in due {
            let team = &self.teams.teams[index];
            if let Some(p) = team
                .players
                .find(id)
                .filter(|p| record.needs_games() && !p.is_on_loan())
            {
                let offer = if p.established_home_role(self.id, record.last, day) {
                    None
                } else {
                    self.trial_opportunity(team, p, day, &booked)
                };
                if let Some(t) = offer {
                    booked.extend(t.fixture);
                    booked.extend(t.last_fixture);
                }
                self.teams.teams[index]
                    .players
                    .find_mut(id)
                    .unwrap()
                    .campaign_view(self.id, day, offer);
            }
            let team = &self.teams.teams[index];
            let Some(p) = team.players.find(id) else {
                continue;
            };
            let mut action = self.campaign_action(team, p, record, &roles, &reserved, day);
            let committed = self.placement_committed(p) || p.move_is_agreed();
            let purpose = p.loan_purpose();
            if action == NextAction::SeekLoan {
                if self.stage_reviewed_loan(index, id, day) {
                    reserved.insert(id);
                } else {
                    action = NextAction::ReviewChoice;
                }
            }
            if matches!(
                action,
                NextAction::Trial(_) | NextAction::SeniorReserve | NextAction::Cover(..)
            ) && !committed
            {
                self.transfer_plan.hold_placement(id);
            } else if action == NextAction::Played
                && !committed
                && purpose.is_some_and(|purpose| purpose.expects_guaranteed_minutes())
            {
                self.transfer_plan.withdraw_placement(id);
            }
            let team = &mut self.teams.teams[index];
            let p = team.players.find_mut(id).unwrap();
            p.record_campaign_decision(team.team_type, day, action);
        }
    }

    fn campaign_action(
        &self,
        team: &Team,
        p: &Player,
        c: CampaignRecord,
        roles: &SeniorKeeperRoles,
        reserved: &FxHashSet<u32>,
        day: NaiveDate,
    ) -> NextAction {
        use NextAction::*;
        if p.is_on_loan() {
            return ReviewSpell;
        }
        if c.coverage == Coverage::Unknown {
            return CheckRecord;
        }
        let h = &p.mind.career.history;
        if h.home.trial.is_some_and(RoleTrial::delivered) {
            return Played;
        }
        if !h.home.available || p.age(day) < 17 {
            return Recover;
        }
        if self.placement_committed(p) || p.move_is_agreed() {
            return InTalks;
        }
        if p.contract
            .as_ref()
            .is_none_or(|deal| deal.expiration <= day + Duration::days(90))
        {
            return ReviewContract;
        }
        if let Some(t) = h.home.trial.filter(|t| t.until > day && !t.delivered()) {
            return Trial(t.position);
        }
        if p.established_home_role(self.id, c.last, day) {
            return Played;
        }
        self.home_or_loan(
            team,
            p,
            c.usage.other.starts >= 6 && c.usage.other.starts * 2 >= c.fixtures,
            roles,
            reserved,
            day,
        )
    }

    pub(super) fn home_or_loan(
        &self,
        team: &Team,
        p: &Player,
        senior_reserve: bool,
        roles: &SeniorKeeperRoles,
        reserved: &FxHashSet<u32>,
        day: NaiveDate,
    ) -> NextAction {
        use NextAction::*;
        let h = &p.mind.career.history;
        if team.team_type.is_own_team()
            && team.league_reputation > 0
            && senior_reserve
            && (h.home.eligible < 3 || h.home.starts * 2 >= h.home.eligible)
            && team.fixture_window.next_after(day).is_some()
            && !p.statuses.has(PlayerStatusType::Bid)
        {
            return SeniorReserve;
        }
        let programme = Programme::of(team, day);
        let protected = team.team_type != TeamType::Main
            && (roles.first == Some(p.id)
                || roles.deputy == Some(p.id)
                || roles.emergency == Some(p.id)
                || matches!(programme, Programme::Playing(_))
                    && !Self::can_spare(team, p.position(), reserved, programme));
        if h.home.cover
            || protected
            || p.is_force_match_selection
            || p.held_for_campaign(day)
            || self.transfer_plan.keeps_in_the_side(p, day)
        {
            let missing = team
                .players
                .iter()
                .find(|other| {
                    other.id != p.id
                        && other.position() == p.position()
                        && other.player_attributes.is_injured
                })
                .map(|p| p.id);
            return Cover(p.position(), missing);
        }
        // A squad awaiting its calendar cannot promise a place or a loan
        // on this evidence alone. Keep an existing approval available for
        // independent review unless there is an actual duty to protect.
        if team.team_type != TeamType::Main
            && programme == Programme::AwaitingDates
            && !Self::can_spare(team, p.position(), reserved, programme)
        {
            return ReviewChoice;
        }
        // A club can look for a development loan when its own squad has
        // no games. It cannot give the player's consent on his behalf.
        let development = !p.can_seek_football_move(day)
            && (p.awaiting_debut(team, day)
                || team.team_type != TeamType::Main
                    && !h.home.internal
                    && (h.home.minutes == 0 || h.home.cause == Some(Blockage::NoProgramme))
                    && matches!(
                        h.home.cause,
                        Some(Blockage::NoProgramme | Blockage::DevelopmentOmissions)
                    ));
        let willing = p.can_seek_football_move(day)
            && p.mind.career.objective.is_some_and(|o| {
                o.club == self.id
                    && o.chosen <= day
                    && o.review >= day
                    && (o.accepts_placement()
                        || !h.home.internal
                            && o.action == Action::DiscussRole
                            && o.fallback == Some(Action::SeekPlacement))
            });
        if h.home.settled
            && p.open_to_placement(day)
            && p.loan_purpose() != Some(LoanOutReason::FinancialRelief)
            && (development || willing)
        {
            SeekLoan
        } else {
            ReviewChoice
        }
    }
}

impl Player {
    fn record_campaign_decision(&mut self, squad: TeamType, day: NaiveDate, action: NextAction) {
        use NextAction::*;
        let owner = self.mind.career.history.owner;
        let mut due = day + Duration::days(7);
        match action {
            Played => {
                self.update_trial(day, None);
            }
            ReviewSpell => {
                if let Some(loan) = self.placement_mut() {
                    loan.review_on = loan.review_on.min(due);
                }
            }
            Trial(position) => {
                let h = &mut self.mind.career.history;
                let trial = h.home.trial.expect("a reviewed opening precedes a trial");
                due = trial.last_fixture.unwrap_or(trial.until).min(trial.until);
                self.mind.career.football.role_trial = Some((position, trial.until));
            }
            Cover(..) => self.mind.career.history.home.cover = true,
            ReviewChoice if self.mind.career.history.home.fixtures.is_none() => {}
            ReviewChoice | SeniorReserve | ReviewContract => due = day + Duration::days(21),
            _ => {}
        }
        let c = self.mind.career.history.campaign.as_mut().unwrap();
        if c.decision
            .is_some_and(|d| d.action == action && d.due > day && d.due <= due)
        {
            return;
        }
        c.reviewed = Some(day);
        c.decision = Some(Decision { action, due });
        let (decision, grounds) = action.grounds();
        LoanLook::review(day, owner, squad, self, decision, grounds, Some(due));
    }
}
