use super::{LoanAim, LoanChallenge, LoanSpellId, PlayerUsage, PracticeReport, SkillKey};
use crate::{HappinessEventType, Player, PlayerPositionType};
use chrono::{Duration, NaiveDate};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Intervention {
    AgreeWork,
    Reassess,
    AskForMinutes,
    RequestReport,
    ArrangeSupport,
    AlignDuties,
    Recall,
    AtExpiry,
    Encourage,
    CorrectDuty,
    SeekMatchTest,
    AskToStay,
}

/// A specific place in the senior side over the remaining loan term.
#[derive(Clone, Copy, Debug)]
pub struct HomeRole {
    pub position: PlayerPositionType,
    pub slot: usize,
    pub fixture: NaiveDate,
    pub share: f32,
    pub away_share: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct Discussion {
    pub date: NaiveDate,
    pub baseline: PlayerUsage,
}

#[derive(Clone, Copy, Debug)]
pub struct FollowUp {
    pub date: NaiveDate,
    pub willing: bool,
    pub release: bool,
    pub accepted: Option<HomeRole>,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct ParentReview {
    pub speaker: Option<u32>,
    pub first_speaker: Option<u32>,
    pub borrower: Option<u32>,
    pub last_contact: Option<NaiveDate>,
    pub last_attempt: Option<NaiveDate>,
    pub opening: Option<f32>,
    pub missed: u8,
    pub confidence: f32,
    pub report: Option<PracticeReport>,
    pub received: Option<NaiveDate>,
    pub visited: Option<NaiveDate>,
    pub visit_from: Option<NaiveDate>,
    pub intervention: Option<Intervention>,
    pub partner: Option<u32>,
    pub usage_review: Option<Discussion>,
    pub follow_up: Option<FollowUp>,
}

#[derive(Clone, Copy, Debug)]
pub struct Contact {
    pub id: LoanSpellId,
    pub date: NaiveDate,
    pub speaker: u32,
    pub borrower: Option<u32>,
    pub share: f32,
    pub visited: Option<NaiveDate>,
    pub report: Option<PracticeReport>,
    pub can_recall: bool,
    pub role: Option<HomeRole>,
    pub willing: bool,
    pub support: Option<u32>,
    pub delivered: bool,
    pub arrange_visit: bool,
}

impl LoanChallenge {
    pub(crate) fn review_selection(&mut self, date: NaiveDate, played: bool) {
        if played {
            self.omissions = 0;
        } else {
            self.omissions = self.omissions.saturating_add(1);
            if matches!(self.omissions, 3 | 6 | 9 | 12) {
                self.review_on = self.review_on.min(date);
            }
        }
    }

    pub(crate) fn contact(&mut self, message: Contact) -> Option<Intervention> {
        let day = message.date;
        let old = self.parent;
        if message.id != self.id
            || self.id.expires < day
            || self.id.started.is_some_and(|s| s > day)
            || old.last_attempt.is_some_and(|d| d >= day)
        {
            return None;
        }
        self.parent.last_attempt = Some(day);
        let same = old.speaker == Some(message.speaker);
        if !message.delivered {
            if same && day >= self.review_on {
                self.parent.missed = old.missed.saturating_add(1);
                if self.parent.missed >= 2 {
                    self.parent.confidence = (old.confidence - 0.18).max(0.0);
                }
            }
            return None;
        }
        let first = old.speaker.is_none();
        let change = !first && !same;
        self.parent.speaker = Some(message.speaker);
        self.parent.first_speaker.get_or_insert(message.speaker);
        self.parent.borrower = message.borrower;
        self.parent.last_contact = Some(day);
        self.parent.opening = Some(message.share);
        self.parent.missed = 0;
        if let Some(report) = message.report.filter(|r| {
            r.last_day.is_some_and(|d| {
                d <= day
                    && old
                        .report
                        .and_then(|r| r.last_day)
                        .is_none_or(|last| last < d)
            })
        }) {
            self.parent.report = Some(report);
            self.parent.received = Some(day);
        }
        if let Some(date) = message
            .visited
            .filter(|d| *d <= day && old.visit_from.is_some_and(|start| start < *d))
        {
            self.parent.visited = Some(date);
        }
        self.parent.visit_from = message.arrange_visit.then_some(day);
        let fresh = self.parent.received == Some(day) || old.visited != self.parent.visited;
        self.parent.confidence = if first || change {
            0.6
        } else if fresh {
            (old.confidence + 0.20).min(1.0)
        } else {
            old.confidence
        };
        if !first || day >= self.review_on {
            self.review_on =
                (day + Duration::days(if change { 21 } else { 42 })).min(self.id.expires);
        }
        let action = self.next_step(message, first, change);
        self.parent.intervention = Some(action);
        Some(action)
    }

    fn next_step(&mut self, message: Contact, first: bool, change: bool) -> Intervention {
        use Intervention::*;
        self.parent.follow_up = None;
        if change {
            if self.omissions >= 3 {
                self.review_on = self.review_on.min(message.date + Duration::days(7));
            }
            return Reassess;
        }
        if self.omissions >= 6 && self.opportunities.tracked {
            return self.review_minutes(message);
        }
        if let Some(partner) = message.support {
            self.parent.partner = Some(partner);
            return ArrangeSupport;
        }
        if self.parent_role != self.duty && message.borrower.is_some() {
            let midfield = |role: PlayerPositionType| {
                role.is_central_midfielder()
                    || role.is_defensive_midfielder()
                    || role.is_attacking_midfielder()
            };
            if midfield(self.parent_role) && midfield(self.duty) {
                self.focus = SkillKey::Passing;
                self.parent_role = self.duty;
                return AlignDuties;
            }
            return Reassess;
        }
        if self.omissions >= 3 && self.opportunities.tracked {
            return if self.parent.received == Some(message.date) {
                SeekMatchTest
            } else {
                RequestReport
            };
        }
        let underuse = self.underused(message.date);
        if first && !underuse {
            if self.aim == LoanAim::Establish
                && message.share >= 0.18
                && self.home > self.away
                && self.intensity >= 0.5
            {
                self.aim = LoanAim::Return;
            }
            return AgreeWork;
        }
        if underuse {
            return self.review_minutes(message);
        }
        self.parent.usage_review = None;
        if message.share < 0.15
            && self.aim == LoanAim::Return
            && self.games.relevant >= 6
            && self.games.reliability().is_some_and(|r| r >= 0.65)
            && message.borrower.is_some()
            && message.willing
        {
            self.aim = LoanAim::Stay;
            return AskToStay;
        }
        if self.parent.visited.is_some()
            && self.parent.visited == message.visited
            && self.games.last_duty_met == Some(false)
        {
            self.focus = match Self::craft(self.parent_role) {
                SkillKey::Passing => SkillKey::FirstTouch,
                SkillKey::Tackling => SkillKey::Positioning,
                SkillKey::Finishing => SkillKey::OffTheBall,
                skill => skill,
            };
            return CorrectDuty;
        }
        if self
            .parent
            .report
            .and_then(|r| r.application(message.date))
            .is_some_and(|a| a >= 0.6)
        {
            if self.games.relevant < 3 {
                SeekMatchTest
            } else {
                Encourage
            }
        } else if self.parent.received != Some(message.date) {
            RequestReport
        } else {
            AgreeWork
        }
    }

    fn review_minutes(&mut self, message: Contact) -> Intervention {
        use Intervention::*;
        if message.borrower.is_none() || !self.opportunities.tracked {
            return Reassess;
        }
        let Some(discussion) = self.parent.usage_review else {
            self.parent.usage_review = Some(Discussion {
                date: message.date,
                baseline: self.opportunities,
            });
            return AskForMinutes;
        };
        let recent = self.opportunities.since(discussion.baseline);
        if message.date <= discussion.date || recent.eligible < 3 {
            return Reassess;
        }
        let accepted = message
            .role
            .filter(|job| self.better_role(*job) && self.excluded());
        let release = accepted.is_some_and(|job| self.cannot_restore(job));
        self.parent.follow_up = Some(FollowUp {
            date: message.date,
            willing: message.willing,
            accepted,
            release,
        });
        if self.restored(recent) {
            self.parent.usage_review = None;
            return Reassess;
        }
        if accepted.is_some() && message.willing && message.can_recall {
            Recall
        } else {
            AtExpiry
        }
    }

    pub(crate) fn better_role(&self, job: HomeRole) -> bool {
        let usage = self.opportunities;
        let played = usage.minutes as f32 / (90.0 * f32::from(usage.eligible.max(1)));
        job.share >= 0.25 && job.share > played && job.share > job.away_share
    }

    pub(crate) fn cannot_restore(&self, job: HomeRole) -> bool {
        self.promised_share
            .map_or(job.away_share == 0.0, |target| job.away_share < target)
    }

    fn restored(&self, usage: PlayerUsage) -> bool {
        match self.promised_share {
            Some(_) => usage
                .delivery(self.promised_share)
                .is_some_and(|d| d.missed == 0),
            None => usage.appearances > 0 || usage.minutes > 0,
        }
    }

    pub(crate) fn excluded(&self) -> bool {
        let Some(discussion) = self.parent.usage_review else {
            return false;
        };
        let total = self.opportunities;
        let period = total.since(discussion.baseline);
        let severe = |usage: PlayerUsage| match self.promised_share {
            None => usage.minutes == 0 && usage.appearances == 0 && self.aim != LoanAim::Cover,
            Some(_) => usage
                .delivery(self.promised_share)
                .is_some_and(|d| usage.minutes.saturating_mul(2) < d.due),
        };
        discussion.baseline.tracked
            && discussion.baseline.eligible >= 6
            && total.tracked
            && period.eligible >= 3
            && severe(total)
            && severe(period)
    }
}

impl Player {
    pub(crate) fn receive_loan_contact(&mut self, message: Contact) {
        let Some(loan) = self.placement_mut() else {
            return;
        };
        let Some(action) = loan.contact(message) else {
            return;
        };
        let aim = self
            .mind
            .career
            .objective
            .as_mut()
            .filter(|a| a.club == message.id.borrower);
        if let Some(aim) = aim
            && aim.review > message.date
            && matches!(
                action,
                Intervention::AlignDuties
                    | Intervention::AskToStay
                    | Intervention::Reassess
                    | Intervention::CorrectDuty
            )
        {
            aim.review = message.date;
        }
        let event = match action {
            Intervention::AskToStay => Some((HappinessEventType::WantsLoanMadePermanent, 3.0)),
            Intervention::ArrangeSupport => Some((HappinessEventType::SeniorMentorSupport, 1.0)),
            Intervention::Recall => Some((HappinessEventType::LoanRecallRequested, -2.0)),
            Intervention::Encourage | Intervention::SeekMatchTest => {
                self.happiness.adjust_morale(1.0);
                None
            }
            _ => None,
        };
        if let Some((kind, magnitude)) = event {
            self.happiness.add_event_with_cooldown(kind, magnitude, 28);
        }
        let situation = self.mind_situation(message.date, 0, "");
        self.review_objective(&situation, message.date, message.id.borrower);
        self.observe_loan_review(
            message.date,
            self.loan_involvement(message.date),
            "parent_contact",
        );
    }

    pub(crate) fn willing_to_return(&self) -> bool {
        !self.player_attributes.is_injured
            && !self.wants_loan_made_permanent()
            && self.placement().is_some_and(|l| {
                l.aim != LoanAim::Stay
                    && (l.aim == LoanAim::Return
                        || self
                            .happiness
                            .has_recent_event(&HappinessEventType::LoanRecallRequested, 60))
            })
    }

    pub(crate) fn recall_after_review(&self) -> bool {
        self.placement().is_some_and(|l| {
            l.parent.intervention == Some(Intervention::Recall)
                && l.excluded()
                && l.parent
                    .follow_up
                    .is_some_and(|f| f.willing && f.accepted.is_some())
        })
    }
}
