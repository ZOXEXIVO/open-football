use super::{
    Arrival, HappinessEventType, PlayingTimeFrustrationConfig, PlayingTimeOpportunityContext,
};
use crate::club::player::mind::observation::CareerComparison;
use crate::club::player::mind::{GoalKind, objective::Measure};
use crate::club::player::training::SessionReport;
use crate::{Player, TrainingType};
use chrono::NaiveDate;

/// Later treatment belongs to this registration. Neither squad assignment nor
/// an improved contract changes the circumstances of the original decision.
#[derive(Debug, Copy, Clone, Default, PartialEq)]
pub(crate) struct Treatment {
    pub(crate) established: bool,
    pub(crate) renewed: bool,
    erosion: f32,
    protected: Option<NaiveDate>,
    support: Option<(u32, NaiveDate)>,
    returned: Option<NaiveDate>,
}

impl Arrival {
    pub fn after_search(
        club: u32,
        accepted: NaiveDate,
        observed_since: NaiveDate,
        confirmed: bool,
        alternatives: u16,
        best_alternative: Option<u32>,
        initial_relief: f32,
    ) -> Self {
        Self {
            club,
            accepted,
            registered: accepted,
            observed_since,
            unemployed_since: confirmed.then_some(observed_since),
            alternatives,
            best_alternative,
            initial_relief,
            treatment: Treatment::default(),
        }
    }

    pub fn wants_to_repay(&self, date: NaiveDate) -> bool {
        self.unemployed_since
            .is_some_and(|start| (self.accepted - start).num_days() >= 60)
            && self.patience(date) >= 0.1
    }
    pub(crate) fn patience(&self, date: NaiveDate) -> f32 {
        if date < self.registered || !CareerComparison::enabled() {
            return 0.0;
        }
        let days = (date - self.registered).num_days() as f32;
        let remaining = 2.0_f32.powf(-days / 365.0);
        let role = if self.treatment.established {
            0.20
        } else {
            1.0
        };
        let security = if self.treatment.renewed { 0.30 } else { 1.0 };
        self.initial_relief * remaining * role * security * (1.0 - self.treatment.erosion)
    }

    pub(crate) fn protect_return(&mut self, club: Option<u32>, day: NaiveDate) {
        if club == Some(self.club)
            && day >= self.registered
            && self.treatment.protected.is_none_or(|old| day > old)
        {
            self.treatment.protected = Some(day);
            self.treatment.support = None;
            self.treatment.returned = None;
        }
    }

    pub(crate) fn note_support(&mut self, report: &SessionReport) {
        if report.place.club == Some(self.club)
            && report.coach != 0
            && self.treatment.returned.is_none()
            && matches!(
                report.session,
                TrainingType::Rehabilitation | TrainingType::LightRecovery
            )
            && self
                .treatment
                .protected
                .is_some_and(|start| (0..=60).contains(&(report.date - start).num_days()))
            && self
                .treatment
                .support
                .is_none_or(|(_, last)| report.date > last)
        {
            self.treatment.support = Some((report.coach, report.date));
        }
    }

    pub(crate) fn returned(&mut self, club: u32, day: NaiveDate) {
        if club == self.club
            && self.treatment.returned.is_none()
            && self
                .treatment
                .support
                .is_some_and(|(_, work)| (1..=90).contains(&(day - work).num_days()))
        {
            self.treatment.returned = Some(day);
        }
    }

    fn care(&self, date: NaiveDate) -> f32 {
        let Some(back) = self.treatment.returned.filter(|day| *day <= date) else {
            return 0.0;
        };
        2.0_f32.powf(-(date - back).num_days().max(0) as f32 / 180.0)
    }
}

#[cfg(feature = "career-census")]
#[derive(Debug)]
pub struct ArrivalReview {
    pub salary_satisfaction: f32,
    pub owed: f32,
    pub patience: f32,
    pub renewed: bool,
    pub recovered: bool,
    pub breach: bool,
}

impl Player {
    /// Keep a high-water mark. A replay, a week off or an internal move cannot
    /// turn a long run of eligible omissions into fresh patience.
    pub(crate) fn review_treatment(&mut self, date: NaiveDate) {
        let Some(arrival) = self.happiness.arrival.as_deref() else {
            return;
        };
        if date < arrival.registered {
            return;
        }
        let opp = self.playing_time_opportunity(date);
        let config = PlayingTimeFrustrationConfig::default();
        let status = self.contract.as_ref().map(|c| &c.squad_status);
        let neglect = if opp.can_judge(status, &config, None).is_some() {
            let owed = self.matches_owed(&opp, &config, date);
            let run = f32::from(
                opp.player_left_out_since_join
                    .saturating_add(opp.player_unused_bench_since_join),
            );
            ((owed - 7.0) / 6.0).clamp(0.0, 1.0) * ((run - 10.0) / 10.0).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let broken = self
            .happiness
            .has_recent_event(&HappinessEventType::PromiseBroken, 28);
        if let Some(arrival) = self.happiness.arrival.as_deref_mut() {
            let state = &mut arrival.treatment;
            if !state.established && self.happiness.is_established_starter {
                state.established = true;
                if let Some(aim) = &mut self.mind.career.objective
                    && aim.reason == GoalKind::KeepImproving
                    && aim.measure == Measure::Minutes
                {
                    aim.review = aim.review.min(date);
                }
            }
            state.erosion = state.erosion.max(if broken { 1.0 } else { neglect });
        }
    }

    pub(crate) fn matches_owed(
        &self,
        opportunity: &PlayingTimeOpportunityContext,
        cfg: &PlayingTimeFrustrationConfig,
        date: NaiveDate,
    ) -> f32 {
        let status = self.contract.as_ref().map(|c| &c.squad_status);
        let share = self.own_expected_start_share(status, date);
        let eligible = f32::from(opportunity.eligible_official_matches_since_join);
        eligible * share - opportunity.actual_involvement_score(cfg)
    }

    pub(crate) fn arrival_patience(&self, day: NaiveDate) -> f32 {
        let Some(job) = self.happiness.arrival.as_deref() else {
            return 0.0;
        };
        if self.mind.career.football.closed_on.is_some()
            || self
                .happiness
                .has_recent_event(&HappinessEventType::PromiseBroken, 28)
            || self
                .happiness
                .has_recent_event(&HappinessEventType::SalaryShock, 14)
        {
            return 0.0;
        }
        job.patience(day)
    }

    /// The census uses the role expectations and overrides from private talks.
    #[cfg(feature = "career-census")]
    pub fn arrival_review(&self, day: NaiveDate) -> Option<ArrivalReview> {
        let job = self.happiness.arrival.as_deref()?;
        let opportunity = self.playing_time_opportunity(day);
        Some(ArrivalReview {
            salary_satisfaction: self.happiness.factors.salary_satisfaction,
            owed: self.matches_owed(&opportunity, &PlayingTimeFrustrationConfig::default(), day),
            patience: self.arrival_patience(day),
            renewed: job.treatment.renewed,
            recovered: job.treatment.returned.is_some_and(|d| d <= day),
            breach: self
                .happiness
                .has_recent_event(&HappinessEventType::PromiseBroken, 28),
        })
    }

    /// Convert one ordinary concern to the response used by morale or a talk.
    /// Callers always supply the raw amount, never an already softened factor.
    pub(crate) fn response_to_shortfall(&self, raw: f32, day: NaiveDate) -> f32 {
        if raw >= 0.0 {
            return raw;
        }
        raw * (1.0 - 0.8 * self.arrival_patience(day))
    }

    pub(crate) fn willing_to_wait(&self, date: NaiveDate) -> bool {
        self.arrival_patience(date) >= 0.45
    }

    pub(crate) fn support_at_renewal(&self, day: NaiveDate) -> f32 {
        self.happiness
            .arrival
            .as_deref()
            .map_or(0.0, |job| 3.0 * job.care(day))
    }

    pub(crate) fn coach_support(&self, speaker: u32, day: NaiveDate) -> f32 {
        let Some(job) = self.happiness.arrival.as_deref() else {
            return 0.0;
        };
        if job
            .treatment
            .support
            .is_some_and(|(coach, _)| coach == speaker)
        {
            2.0 * job.care(day)
        } else {
            0.0
        }
    }
}

#[cfg(test)]
impl Arrival {
    pub(crate) fn sole_offer(club: u32, day: NaiveDate) -> Box<Self> {
        Box::new(Self {
            club,
            accepted: day,
            registered: day,
            unemployed_since: None,
            observed_since: day,
            alternatives: 0,
            best_alternative: None,
            initial_relief: 1.0,
            treatment: Treatment::default(),
        })
    }
}

#[cfg(test)]
mod tests;
