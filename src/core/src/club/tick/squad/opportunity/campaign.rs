use super::Programme;
use crate::PlayerPositionType;
use crate::club::player::mind::MindSituation;
use crate::club::player::mind::access::campaign::{CampaignRecord, Coverage, Decision, NextAction};
use crate::club::player::mind::access::{Blockage, RoleTrial};
use crate::club::player::mind::objective::Action;
use crate::club::staff::perception::{DevelopmentFormEvidence, SeniorRole, SeniorStandard};
use crate::club::tick::squad::SeniorKeeperRoles;
use crate::transfers::loan::observation::LoanLook;
use crate::transfers::pipeline::LoanOutReason;
use crate::{Club, Person, Player, PlayerStatusType, Team, TeamType};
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
    fn campaign_due(&self, day: NaiveDate) -> Option<CampaignRecord> {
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
                Played => return None,
                ReviewSpell => !self.is_on_loan(),
                Recover => self.mind.career.history.home.available,
                Trial(_) | Cover(..) | SeniorReserve => true,
                _ => self.is_on_loan(),
            };
            if !changed && day < d.due {
                return None;
            }
        }
        Some(c)
    }

    fn campaign_view(&mut self, owner: u32, day: NaiveDate, fixture: Option<NaiveDate>) {
        let junior = self.career_age(day) < MindSituation::SENIOR_AMBITION_AGE;
        let history = &mut self.mind.career.history;
        if history.home.trial.is_some_and(RoleTrial::delivered) {
            self.mind.career.football.role_trial = None;
            return;
        }
        if let Some(Decision {
            action: NextAction::Trial(_),
            due,
        }) = history.campaign.and_then(|c| c.decision)
            && (day >= due || fixture.is_none_or(|date| date > due))
            && history.home.trial.is_none_or(|t| !t.delivered())
        {
            history.home.trial = None;
            history.missed_trial = Some(day);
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
        history.unresolved.get_or_insert(day);
        history.first.get_or_insert(day);
        history.latest = Some(day);
        history.cause.get_or_insert(Blockage::SeniorOmissions);
        if history.home.available {
            history.home.settled = true;
            if !junior {
                history.home.cause.get_or_insert(Blockage::SeniorOmissions);
            }
        }
        let fixed = self.mind.career.objective.is_some_and(|o| {
            o.review > day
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
    pub(super) fn review_campaigns(&mut self, day: NaiveDate) {
        let mut due = Vec::new();
        let fixture = self
            .teams
            .main()
            .and_then(|t| t.fixture_window.next_after(day));
        for (i, team) in self.teams.teams.iter_mut().enumerate() {
            for p in &mut team.players.players {
                let Some(c) = p.campaign_due(day) else {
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
                if c.needs_games() && !p.is_on_loan() {
                    p.campaign_view(self.id, day, fixture);
                }
                due.push((i, p.id, c));
            }
        }
        if due.is_empty() {
            return;
        }
        let roles = self.senior_keeper_roles(day);
        let mut reserved = FxHashSet::default();
        for (index, id, record) in due {
            let team = &self.teams.teams[index];
            let Some(p) = team.players.find(id) else {
                continue;
            };
            let mut action = self.campaign_action(team, p, record, &roles, &reserved, day);
            if action == NextAction::SeekLoan
                && matches!(
                    p.loan_purpose(),
                    Some(LoanOutReason::FinancialRelief | LoanOutReason::Surplus)
                )
            {
                action = NextAction::ReviewChoice;
            }
            if action == NextAction::SeekLoan {
                self.on_pathway_loan_staged(id, LoanOutReason::NeedsFirstTeamMinutes, day);
                if self
                    .transfer_plan
                    .loan_out_candidates
                    .iter()
                    .any(|c| c.player_id == id && c.placement.is_some())
                {
                    reserved.insert(id);
                } else {
                    action = NextAction::ReviewChoice;
                }
            }
            if matches!(
                action,
                NextAction::Trial(_) | NextAction::SeniorReserve | NextAction::Cover(..)
            ) && !self.placement_committed(self.teams.teams[index].players.find(id).unwrap())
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
        if h.missed_trial.is_none_or(|d| d < c.last)
            && p.career_appearance_evidence().any(|r| {
                r.context.date.is_some_and(|d| d > c.last)
                    && r.context.team_type == Some(TeamType::Main)
                    && r.appearances > 0
            })
        {
            return Played;
        }
        self.home_or_loan(team, p, c, roles, reserved, day)
    }

    fn home_or_loan(
        &self,
        team: &Team,
        p: &Player,
        c: CampaignRecord,
        roles: &SeniorKeeperRoles,
        reserved: &FxHashSet<u32>,
        day: NaiveDate,
    ) -> NextAction {
        use NextAction::*;
        let h = &p.mind.career.history;
        if h.missed_trial.is_none()
            && !p.insists_on_sale(self.id, day)
            && (h.failed_windows > 0 || h.outreach.is_some_and(|r| r.attempts >= 3))
            && let Some(shirt) = self.trial_opportunity(team, p, day)
        {
            return Trial(shirt);
        }
        if team.team_type == TeamType::Main
            && h.missed_trial.is_none()
            && !p.insists_on_sale(self.id, day)
            && let Some(entry) = team.staffs.head_coach().squad_plan.entry(p.id)
            && entry.share >= 0.35
            && entry.unmet_floor.is_none()
            && let Some(shirt) = entry.shirt
            && p.positions().contains(&shirt)
            && team
                .fixture_window
                .next_after(day)
                .is_some_and(|d| d <= day + Duration::days(42))
        {
            return Trial(shirt);
        }
        if team.team_type.is_own_team()
            && team.league_reputation > 0
            && c.usage.other.starts >= 6
            && c.usage.other.starts * 2 >= c.fixtures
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
                || programme != Programme::Inactive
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
        // A club can look for a development loan when its own squad has
        // no games. It cannot give the player's consent on his behalf.
        let development = !p.can_seek_football_move(day)
            && team.team_type != TeamType::Main
            && !h.home.internal
            && h.home.minutes == 0
            && matches!(
                h.home.cause,
                Some(Blockage::NoProgramme | Blockage::DevelopmentOmissions)
            );
        if p.open_to_placement(day)
            && (development
                || p.can_seek_football_move(day)
                    && p.mind
                        .career
                        .objective
                        .is_some_and(|o| o.accepts_placement()))
        {
            SeekLoan
        } else {
            ReviewChoice
        }
    }

    fn trial_opportunity(
        &self,
        side: &Team,
        p: &Player,
        day: NaiveDate,
    ) -> Option<PlayerPositionType> {
        let main = self.teams.main()?;
        if p.positions.is_goalkeeper()
            || p.is_force_match_selection
            || p.held_for_campaign(day)
            || p.player_attributes.is_banned
            || p.statuses.is_on_international_duty()
        {
            return None;
        }
        let window = &main.fixture_window;
        let chance = window
            .domestic
            .upcoming
            .iter()
            .chain(&window.continental.upcoming)
            .filter(|f| (1..=42).contains(&(f.date - day).num_days()))
            .any(|f| {
                (f.importance <= 0.55
                    || window
                        .domestic
                        .upcoming
                        .iter()
                        .chain(&window.continental.upcoming)
                        .any(|other| (1..=4).contains(&(f.date - other.date).num_days())))
                    && (side.id == main.id || !side.fixture_window.plays_on(f.date))
            });
        if !chance {
            return None;
        }
        let standard = SeniorStandard::of(main, day);
        main.tactics()
            .positions()
            .iter()
            .copied()
            .filter(|&shirt| {
                if !p.positions.has_position(shirt) || shirt.is_goalkeeper() {
                    return false;
                }
                let form = shirt == p.position()
                    && DevelopmentFormEvidence::senior_trial(p, self.id, day) > 0.0;
                let sessions = p
                    .training_history
                    .session_reports()
                    .rev()
                    .filter(|r| {
                        r.registration == p.registration
                            && r.place.club == Some(self.id)
                            && r.position == shirt
                            && (0..=28).contains(&(day - r.date).num_days())
                    })
                    .take(6);
                let (n, grades) = sessions.fold((0, 0.0), |(n, sum), r| (n + 1, sum + r.grade));
                if !form && (n < 4 || grades < 13.0 * n as f32) {
                    return false;
                }
                let role = SeniorRole::read(p, shirt, main, day);
                role.reading.is_some_and(|r| r.confidence >= 0.20)
                    && role
                        .level(main, shirt)
                        .is_some_and(|l| l.saturating_add(14) >= standard.at(shirt))
            })
            .min_by_key(|&shirt| {
                main.players
                    .iter()
                    .filter(|other| {
                        other.id != p.id
                            && other.positions.has_position(shirt)
                            && !other.player_attributes.is_injured
                    })
                    .count()
            })
    }
}

impl Player {
    fn record_campaign_decision(&mut self, squad: TeamType, day: NaiveDate, action: NextAction) {
        use NextAction::*;
        let owner = self.mind.career.history.owner;
        let mut due = day + Duration::days(7);
        match action {
            Played => {
                self.mind.career.history.home.trial = None;
                self.mind.career.football.role_trial = None;
            }
            ReviewSpell => {
                if let Some(loan) = self.placement_mut() {
                    loan.review_on = loan.review_on.min(due);
                }
            }
            Trial(position) => {
                let h = &mut self.mind.career.history;
                let trial = h.home.trial.get_or_insert(RoleTrial {
                    position,
                    until: day + Duration::days(42),
                    minutes: 0,
                    starts: 0,
                    eligible_at_start: self.happiness.eligible_official_matches_since_join,
                });
                due = trial.until;
                self.mind.career.football.role_trial = Some((position, due));
            }
            ReviewChoice | SeniorReserve | ReviewContract => due = day + Duration::days(21),
            _ => {}
        }
        let c = self.mind.career.history.campaign.as_mut().unwrap();
        if c.decision
            .is_some_and(|d| d.action == action && d.due > day)
        {
            return;
        }
        c.reviewed = Some(day);
        c.decision = Some(Decision { action, due });
        let (decision, grounds) = action.grounds();
        LoanLook::review(day, owner, squad, self, decision, grounds, Some(due));
    }
}
