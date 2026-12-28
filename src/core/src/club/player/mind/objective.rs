//! One personal next step. A target by itself promises no playing time.
use super::observation::CareerComparison;
use super::{
    CareerArc, CareerMind, CareerPlan, CareerPlanner, GoalKind, GoalOrigin, MindClock,
    MindSituation,
};
use crate::PlayerPositionType;
mod competition;
mod football;
pub(crate) use football::{Extension, Priorities};
mod international;
pub mod loans;
mod personal;
mod placement;
mod prospects;
use crate::club::player::development::SkillKey;
use crate::club::player::events::{MatchOutcome, MatchParticipation};
use crate::club::player::model::ManagerPromiseKind;
use crate::transfers::deal::pitch::PitchClaim;
use crate::{Player, PlayerSquadStatus, PlayerStatusType, PrivateTalkReason};
use chrono::{Duration, NaiveDate};
pub use international::InternationalEvidence;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    SeekAssessment,
    Compete,
    PlayForSelection(Option<PlayerPositionType>),
    TryRole(PlayerPositionType),
    Practise(SkillKey),
    SeekPlacement,
    DiscussRole,
    DiscussRegistration,
    DiscussLeadership,
    Settle,
    ReturnHome,
    FinishCampaign,
    LeadRecovery,
    EarnHonour,
    SeekSupport,
    Renew,
    Move,
    Mentor,
    Retire,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Measure {
    Minutes,
    Starts(PlayerPositionType),
    Work(SkillKey),
    CallUp,
    Caps,
    Tournament,
    Registration,
    Promotion,
    Honours,
    Captaincies,
    ContractDays,
    Contacts,
    Mentoring,
    Challenge(u32),
    Farewell,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Objective {
    pub reason: GoalKind,
    pub plan: Option<CareerArc>,
    pub club: u32,
    pub action: Action,
    pub measure: Measure,
    pub baseline: u32,
    pub progress: u32,
    pub target: u32,
    pub chosen: NaiveDate,
    pub review: NaiveDate,
    pub fallback: Option<Action>,
    pub strength: f32,
}

/// Only the preference needed to judge a proposed role leaves the mind.
/// The player's private evidence and conversations stay with him.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OfferPriority {
    FirstMinutes,
    RegularFootball,
    ContinentalPlace,
    FinishCampaign(NaiveDate),
    LeadRecovery,
    FirstHonour,
    SettleAt(u32),
    ReturnHome,
    Leadership,
    BeforeSelection {
        on: NaiveDate,
        position: Option<PlayerPositionType>,
    },
    StartingRole(PlayerPositionType),
}

/// Observations since this registration. These are personal tests, separate
/// from the club's assessment of the player and from its promises.
#[derive(Clone, Copy, Debug, Default)]
pub struct FootballEvidence {
    pub senior_opening: bool,
    pub minutes: u32,
    pub starts_in_goal: u16,
    pub continental_exclusions: u8,
    pub relegated: Option<NaiveDate>,
    pub deputy_win: Option<NaiveDate>,
    pub lost_captaincy: Option<NaiveDate>,
    pub isolated_since: Option<NaiveDate>,
    pub helped_youngster: Option<NaiveDate>,
    pub farewell: Option<NaiveDate>,
    pub role_trial: Option<(PlayerPositionType, NaiveDate)>,
    pub closed_on: Option<NaiveDate>,
    pub weakness: Option<(SkillKey, u8, NaiveDate)>,
}

impl FootballEvidence {
    fn observe(&mut self, game: &MatchOutcome<'_>) {
        self.minutes = self
            .minutes
            .saturating_add(u32::from(game.stats.minutes_played));
        if game.slot == Some(PlayerPositionType::Goalkeeper)
            && matches!(game.participation, MatchParticipation::Starter)
        {
            self.starts_in_goal = self.starts_in_goal.saturating_add(1);
        }
        let line = game.stats;
        let problem = if game.slot == Some(PlayerPositionType::Goalkeeper)
            && (line.zone_stats.gk_failed_claims_to_shot > 0
                || line.zone_stats.gk_failed_claims_to_goal > 0)
        {
            SkillKey::GkHandling
        } else if line.crosses_attempted >= 5 && line.crosses_completed == 0 {
            SkillKey::Crossing
        } else if line.passes_attempted >= 15 && line.passes_completed * 2 < line.passes_attempted {
            SkillKey::Passing
        } else if line.errors_leading_to_shot + line.errors_leading_to_goal > 0 {
            SkillKey::Concentration
        } else {
            return;
        };
        let prior = self.weakness.filter(|(skill, _, at)| {
            *skill == problem && (0..=56).contains(&(game.date - *at).num_days())
        });
        self.weakness = Some((
            problem,
            prior.map_or(1, |(_, n, at)| n.saturating_add(u8::from(at < game.date))),
            game.date,
        ));
    }
}

impl Objective {
    pub(crate) fn accepts_placement(self) -> bool {
        self.action == Action::SeekPlacement
            || self.action == Action::Move && self.fallback == Some(Action::SeekPlacement)
    }

    pub fn priority(self) -> Option<OfferPriority> {
        if matches!(self.action, Action::Move | Action::SeekPlacement)
            && self.measure == Measure::Minutes
            && self.target >= 180
        {
            return Some(OfferPriority::RegularFootball);
        }
        if self.reason == GoalKind::StayAtThisClub
            && matches!(self.measure, Measure::Minutes | Measure::Starts(_))
        {
            return None;
        }
        if let Action::PlayForSelection(position) = self.action {
            return Some(OfferPriority::BeforeSelection {
                on: self.review,
                position,
            });
        }
        match self.measure {
            Measure::Promotion if self.action == Action::LeadRecovery => {
                Some(OfferPriority::LeadRecovery)
            }
            Measure::Promotion => Some(OfferPriority::FinishCampaign(self.review)),
            Measure::Honours => Some(OfferPriority::FirstHonour),
            Measure::Captaincies if self.action == Action::Renew => Some(OfferPriority::Leadership),
            Measure::ContractDays if self.action == Action::Settle => {
                Some(OfferPriority::SettleAt(self.club))
            }
            Measure::ContractDays if self.action == Action::ReturnHome => {
                Some(OfferPriority::ReturnHome)
            }
            Measure::Registration => Some(OfferPriority::ContinentalPlace),
            Measure::Minutes if self.target == 1 => Some(OfferPriority::FirstMinutes),
            Measure::Starts(role) => Some(OfferPriority::StartingRole(role)),
            _ => None,
        }
    }

    pub fn request(self) -> Option<PrivateTalkReason> {
        match self.action {
            Action::SeekAssessment | Action::Practise(_) => Some(PrivateTalkReason::Development),
            Action::DiscussRegistration => Some(PrivateTalkReason::ContinentalRegistration),
            Action::DiscussRole => Some(PrivateTalkReason::TacticalRole),
            Action::SeekPlacement | Action::Move => Some(PrivateTalkReason::TransferStatus),
            Action::Renew | Action::DiscussLeadership if self.measure == Measure::Captaincies => {
                Some(PrivateTalkReason::CaptaincyOrStatus)
            }
            Action::Renew | Action::ReturnHome => Some(PrivateTalkReason::Contract),
            Action::SeekSupport => Some(PrivateTalkReason::SettlingIn),
            _ => None,
        }
    }

    fn keep(self, next: Option<Self>, today: NaiveDate) -> bool {
        if self.progress >= self.target || today >= self.review {
            return false;
        }
        next.is_none_or(|other| {
            (self.action == other.action && self.measure == other.measure)
                || other.strength < self.strength + CareerPlan::SWITCH_MARGIN
        })
    }
}

impl CareerMind {
    pub(crate) fn new_registration(&mut self) {
        if let Some(aim) = self.objective {
            self.history.remember_target(aim);
        }
        self.objective = None;
        self.football = FootballEvidence::default();
    }

    pub(crate) fn continental_review(&mut self, admitted: bool) {
        if !CareerComparison::enabled() {
            return;
        }
        if admitted {
            self.football.continental_exclusions = 0;
            if self
                .objective
                .is_some_and(|aim| aim.measure == Measure::Registration)
            {
                self.objective = None;
            }
        } else {
            self.football.continental_exclusions =
                self.football.continental_exclusions.saturating_add(1);
        }
    }

    pub(crate) fn observe_football(&mut self, game: &MatchOutcome<'_>) -> bool {
        if !CareerComparison::enabled() || game.is_friendly || !self.history.football.new_game(game)
        {
            return false;
        }
        if let Some(aim) = self.objective {
            self.history.remember_target(aim);
        }
        self.football.observe(game);
        if game.club_id == self.history.owner {
            self.history
                .played_senior_minutes(game.stats.minutes_played);
        }
        for access in [&mut self.history.home, &mut self.history.away] {
            if access.club == game.club_id
                && let Some(trial) = &mut access.trial
            {
                trial.played(game);
            }
        }
        if let Some(aim) = &mut self.objective
            && aim.club == game.club_id
            && game.date >= aim.chosen
        {
            aim.progress = aim.progress.saturating_add(aim.measure.credit(game));
        }
        true
    }

    pub(crate) fn route_closed(&mut self, date: NaiveDate) {
        if !CareerComparison::enabled() {
            return;
        }
        self.football.closed_on = Some(date);
        if let Some(current) = &mut self.objective
            && matches!(current.measure, Measure::Minutes | Measure::Starts(_))
        {
            current.review = current.review.min(date);
        }
    }

    pub(crate) fn trial_in_progress(&self, date: NaiveDate) -> bool {
        self.objective.is_some_and(|aim| {
            matches!(aim.action, Action::TryRole(_))
                && date < aim.review
                && self.football.closed_on.is_none()
        })
    }
}

struct Deliberation<'a> {
    player: &'a Player,
    situation: &'a MindSituation,
    club: u32,
    date: NaiveDate,
}

impl Deliberation<'_> {
    fn nominate(
        &self,
        reason: GoalKind,
        action: Action,
        measure: Measure,
        target: u32,
        strength: f32,
    ) -> Objective {
        let career = &self.player.mind.career;
        let baseline = match measure {
            Measure::Minutes => career.football.minutes,
            Measure::Starts(PlayerPositionType::Goalkeeper) => {
                u32::from(career.football.starts_in_goal)
            }
            _ => 0,
        };
        Objective {
            reason,
            action,
            measure,
            target,
            baseline,
            plan: career.plan.map(|plan| plan.arc),
            club: self.club,
            chosen: self.date,
            review: self.date + Duration::days(42),
            progress: 0,
            strength: strength
                .max(self.player.mind.pressure_of(reason))
                .clamp(0.0, 1.0),
            fallback: None,
        }
    }

    fn football(&self) -> Option<Objective> {
        let p = self.player;
        let facts = p.mind.career.football;
        let s = self.situation;
        let plan = p.mind.career.plan;
        let wants_minutes = p.mind.goals().live().any(|g| {
            matches!(
                g.kind,
                GoalKind::PlayFirstTeamFootball | GoalKind::WinBackMyPlace | GoalKind::GoOutOnLoan
            )
        });
        let model = p.example_for(self.date);
        let opening = model.is_some()
            || p.same_route(self.club, self.date)
            || p.happiness.arrival.as_deref().is_some_and(|job| {
                job.club == self.club
                    && job.initial_relief >= 0.5
                    && (self.date - job.registered).num_days() < 365
            })
            || facts.senior_opening
            || facts.role_trial.is_some_and(|(_, until)| until > self.date)
            || p.has_football_promise(self.date)
            || s.has_squad_view() && !s.is_first_choice()
            || plan.is_some_and(|a| {
                matches!(
                    a.arc,
                    CareerArc::BreakThroughHere | CareerArc::ClaimMyPlace | CareerArc::ProveOnLoan
                )
            });
        if !opening && !wants_minutes && facts.closed_on.is_none() {
            return None;
        }
        if let Some(date) = facts.closed_on.filter(|date| *date <= self.date) {
            let mut choice = self.nominate(
                GoalKind::PlayFirstTeamFootball,
                Action::SeekPlacement,
                Measure::Minutes,
                90,
                0.8,
            );
            choice.review = (date + Duration::days(14)).max(self.date + Duration::days(7));
            choice.fallback = Some(Action::Compete);
            return Some(choice);
        }
        if let Some((skill, n, last)) = facts.weakness
            && n >= 3
            && (0..=42).contains(&(self.date - last).num_days())
            && p.has_football_promise(self.date)
        {
            let mut aim = self.nominate(
                GoalKind::KeepImproving,
                Action::Practise(skill),
                Measure::Work(skill),
                4,
                0.92,
            );
            aim.fallback = Some(Action::SeekAssessment);
            return Some(aim);
        }
        if let Some((position, review)) = p.accepted_trial(self.date) {
            let mut trial = self.nominate(
                GoalKind::PlayInMyBestRole,
                Action::TryRole(position),
                Measure::Starts(position),
                2,
                0.9,
            );
            trial.review = review;
            trial.fallback = Some(Action::DiscussRole);
            return Some(trial);
        }
        if p.same_route(self.club, self.date) {
            return Some(self.nominate(
                GoalKind::PlayFirstTeamFootball,
                Action::SeekAssessment,
                Measure::Minutes,
                90,
                0.70,
            ));
        }
        if let Some(example) = model
            && !s.is_regular_here()
        {
            return Some(self.nominate(
                GoalKind::KeepImproving,
                Action::Practise(example.skill),
                Measure::Work(example.skill),
                5,
                example.remaining(self.date),
            ));
        }
        self.compete()
    }

    fn compete(&self) -> Option<Objective> {
        let p = self.player;
        let s = self.situation;
        let facts = p.mind.career.football;
        if let Some(job) = p.happiness.arrival.as_deref()
            && job.club == self.club
            && job.initial_relief >= 0.5
            && (0..365).contains(&(self.date - job.registered).num_days())
        {
            if job.treatment.established {
                return Some(self.nominate(
                    GoalKind::WinTheManagersTrust,
                    Action::Compete,
                    Measure::Starts(p.position()),
                    4,
                    0.6,
                ));
            }
            if p.willing_to_wait(self.date) && !p.position().is_goalkeeper() {
                return Some(self.nominate(
                    GoalKind::KeepImproving,
                    Action::Compete,
                    Measure::Minutes,
                    90,
                    0.55,
                ));
            }
        }
        if s.is_regular_here() {
            return None;
        }
        if s.age <= 23
            && s.heart_club != 0
            && s.heart_club != self.club
            && s.has_squad_view()
            && s.pecking_rank <= 2
            && (1..450).contains(&facts.minutes)
        {
            let position = p.position();
            let mut choice = self.nominate(
                GoalKind::WinBackMyPlace,
                Action::Compete,
                Measure::Starts(position),
                3,
                0.72,
            );
            choice.fallback = Some(Action::DiscussRole);
            return Some(choice);
        }
        let first = facts.minutes == 0 && !p.made_senior_debut && s.age <= 21;
        let keeper = p.position().is_goalkeeper();
        let mut aim = if keeper {
            self.nominate(
                GoalKind::WinBackMyPlace,
                Action::Compete,
                Measure::Starts(PlayerPositionType::Goalkeeper),
                3,
                0.6,
            )
        } else if first {
            self.nominate(
                GoalKind::PlayFirstTeamFootball,
                Action::SeekAssessment,
                Measure::Minutes,
                1,
                0.55,
            )
        } else {
            self.nominate(
                GoalKind::PlayFirstTeamFootball,
                Action::Compete,
                Measure::Minutes,
                180,
                0.45,
            )
        };
        if s.has_squad_view() && !s.is_first_choice() && !s.is_on_loan && s.contract_days_left > 90
        {
            aim.fallback = Some(Action::SeekPlacement);
        }
        Some(aim)
    }

    fn continental(&self) -> Option<Objective> {
        let mind = &self.player.mind;
        if mind.career.football.continental_exclusions < 2 {
            return None;
        }
        let goal = mind.goals().live().find(|g| {
            matches!(
                g.kind,
                GoalKind::PlayContinentalFootball | GoalKind::PlayInLibertadores
            )
        })?;
        let mut aim = self.nominate(
            goal.kind,
            Action::DiscussRegistration,
            Measure::Registration,
            1,
            0.88,
        );
        aim.fallback = Some(Action::SeekPlacement);
        Some(aim)
    }

    fn choose(&self) -> Option<Objective> {
        let competition = self.competition();
        let personal = self.personal();
        let prospects = self.prospects();
        let international = self.international();
        let senior = self.situation.considers_senior_football()
            && self.player.can_seek_football_move(self.date);
        let access = if senior {
            self.access()
        } else {
            self.academy_role()
        };
        let placement = if senior { self.placement() } else { None };
        let best = [
            access.or_else(|| if senior { self.football() } else { None }),
            self.continental(),
            international,
            placement,
            competition,
            personal,
            prospects,
        ]
        .into_iter()
        .flatten()
        .max_by(|a, b| a.strength.total_cmp(&b.strength));
        if let Some(current) = self.player.mind.career.objective
            && current.club == self.club
            && (!matches!(
                current.measure,
                Measure::CallUp | Measure::Caps | Measure::Tournament
            ) || international.is_some_and(|aim| aim.measure == current.measure))
            && (!matches!(current.measure, Measure::Minutes | Measure::Starts(_))
                || access.map_or(senior, |next| {
                    next.action == current.action && next.reason == current.reason
                }))
            && !placement.is_some_and(|next| {
                next.action == Action::DiscussRole && current.action != next.action
            })
            && (!matches!(current.measure, Measure::Promotion | Measure::Honours)
                || competition.is_some_and(|new| new.action == current.action))
            && (!matches!(
                current.measure,
                Measure::Captaincies | Measure::Contacts | Measure::ContractDays
            ) || personal.is_some_and(|new| new.action == current.action))
            && (!matches!(
                current.measure,
                Measure::Mentoring | Measure::Farewell | Measure::Challenge(_)
            ) || prospects.is_some_and(|new| new.measure == current.measure))
            && current.keep(best, self.date)
        {
            Some(current)
        } else {
            best
        }
    }
}

impl Player {
    pub(crate) fn wants_first_minutes(&self, today: NaiveDate) -> bool {
        CareerComparison::enabled()
            && (MindSituation::SENIOR_AMBITION_AGE..=21).contains(&self.career_age(today))
            && !self.made_senior_debut
            && self.free_agent_state().is_some_and(|history| {
                matches!(
                    history.last_squad_status,
                    PlayerSquadStatus::HotProspectForTheFuture | PlayerSquadStatus::DecentYoungster
                )
            })
    }

    fn has_football_promise(&self, day: NaiveDate) -> bool {
        self.promises.iter().any(|p| {
            p.origin.registration == self.registration
                && p.made_on <= day
                && day <= p.deadline
                && matches!(
                    p.kind,
                    ManagerPromiseKind::StartingRole
                        | ManagerPromiseKind::PlayingTime
                        | ManagerPromiseKind::PreferredPosition
                )
        })
    }

    pub(crate) fn accepted_trial(
        &self,
        date: NaiveDate,
    ) -> Option<(PlayerPositionType, NaiveDate)> {
        if let Some(t) = self.mind.career.history.home.trial
            && t.fixture.is_some()
        {
            return (t.holds(date) && t.started.is_none_or(|d| d <= date))
                .then_some((t.position, t.until));
        }
        let trial = self.mind.career.football.role_trial;
        if trial.is_some_and(|(_, end)| date < end) {
            return trial;
        }
        let pledges = &self.decision_history.recruitment_pledges;
        pledges.iter().rev().find_map(|pledge| {
            if let PitchClaim::PlayPosition(position) = pledge.pitch.claim
                && pledge.registration == self.registration
                && pledge.outcome.is_none()
                && pledge.signed_on <= date
                && date < pledge.pitch.until
                && position != self.position()
            {
                Some((position, pledge.pitch.until))
            } else {
                None
            }
        })
    }

    pub(crate) fn review_objective(
        &mut self,
        situation: &MindSituation,
        date: NaiveDate,
        club: u32,
    ) {
        if !CareerComparison::enabled() || self.is_retired() || club == 0 {
            return;
        }
        self.review_ambitions(situation, date, club);
        self.update_isolation(situation, date);
        self.consider_invitation(situation, date, club);
        if self.mind.career.history.review_window(situation, date)
            && let Some(aim) = &mut self.mind.career.objective
            && aim.accepts_placement()
        {
            aim.review = date;
        }
        let mut choice = Deliberation {
            player: self,
            situation,
            club,
            date,
        }
        .choose();
        if let Some(aim) = &mut choice
            && self.mind.career.history.unresolved.is_some()
            && !situation.is_on_loan
            && matches!(aim.measure, Measure::Minutes | Measure::Starts(_))
        {
            self.mind.career.align_plan(aim, situation, date);
        }
        if choice.is_some_and(Objective::accepts_placement) {
            self.mind.career.history.search_until(date, situation);
        } else if choice
            .is_some_and(|aim| matches!(aim.action, Action::Settle | Action::TryRole(_)))
        {
            self.mind.career.history.pending_window = None;
        }
        if let Some(aim) = choice {
            self.mind.career.history.remember_target(aim);
        }
        self.mind.career.objective = choice;
        if !situation.is_on_loan {
            // Keep the terms of a pending bid through registration. Their
            // original expiry still governs new offers.
            self.mind.career.history.preference = if self.move_is_agreed() {
                self.mind
                    .career
                    .history
                    .preference
                    .filter(|_| self.placement_authorised(date) && self.needs_loan_minutes())
            } else {
                choice.and_then(|aim| self.loan_choice(aim, situation, date))
            };
        }
    }

    pub(crate) fn objective_request(&self, today: NaiveDate) -> Option<PrivateTalkReason> {
        let aim = self.mind.career.objective?;
        let request = aim.request()?;
        if request == PrivateTalkReason::TransferStatus
            && matches!(aim.measure, Measure::Minutes | Measure::Starts(_))
            && !self.can_seek_football_move(today)
        {
            return None;
        }
        if request == PrivateTalkReason::TransferStatus
            && (self.is_on_loan()
                || self.move_is_agreed()
                || self.pending_pre_contract().is_some()
                || self.statuses.has(PlayerStatusType::Bid)
                || self.waits_on_the_window()
                || self.accepted_trial(today).is_some()
                || self
                    .mind
                    .career
                    .history
                    .outreach
                    .is_some_and(|r| today < r.due)
                || self
                    .mind
                    .career
                    .history
                    .answer
                    .is_some_and(|(_, _, review)| today < review))
        {
            return None;
        }
        let mut since = self
            .mind
            .career
            .history
            .answer
            .filter(|_| request == PrivateTalkReason::TransferStatus)
            .map_or(aim.chosen, |(_, _, due)| due.max(aim.chosen));
        if request == PrivateTalkReason::TransferStatus
            && let Some(review) = self.mind.career.history.outreach
        {
            since = since.max(review.due);
        }
        if today < aim.chosen
            || today > aim.review
            || self
                .interactions
                .entries
                .iter()
                .any(|t| t.date >= since && t.topic == request.interaction_topic())
        {
            return None;
        }
        Some(request)
    }
}

impl CareerMind {
    fn align_plan(&mut self, aim: &mut Objective, s: &MindSituation, date: NaiveDate) {
        let arc = match aim.action {
            Action::SeekPlacement => CareerArc::ProveOnLoan,
            Action::Move => CareerArc::StepDownToPlay,
            Action::Settle => CareerArc::SettleAtMyLevel,
            Action::TryRole(_) | Action::Compete => CareerArc::BreakThroughHere,
            _ => return,
        };
        aim.plan = Some(arc);
        if self.plan.is_none_or(|p| p.arc != arc) {
            let mut next = CareerPlan::new(
                arc,
                GoalOrigin::SelfDrive,
                aim.strength,
                MindClock::day(date),
                CareerPlanner::review_days_for(arc, s),
                s.career_runway(),
            );
            next.follows = self.plan.map(|p| p.arc);
            self.plan = Some(next);
        }
    }
}
