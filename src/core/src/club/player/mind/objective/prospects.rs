use super::{
    Action, CareerComparison, CareerMind, Deliberation, GoalKind, Measure, MindSituation,
    Objective, Player, PlayerSquadStatus,
};
use crate::club::player::lifecycle::RetirementWindow;
use crate::club::player::mind::{ChapterKind, EpochDay, MindClock};
use crate::{
    HappinessEventType, Person, PlayerStatusType, TransferInterestSource, TransferInterestStage,
    TransferSportingFit,
};
use chrono::{Duration, NaiveDate};

impl Player {
    pub(crate) fn mentored_on(&mut self, date: NaiveDate) {
        if !CareerComparison::enabled() {
            return;
        }
        let career = &mut self.mind.career;
        if career
            .football
            .helped_youngster
            .is_some_and(|last| last >= date)
        {
            return;
        }
        career.football.helped_youngster = Some(date);
        if let Some(aim) = &mut career.objective
            && aim.measure == Measure::Mentoring
            && date >= aim.chosen
        {
            aim.progress = aim.progress.saturating_add(1);
        }
    }

    pub(crate) fn review_final_campaign(&mut self, day: NaiveDate, end: NaiveDate, years: u8) {
        if !CareerComparison::enabled() {
            return;
        }
        let final_season = self.contract.is_some()
            && years == 1
            && self.age(day) >= RetirementWindow::of(self).opens
            && self
                .happiness
                .has_recent_event(&HappinessEventType::RetirementConsidering, 180)
            && self
                .mind
                .goals()
                .live()
                .any(|g| g.kind == GoalKind::RetireOnMyTerms);
        self.mind.career.football.farewell = final_season.then_some(end);
    }

    fn continuing_role(&self, date: NaiveDate) -> bool {
        self.has_football_promise(date)
            || self
                .squad_standing_view
                .is_some_and(|s| s.is_first_choice())
                && self.contract.as_ref().is_some_and(|c| {
                    c.expiration >= date + Duration::days(60)
                        && matches!(
                            c.squad_status,
                            PlayerSquadStatus::KeyPlayer | PlayerSquadStatus::FirstTeamRegular
                        )
                })
    }

    pub(crate) fn retirement_with_prospects(&self, date: NaiveDate, ordinary: f32) -> f32 {
        if !CareerComparison::enabled() {
            return ordinary;
        }
        let career = &self.mind.career;
        if career
            .football
            .farewell
            .is_some_and(|end| (end - date).num_days() <= 45)
        {
            if self.continuing_role(date) {
                return ordinary * 0.6;
            }
            return ordinary.max(0.75);
        }
        if career
            .objective
            .is_some_and(|aim| aim.action == Action::Mentor && date <= aim.review)
            && self.mentoring_role(date)
        {
            return ordinary * 0.55;
        }
        // A credible role at another level buys time even without a farewell.
        if self.continuing_role(date) {
            return ordinary * 0.7;
        }
        ordinary
    }

    pub(crate) fn mentoring_role(&self, date: NaiveDate) -> bool {
        self.mind
            .career
            .football
            .helped_youngster
            .is_some_and(|last| (0..=60).contains(&(date - last).num_days()))
            && self.statuses.has(PlayerStatusType::Lrn)
            && self.contract.as_ref().is_some_and(|c| {
                c.expiration >= date
                    && matches!(
                        c.squad_status,
                        PlayerSquadStatus::MainBackupPlayer
                            | PlayerSquadStatus::FirstTeamSquadRotation
                    )
            })
    }

    pub(super) fn consider_invitation(&mut self, s: &MindSituation, date: NaiveDate, club: u32) {
        if !s.is_regular_here()
            || s.appearances_tracked < 12
            || s.recent_rating < 7.0
            || s.is_on_loan
        {
            return;
        }
        let career = &self.mind.career;
        let rose = career.anchors.chapters.iter().any(|c| {
            c.kind == ChapterKind::NewSummit
                && c.league_reputation > 0
                && c.league_reputation.saturating_add(500) <= s.division_reputation
        });
        if !rose {
            return;
        }
        let invitation = self
            .happiness
            .recent_events
            .iter()
            .filter(|e| e.days_ago <= 28)
            .filter_map(|event| {
                let contact = event.transfer_interest()?;
                let buyer = contact.interested_club_id?;
                if buyer == 0
                    || buyer == club
                    || !matches!(
                        contact.interest_stage,
                        TransferInterestStage::BidSubmitted
                            | TransferInterestStage::NegotiationsOpened
                            | TransferInterestStage::TermsAgreed
                    )
                    || !matches!(
                        contact.interest_source,
                        TransferInterestSource::ConfirmedApproach
                            | TransferInterestSource::ContractTalk
                    )
                    || contact.league_reputation_gap < 500 && contact.reputation_gap < 10
                    || matches!(
                        contact.sporting_fit,
                        Some(
                            TransferSportingFit::PoorRoleFit
                                | TransferSportingFit::FinancialFitOnly
                        )
                    )
                {
                    return None;
                }
                let on = date - Duration::days(i64::from(event.days_ago));
                Some((MindClock::day(on), buyer))
            })
            .max();
        if invitation > career.invitation {
            self.mind.career.invitation = invitation;
        }
    }
}

impl CareerMind {
    pub(crate) fn progress_for_review(&self, today: EpochDay) -> f32 {
        let progress = self.improvement();
        let Some((date, _)) = self.invitation else {
            return progress;
        };
        if self
            .anchors
            .dream
            .is_some_and(|d| d.reviewed_on < date && date <= today)
        {
            return progress.max(0.4);
        }
        progress
    }
}

impl Deliberation<'_> {
    pub(super) fn prospects(&self) -> Option<Objective> {
        let p = self.player;
        let career = &p.mind.career;
        if let Some(end) = career.football.farewell
            && !p.continuing_role(self.date)
            && (end - self.date).num_days() <= 120
        {
            let mut aim = self.nominate(
                GoalKind::RetireOnMyTerms,
                Action::Retire,
                Measure::Farewell,
                1,
                0.93,
            );
            aim.review = end.max(self.date + Duration::days(7));
            return Some(aim);
        }
        if self.situation.age >= 30
            && p.mentoring_role(self.date)
            && (p
                .happiness
                .has_recent_event(&HappinessEventType::CoachingCareerInterest, 365)
                || p.mind
                    .goals()
                    .live()
                    .any(|g| g.kind == GoalKind::MoveIntoCoaching))
        {
            return Some(self.nominate(
                GoalKind::MoveIntoCoaching,
                Action::Mentor,
                Measure::Mentoring,
                2,
                0.83,
            ));
        }
        if let Some((at, buyer)) = career.invitation
            && self.club != buyer
            && self.situation.is_regular_here()
            && (0..=28).contains(&(self.date - MindClock::date(at)).num_days())
        {
            let mut aim = self.nominate(
                GoalKind::StepUpToABiggerClub,
                Action::Move,
                Measure::Challenge(buyer),
                1,
                0.8,
            );
            aim.review = MindClock::date(at) + Duration::days(29);
            aim.fallback = Some(Action::Compete);
            return Some(aim);
        }
        None
    }
}
