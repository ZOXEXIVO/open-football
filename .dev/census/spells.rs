use chrono::NaiveDate;
use core::{LoanSpellVerdict, SimulatorData};
use std::collections::{BTreeMap, HashMap};

#[derive(Default, Clone, Copy)]
struct Use {
    imported: bool,
    parent: u32,
    borrower: u32,
    season: Option<i32>,
    start: Option<NaiveDate>,
    promised: Option<f32>,
    eligible: u16,
    minutes: u32,
    ended: Option<NaiveDate>,
    underused: Option<bool>,
    unreadable: bool,
}

#[derive(Default)]
struct Totals {
    spells: usize,
    completed: usize,
    eligible: u64,
    played: u64,
    known_promise: usize,
    eligible_with_promise: u64,
    played_with_promise: u64,
    promised_minutes: f64,
    inconclusive: usize,
    assessed: usize,
    underused: usize,
}

impl Totals {
    fn observe(&mut self, row: &Use) {
        let eligible = u64::from(row.eligible) * 90;
        self.spells += 1;
        self.completed += usize::from(row.ended.is_some());
        self.eligible += eligible;
        self.played += u64::from(row.minutes);
        if let Some(share) = row.promised {
            self.known_promise += 1;
            self.eligible_with_promise += eligible;
            self.played_with_promise += u64::from(row.minutes);
            self.promised_minutes += eligible as f64 * f64::from(share);
        }
        self.inconclusive += usize::from(row.unreadable);
        self.assessed += usize::from(row.underused.is_some());
        self.underused += usize::from(row.underused == Some(true));
    }

    fn report(&self, group: &str) {
        println!(
            "pathway loan-use {group} spells={} promised_spells={} unknown_promise={} eligible_minutes={} played_minutes={} eligible_minutes_with_promise={} promised_minutes={:.1} played_minutes_with_promise={} completed_spells={} insufficient_evidence={} underuse_assessed={} underused={}",
            self.spells,
            self.known_promise,
            self.spells - self.known_promise,
            self.eligible,
            self.played,
            self.eligible_with_promise,
            self.promised_minutes,
            self.played_with_promise,
            self.completed,
            self.inconclusive,
            self.assessed,
            self.underused
        );
    }
}

#[derive(Default)]
pub(super) struct Spells {
    active: BTreeMap<u32, Use>,
    replaced: Vec<(u32, Use)>,
    finished: BTreeMap<(u32, u32, u32, NaiveDate), Use>,
}

impl Spells {
    pub(super) fn start(
        &mut self,
        id: u32,
        parent: u32,
        borrower: u32,
        season: Option<i32>,
        start: Option<NaiveDate>,
        imported: bool,
    ) {
        if let Some(previous) = self.active.insert(
            id,
            Use {
                imported,
                parent,
                borrower,
                season,
                start,
                ..Default::default()
            },
        ) {
            self.replaced.push((id, previous));
        }
    }

    pub(super) fn observe(&mut self, data: &SimulatorData, date: NaiveDate) {
        for (id, mut row) in self.replaced.drain(..) {
            Self::finish(data, date, id, &mut row);
            self.finished
                .insert((id, row.parent, row.borrower, date), row);
        }
        self.active.retain(|&id, row| {
            let player = data.player(id);
            if let Some(p) = player
                && let Some(contract) = &p.contract_loan
                && contract.loan_from_club_id == Some(row.parent)
                && contract.loan_to_club_id == Some(row.borrower)
            {
                row.promised = contract.loan_playing_time.as_ref().map(|r| r.share);
                row.eligible = p.happiness.eligible_official_matches_since_join;
                row.minutes = p.happiness.official_minutes_since_join;
                return true;
            }
            Self::finish(data, date, id, row);
            self.finished
                .insert((id, row.parent, row.borrower, date), *row);
            false
        });
    }

    fn finish(data: &SimulatorData, date: NaiveDate, id: u32, row: &mut Use) {
        let record = data.player(id).and_then(|p| {
            p.statistics_history.completed_loans.iter().rev().find(|s| {
                s.parent_club_id == row.parent
                    && s.borrower_club_id == row.borrower
                    && s.ended == date
                    && row.start.is_none_or(|start| s.started == Some(start))
            })
        });
        if let Some(s) = record {
            row.promised = s.promised_share;
            row.eligible = s.spell.eligible_fixtures;
            row.minutes = s.spell.minutes;
            row.unreadable = s.spell.verdict == LoanSpellVerdict::Inconclusive;
            row.underused = s.role_trust.filter(|_| !row.unreadable).map(|t| t < 0.0);
        } else {
            row.unreadable = true;
        }
        row.ended = Some(date);
    }

    pub(super) fn report(&self) {
        let mut by_source = [Totals::default(), Totals::default()];
        let mut by_borrower = BTreeMap::<_, Totals>::new();
        for row in self.finished.values().chain(self.active.values()) {
            by_source[usize::from(row.imported)].observe(row);
            by_borrower
                .entry((row.borrower, row.season))
                .or_default()
                .observe(row);
        }
        for (i, total) in by_source.iter().enumerate() {
            total.report(&format!("imported={}", i == 1));
        }
        for ((borrower, season), total) in by_borrower {
            total.report(&format!("borrower={borrower} opening_season={season:?}"));
        }
        let mut by_player = HashMap::<u32, (usize, usize)>::new();
        for (&(id, _, _, _), s) in &self.finished {
            if let Some(underused) = s.underused {
                let tally = by_player.entry(id).or_default();
                tally.0 += 1;
                tally.1 += usize::from(underused);
            }
        }
        println!(
            "pathway repeat-underuse players_repeatedly_underused={} players_with_two_assessed_spells={} players_with_one_assessed_spell_or_more={}",
            by_player.values().filter(|x| x.1 >= 2).count(),
            by_player.values().filter(|x| x.0 >= 2).count(),
            by_player.len()
        );
    }
}
