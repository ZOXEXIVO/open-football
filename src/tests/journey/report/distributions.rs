//! Survey seasons begin on the run anniversary. League opportunities instead
//! follow the actual campaign so that e.g. a spring league remains intact.
use super::{Rate, Run, SimulatorData};
use chrono::{Datelike, NaiveDate};
use simulator_core::league::League;
use simulator_core::{
    Club, CompetitionId, FixtureId, Person, Player, PlayerFieldPositionGroup, RoundId, TeamType,
};
use std::collections::{BTreeMap, HashMap};
use std::fs::{File, write};
use std::io::{BufWriter, Write};
use std::mem::swap;
use std::path::Path;

#[derive(Default)]
struct Distribution {
    values: BTreeMap<i64, u64>,
    n: u64,
    mean: f64,
    squared_deviation: f64,
}

impl Distribution {
    fn add(&mut self, value: i64) {
        *self.values.entry(value).or_default() += 1;
        self.n += 1;
        let delta = value as f64 - self.mean;
        self.mean += delta / self.n as f64;
        self.squared_deviation += delta * (value as f64 - self.mean);
    }

    fn percentile(&self, rank: u64) -> i64 {
        let target = (self.n * rank).div_ceil(100).max(1);
        let mut count = 0;
        for (&value, &n) in &self.values {
            count += n;
            if count >= target {
                return value;
            }
        }
        unreachable!("no samples in reported distribution")
    }
}

impl Rate {
    // Descriptive binomial intervals. Repeated observations of a player,
    // coach or club are correlated, not independent trials.
    fn interval(&self) -> Option<(f64, f64)> {
        if self.base == 0 {
            return None;
        }
        assert!(self.count <= self.base);
        let z = 1.959963984540054;
        let n = self.base as f64;
        let p = self.count as f64 / n;
        let denominator = 1.0 + z * z / n;
        let centre = (p + z * z / (2.0 * n)) / denominator;
        let radius = z * ((p * (1.0 - p) + z * z / (4.0 * n)) / n).sqrt() / denominator;
        Some((
            100.0 * (centre - radius).max(0.0),
            100.0 * (centre + radius).min(1.0),
        ))
    }

    fn add(&mut self, hit: bool) {
        self.total(u64::from(hit), 1);
    }

    fn total(&mut self, count: u64, base: u64) {
        assert!(count <= base);
        self.count += count;
        self.base += base;
    }

    fn percent(&self) -> String {
        self.per_hundred()
            .map_or_else(|| "NA".into(), |n| format!("{n:.4}"))
    }
}

#[derive(Default)]
struct Usage {
    starts: Rate,
    played: Rate,
    minutes: u64,
}

impl Usage {
    fn add(&mut self, start: bool, minutes: Option<u16>) {
        self.starts.add(start);
        if let Some(minutes) = minutes {
            self.played.add(minutes > 0);
            self.minutes += u64::from(minutes);
        }
    }
}

#[derive(Clone, Copy)]
struct Opening {
    age: u8,
    ability: u8,
    role: PlayerFieldPositionGroup,
    academy: bool,
    senior_minutes: u32,
}

impl Opening {
    fn of(player: &Player, date: NaiveDate, team: Option<TeamType>) -> Self {
        Self {
            age: player.age(date),
            ability: player.player_attributes.current_ability,
            role: player.position().position_group(),
            academy: team.is_some_and(|team| team.is_youth()),
            senior_minutes: 0,
        }
    }

    fn cohort(&self) -> String {
        let ages = match self.age {
            ..=17 => "u18",
            18..=21 => "18-21",
            22..=29 => "22-29",
            30..=34 => "30-34",
            _ => "35+",
        };
        format!("{ages}-{:?}", self.role)
    }
}

type Band = (i32, &'static str, String);
#[derive(Default)]
pub(crate) struct Survey {
    pub(crate) population: usize,
    start: Option<NaiveDate>,
    season: i32,
    observe: bool,
    opening: HashMap<u32, Opening>,
    previous: HashMap<u32, Opening>,
    managers: HashMap<u32, Option<u32>>,
    rates: BTreeMap<Band, Rate>,
    distributions: BTreeMap<Band, Distribution>,
    usage: BTreeMap<(u16, u32, usize), Usage>,
    history: Vec<String>,
}

impl Survey {
    pub(crate) fn new(run: &Run) -> Self {
        Self {
            start: Some(run.start),
            season: run.start.year(),
            observe: run.observe,
            ..Self::default()
        }
    }

    pub(crate) fn day(&mut self, day: NaiveDate) {
        self.season = day.year()
            - i32::from(
                self.start
                    .is_some_and(|start| (day.month(), day.day()) < (start.month(), start.day())),
            );
    }

    pub(crate) fn rate(&mut self, metric: &'static str, band: &str, hit: bool) {
        self.rates
            .entry((self.season, metric, band.to_owned()))
            .or_default()
            .add(hit);
    }

    pub(crate) fn sample(&mut self, metric: &'static str, band: &str, value: i64) {
        self.distributions
            .entry((self.season, metric, band.to_owned()))
            .or_default()
            .add(value);
    }

    pub(crate) fn training(&mut self, opportunities: u32, inactive: u32) {
        if opportunities > 0 {
            self.rates
                .entry((
                    self.season,
                    "training_unavailable",
                    "player_opportunities".into(),
                ))
                .or_default()
                .total(inactive.into(), opportunities.into());
        }
    }

    pub(crate) fn roster(&mut self, p: &Player, age: u8, free: bool) {
        let band = if free {
            "free"
        } else if age <= 21 {
            "u22"
        } else if age >= 30 {
            "30+"
        } else {
            "22-29"
        };
        let injury = &p.player_attributes;
        self.rate("injured_player_snapshots", band, injury.is_injured);
        if injury.is_injured {
            self.sample(
                "injury_days_remaining",
                band,
                injury.injury_days_remaining.into(),
            );
        }
    }

    pub(crate) fn club(&mut self, club: &Club, weekly: bool) {
        let Some(team) = club.teams.main() else {
            return;
        };
        let manager = team.staffs.social_head_coach().map(|manager| manager.id);
        let size = match team.reputation.world {
            0..=2999 => "small",
            3000..=6999 => "medium",
            _ => "large",
        };
        if let Some(old) = self.managers.insert(club.id, manager) {
            if old.is_some() {
                self.rate("manager_exits_per_occupied_club_day", size, old != manager);
            }
            self.rate("manager_vacant_club_days", size, manager.is_none());
        }
        if weekly {
            let pressure = &club.board.pressure;
            self.sample(
                "supporter_pressure_weekly",
                size,
                pressure.supporter_pressure.into(),
            );
            self.sample(
                "media_pressure_weekly",
                size,
                pressure.media_pressure.into(),
            );
        }
    }

    pub(crate) fn league(fixture: Option<FixtureId>) -> Option<(u16, u32)> {
        let id = fixture?;
        if let CompetitionId::DomesticLeague(league) = id.edition.competition
            && matches!(id.round, RoundId::League { .. })
        {
            Some((id.edition.start_year, league))
        } else {
            None
        }
    }

    pub(crate) fn draw(&mut self, (year, id): (u16, u32), draw: bool) {
        if !self.observe {
            return;
        }
        self.rates
            .entry((year.into(), "league_draws", format!("league_{id}")))
            .or_default()
            .add(draw);
    }

    pub(crate) fn settled_league(&mut self, league: &League, day: NaiveDate) {
        if league.friendly || league.is_cup {
            return;
        }
        let Some(result) = league
            .last_settlement
            .as_ref()
            .filter(|s| s.closed_on == day)
        else {
            return;
        };
        for row in &result.table {
            if row.played == 0 {
                continue;
            }
            let campaign = i32::from(result.opening_year);
            let measure = (
                campaign,
                "earned_points_per_100_games",
                format!("league_{}", league.id),
            );
            let points = 100.0 * f64::from(row.points) / f64::from(row.played);
            self.distributions
                .entry(measure)
                .or_default()
                .add(points.round() as i64);
        }
    }

    pub(crate) fn involvement(
        &mut self,
        edition: Option<(u16, u32)>,
        id: u32,
        role: usize,
        start: bool,
        minutes: Option<u16>,
    ) {
        if let Some((year, league)) = edition {
            self.usage
                .entry((year, league, role))
                .or_default()
                .add(start, minutes);
        }
        if let Some(row) = self.opening.get_mut(&id) {
            row.senior_minutes += u32::from(minutes.unwrap_or_default());
        }
    }
}

#[derive(Default)]
struct Retention {
    registered: usize,
    youth: usize,
    academy: usize,
    player_rows: usize,
    loan_spells: usize,
    team_games: usize,
    retired: usize,
    transfers: usize,
}

impl Retention {
    fn player(&mut self, p: &Player) {
        self.player_rows += p.statistics_history.items.len();
        self.loan_spells += p.statistics_history.completed_loans.len();
    }
}

impl Survey {
    // Follow every member of the opening population. Entrants join the next
    // cohort and never dilute this season's retirement or progression rates.
    fn observe_player(
        &mut self,
        p: &Player,
        date: NaiveDate,
        route: &'static str,
        team: Option<TeamType>,
    ) {
        if !self.observe {
            return;
        }
        let mut current = Opening::of(p, date, team);
        current.academy |= route == "academy";
        self.opening.insert(p.id, current);
        if let Some(old) = self.previous.remove(&p.id) {
            let band = old.cohort();
            self.rate("opening_cohort_retired", &band, false);
            self.sample(
                "ability_change_active",
                &band,
                i64::from(current.ability) - i64::from(old.ability),
            );
            self.sample("senior_minutes", &band, old.senior_minutes.into());
            if old.academy {
                self.rate("academy_to_first_team", &band, team == Some(TeamType::Main));
                self.rate("academy_senior_minutes", &band, old.senior_minutes > 0);
            }
        }
        if self.start != Some(date) {
            self.sample("age_at_census", route, current.age.into());
            self.sample("ability_at_census", route, current.ability.into());
        }
    }

    fn retirees(&mut self, p: &Player) {
        let Some(old) = self.previous.remove(&p.id) else {
            return;
        };
        let band = old.cohort();
        self.rate("opening_cohort_retired", &band, true);
        self.sample("retirement_opening_age", &band, old.age.into());
        self.sample("senior_minutes", &band, old.senior_minutes.into());
        if old.academy {
            self.rate("academy_to_first_team", &band, false);
            self.rate("academy_senior_minutes", &band, old.senior_minutes > 0);
        }
    }

    pub(crate) fn census(&mut self, world: &SimulatorData) {
        let date = world.date.date();
        let initial = self.start == Some(date);
        self.previous.clear();
        swap(&mut self.opening, &mut self.previous);
        let mut rows = Retention::default();
        for country in world.continents.iter().flat_map(|area| &area.countries) {
            rows.transfers += country.transfer_market.transfer_history.len();
            for club in &country.clubs {
                for team in club.teams.iter() {
                    rows.team_games += team.match_history.items().len();
                    for player in team.players.iter() {
                        rows.registered += 1;
                        let route = if team.team_type.is_youth() {
                            rows.youth += 1;
                            "youth"
                        } else if team.team_type == TeamType::Main {
                            "first_team"
                        } else {
                            "reserve"
                        };
                        rows.player(player);
                        self.observe_player(player, date, route, Some(team.team_type));
                    }
                }
                for player in club.academy.players.iter() {
                    rows.academy += 1;
                    rows.player(player);
                    self.observe_player(player, date, "academy", None);
                }
            }
            rows.retired += country.retired_players.len();
            for player in country.retired_players.iter() {
                rows.player(player);
                self.retirees(player);
            }
        }
        for player in world.free_agents.iter() {
            rows.player(player);
            self.observe_player(player, date, "free", None);
        }
        for external in world.external_registrations.players.values() {
            rows.player(&external.player);
            self.observe_player(&external.player, date, "external", None);
        }
        self.population = rows.registered
            + rows.academy
            + world.free_agents.len()
            + world.external_registrations.players.len();
        if !initial && self.observe {
            let losses = self
                .previous
                .values()
                .map(|row| row.cohort())
                .collect::<Vec<_>>();
            for band in losses {
                self.sample("untraced_opening_players", &band, 1);
            }
        }
        if self.history.is_empty() {
            self.history.push("as_of\tregistered\tincluding_youth\tacademy\tfree\texternal\tretired\tplayer_history_items\tcompleted_loans\tteam_history_games\tstored_matches\ttransfer_records\taward_shortlists".into());
        }
        self.history.push(format!(
            "{date}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
            rows.registered,
            rows.youth,
            rows.academy,
            world.free_agents.len(),
            world.external_registrations.players.len(),
            rows.retired,
            rows.player_rows,
            rows.loan_spells,
            rows.team_games,
            world.match_store.len(),
            rows.transfers,
            world.annual_awards.len()
        ));
    }

    pub(crate) fn tables(&self, out: &Path) {
        write(out.join("measures.txt"), Self::MEASURES).unwrap();
        let file = |name: &str| BufWriter::new(File::create(out.join(name)).unwrap());
        let mut rates = file("season_rates.tsv");
        writeln!(rates,"opening_year\tmeasure\tcohort\tcount\tdenominator\tper_100\twilson95_low\twilson95_high").unwrap();
        for ((year, metric, group), rate) in &self.rates {
            let Some((lo, hi)) = rate.interval() else {
                continue;
            };
            writeln!(
                rates,
                "{year}\t{metric}\t{group}\t{}\t{}\t{}\t{lo:.4}\t{hi:.4}",
                rate.count,
                rate.base,
                rate.percent()
            )
            .unwrap();
        }
        let mut distributions = file("distributions.tsv");
        writeln!(
            distributions,
            "opening_year\tmeasure\tcohort\tn\tmean\tsample_sd\tmin\tp10\tp50\tp90\tmax"
        )
        .unwrap();
        for ((year, metric, group), row) in &self.distributions {
            let sd = if row.n > 1 {
                format!("{:.4}", (row.squared_deviation / (row.n - 1) as f64).sqrt())
            } else {
                "NA".into()
            };
            let [min, p10, p50, p90, max] = [0, 10, 50, 90, 100].map(|rank| row.percentile(rank));
            writeln!(
                distributions,
                "{year}\t{metric}\t{group}\t{}\t{:.4}\t{sd}\t{min}\t{p10}\t{p50}\t{p90}\t{max}",
                row.n, row.mean
            )
            .unwrap();
        }
        let mut usage = file("league_usage.tsv");
        writeln!(usage,"opening_year\tleague\trole\teligible\tstarts\tstart_percent\tknown_minutes\tappearances\tinvolvement_percent\tminutes").unwrap();
        for ((year, league, role), row) in &self.usage {
            let role = PlayerFieldPositionGroup::ALL[*role];
            writeln!(
                usage,
                "{year}\t{league}\t{role:?}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
                row.starts.base,
                row.starts.count,
                row.starts.percent(),
                row.played.base,
                row.played.count,
                row.played.percent(),
                row.minutes
            )
            .unwrap();
        }
        let mut history = file("retention.tsv");
        writeln!(history, "{}", self.history.join("\n")).unwrap();
        for mut writer in [rates, distributions, usage, history] {
            writer.flush().unwrap();
        }
    }

    const MEASURES:&'static str="Survey years run from each anniversary to the next. The final survey may span a partial year. League draw rates, earned points per 100 games and league usage follow each competition's own opening year. Only settled tables contribute to earned points. The sample is one team per settled campaign.

Each league usage row counts available senior candidates by role at selection. Starts use all eligible opportunities. Involvement uses opportunities with known minutes and counts appearances with positive minutes. The minutes column sums their playing time. Each game counts once for league draws.

Season rates show observed events and denominators. Wilson 95% intervals describe binomial sampling uncertainty only. Repeated observations of individuals and clubs may be correlated. Distributions use nearest-rank percentiles. Sample standard deviation requires two observations.

Development, retirement and progression use traced opening players grouped by age and role at the opening census. New entrants join the next cohort. Ability changes compare players active at both censuses. Untraced opening players are reported separately. Academy progression includes academy and youth-team players. Senior minutes cover observed competitive first-team appearances.

Injury counts cover roster snapshots. Training availability counts observed opportunities excluding days without a session. Underuse requires at least eight eligible games since joining. Manager exits count changes from occupied posts per occupied club day. Supporter and media pressure are sampled weekly. Loan minutes require a completed assessment. Cross-border rates require a known origin and destination.

Retention counts stored records at the start, anniversaries and end in both observer modes. Registered players include youth teams. Academy, free and external pools are separate. Outliers retain their original dates and facts in issues.tsv. To inspect a sample, replay the same build, data, mode, workers, seed and start through its recorded day count.
";
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_and_long_leagues_keep_actual_opportunities_and_missing_minutes_separate() {
        let mut survey = Survey::default();
        for (league, games) in [(1, 22), (2, 46)] {
            for n in 0..games {
                survey.involvement(
                    Some((2027, league)),
                    1,
                    0,
                    n % 2 == 0,
                    Some(if n % 2 == 0 { 90 } else { 0 }),
                );
            }
            let row = &survey.usage[&(2027, league, 0)];
            assert_eq!(row.starts.base, games);
            assert_eq!(row.minutes, 45 * games);
            assert_eq!(row.played.per_hundred(), Some(50.0));
        }
        survey.involvement(Some((2027, 2)), 1, 0, false, None);
        let row = &survey.usage[&(2027, 2, 0)];
        assert_eq!((row.starts.base, row.played.base), (47, 46));
        assert_eq!(row.played.per_hundred(), Some(50.0));
    }

    #[test]
    fn an_anniversary_starts_new_denominators_but_leagues_follow_their_own_calendar() {
        let start = NaiveDate::from_ymd_opt(2026, 8, 1).unwrap();
        let mut survey = Survey {
            start: Some(start),
            observe: true,
            ..Survey::default()
        };
        for date in [
            start,
            start.with_year(2027).unwrap().pred_opt().unwrap(),
            start.with_year(2027).unwrap(),
        ] {
            survey.day(date);
            survey.rate("kept", "playing_time", date == start);
            survey.draw((2027, 44), true);
        }
        assert_eq!(
            survey.rates[&(2026, "kept", "playing_time".into())].per_hundred(),
            Some(50.)
        );
        assert_eq!(survey.rates[&(2027, "kept", "playing_time".into())].base, 1);
        let draws = &survey.rates[&(2027, "league_draws", "league_44".into())];
        assert_eq!(draws.base, 3);
        assert!(draws.interval().unwrap().0 < 50.0);
        assert!(Rate::default().interval().is_none());
    }

    #[test]
    fn duplicates_count_and_extreme_values_survive_the_percentile_summary() {
        let mut sample = Distribution::default();
        for value in [-5, -5, 0, 1, 1, 1, 1, 2, 2, 999] {
            sample.add(value);
        }
        assert_eq!(sample.n, 10);
        assert_eq!(
            [0, 10, 50, 90, 100].map(|p| sample.percentile(p)),
            [-5, -5, 1, 2, 999]
        );
    }
}
