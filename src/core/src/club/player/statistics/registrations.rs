//! Registration details which the per-season statistical totals cannot retain.
use super::{CurrentSeasonEntry, LoanReturn, PlayerStatisticsHistory, TeamInfo};
use crate::league::{Season, SeasonCalendar};
use chrono::NaiveDate;
use std::ops::{Deref, DerefMut};
use std::sync::{Arc, LazyLock};

#[derive(Debug, Clone)]
pub(super) struct LoanRegistration {
    pub source: TeamInfo,
    pub source_seq: u32,
    pub owner: String,
    pub borrower: TeamInfo,
    pub seq: u32,
    pub start: NaiveDate,
    pub end: Option<NaiveDate>,
    pub restored: Option<LoanReturn>,
}

#[derive(Debug, Clone, Copy)]
pub(super) struct FiledSpell {
    pub ledger: u32,
    pub source: u32,
    pub joined: NaiveDate,
    pub departed: Option<NaiveDate>,
    pub played: bool,
}

#[derive(Default, Debug, Clone)]
pub(super) struct RegistrationFacts {
    pub loans: Vec<LoanRegistration>,
    pub filed: Vec<FiledSpell>,
    pub seeds: Vec<(u32, u16)>,
    pub releases: Vec<NaiveDate>,
    pub purchases: Vec<u32>,
    pub official_cups: Vec<u32>,
    pub calendars: Vec<(String, SeasonCalendar)>,
}

// World snapshots clone every player. Share unmodified facts, including the
// empty set on players with no recorded transitions.
#[derive(Debug, Clone, Default)]
pub(super) struct Registrations(Option<Arc<RegistrationFacts>>);

impl Deref for Registrations {
    type Target = RegistrationFacts;
    fn deref(&self) -> &Self::Target {
        static EMPTY: LazyLock<RegistrationFacts> = LazyLock::new(RegistrationFacts::default);
        self.0.as_deref().unwrap_or(&EMPTY)
    }
}
impl DerefMut for Registrations {
    fn deref_mut(&mut self) -> &mut Self::Target {
        Arc::make_mut(self.0.get_or_insert_with(Default::default))
    }
}
impl RegistrationFacts {
    pub fn calendar(&self, slug: &str) -> Option<SeasonCalendar> {
        self.calendars
            .iter()
            .find(|(s, _)| s == slug)
            .map(|(_, c)| *c)
    }

    pub fn year(&self, slug: &str, date: NaiveDate) -> u16 {
        self.calendar(slug).map_or_else(
            || Season::from_date(date).start_year,
            |calendar| calendar.season_of(date).opening_year as u16,
        )
    }

    pub fn year_of(&self, entry: &CurrentSeasonEntry) -> u16 {
        self.seeds
            .iter()
            .find(|(seq, _)| *seq == entry.seq_id)
            .map_or_else(
                || self.year(&entry.league_slug, entry.joined_date),
                |(_, year)| *year,
            )
    }

    pub fn window(&self, slug: &str, season: &Season) -> (NaiveDate, NaiveDate) {
        self.calendar(slug).map_or_else(
            || (season.start_date(), season.end_date()),
            |calendar| calendar.playing_window(season.start_year),
        )
    }

    pub fn finish_loan(&mut self, date: NaiveDate) -> Option<&mut LoanRegistration> {
        let registration = self.loans.last_mut()?;
        if registration.end.is_some_and(|end| end != date) {
            return None;
        }
        registration.end = Some(date);
        Some(registration)
    }

    pub fn file(&mut self, ledger: u32, entry: &CurrentSeasonEntry, played: bool) {
        self.filed.push(FiledSpell {
            ledger,
            source: entry.seq_id,
            joined: entry.joined_date,
            departed: entry.departed_date,
            played: played || self.official_cups.contains(&entry.seq_id),
        });
    }
}

impl PlayerStatisticsHistory {
    pub(crate) fn remember_calendar(&mut self, slug: &str, calendar: SeasonCalendar) {
        if !slug.is_empty() && self.registrations.calendar(slug).is_none() {
            self.registrations.calendars.push((slug.into(), calendar));
        }
    }

    pub(super) fn note_loan(
        &mut self,
        from: &TeamInfo,
        parent: &TeamInfo,
        to: &TeamInfo,
        seq: u32,
        date: NaiveDate,
    ) {
        let source = self
            .current
            .iter()
            .rev()
            .find(|e| !e.is_loan && e.team_slug == from.slug && e.departed_date == Some(date))
            .expect("loan departure recorded before arrival");
        self.registrations.loans.push(LoanRegistration {
            source: source.team_info(),
            owner: parent.slug.clone(),
            source_seq: source.seq_id,
            borrower: to.clone(),
            seq,
            start: date,
            end: None,
            restored: None,
        });
    }

    pub(super) fn reseed(&mut self, team: &TeamInfo, is_loan: bool, fee: Option<f64>, year: u16) {
        let start = self
            .registrations
            .window(&team.league_slug, &Season::new(year))
            .0;
        let seq = self.push_new_entry(team, Default::default(), is_loan, fee, start);
        self.registrations.seeds.push((seq, year));
    }
}

impl CurrentSeasonEntry {
    pub(super) fn team_info(&self) -> TeamInfo {
        TeamInfo {
            name: self.team_name.clone(),
            slug: self.team_slug.clone(),
            reputation: self.team_reputation,
            league_name: self.league_name.clone(),
            league_slug: self.league_slug.clone(),
        }
    }
}
