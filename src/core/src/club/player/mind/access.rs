//! What the player can establish from his fixtures and his own involvement.
//! Changing squad or signing new terms does not change who owns his contract.
use super::MindSituation;
use crate::PlayerPositionType;
use crate::club::player::events::{MatchOutcome, MatchParticipation};
use crate::club::player::happiness::CompletedLoanSpell;
use chrono::{Duration, NaiveDate};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Blockage {
    NoProgramme,
    SeniorOmissions,
    DevelopmentOmissions,
    TrialMissed,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CareerAccess {
    pub club: u32,
    pub team: u32,
    pub available: bool,
    pub settled: bool,
    /// None while a calendar is outstanding, zero only for an inactive team.
    pub fixtures: Option<u16>,
    pub eligible: u16,
    pub starts: u16,
    pub minutes: u32,
    pub internal: bool,
    pub cover: bool,
    pub cause: Option<Blockage>,
    pub trial: Option<RoleTrial>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RoleTrial {
    pub position: PlayerPositionType,
    pub until: NaiveDate,
    pub starts: u16,
    pub minutes: u32,
    pub eligible_at_start: u16,
}

impl RoleTrial {
    pub fn delivered(self) -> bool {
        self.starts >= 2 || !self.position.is_goalkeeper() && self.minutes >= 180
    }

    pub(crate) fn played(&mut self, game: &MatchOutcome<'_>) {
        if game.slot == Some(self.position) && game.date <= self.until {
            self.starts = self.starts.saturating_add(u16::from(matches!(
                game.participation,
                MatchParticipation::Starter
            )));
            self.minutes = self
                .minutes
                .saturating_add(u32::from(game.stats.minutes_played));
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LoanUse {
    pub club: u32,
    pub ended: NaiveDate,
    pub eligible: u16,
    pub starts: u16,
    pub minutes: u32,
}

impl LoanUse {
    pub fn unused(self) -> bool {
        self.eligible >= u16::from(MindSituation::TRACKED_APPS) && self.minutes == 0
    }
}

#[derive(Debug, Clone, Copy, Default)]
pub struct CareerHistory {
    pub owner: u32,
    pub since: Option<NaiveDate>,
    pub first: Option<NaiveDate>,
    pub latest: Option<NaiveDate>,
    pub cause: Option<Blockage>,
    pub home: CareerAccess,
    pub away: CareerAccess,
    pub last_loan: Option<LoanUse>,
    pub unresolved: Option<NaiveDate>,
    pub missed_trial: Option<NaiveDate>,
    pub pending_window: Option<NaiveDate>,
    pub reviewed_window: Option<NaiveDate>,
    pub failed_windows: u8,
    /// Time actually available while blocked. Renaming a squad or
    /// returning from loan must neither restart nor age this clock.
    pub waiting_days: u16,
    pub reviewed_on: Option<NaiveDate>,
    pub answer: Option<(NaiveDate, CareerAnswer, NaiveDate)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CareerAnswer {
    Trial(PlayerPositionType),
    NeedCover,
    FindLoan,
    ConsiderSale,
    Retain,
}

impl CareerHistory {
    pub(crate) fn observe(&mut self, owner: u32, day: NaiveDate, access: CareerAccess) {
        if owner == 0 {
            return;
        }
        if self.owner != owner {
            *self = Self {
                owner,
                since: Some(day),
                ..Default::default()
            };
        }
        if owner != access.club {
            self.pending_window = None;
            self.reviewed_on = None;
            self.away = access;
            return;
        }
        if self.unresolved.is_some()
            && self.home.available
            && access.available
            && !access.internal
            && access.trial.is_none()
            && (access.cause.is_some() || access.fixtures.is_some_and(|n| n > 0))
            && let Some(previous) = self.reviewed_on
        {
            let elapsed = (day - previous).num_days().clamp(0, 7) as u16;
            self.waiting_days = self.waiting_days.saturating_add(elapsed);
        }
        self.reviewed_on = Some(day);
        self.home = access;
        if let Some(reason) = access.cause {
            self.first.get_or_insert(day);
            self.unresolved.get_or_insert(day);
            self.latest = Some(day);
            self.cause = Some(reason);
            if reason == Blockage::TrialMissed {
                self.missed_trial = Some(day);
            }
        }
    }

    /// Only a search in progress when the main window closed can fail.
    /// Keep a separate clock from career plans, which can change mid-window.
    pub(super) fn review_window(&mut self, s: &MindSituation, date: NaiveDate) -> bool {
        if s.is_on_loan || self.owner == 0 || self.owner != s.access.club {
            return false;
        }
        let developed = !s.in_first_team
            && s.access.eligible >= 3
            && s.access.starts >= 2
            && s.access.starts.saturating_mul(2) >= s.access.eligible;
        if developed || s.is_regular_here() {
            self.unresolved = None;
            self.pending_window = None;
            self.failed_windows = 0;
            self.waiting_days = 0;
            self.missed_trial = None;
            self.answer = None;
            return false;
        }
        let Some(close) = self.pending_window.filter(|day| *day < date) else {
            return false;
        };
        self.pending_window = None;
        if self.reviewed_window.is_some_and(|last| last >= close)
            || self.unresolved.is_none_or(|start| start > close)
            || !s.access.available
            || !s.access.settled
            || s.access.internal
            || s.access.trial.is_some_and(|t| t.until >= close)
        {
            return false;
        }
        self.reviewed_window = Some(close);
        self.failed_windows = self.failed_windows.saturating_add(1);
        true
    }

    pub(super) fn search_until(&mut self, date: NaiveDate, s: &MindSituation) {
        if !s.is_on_loan
            && self.unresolved.is_some()
            && s.access.available
            && s.days_to_main_window_close != u16::MAX
        {
            self.pending_window =
                date.checked_add_signed(Duration::days(i64::from(s.days_to_main_window_close)));
        }
    }

    pub(crate) fn returned(&mut self, loan: &CompletedLoanSpell) {
        if self.owner == 0 {
            self.owner = loan.parent_club_id;
        }
        if self.owner == loan.parent_club_id {
            let duty = loan
                .assessment
                .map(|read| read.usage)
                .filter(|u| u.eligible > 0);
            self.last_loan = Some(LoanUse {
                club: loan.borrower_club_id,
                ended: loan.ended,
                eligible: duty.map_or(loan.spell.eligible_fixtures, |u| u.eligible),
                starts: duty.map_or(loan.spell.starts, |u| u.starts),
                minutes: duty.map_or(loan.spell.minutes, |u| u.minutes),
            });
            // Both the host's record and the old home lineup are stale. Keep
            // the owner's search history until he actually gets a run of games.
            self.home = CareerAccess::default();
            self.away = CareerAccess::default();
            self.answer = None;
            self.pending_window = None;
            self.reviewed_on = None;
        }
    }

    pub(crate) fn at(&self, on_loan: bool) -> CareerAccess {
        if on_loan { self.away } else { self.home }
    }
}
