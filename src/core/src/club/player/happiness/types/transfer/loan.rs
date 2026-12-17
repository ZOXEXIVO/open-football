use crate::TeamType;
use crate::club::player::PlayerUsage;
use crate::club::player::happiness::{CareerExpectation, PlayingTimeFrustrationConfig};
use crate::club::player::model::LoanDelivery;
use crate::club::player::model::placement::{HomeRole, LoanAssessment, LoanChallenge};
use crate::club::player::model::registration::LoanSpellId;
use crate::club::player::statistics::{AppearanceCompetition, AppearanceContext, LoanReturnCause};
use crate::transfers::loan::LoanOpening;
use crate::{HappinessEventType, Player, PlayerStatistics};
use chrono::NaiveDate;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoanEventKind {
    LoanListingAccepted,
    LoanDevelopmentProgress,
    LoanMinutesConcern,
    LoanRecallDiscussed,
    SettledOnLoan,
    LoanMovePermanentInterest,
    LoanRoleBroken,
    ParentClubSatisfied,
    ParentClubConcerned,
    /// Parent club / player is formally pushing to recall the loan
    /// because it is failing. Stronger than `LoanRecallDiscussed`.
    LoanRecallRequested,
    /// Aggregated monthly development warning — the loan is not helping
    /// the player progress (minutes, role, level, training, no progress).
    LoanDevelopmentConcern,
    /// The spell is over and the parent club has read the record: how
    /// many games he played, how he played in them, and what that is
    /// worth. Emitted once, on the way home. Carries the whole spell —
    /// see [`LoanSpellVerdict`].
    LoanSpellReviewed,
}

impl LoanEventKind {
    pub fn as_i18n_key(&self) -> &'static str {
        match self {
            LoanEventKind::LoanListingAccepted => "loan_kind_listing_accepted",
            LoanEventKind::LoanDevelopmentProgress => "loan_kind_development_progress",
            LoanEventKind::LoanMinutesConcern => "loan_kind_minutes_concern",
            LoanEventKind::LoanRecallDiscussed => "loan_kind_recall_discussed",
            LoanEventKind::SettledOnLoan => "loan_kind_settled",
            LoanEventKind::LoanMovePermanentInterest => "loan_kind_permanent_interest",
            LoanEventKind::LoanRoleBroken => "loan_kind_role_broken",
            LoanEventKind::ParentClubSatisfied => "loan_kind_parent_satisfied",
            LoanEventKind::ParentClubConcerned => "loan_kind_parent_concerned",
            LoanEventKind::LoanRecallRequested => "loan_kind_recall_requested",
            LoanEventKind::LoanDevelopmentConcern => "loan_kind_development_concern",
            LoanEventKind::LoanSpellReviewed => "loan_kind_spell_reviewed",
        }
    }
}

/// What the parent club makes of a finished loan spell.
///
/// Two things decide it, and they are the two things a loan is for:
/// **did he play**, and **how did he play**. Neither is read as a raw
/// count — a fortnight's cover and a full season are not the same
/// denominator — so the minutes axis is the share of the borrower's
/// matches he actually started, and the form axis is his rating against
/// the level he was playing at. A spell too short to judge says so
/// rather than inventing a verdict from three appearances.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoanSpellVerdict {
    /// Played nearly every week and played well. The loan did exactly
    /// what it was sent to do.
    Standout,
    /// A proper run of games at a decent standard. The season the loan
    /// was arranged for.
    Successful,
    /// He played, and the football was unremarkable either way.
    Steady,
    /// He was there, but he was not in the team. Whatever the reason,
    /// the club got no football out of it.
    Peripheral,
    /// A real sample of matches, and he was visibly below the standard
    /// of them.
    Struggled,
    /// Too little of it happened to draw a conclusion — a short spell,
    /// an injury, a January recall.
    Inconclusive,
}

impl LoanSpellVerdict {
    pub fn as_i18n_key(&self) -> &'static str {
        match self {
            LoanSpellVerdict::Standout => "loan_verdict_standout",
            LoanSpellVerdict::Successful => "loan_verdict_successful",
            LoanSpellVerdict::Steady => "loan_verdict_steady",
            LoanSpellVerdict::Peripheral => "loan_verdict_peripheral",
            LoanSpellVerdict::Struggled => "loan_verdict_struggled",
            LoanSpellVerdict::Inconclusive => "loan_verdict_inconclusive",
        }
    }

    pub fn as_token(&self) -> &'static str {
        match self {
            LoanSpellVerdict::Standout => "standout",
            LoanSpellVerdict::Successful => "successful",
            LoanSpellVerdict::Steady => "steady",
            LoanSpellVerdict::Peripheral => "peripheral",
            LoanSpellVerdict::Struggled => "struggled",
            LoanSpellVerdict::Inconclusive => "inconclusive",
        }
    }

    /// True for the verdicts a club reads as the loan having worked.
    /// Used by callers that want the judgement without the wording.
    pub fn is_positive(&self) -> bool {
        matches!(
            self,
            LoanSpellVerdict::Standout | LoanSpellVerdict::Successful
        )
    }

    /// Judge actual official use against the opportunities the player could take.
    pub fn classify(eligible: u16, starts: u16, minutes: u32, rating: Option<f32>) -> Self {
        let share = minutes as f32 / (90.0 * f32::from(eligible.max(1)));
        if eligible < 6 {
            LoanSpellVerdict::Inconclusive
        } else if share < 0.20 && f32::from(eligible) * (1.0 - share) >= 7.0 {
            LoanSpellVerdict::Peripheral
        } else if minutes < 270 {
            LoanSpellVerdict::Inconclusive
        } else {
            match rating {
                Some(r)
                    if r >= 7.05
                        && share >= 0.62
                        && f32::from(starts) >= 0.5 * f32::from(eligible) =>
                {
                    LoanSpellVerdict::Standout
                }
                Some(r) if r >= 6.75 && share >= 0.40 => LoanSpellVerdict::Successful,
                Some(r) if r < 6.30 => LoanSpellVerdict::Struggled,
                _ => LoanSpellVerdict::Steady,
            }
        }
    }
}

/// Why a parent club / player is pushing to recall a loan. Closed enum so
/// the renderer copy stays bounded. The first implementation focuses on
/// `InsufficientMinutes`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoanConcernReason {
    InsufficientMinutes,
    WrongRole,
    LevelTooHigh,
    LevelTooLow,
    TrainingQuality,
    ParentSquadNeed,
}

impl LoanConcernReason {
    pub fn as_i18n_key(&self) -> &'static str {
        match self {
            LoanConcernReason::InsufficientMinutes => "loan_reason_insufficient_minutes",
            LoanConcernReason::WrongRole => "loan_reason_wrong_role",
            LoanConcernReason::LevelTooHigh => "loan_reason_level_too_high",
            LoanConcernReason::LevelTooLow => "loan_reason_level_too_low",
            LoanConcernReason::TrainingQuality => "loan_reason_training_quality",
            LoanConcernReason::ParentSquadNeed => "loan_reason_parent_squad_need",
        }
    }
}

/// Why a young player's loan is judged to be failing development. Several
/// of these can be present at once — the emit site pushes every signal it
/// observed and the renderer surfaces the strongest.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoanDevelopmentConcernReason {
    InsufficientMinutes,
    WrongRole,
    LevelMismatch,
    PoorTrainingEnvironment,
    NoProgress,
    PoorMatchPerformance,
}

impl LoanDevelopmentConcernReason {
    pub fn as_i18n_key(&self) -> &'static str {
        match self {
            LoanDevelopmentConcernReason::InsufficientMinutes => {
                "loan_dev_reason_insufficient_minutes"
            }
            LoanDevelopmentConcernReason::WrongRole => "loan_dev_reason_wrong_role",
            LoanDevelopmentConcernReason::LevelMismatch => "loan_dev_reason_level_mismatch",
            LoanDevelopmentConcernReason::PoorTrainingEnvironment => {
                "loan_dev_reason_poor_training"
            }
            LoanDevelopmentConcernReason::NoProgress => "loan_dev_reason_no_progress",
            LoanDevelopmentConcernReason::PoorMatchPerformance => {
                "loan_dev_reason_poor_performance"
            }
        }
    }
}

#[derive(Debug, Clone)]
pub struct LoanEventContext {
    pub kind: LoanEventKind,
    pub parent_club_id: Option<u32>,
    pub loan_club_id: Option<u32>,
    pub minutes_share: Option<f32>,
    pub permanent_option_present: bool,
    /// Appearances the loanee was expected to have by now.
    pub expected_apps_by_now: Option<u16>,
    /// Appearances the loanee actually has.
    pub actual_apps: Option<u16>,
    /// Shortfall (`expected - actual`), pre-computed for the renderer.
    pub deficit_apps: Option<u16>,
    /// Days elapsed since the loan started.
    pub loan_days_elapsed: Option<u16>,
    /// Single recall reason (recall-request events).
    pub recall_reason: Option<LoanConcernReason>,
    /// Development-failure reasons (development-concern events).
    pub development_reasons: Vec<LoanDevelopmentConcernReason>,
    /// The finished spell, read on the way home. Only
    /// [`LoanEventKind::LoanSpellReviewed`] carries it — every other kind
    /// is reporting on a loan still in progress.
    ///
    /// Captured at the moment of return, because the borrower-season
    /// statistics it is read off are frozen and reset seconds later; the
    /// numbers cannot be recovered from the player afterwards.
    pub spell: Option<LoanSpellRecord>,
}

/// What a player did while he was away. Plain counts plus the verdict
/// they produced, so the renderer never has to re-derive the judgement
/// from the numbers and disagree with the event that carried it.
#[derive(Debug, Clone, Copy)]
pub struct LoanSpellRecord {
    pub verdict: LoanSpellVerdict,
    pub eligible_fixtures: u16,
    pub minutes: u32,
    /// Mean standard of the matches in which he played, weighted by minutes.
    pub playing_standard: Option<f32>,
    pub starts: u16,
    pub appearances: u16,
    pub goals: u16,
    pub assists: u16,
    /// Realistic per-position average rating over the spell. `None` when
    /// he never played, which is not the same as having played badly.
    pub average_rating: Option<f32>,
    pub days: u16,
    /// The other half of the record — and, for a goalkeeper, the whole
    /// of it. Goals and assists describe an outfielder's season; a
    /// keeper's is shut-outs and the ones that went past him.
    pub clean_sheets: u16,
    pub conceded: u16,
    /// He spent the spell in goal.
    ///
    /// Carried on the record rather than looked up later, because
    /// everything that reads a finished spell reads it through this
    /// struct and never sees the player: by the time the report is
    /// rendered he is back at the parent club, and by the time the
    /// paper is set he is a row in an event feed.
    pub is_goalkeeper: bool,
}

impl LoanSpellRecord {
    /// Share of the borrower's matches he started over the spell, 0..1 —
    /// on the same scale as the live rolling share, which the return
    /// itself resets.
    pub fn start_share(&self) -> f32 {
        f32::from(self.starts) / f32::from(self.eligible_fixtures.max(1))
    }

    /// Matches of that season he was there for — the sample behind
    /// [`Self::start_share`]. A fortnight's cover says nothing; a
    /// half-season of not being picked says a great deal.
    pub fn matches_available(&self) -> u8 {
        self.eligible_fixtures.min(u16::from(u8::MAX)) as u8
    }
}

#[derive(Debug, Clone, Default)]
pub struct LoanPerformance {
    pub challenge: Option<LoanChallenge>,
    pub(crate) opening: Option<(LoanSpellId, LoanOpening)>,
    pub statistics: PlayerStatistics,
    pub standard_minutes: f32,
    /// Football already played for the borrower before signing a loan-back.
    pub usage_on_signing: PlayerUsage,
    /// Eligible first-team fixtures under a signed senior role, including omissions.
    pub senior_usage: Option<PlayerUsage>,
    pub last_senior_fixture: Option<NaiveDate>,
    /// Scheduled development football booked outside the official club-spell counters.
    pub development_usage: PlayerUsage,
}

/// Only eligible senior fixtures enter these counters. The aggregate spell
/// below can also include appearances in the academy and reserves.
#[derive(Debug, Clone, Copy)]
pub struct MinutesReview {
    pub role: HomeRole,
    pub discussed: NaiveDate,
    pub reviewed: NaiveDate,
    pub total: PlayerUsage,
    pub subsequent: PlayerUsage,
}

#[derive(Debug, Clone, Copy)]
pub enum LoanReturnReason {
    EndOfSpell,
    Cancellation,
    Release(MinutesReview),
    Recall(MinutesReview),
    Emergency { role: HomeRole, absent: u32 },
}

impl LoanReturnReason {
    pub fn cause(self) -> LoanReturnCause {
        match self {
            Self::EndOfSpell => LoanReturnCause::EndOfSpell,
            Self::Cancellation => LoanReturnCause::Cancellation,
            Self::Release(_) => LoanReturnCause::BorrowerRelease,
            Self::Recall(_) => LoanReturnCause::RecallMinutes,
            Self::Emergency { .. } => LoanReturnCause::RecallEmergency,
        }
    }

    pub fn job(self) -> Option<HomeRole> {
        match self {
            Self::Release(review) | Self::Recall(review) => Some(review.role),
            Self::Emergency { role, .. } => Some(role),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct CompletedLoanSpell {
    pub scheduled_end: Option<NaiveDate>,
    /// Ownership can also change directly, without a return.
    pub returned: Option<LoanReturnReason>,
    pub parent_seq: Option<u32>,
    pub assessment: Option<LoanAssessment>,
    pub registration: u32,
    pub parent_club_id: u32,
    pub borrower_club_id: u32,
    pub started: Option<NaiveDate>,
    pub ended: NaiveDate,
    pub promised_share: Option<f32>,
    pub role_trust: Option<f32>,
    /// Dated evidence of help or unresolved isolation in this dressing room.
    pub settling: Option<f32>,
    pub spell: LoanSpellRecord,
}

/// Shortfall relative to the two independently signed football commitments.
#[derive(Debug, Clone, Copy)]
pub(crate) struct LoanInvolvement {
    pub delivery: Option<LoanDelivery>,
    pub expected_apps: u16,
    pub actual_apps: u16,
    pub minutes_share: f32,
    pub severity: f32,
    pub role_trust: Option<f32>,
}

impl Player {
    pub(crate) fn begin_retained_loan(&mut self) {
        self.happiness.loan_performance = Some(Box::new(LoanPerformance {
            usage_on_signing: PlayerUsage::at_club(self),
            ..Default::default()
        }));
    }

    /// Opportunities at the level promised under this loan, across season boundaries.
    pub fn loan_usage(&self) -> PlayerUsage {
        self.happiness
            .loan_performance
            .as_deref()
            .and_then(|p| p.senior_usage)
            .unwrap_or_else(|| self.prior_loan_role_usage())
    }

    pub(crate) fn official_loan_usage(&self) -> PlayerUsage {
        let current = PlayerUsage::at_club(self);
        self.happiness
            .loan_performance
            .as_deref()
            .map_or(current, |p| current.since(p.usage_on_signing))
    }

    fn prior_loan_role_usage(&self) -> PlayerUsage {
        let Some(loan) = self
            .contract_loan
            .as_ref()
            .filter(|l| l.loan_playing_time.is_some())
        else {
            return self.official_loan_usage();
        };
        let mut usage = self.official_loan_usage();
        // Old loans can have official B-team games in the club ledger.
        for row in self.public_appearances(loan.expiration).filter(|r| {
            r.is_loan
                && r.context.club_id == loan.loan_to_club_id
                && r.context
                    .date
                    .is_some_and(|d| loan.started.is_none_or(|s| d >= s))
                && r.context
                    .competition
                    .is_some_and(|c| c != AppearanceCompetition::Friendly)
                && r.context.team_type.is_some_and(|t| t != TeamType::Main)
        }) {
            usage.eligible = usage.eligible.saturating_sub(row.appearances);
            usage.appearances = usage.appearances.saturating_sub(row.appearances);
            usage.starts = usage.starts.saturating_sub(row.starts.unwrap_or(0));
            usage.minutes = usage.minutes.saturating_sub(row.minutes.unwrap_or(0));
        }
        usage
    }

    pub(crate) fn observe_loan_role_fixture(
        &mut self,
        context: &AppearanceContext,
        eligible: bool,
        appearance: Option<(bool, u16)>,
    ) {
        let Some(date) = context.date else { return };
        let Some(loan) = &self.contract_loan else {
            return;
        };
        let signed = loan.loan_playing_time.is_some();
        if loan.loan_to_club_id != context.club_id
            || context.club_id.is_none()
            || loan.started.is_some_and(|start| date < start)
            || date > loan.expiration
        {
            return;
        }
        let current = self
            .placement()
            .is_some_and(|p| Some(p.id.borrower) == context.club_id);
        if !signed && !current {
            return;
        }
        // Freeze the baseline before official B-team or youth statistics are posted.
        let baseline = signed.then(|| self.loan_usage());
        let performance = self
            .happiness
            .loan_performance
            .get_or_insert_with(Default::default);
        if let Some(previous) = baseline {
            performance.senior_usage.get_or_insert(previous);
        }
        if context.team_type != Some(TeamType::Main)
            || context
                .competition
                .is_none_or(|c| c == AppearanceCompetition::Friendly)
            || (!eligible && appearance.is_none())
            || performance
                .last_senior_fixture
                .is_some_and(|last| last >= date)
        {
            return;
        }
        performance.last_senior_fixture = Some(date);
        if let Some(usage) = &mut performance.senior_usage {
            usage.observe_fixture(appearance);
        }
        if current && let Some(challenge) = &mut performance.challenge {
            challenge.last_fixture = Some(date);
            if let Some(usage) = performance.senior_usage {
                challenge.opportunities = usage;
            } else {
                challenge.opportunities.observe_fixture(appearance);
            }
            challenge.review_selection(date, appearance.is_some_and(|(_, minutes)| minutes > 0));
            if challenge.parent.usage_review.is_some_and(|at| {
                challenge.opportunities.eligible >= at.baseline.eligible.saturating_add(3)
            }) {
                challenge.review_on = challenge.review_on.min(date);
            }
        }
    }

    pub(crate) fn can_judge_loan(
        &self,
        date: NaiveDate,
        usage: PlayerUsage,
        status: Option<&crate::PlayerSquadStatus>,
        cfg: &PlayingTimeFrustrationConfig,
        minimum: Option<u16>,
    ) -> Option<f32> {
        let start = self.contract_loan.as_ref()?.started;
        let mut opportunity = self.playing_time_opportunity(date);
        if let Some(start) = start {
            opportunity.days_since_join = (date - start).num_days().max(0);
        }
        opportunity.eligible_official_matches_since_join = usage.eligible;
        opportunity.can_judge(status, cfg, minimum)
    }

    pub(crate) fn observe_loan_review(
        &self,
        date: NaiveDate,
        read: Option<LoanInvolvement>,
        stage: &'static str,
    ) {
        use crate::club::player::model::assurance::{AssuranceObservation, LoanReview};
        if let Some(reader) = AssuranceObservation::reader() {
            reader.loan(
                self,
                date,
                read.map(|r| LoanReview {
                    expected_appearances: r.expected_apps,
                    actual_appearances: r.actual_apps,
                    minutes_share: r.minutes_share,
                    severity: r.severity,
                    role_trust: r.role_trust,
                }),
                stage,
            );
        }
    }

    pub(crate) fn loan_involvement(&self, date: NaiveDate) -> Option<LoanInvolvement> {
        let loan = self.contract_loan.as_ref()?;
        let usage = self.loan_usage();
        if usage.eligible == 0 {
            return None;
        }
        let start = loan.started?;
        let cfg = PlayingTimeFrustrationConfig::default();
        let role = loan.loan_playing_time.as_ref();
        let status = role.map(|r| &r.status);
        let grace = self.can_judge_loan(date, usage, status, &cfg, loan.loan_min_appearances)?;
        let eligible = f32::from(usage.eligible);
        let actual_apps = usage.appearances;
        let delivered = usage.minutes as f32 / 90.0;
        let expected_apps = loan.loan_min_appearances.map_or(0, |target| {
            let due = if date >= loan.expiration {
                target
            } else {
                // Imported clauses without a fixture projection assume one game per week.
                let fixtures = loan.loan_expected_fixtures.map_or_else(
                    || ((loan.expiration - start).num_days() as f32 / 7.0).max(1.0),
                    |n| f32::from(n.max(1)),
                );
                (f32::from(target) * (eligible / fixtures).min(1.0)).floor() as u16
            };
            due.min(usage.eligible)
        });
        let share = delivered / eligible;
        let shared_debt = self
            .decision_history
            .recruitment_pledges
            .iter()
            .rev()
            .find(|p| {
                p.shared_loan_role
                    && Some(p.pitch.club_id) == loan.loan_to_club_id
                    && Some(p.signed_on) == loan.started
            })
            .and_then(|p| p.shared_start_debt());
        let delivery = usage.delivery(role.map(|r| r.share));
        let expected_football = delivery.map_or(0.0, |d| d.due as f32 / 90.0);
        let mut role_debt = delivery.map_or(0.0, |d| d.missed as f32 / 90.0);
        if let Some(start_debt) = shared_debt {
            role_debt = role_debt.max(start_debt);
        }
        let owed = role_debt.max(f32::from(expected_apps.saturating_sub(actual_apps)));
        let career_stake = CareerExpectation::of(self, status, date).stake;
        let severity = cfg.owed_severity(owed) * grace * career_stake;
        let role_trust = role.map(|r| {
            let assurance = cfg.owed_severity(eligible * r.share) * grace;
            let role_football = if role_debt > 0.0 {
                expected_football - role_debt
            } else {
                delivered
            };
            assurance
                * ((role_football / eligible / r.share.max(0.01) - 0.9) / 0.3).clamp(-1.0, 1.0)
        });
        Some(LoanInvolvement {
            delivery,
            expected_apps,
            actual_apps,
            minutes_share: share,
            severity,
            role_trust,
        })
    }

    pub fn loan_spell_record(&self, date: NaiveDate) -> LoanSpellRecord {
        let h = &self.happiness;
        let played = h.loan_performance.as_deref();
        let usage = self.official_loan_usage();
        let youth = played.map(|p| p.development_usage).unwrap_or_default();
        let minutes = usage.minutes.saturating_add(youth.minutes);
        let eligible = usage.eligible.saturating_add(youth.eligible);
        let starts = usage.starts.saturating_add(youth.starts);
        let appearances = usage.appearances.saturating_add(youth.appearances);
        let days = self
            .contract_loan
            .as_ref()
            .and_then(|loan| loan.started)
            .map_or(0, |start| (date - start).num_days())
            .clamp(0, i64::from(u16::MAX)) as u16;
        let position = self.position();
        let rating = played.and_then(|p| {
            let rating = p
                .statistics
                .average_rating_realistic(position.position_group());
            (minutes >= 270 && rating > 0.0).then_some(rating)
        });
        let verdict = LoanSpellVerdict::classify(eligible, starts, minutes, rating);
        LoanSpellRecord {
            verdict,
            eligible_fixtures: eligible,
            starts,
            appearances,
            minutes,
            playing_standard: played
                .filter(|_| minutes > 0)
                .map(|p| p.standard_minutes / minutes as f32),
            average_rating: rating,
            days,
            goals: played.map_or(0, |p| p.statistics.goals),
            assists: played.map_or(0, |p| p.statistics.assists),
            clean_sheets: played.map_or(0, |p| p.statistics.clean_sheets),
            conceded: played.map_or(0, |p| p.statistics.conceded),
            is_goalkeeper: position.is_goalkeeper(),
        }
    }

    pub(crate) fn return_job(&self, owner: u32, day: NaiveDate) -> Option<HomeRole> {
        self.statistics_history
            .completed_loans
            .last()
            .filter(|s| s.parent_club_id == owner && s.ended == day)?
            .returned?
            .job()
    }

    pub(crate) fn close_loan_evidence(
        &mut self,
        borrower_club_id: u32,
        date: NaiveDate,
    ) -> Option<LoanSpellRecord> {
        let loan = self.contract_loan.as_ref()?;
        let parent_club_id = loan.loan_from_club_id.unwrap_or(0);
        if let Some(last) = self.statistics_history.completed_loans.last()
            && last.registration == self.registration
            && last.borrower_club_id == borrower_club_id
            && last.parent_club_id == parent_club_id
            && last.started == loan.started
            && last.ended == date
        {
            return Some(last.spell);
        }
        let involvement = self.loan_involvement(date);
        self.observe_loan_review(date, involvement, "spell_closed");
        let record = CompletedLoanSpell {
            scheduled_end: Some(loan.expiration),
            returned: None,
            parent_seq: None,
            assessment: self.assess_placement(date),
            registration: self.registration,
            parent_club_id,
            borrower_club_id,
            started: loan.started,
            ended: date,
            promised_share: loan.loan_playing_time.as_ref().map(|r| r.share),
            role_trust: involvement.and_then(|read| read.role_trust),
            settling: self.current_loan_adjustment(date),
            spell: self.loan_spell_record(date),
        };
        let usage = self.loan_usage();
        let missed = if date >= loan.expiration {
            loan.loan_min_appearances
                .is_some_and(|minimum| usage.appearances < minimum.min(usage.eligible))
        } else {
            involvement.is_some_and(|v| v.actual_apps < v.expected_apps)
        };
        self.mind.career.history.returned(&record, missed);
        self.statistics_history.completed_loans.push(record);
        Some(record.spell)
    }

    pub(crate) fn current_loan_adjustment(&self, date: NaiveDate) -> Option<f32> {
        let start = self.contract_loan.as_ref()?.started?;
        let days = (date - start).num_days().clamp(0, 42) as u16;
        if days < 7 {
            return None;
        }
        let recent = |kind| self.happiness.has_recent_event(&kind, days);
        let help = self
            .decision_history
            .last_mentoring_session
            .filter(|(on, _, _)| {
                *on >= start && (0..=i64::from(days)).contains(&(date - *on).num_days())
            })
            .map(|(_, _, help)| help);
        let coached = self.decision_history.recruitment_pledges.iter().any(|r| {
            r.signed_on >= start
                && r.last_coaching_day
                    .is_some_and(|on| (0..=i64::from(days)).contains(&(date - on).num_days()))
        });
        let isolated = recent(HappinessEventType::FeelingIsolated);
        if isolated && help != Some(true) && !coached {
            Some(-1.0)
        } else if recent(HappinessEventType::SettledIntoSquad)
            || recent(HappinessEventType::AdaptationBreakthrough)
            || help == Some(true)
            || coached
        {
            Some(if isolated { 0.15 } else { 0.7 })
        } else {
            help.map(|_| -0.5)
        }
    }

    pub(crate) fn previous_loan_adjustment(&self, borrower: u32, day: NaiveDate) -> Option<f32> {
        if self
            .contract_loan
            .as_ref()
            .is_some_and(|l| l.loan_to_club_id == Some(borrower))
        {
            return self.current_loan_adjustment(day);
        }
        CompletedLoanSpell::previous_adjustment(
            &self.statistics_history.completed_loans,
            borrower,
            day,
        )
    }

    pub(crate) fn borrower_role_trust(&self, borrower: u32, date: NaiveDate) -> f32 {
        if self
            .contract_loan
            .as_ref()
            .is_some_and(|l| l.loan_to_club_id == Some(borrower))
            && let Some(trust) = self.loan_involvement(date).and_then(|r| r.role_trust)
        {
            return trust;
        }
        self.statistics_history
            .completed_loans
            .iter()
            .rev()
            .filter(|record| record.borrower_club_id == borrower)
            .find_map(|record| record.role_trust)
            .unwrap_or(0.0)
    }
}

impl CompletedLoanSpell {
    pub(crate) fn previous_adjustment(
        records: &[Self],
        borrower: u32,
        day: NaiveDate,
    ) -> Option<f32> {
        let spell = records
            .iter()
            .rev()
            .find(|r| r.borrower_club_id == borrower)?;
        let age = (day - spell.ended).num_days();
        (0..730)
            .contains(&age)
            .then_some(spell.settling? * (1.0 - age as f32 / 730.0))
    }
}

impl LoanEventContext {
    pub fn new(kind: LoanEventKind) -> Self {
        Self {
            kind,
            parent_club_id: None,
            loan_club_id: None,
            minutes_share: None,
            permanent_option_present: false,
            expected_apps_by_now: None,
            actual_apps: None,
            deficit_apps: None,
            loan_days_elapsed: None,
            recall_reason: None,
            development_reasons: Vec::new(),
            spell: None,
        }
    }

    pub fn with_parent_club(mut self, id: u32) -> Self {
        self.parent_club_id = Some(id);
        self
    }
    pub fn with_loan_club(mut self, id: u32) -> Self {
        self.loan_club_id = Some(id);
        self
    }
    pub fn with_minutes_share(mut self, share: f32) -> Self {
        self.minutes_share = Some(share);
        self
    }
    pub fn with_permanent_option(mut self, present: bool) -> Self {
        self.permanent_option_present = present;
        self
    }
    pub fn with_expected_apps(mut self, apps: u16) -> Self {
        self.expected_apps_by_now = Some(apps);
        self
    }
    pub fn with_actual_apps(mut self, apps: u16) -> Self {
        self.actual_apps = Some(apps);
        self
    }
    pub fn with_deficit_apps(mut self, deficit: u16) -> Self {
        self.deficit_apps = Some(deficit);
        self
    }
    pub fn with_loan_days_elapsed(mut self, days: u16) -> Self {
        self.loan_days_elapsed = Some(days);
        self
    }
    pub fn with_recall_reason(mut self, reason: LoanConcernReason) -> Self {
        self.recall_reason = Some(reason);
        self
    }
    pub fn with_development_reason(mut self, reason: LoanDevelopmentConcernReason) -> Self {
        if !self.development_reasons.contains(&reason) {
            self.development_reasons.push(reason);
        }
        self
    }
    pub fn with_spell(mut self, spell: LoanSpellRecord) -> Self {
        self.spell = Some(spell);
        self
    }
}

#[cfg(test)]
mod tests {
    use super::LoanSpellVerdict;

    /// A season on loan playing every week and playing well is the
    /// verdict the whole loan was arranged to produce.
    #[test]
    fn a_full_season_played_well_reads_as_a_standout_spell() {
        assert_eq!(
            LoanSpellVerdict::classify(38, 32, 2950, Some(7.21)),
            LoanSpellVerdict::Standout
        );
    }

    /// The same rating off a bench career is not a good loan. The club
    /// sent him out to play, and he did not play.
    #[test]
    fn a_good_rating_off_three_starts_is_not_a_successful_loan() {
        assert_eq!(
            LoanSpellVerdict::classify(38, 3, 340, Some(7.30)),
            LoanSpellVerdict::Peripheral
        );
    }

    /// A real run of games clearly below the standard of them.
    #[test]
    fn a_regular_who_played_badly_reads_as_a_struggle() {
        assert_eq!(
            LoanSpellVerdict::classify(32, 24, 2170, Some(6.05)),
            LoanSpellVerdict::Struggled
        );
    }

    /// Six weeks of emergency cover tells nobody anything, however the
    /// six weeks went — the sample is the problem, not the football.
    #[test]
    fn a_spell_too_short_to_read_says_so() {
        assert_eq!(
            LoanSpellVerdict::classify(4, 4, 360, Some(7.40)),
            LoanSpellVerdict::Inconclusive
        );
        assert_eq!(
            LoanSpellVerdict::classify(2, 1, 100, None),
            LoanSpellVerdict::Inconclusive
        );
    }

    /// …but a short spell he played every game of did tell them
    /// something, and the appearance count is what says so.
    #[test]
    fn a_short_spell_he_played_every_game_of_is_still_readable() {
        assert_eq!(
            LoanSpellVerdict::classify(8, 8, 720, Some(7.10)),
            LoanSpellVerdict::Standout
        );
    }

    /// The rate is per eligible fixture, so a half-season regular and a full-season
    /// regular reach the same verdict off very different raw counts.
    #[test]
    fn the_minutes_axis_is_a_rate_not_a_count() {
        let half = LoanSpellVerdict::classify(18, 15, 1440, Some(6.85));
        let full = LoanSpellVerdict::classify(36, 30, 2880, Some(6.85));

        assert_eq!(half, LoanSpellVerdict::Successful);
        assert_eq!(half, full);
    }
}
