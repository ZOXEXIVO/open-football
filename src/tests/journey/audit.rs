use super::Report;
use chrono::{Datelike, NaiveDate};
use simulator_core::club::player::model::settlement::AssuranceOutcome;
use std::cmp::Reverse;
use std::collections::BTreeMap;
use std::fs::write;
use std::path::Path;

impl Report {
    pub fn assurance(&mut self, row: AssuranceOutcome) {
        let id = row.id.player;
        let key = format!("{:?}", row.id);
        if !self.unique_receipt(&key) {
            self.failure(row.reviewed, id, "repeated_settlement", key);
            return;
        }
        self.event(row.reviewed, id, "assurance", format!("{row:?}"));
        self.rate("promise_kept", &format!("{:?}", row.id.subject), row.kept);
    }
    pub fn firsthand(appearances: u16, minutes: Option<u32>) -> bool {
        appearances > 0 && minutes != Some(0)
    }
    pub fn complete(&self, day: NaiveDate, horizon: NaiveDate, observe: bool) -> bool {
        day >= horizon
            && observe
            && self.failures == 0
            && self.matches > 0
            && self.lines > 0
            && self.sessions == self.scored
            && self.missing_games == 0
            && self.unpaired == 0
            && self.residents.iter().all(|n| *n > 0 && *n < 50_000_000_000)
            && !self.residents.is_empty()
    }
    pub fn samples(&self, place: &Path, seed: u64, start: NaiveDate) {
        let mut groups = BTreeMap::new();
        for (date, cause, id, score) in &self.cases {
            let year =
                date.year() - i32::from((date.month(), date.day()) < (start.month(), start.day()));
            groups.entry((year, cause)).or_insert_with(Vec::new).push((
                Reverse(*score),
                *id,
                *date,
            ));
        }
        let mut text = String::from(
            "group\tplayer\tseverity\tcomparison\tverdict\topening_year\tobserved\tseed\treplay_days\n",
        );
        for ((year, cause), mut people) in groups {
            people.sort_unstable();
            people.dedup();
            for (Reverse(score), id, date) in people.into_iter().take(5) {
                let days = (date - start).num_days() + 1;
                let Some(player) = self.current.get(&id) else {
                    text.push_str(&format!(
                        "{cause}\t{id}\t{score}\t[]\tneeds review\t{year}\t{date}\t{seed}\t{days}\n"
                    ));
                    continue;
                };
                let mut peers: Vec<_> = self
                    .current
                    .iter()
                    .filter(|(other, p)| {
                        !self.flagged.contains(other)
                            && p.keeper == player.keeper
                            && p.role == player.role
                            && p.age.abs_diff(player.age) <= 2
                            && p.level.abs_diff(player.level) <= 10
                            && p.stature.abs_diff(player.stature) < 1000
                            && p.division == player.division
                            && p.eligible.abs_diff(player.eligible) <= 10
                    })
                    .map(|(&other, _)| other)
                    .collect();
                peers.sort_unstable();
                peers.truncate(5);
                text.push_str(&format!(
                    "{cause}\t{id}\t{score}\t{peers:?}\tneeds review\t{year}\t{date}\t{seed}\t{days}\n"
                ));
            }
        }
        write(place.join("samples.tsv"), text).unwrap();
    }
}

impl Report {
    pub fn unique_receipt(&mut self, identity: &str) -> bool {
        self.answers.insert(identity.to_owned())
    }
    pub fn eligible_after_bid(pending: bool, immediate: bool, withheld_for_move: bool) -> bool {
        !pending || immediate || !withheld_for_move
    }
    pub fn approved(signed: bool, owner: bool, player: bool) -> bool {
        !signed || (owner && player)
    }
    pub fn trace_loan_outcome(
        &mut self,
        id: u32,
        registration: u32,
        day: NaiveDate,
        supported: bool,
        route: &str,
        minutes: u32,
        closed: bool,
    ) {
        if !closed || !self.followups.insert((id, registration)) {
            return;
        }
        let group = if supported {
            "supported"
        } else {
            "no_work_record"
        };
        for outcome in ["returned", "sold", "loaned_again", "released", "retired"] {
            self.rate(outcome, group, route == outcome);
        }
        if route == "returned" {
            self.rate("parent_minutes", group, minutes > 0);
        }
        self.event(
            day,
            id,
            "loan_follow_up",
            format!("registration={registration} practice={group} next={route} minutes={minutes}"),
        );
    }
    pub fn scout_coverage(
        &mut self,
        day: NaiveDate,
        id: u32,
        loan: bool,
        capacity: bool,
        relevant: bool,
        watched: bool,
        followed: bool,
    ) {
        let population = if loan { "loan" } else { "owned" };
        self.rate("scout_capacity", population, capacity);
        if capacity && relevant {
            self.rate("scout_live_view", population, watched);
            if watched {
                self.rate("return_visit", population, followed);
            }
            if !followed && !self.flagged.contains(&id) {
                self.unusual(day,id,"no_follow_up",i64::from(!watched),format!("market={population} watched={watched} relevant={relevant} capacity={capacity}"));
            }
        }
    }
}
