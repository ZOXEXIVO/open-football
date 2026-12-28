use super::Player;
use crate::club::player::mailbox::ExitInterest;
use crate::competitions::rules::{ClearanceRecord, RegistrationRecord};
use crate::competitions::{AssociationId, EditionId};
use chrono::{Datelike, Months, NaiveDate};
use std::ptr;

#[cfg(test)]
mod tests;

#[derive(Clone, Debug)]
pub struct TrainingSpell {
    pub club: u32,
    pub association: AssociationId,
    pub registration: u32,
    pub from: NaiveDate,
    pub through: Option<NaiveDate>,
    pub loan: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrainingCredit {
    Unknown,
    TooShort,
    Qualified,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ListDecision {
    Senior,
    Youth,
    OutsideQuota,
    AwaitingSubmission,
    UnverifiedHistory,
    Ineligible,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NextSubmission {
    Domestic(NaiveDate),
    Knockout,
    QuarterFinals,
    SemiFinals,
    NextEdition,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Submission {
    pub edition: EditionId,
    pub club: u32,
    pub registration: u32,
    pub effective: NaiveDate,
    pub decision: ListDecision,
    pub next: Option<NextSubmission>,
}

#[derive(Clone, Debug, Default)]
pub struct PlayingRecord {
    pub employment: EmploymentRules,
    pub(crate) imminent_abroad: bool,
    pub exit_interest: Vec<ExitInterest>,
    pub spells: Vec<TrainingSpell>,
    pub citizenship: Vec<u32>,
    pub approvals: Vec<ClearanceRecord>,
    pub decisions: Vec<Submission>,
}

impl PlayingRecord {
    pub fn file(&mut self, entry: &RegistrationRecord) {
        self.spells.push(TrainingSpell {
            club: entry.club_id,
            association: entry.association,
            registration: 0,
            from: entry.from,
            through: Some(entry.through),
            loan: entry.loan,
        });
    }

    pub fn close(&mut self, date: NaiveDate) {
        if let Some(last) = self.spells.last_mut().filter(|s| s.through.is_none()) {
            last.through = date.pred_opt();
        }
    }

    pub fn current(&self) -> Option<&TrainingSpell> {
        self.spells.last().filter(|s| s.through.is_none())
    }

    /// Intersect the evidence with the eligibility window, then take its
    /// union so concurrent registrations never earn two days for one.
    fn intervals(
        &self,
        start: NaiveDate,
        end: NaiveDate,
        qualifies: impl Fn(&TrainingSpell) -> bool,
    ) -> Vec<(NaiveDate, NaiveDate)> {
        let mut periods: Vec<_> = self
            .spells
            .iter()
            .filter(|s| qualifies(s))
            .filter_map(|s| {
                let from = s.from.max(start);
                let through = s.through.unwrap_or(end).min(end);
                (from <= through).then_some((from, through))
            })
            .collect();
        periods.sort_unstable();
        let mut merged = Vec::<(NaiveDate, NaiveDate)>::new();
        for (start, end) in periods {
            if let Some(last) = merged.last_mut()
                && (start - last.1).num_days() <= 1
            {
                last.1 = last.1.max(end);
            } else {
                merged.push((start, end));
            }
        }
        merged
    }

    pub fn training(
        &self,
        birth: NaiveDate,
        on: NaiveDate,
        european: bool,
        qualifies: impl Fn(&TrainingSpell) -> bool,
    ) -> TrainingCredit {
        let birthday = birth + Months::new(21 * 12);
        let last = birthday.year() + i32::from(birthday.month() >= 7);
        let end = on.min(NaiveDate::from_ymd_opt(last, 6, 30).unwrap());
        let start = if european {
            NaiveDate::from_ymd_opt(last - 7, 7, 1).unwrap()
        } else {
            birth
        };
        let merged = self.intervals(start, end, qualifies);
        if merged.is_empty() && self.intervals(start, end, |_| true).is_empty() {
            return TrainingCredit::Unknown;
        }
        let days = merged
            .iter()
            .map(|(from, through)| (*through - *from).num_days() + 1)
            .sum::<i64>();
        let seasons = (start.year()..end.year())
            .filter(|year| {
                let first = NaiveDate::from_ymd_opt(*year, 7, 1).unwrap();
                let last = NaiveDate::from_ymd_opt(*year + 1, 6, 30).unwrap();
                merged
                    .iter()
                    .any(|(from, to)| *from <= first && *to >= last)
            })
            .count();
        if seasons >= 3 || days >= 365 * 3 {
            TrainingCredit::Qualified
        } else {
            TrainingCredit::TooShort
        }
    }

    pub fn list_b(
        &self,
        club: u32,
        association: AssociationId,
        birth: NaiveDate,
        on: NaiveDate,
    ) -> bool {
        let start = birth + Months::new(15 * 12);
        let local = self.intervals(start, on, |s| s.club == club);
        if local.iter().any(|(from, through)| {
            through
                .succ_opt()
                .is_some_and(|end| end >= *from + Months::new(24))
        }) {
            return true;
        }
        // Three consecutive years may include one domestic loan of up to
        // twelve months. Unexplained interruptions are never counted.
        self.spells
            .iter()
            .filter(|s| {
                s.loan && s.association == association && s.club != club && s.through.is_some()
            })
            .any(|loan| {
                let through = loan.through.unwrap();
                if through >= loan.from + Months::new(12) {
                    return false;
                }
                self.intervals(start, on, |s| s.club == club || ptr::eq(s, loan))
                    .iter()
                    .any(|(from, to)| {
                        *from < loan.from
                            && *to > through
                            && to
                                .succ_opt()
                                .is_some_and(|end| end >= *from + Months::new(36))
                    })
            })
    }

    pub fn approved(&self, club: u32, association: AssociationId, day: NaiveDate) -> bool {
        self.approvals.iter().any(|entry| {
            entry.club_id == club
                && entry.association == association
                && entry.approved_on <= day
                && day <= entry.through
                && !entry.source.is_empty()
        })
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EmploymentRules {
    pub minimum_age: u8,
}

impl EmploymentRules {
    pub fn for_code(code: &str) -> Self {
        let minimum_age = match code.to_ascii_lowercase().as_str() {
            "gb" | "en" | "eng" | "gb-eng" => 17,
            _ => 0,
        };
        Self { minimum_age }
    }

    pub fn permits(self, age: u8, years: u8) -> bool {
        age >= self.minimum_age && (1..=if age < 18 { 3 } else { 5 }).contains(&years)
    }
}

impl Player {
    /// Eligibility changes on the actual birthday. A fixed number of
    /// simulated days per year would clear minors early after leap years.
    pub(crate) fn registration_age(&self, day: NaiveDate) -> u8 {
        day.years_since(self.birth_date)
            .unwrap_or_default()
            .min(255) as u8
    }

    pub fn permits_contract(&self, signing: NaiveDate, years: u8) -> bool {
        self.playing_record
            .employment
            .permits(self.registration_age(signing), years)
    }

    pub(crate) fn extension_limit(&self, signing: NaiveDate) -> Option<NaiveDate> {
        if self.pending_pre_contract().is_some()
            || self.future_purchase.is_some()
            || !self.permits_contract(signing, 1)
        {
            return None;
        }
        let years = if self.registration_age(signing) < 18 {
            3
        } else {
            5
        };
        signing.checked_add_months(Months::new(12 * years))
    }

    /// The last registered association follows a released player. A
    /// passport cannot substitute for a clearance or a training spell.
    pub fn cleared_to_register(
        &self,
        origin: Option<u32>,
        receiving: u32,
        club: u32,
        day: NaiveDate,
    ) -> bool {
        if self.registration_age(day) >= 18 {
            return true;
        }
        let source = self
            .playing_record
            .current()
            .or_else(|| self.playing_record.spells.iter().max_by_key(|s| s.through))
            .map(|s| s.association)
            .or_else(|| origin.map(AssociationId::Domestic));
        let destination = AssociationId::Domestic(receiving);
        source == Some(destination) || self.playing_record.approved(club, destination, day)
    }

    pub fn record_registration(&mut self, club: u32, association: u32, date: NaiveDate) {
        if self
            .playing_record
            .current()
            .is_some_and(|s| s.club == club && s.registration == self.registration)
        {
            return;
        }
        let from = self
            .last_transfer_date
            .filter(|d| *d <= date && self.registration > 0)
            .unwrap_or(date);
        self.playing_record.close(from);
        self.playing_record.imminent_abroad = false;
        self.playing_record.spells.push(TrainingSpell {
            club,
            registration: self.registration,
            association: AssociationId::Domestic(association),
            from,
            through: None,
            loan: self.contract_loan.is_some(),
        });
    }

    pub fn passport(&self, association: u32) -> bool {
        self.country_id == association || self.playing_record.citizenship.contains(&association)
    }
}

/// A squad assignment is deliberately absent. A loan can span several teams.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct LoanSpellId {
    pub player: u32,
    pub registration: u32,
    pub owner: Option<u32>,
    pub borrower: u32,
    pub started: Option<NaiveDate>,
    pub expires: NaiveDate,
}

impl Player {
    pub(crate) fn begin_registration(&mut self) {
        self.registration += 1;
        self.mind.career.new_registration();
    }

    pub fn loan_spell_id(&self, borrower: u32) -> Option<LoanSpellId> {
        let loan = self.contract_loan.as_ref()?;
        Some(LoanSpellId {
            player: self.id,
            registration: self.registration,
            owner: loan.loan_from_club_id.filter(|id| *id != 0),
            borrower,
            started: loan.started,
            expires: loan.expiration,
        })
    }
}
