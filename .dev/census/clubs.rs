use chrono::NaiveDate;
use core::SimulatorData;
use core::transfers::TransferType;
use std::collections::{BTreeMap, BTreeSet, HashMap};

#[derive(Default)]
struct SeasonRow {
    promoted_on: Option<NaiveDate>,
    recorded_prior: Option<u32>,
    division: u32,
    year: i32,
    fee_room: f64,
    wage_room: Option<f64>,
    gaps: Option<usize>,
    loans_in: usize,
    loans_out: usize,
    purchases: usize,
    frees: usize,
    moves: usize,
}

impl SeasonRow {
    fn distance(&self, other: &Self) -> Option<f64> {
        let wages = self
            .wage_room
            .zip(other.wage_room)
            .map_or(0.0, |(a, b)| (a.ln_1p() - b.ln_1p()).abs());
        let fees = (self.fee_room.ln_1p() - other.fee_room.ln_1p()).abs();
        Some(wages + fees + self.gaps?.abs_diff(other.gaps?) as f64)
    }
}

#[derive(Default)]
pub(super) struct ClubSeasons {
    rows: BTreeMap<(u32, u32, i32), SeasonRow>,
    memberships: Memberships,
}

type DivisionSeason = (u32, i32);

#[derive(Default)]
struct Memberships {
    dates: HashMap<u32, Vec<(NaiveDate, Option<DivisionSeason>)>>,
    seasons: HashMap<(u32, i32), BTreeSet<u32>>,
}

impl Memberships {
    fn latest(&self, club: u32) -> Option<DivisionSeason> {
        self.dates.get(&club)?.last()?.1
    }

    fn year(&self, club: u32, division: u32, calendar: i32, promotion: Option<i32>) -> i32 {
        let same_division = self.latest(club).filter(|(league, _)| *league == division);
        same_division
            .map_or(calendar, |(_, prior)| prior.max(calendar))
            .max(promotion.unwrap_or(calendar))
    }

    fn record(&mut self, club: u32, date: NaiveDate, placement: Option<DivisionSeason>) {
        if placement == self.latest(club) {
            return;
        }
        let dates = self.dates.entry(club).or_default();
        if dates.last().is_some_and(|(on, _)| *on == date) {
            dates.pop();
        }
        dates.push((date, placement));
        if let Some((division, year)) = placement {
            self.seasons
                .entry((club, year))
                .or_default()
                .insert(division);
        }
    }

    fn at(&self, club: u32, date: NaiveDate) -> Option<DivisionSeason> {
        let dates = self.dates.get(&club)?;
        let next = dates.partition_point(|(on, _)| *on <= date);
        dates.get(next.checked_sub(1)?)?.1
    }

    fn context(&self, club: u32, row: &SeasonRow, on: Option<NaiveDate>) -> &'static str {
        if row
            .promoted_on
            .is_some_and(|promotion| on.is_none_or(|date| date >= promotion))
        {
            return "promoted";
        }
        let same =
            |divisions: &BTreeSet<u32>| divisions.len() == 1 && divisions.contains(&row.division);
        let prior = self
            .seasons
            .get(&(club, row.year - 1))
            .map_or(row.recorded_prior == Some(row.division), same);
        if prior && self.seasons.get(&(club, row.year)).is_some_and(same) {
            "continuing"
        } else {
            "other_or_unknown"
        }
    }
}

impl ClubSeasons {
    pub(super) fn year(&self, club: u32) -> Option<i32> {
        self.memberships.latest(club).map(|(_, year)| year)
    }

    pub(super) fn observe(&mut self, data: &SimulatorData, date: NaiveDate) {
        for country in data.continents.iter().flat_map(|c| &c.countries) {
            let calendars: HashMap<_, _> = country
                .leagues
                .leagues
                .iter()
                .filter(|l| !l.friendly)
                .map(|l| {
                    (
                        l.id,
                        l.settings.season_calendar().season_of(date).opening_year,
                    )
                })
                .collect();
            for club in &country.clubs {
                let registration = club.teams.main().and_then(|team| {
                    let division = team.league_id?;
                    Some((team, division, *calendars.get(&division)?))
                });
                let Some((team, division, calendar_year)) = registration else {
                    self.memberships.record(club.id, date, None);
                    continue;
                };
                // A promoted side has entered next season's division even when
                // the calendar still identifies the campaign that just ended.
                let promotion = club
                    .transfer_plan
                    .promotion
                    .filter(|p| p.league_id == division && p.on <= date);
                let year = self.memberships.year(
                    club.id,
                    division,
                    calendar_year,
                    promotion.map(|p| p.season_start_year),
                );
                let key = (club.id, division, year);
                self.memberships
                    .record(club.id, date, Some((division, year)));
                let row = self.rows.entry(key).or_insert_with(|| {
                    let prior = u16::try_from(year - 1)
                        .ok()
                        .and_then(|year| team.league_history.league_for_season(year));
                    let wage_room = club.finance.wage_budget.as_ref().map(|budget| {
                        (budget.amount
                            - club
                                .teams
                                .iter()
                                .map(|t| f64::from(t.get_annual_salary()))
                                .sum::<f64>())
                        .max(0.0)
                    });
                    SeasonRow {
                        division,
                        year,
                        recorded_prior: prior,
                        fee_room: club
                            .finance
                            .transfer_budget
                            .as_ref()
                            .map_or(club.transfer_plan.available_budget(), |b| b.amount)
                            .max(0.0),
                        wage_room,
                        ..Default::default()
                    }
                });
                if let Some(review) = promotion.filter(|p| p.season_start_year == year) {
                    row.promoted_on.get_or_insert(review.on);
                }
                if row.gaps.is_none()
                    && let Some(brief) = &club.transfer_plan.brief
                    && promotion.is_none_or(|p| brief.planned_on >= p.on)
                {
                    row.gaps = Some(brief.slots.iter().filter(|s| s.gap > 0).count());
                }
            }
        }
    }

    pub(super) fn context(&self, club: u32, date: NaiveDate) -> &'static str {
        let Some((division, year)) = self.memberships.at(club, date) else {
            return "unknown";
        };
        self.rows
            .get(&(club, division, year))
            .map_or("unknown", |row| {
                self.memberships.context(club, row, Some(date))
            })
    }

    pub(super) fn moved(&mut self, from: u32, to: u32, kind: &TransferType) {
        if let Some((division, year)) = self.memberships.latest(to)
            && let Some(row) = self.rows.get_mut(&(to, division, year))
        {
            row.moves += 1;
            match kind {
                TransferType::Permanent => row.purchases += 1,
                TransferType::Free => row.frees += 1,
                TransferType::Loan(_) => row.loans_in += 1,
            }
        }
        if matches!(kind, TransferType::Loan(_))
            && let Some((division, year)) = self.memberships.latest(from)
            && let Some(row) = self.rows.get_mut(&(from, division, year))
        {
            row.loans_out += 1;
        }
    }

    fn closest_peer(&self, row: &SeasonRow) -> (usize, Option<(u32, &SeasonRow, f64)>) {
        let peers = self.rows.iter().filter(|(key, other)| {
            other.year == row.year
                && other.division == row.division
                && self.memberships.context(key.0, other, None) == "continuing"
        });
        let eligible = peers.clone().count();
        let nearest = peers
            .filter_map(|(&(id, _, _), other)| Some((id, other, row.distance(other)?)))
            .min_by(|a, b| a.2.total_cmp(&b.2).then(a.0.cmp(&b.0)));
        (eligible, nearest)
    }

    pub(super) fn report(&self) {
        let mut matched = 0usize;
        let mut promoted = 0usize;
        for (&(club, _, _), row) in &self.rows {
            let context = self.memberships.context(club, row, None);
            println!(
                "pathway club-season club={club} league={} season={} context={} fee_room={} wage_room={:?} initial_gaps={:?} loans_in={} loans_out={} purchases={} free={} arrivals={}",
                row.division,
                row.year,
                context,
                row.fee_room,
                row.wage_room,
                row.gaps,
                row.loans_in,
                row.loans_out,
                row.purchases,
                row.frees,
                row.moves
            );
            if context != "promoted" {
                continue;
            }
            promoted += 1;
            let (eligible, peer) = self.closest_peer(row);
            if let Some((id, other, distance)) = peer {
                matched += 1;
                println!(
                    "pathway promotion-match season={} division={} promoted={club} continuing={id} distance={distance:.3} eligible_peers={eligible} loans_in={}/{} purchases={}/{} free={}/{}",
                    row.year,
                    row.division,
                    row.loans_in,
                    other.loans_in,
                    row.purchases,
                    other.purchases,
                    row.frees,
                    other.frees
                );
            } else {
                println!(
                    "pathway promotion-match season={} division={} promoted={club} continuing=unknown eligible_peers={eligible}",
                    row.year, row.division
                );
            }
        }
        println!(
            "pathway promotion-matches matched={matched} promoted_club_seasons={promoted} all_club_seasons={}",
            self.rows.len()
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fixture;

    impl Fixture {
        fn august(year: i32) -> NaiveDate {
            NaiveDate::from_ymd_opt(year, 8, 1).unwrap()
        }

        fn place(
            clubs: &mut ClubSeasons,
            club: u32,
            division: u32,
            year: i32,
            date: NaiveDate,
        ) -> &mut SeasonRow {
            clubs.memberships.record(club, date, Some((division, year)));
            clubs
                .rows
                .entry((club, division, year))
                .or_insert_with(|| SeasonRow {
                    division,
                    year,
                    gaps: Some(1),
                    fee_room: 80_000.0,
                    wage_room: Some(100_000.0),
                    ..Default::default()
                })
        }
    }

    #[test]
    fn continuing_peers_require_unique_adjacent_memberships_and_comparable_gaps() {
        let mut clubs = ClubSeasons::default();
        for club in [3, 4, 5, 6] {
            Fixture::place(&mut clubs, club, 10, 2026, Fixture::august(2026));
            Fixture::place(&mut clubs, club, 10, 2027, Fixture::august(2027));
        }
        clubs.rows.get_mut(&(3, 10, 2027)).unwrap().gaps = None;
        assert_eq!(clubs.context(4, Fixture::august(2026)), "other_or_unknown");
        assert_eq!(clubs.context(4, Fixture::august(2027)), "continuing");
        // A second division observed for the same year invalidates that year's
        // apparent continuity even when the first observation looked plausible.
        Fixture::place(
            &mut clubs,
            6,
            12,
            2027,
            Fixture::august(2027).succ_opt().unwrap(),
        );
        assert_eq!(clubs.context(6, Fixture::august(2027)), "other_or_unknown");
        Fixture::place(&mut clubs, 6, 12, 2028, Fixture::august(2028)).recorded_prior = Some(12);
        assert_eq!(clubs.context(6, Fixture::august(2028)), "other_or_unknown");
        Fixture::place(&mut clubs, 7, 9, 2026, Fixture::august(2026));
        Fixture::place(&mut clubs, 7, 10, 2027, Fixture::august(2027)).promoted_on =
            Some(Fixture::august(2027));
        let promoted = &clubs.rows[&(7, 10, 2027)];
        let (eligible, nearest) = clubs.closest_peer(promoted);
        assert_eq!(eligible, 3);
        assert_eq!(nearest.map(|(id, _, dist)| (id, dist)), Some((4, 0.0)));
    }

    #[test]
    fn an_early_promotion_uses_the_new_calendar_until_rollover_and_contacts_follow_the_date() {
        let mut clubs = ClubSeasons::default();
        let june = NaiveDate::from_ymd_opt(2027, 6, 1).unwrap();
        Fixture::place(&mut clubs, 1, 20, 2026, Fixture::august(2026));
        assert_eq!(clubs.memberships.year(1, 10, 2026, Some(2027)), 2027);
        Fixture::place(&mut clubs, 1, 10, 2027, june).promoted_on = Some(june);
        assert_eq!(clubs.memberships.year(1, 10, 2026, None), 2027);
        assert_eq!(clubs.memberships.year(1, 10, 2027, None), 2027);
        assert_eq!(
            clubs.context(1, june.pred_opt().unwrap()),
            "other_or_unknown"
        );
        assert_eq!(clubs.context(1, june), "promoted");
        assert_eq!(clubs.context(1, Fixture::august(2027)), "promoted");
        Fixture::place(&mut clubs, 1, 10, 2028, Fixture::august(2028));
        assert_eq!(clubs.context(1, Fixture::august(2028)), "continuing");
        assert_eq!(clubs.context(1, june), "promoted");
        assert_eq!(clubs.context(1, Fixture::august(2025)), "unknown");
        clubs.memberships.record(1, Fixture::august(2029), None);
        assert_eq!(clubs.context(1, Fixture::august(2029)), "unknown");
    }

    #[test]
    fn unobserved_adjacent_year_requires_recorded_division_history() {
        let mut clubs = ClubSeasons::default();
        Fixture::place(&mut clubs, 1, 10, 2026, Fixture::august(2026));
        Fixture::place(&mut clubs, 1, 10, 2028, Fixture::august(2028));
        assert_eq!(clubs.context(1, Fixture::august(2028)), "other_or_unknown");
        Fixture::place(&mut clubs, 2, 10, 2026, Fixture::august(2026)).recorded_prior = Some(10);
        assert_eq!(clubs.context(2, Fixture::august(2026)), "continuing");
        Fixture::place(&mut clubs, 3, 20, 2026, Fixture::august(2026));
        Fixture::place(&mut clubs, 3, 10, 2027, Fixture::august(2027)).recorded_prior = Some(10);
        assert_eq!(clubs.context(3, Fixture::august(2027)), "other_or_unknown");
    }
}
