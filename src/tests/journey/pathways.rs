//! Independent cohorts for the whole population and the first confirmed
//! blockage. A move changes the spell, never either entry date.
use super::cohorts::{Place, Snapshot};
use super::{Report, SimulatorData};
use chrono::{Datelike, NaiveDate};
use simulator_core::club::player::mind::objective::{Action, Objective};
use simulator_core::club::player::mind::observation::CareerReading;
use simulator_core::club::player::mind::{GoalKind, MindSituation};
use simulator_core::transfers::{CompletedTransfer, TransferType};
use simulator_core::{Player, PlayerPositionType, PlayerStatusType, Team};
use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::{BufWriter, Write};

const HORIZONS: [i32; 4] = [1, 2, 5, 10];

#[derive(Default)]
pub(super) struct Pathways {
    people: HashMap<u32, History>,
    table: Option<BufWriter<File>>,
}

#[derive(Clone, Copy)]
struct Entry {
    date: NaiveDate,
    cause: &'static str,
    place: Snapshot,
    position: PlayerPositionType,
    ambition: f32,
}

#[derive(Default)]
struct Outcomes {
    eligible: u32,
    starts: u32,
    minutes: u32,
    senior: u32,
    parent: u32,
    first_regular: Option<NaiveDate>,
    first_loan: Option<NaiveDate>,
    permanent: Option<NaiveDate>,
    release: Option<NaiveDate>,
    free_since: Option<NaiveDate>,
    unemployed: i64,
    changed_owner: bool,
    destination_tier: Option<u8>,
    loans: u16,
    unused: u16,
    reviews: u32,
    changes: u32,
    requests: u16,
    renewals: u16,
    unsupported: u16,
    missed: bool,
    last: Option<Objective>,
    stay: Option<NaiveDate>,
    gap: bool,
}

struct Follow {
    entry: Entry,
    result: Outcomes,
    next: usize,
}

#[derive(Default)]
struct Spell {
    club: u32,
    loan: bool,
    eligible: u32,
    minutes: u32,
    recent: u8,
    share: Option<f32>,
}

struct History {
    population: Follow,
    blocked: Option<Follow>,
    owner: u32,
    since: NaiveDate,
    spell: Spell,
    decisions: usize,
    observed: Option<NaiveDate>,
    retired: Option<NaiveDate>,
}

impl Entry {
    fn new(p: &Player, place: Snapshot, date: NaiveDate, cause: &'static str) -> Self {
        Self {
            date,
            place,
            cause,
            position: p.position(),
            ambition: p.attributes.ambition,
        }
    }

    /// The census calendar runs from August through July. Follow activity
    /// immediately but require N whole seasons, excluding a partial first one.
    fn end(self, years: i32) -> NaiveDate {
        let year = self.date.year() + i32::from((self.date.month(), self.date.day()) > (8, 1));
        NaiveDate::from_ymd_opt(year + years, 8, 1).unwrap()
    }
}

impl Follow {
    fn new(entry: Entry) -> Self {
        let mut result = Outcomes::default();
        if entry.place.free {
            result.free_since = Some(entry.date);
        }
        Self {
            entry,
            result,
            next: 0,
        }
    }

    fn status(&self, through: NaiveDate, retired: Option<NaiveDate>, years: i32) -> &'static str {
        let end = self.entry.end(years);
        if retired.is_some_and(|date| date < end) {
            "retired"
        } else if self.result.gap {
            "unknown"
        } else if through < end {
            "incomplete"
        } else {
            "complete"
        }
    }

    fn write(
        &mut self,
        out: &mut impl Write,
        id: u32,
        through: NaiveDate,
        retired: Option<NaiveDate>,
        last: bool,
    ) {
        while let Some(&years) = HORIZONS.get(self.next) {
            if !last && self.entry.end(years) > through {
                break;
            }
            self.next += 1;
            let status = self.status(through, retired, years);
            let e = &self.entry;
            let p = e.place;
            let r = &self.result;
            let days = |d: Option<NaiveDate>| d.map_or(-1, |d| (d - e.date).num_days());
            let unemployed = r.unemployed
                + r.free_since
                    .map_or(0, |d| (retired.unwrap_or(through) - d).num_days().max(0));
            let (action, reason, chosen, due) = r.last.map_or_else(
                || ("unknown".to_owned(), "unknown".to_owned(), -1, -1),
                |a| {
                    (
                        format!("{:?}", a.action),
                        format!("{:?}", a.reason),
                        days(Some(a.chosen)),
                        days(Some(a.review)),
                    )
                },
            );
            let idle = p.owner != 0 && !r.changed_owner && r.minutes == 0;
            writeln!(out,
                "{id}\t{}\t{}\t{years}\t{status}\t{}\t{}\t{}\t{}\t{}\t{}\t{:?}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{unemployed}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{action}\t{reason}\t{chosen}\t{due}\t{}\t{}\t{}",
                e.date, e.cause, p.owner, p.nation, p.division, p.stature, p.role, p.age, e.position, e.ambition,
                p.keeper, p.level, r.eligible, r.starts, r.minutes, r.senior, r.parent, days(r.first_regular),
                days(r.first_loan), days(r.permanent), days(r.release), r.free_since.is_some(), r.changed_owner,
                idle, r.loans, r.unused, r.destination_tier.unwrap_or_default(), r.reviews, r.changes, r.requests,
                r.renewals, r.unsupported, days(r.stay), r.missed, days(retired)
            ).unwrap();
        }
    }
}

impl Outcomes {
    fn review(&mut self, day: NaiveDate, objective: Option<Objective>) {
        self.reviews += 1;
        if let Some(old) = self.last {
            self.missed |= old.review < day
                && objective.is_some_and(|a| a.review == old.review && a.chosen == old.chosen);
        }
        if self.last.map(|a| (a.action, a.reason)) != objective.map(|a| (a.action, a.reason)) {
            self.changes += 1;
        }
        if let Some(o) = objective
            && (matches!(o.action, Action::Settle | Action::Mentor)
                || o.reason == GoalKind::StayAtThisClub && o.action == Action::Renew)
        {
            self.stay = Some(o.chosen);
        }
        self.last = objective;
    }

    fn register(&mut self, date: NaiveDate, club: u32, loan: bool, returned: bool) {
        if loan {
            self.first_loan.get_or_insert(date);
            self.loans += 1;
        } else if club == 0 {
            self.changed_owner = true;
            self.release.get_or_insert(date);
            self.free_since.get_or_insert(date);
        } else if !returned {
            if let Some(since) = self.free_since.take() {
                self.unemployed += (date - since).num_days().max(0);
            }
            self.changed_owner = true;
            self.permanent.get_or_insert(date);
        }
    }
}

impl History {
    fn new(entry: Entry) -> Self {
        let s = entry.place;
        Self {
            population: Follow::new(entry),
            blocked: None,
            owner: s.owner,
            since: entry.date,
            spell: Spell {
                club: s.club,
                loan: s.owner != s.club,
                ..Default::default()
            },
            decisions: 0,
            observed: None,
            retired: None,
        }
    }

    fn tracks(&mut self) -> impl Iterator<Item = &mut Follow> {
        [Some(&mut self.population), self.blocked.as_mut()]
            .into_iter()
            .flatten()
    }

    fn register(&mut self, date: NaiveDate, owner: u32, club: u32, loan: bool) {
        if (self.owner, self.spell.club, self.spell.loan) == (owner, club, loan) {
            return;
        }
        let returned = self.spell.loan && owner == self.owner && !loan && owner == club;
        let unused = self.spell.loan && self.spell.eligible > 0 && self.spell.minutes == 0;
        for track in self.tracks() {
            if date >= track.entry.date {
                track.result.unused += u16::from(unused);
                track.result.register(date, club, loan, returned);
            }
        }
        if self.owner != owner {
            self.since = date;
            self.owner = owner;
        }
        self.spell = Spell {
            club,
            loan,
            ..Default::default()
        };
    }

    fn played(
        &mut self,
        date: NaiveDate,
        club: u32,
        senior: bool,
        loan: bool,
        start: bool,
        minutes: Option<u16>,
    ) {
        let m = u32::from(minutes.unwrap_or_default());
        let mut regular = false;
        if senior {
            let spell = &mut self.spell;
            if spell.club != club {
                *spell = Spell {
                    club,
                    loan,
                    ..Default::default()
                };
            }
            spell.eligible += 1;
            spell.minutes += m;
            spell.recent = (spell.recent << 1) | u8::from(start && m > 0);
            let games = MindSituation::TRACKED_APPS;
            let starts = (spell.recent & ((1 << games) - 1)).count_ones();
            let view = MindSituation {
                in_first_team: true,
                appearances_tracked: spell.eligible.min(u32::from(games)) as u8,
                starter_ratio: starts as f32 / f32::from(games),
                ..Default::default()
            };
            regular = view.is_regular_here()
                && spell
                    .share
                    .is_none_or(|target| view.starter_ratio >= target);
        }
        for track in self.tracks() {
            let r = &mut track.result;
            r.gap |= minutes.is_none();
            r.minutes += m;
            if senior {
                r.eligible += 1;
                r.starts += u32::from(start);
                r.senior += m;
                if !loan && track.entry.place.owner == club {
                    r.parent += m;
                }
                if regular {
                    r.first_regular.get_or_insert(date);
                }
            }
        }
    }
}

impl Pathways {
    pub fn opening(&mut self, world: &SimulatorData) {
        let day = world.date.date();
        let mut enter = |player: &Player, place| {
            let s = Snapshot::take(player, place, day);
            self.people.insert(
                player.id,
                History::new(Entry::new(player, s, day, "population")),
            );
        };
        for country in world.continents.iter().flat_map(|area| &area.countries) {
            for club in &country.clubs {
                let Some(main) = club.teams.main() else {
                    continue;
                };
                let side = Place {
                    club: club.id,
                    nation: country.id,
                    stature: main.reputation.world,
                    division: country.club_league(club.id).map_or(0, |l| l.settings.tier),
                };
                for p in club.teams.iter().flat_map(|team| team.players.iter()) {
                    enter(p, side);
                }
            }
        }
        for p in world.free_agents.iter() {
            enter(p, Place::default());
        }
    }

    pub fn open(mut out: BufWriter<File>) -> Self {
        writeln!(out, "player\tentry\tcause\tseasons\tstatus\towner\tcountry\ttier\tstature\trole\tage\tposition\tambition\tkeeper\tability\teligible\tstarts\tminutes\tsenior_minutes\tparent_minutes\tregular_day\tloan_day\tpermanent_day\trelease_day\tunemployed_days\tfree\tleft_owner\tsame_owner_idle\tloans\tunused\tdestination_tier\treviews\tchanges\trequests\trenewals\tcheck_renewals\taction\treason\tchosen_day\tdue_day\tstay_day\tmissed_review\tretired_day").unwrap();
        Self {
            table: Some(out),
            ..Default::default()
        }
    }

    pub fn review(&mut self, row: CareerReading) {
        if let Some(history) = self.people.get_mut(&row.player) {
            for track in history.tracks() {
                track.result.review(row.date, row.objective);
            }
        }
    }

    pub fn transfer(&mut self, row: &CompletedTransfer) {
        if row.from_club_id == row.to_club_id
            || row.reason.key.starts_with("signing_reason_academy_")
        {
            return;
        }
        if let Some(h) = self.people.get_mut(&row.player_id) {
            let loan = matches!(row.transfer_type, TransferType::Loan(_));
            let owner = if loan {
                row.from_club_id
            } else {
                row.to_club_id
            };
            h.register(row.transfer_date, owner, row.to_club_id, loan);
        }
    }

    pub fn checkpoint(&mut self, world: &SimulatorData, day: NaiveDate, seen: &HashSet<u32>) {
        for (&id, history) in &mut self.people {
            if history.retired.is_none() && !seen.contains(&id) {
                if world.retired_player(id).is_some() {
                    history.retired = Some(day);
                } else {
                    for follow in history.tracks() {
                        follow.result.gap = true;
                    }
                }
            }
        }
        if (day.month(), day.day()) == (7, 31) {
            self.write(day.succ_opt().unwrap(), false);
        }
    }

    fn write(&mut self, through: NaiveDate, last: bool) {
        let Some(out) = &mut self.table else { return };
        let mut ids = self.people.keys().copied().collect::<Vec<_>>();
        ids.sort_unstable();
        for id in ids {
            let h = self.people.get_mut(&id).unwrap();
            let retired = h.retired;
            for follow in h.tracks() {
                follow.write(out, id, through, retired, last);
            }
        }
        out.flush().unwrap();
    }

    pub fn finish(&mut self, through: NaiveDate) {
        self.write(through, true);
    }
}

impl Report {
    pub(super) fn observe_path(
        &mut self,
        p: &Player,
        team: Option<&Team>,
        s: Snapshot,
        day: NaiveDate,
    ) {
        let h = self
            .paths
            .people
            .entry(p.id)
            .or_insert_with(|| History::new(Entry::new(p, s, day, "population")));
        h.register(day, s.owner, s.club, s.owner != s.club);
        h.spell.share = p
            .contract_loan
            .as_ref()
            .and_then(|l| l.loan_playing_time.as_ref())
            .map(|r| r.share);
        let cause = if h.blocked.is_none() {
            team.and_then(|t| t.observed_blockage(p, day, h.since))
        } else {
            None
        };
        if let Some(reason) = cause {
            h.blocked = Some(Follow::new(Entry::new(p, s, day, reason)));
        }
        let previous = self.current.get(&p.id);
        let renewed = previous.is_some_and(|old| {
            !s.free && s.owner == old.owner && old.expiry.is_some() && s.expiry > old.expiry
        });
        let requested = s.requested && previous.is_none_or(|old| !old.requested);
        for track in h.tracks() {
            let r = &mut track.result;
            if s.club != track.entry.place.owner && !s.free && s.division > 0 {
                r.destination_tier.get_or_insert(s.division);
            }
            r.requests += u16::from(requested);
            if renewed {
                r.renewals += 1;
                r.unsupported += u16::from(r.minutes == 0 && r.stay.is_none());
            }
        }
        let previous_count = h.decisions;
        h.decisions = p.decision_history.items.len();
        let last = h.observed.replace(day);
        if h.decisions != previous_count {
            for item in p.decision_history.items.iter().skip(previous_count) {
                self.event(item.date, p.id, "decision", format!("{item:?}"));
            }
        }
        for reply in p
            .interactions
            .entries
            .iter()
            .rev()
            .take_while(|r| last.is_none_or(|d| d < r.date))
        {
            self.event(reply.date, p.id, "manager_response", format!("{reply:?}"));
        }
        if let Some(reason) = cause {
            self.event(
                day,
                p.id,
                "blocked",
                format!(
                    "cause={reason} entry={s:?} objective={:?} plan={:?}",
                    p.mind.career.objective,
                    p.plan.as_ref().map(|plan| plan.intention)
                ),
            );
        }
        if renewed {
            self.event(
                day,
                p.id,
                "extension",
                format!(
                    "expiry={:?} plan={:?}",
                    s.expiry,
                    p.plan.as_ref().map(|plan| plan.intention)
                ),
            );
        }
        if requested
            && let Some(since) = p
                .statuses
                .statuses
                .iter()
                .find(|f| f.status == PlayerStatusType::Req)
        {
            self.event(
                since.start_date,
                p.id,
                "formal_request",
                format!("club={}", s.club),
            );
        }
    }

    pub(super) fn competitive_use(
        &mut self,
        date: NaiveDate,
        id: u32,
        club: u32,
        senior: bool,
        loan: bool,
        started: bool,
        minutes: Option<u16>,
    ) {
        if let Some(h) = self.paths.people.get_mut(&id) {
            h.played(date, club, senior, loan, started, minutes);
            if h.blocked.is_some() {
                self.event(date, id, "opportunity", format!("club={club} senior={senior} loan={loan} start={started} minutes={minutes:?}"));
            }
        }
    }
}

#[cfg(test)]
mod tests;
