mod replay;
use super::*;
use serde::{Deserialize, Serialize};
use simulator_core::club::player::statistics::{
    AppearanceCompetition, AppearanceEvidence, MatchPerformance,
};
use simulator_core::{Player, PlayerStatusType, Team};
use std::fs::File;
use std::io::{BufWriter, Write};
use web::{PotentialStarsView, StarRating};

type Pair = [Option<u8>; 2];

#[derive(Default, Debug)]
struct Distribution {
    // Established, provisional, missing. Bands are indexed by half stars.
    status: [usize; 3],
    bands: [usize; 11],
    confidence: u64,
    down_same_up: [usize; 3],
}

impl Distribution {
    fn record(&mut self, field: StarRating, previous: Option<u8>) {
        if let Some(band) = Self::band(field) {
            self.status[usize::from(field.provisional)] += 1;
            self.bands[usize::from(band)] += 1;
            self.confidence += u64::from(field.confidence);
            if let Some(old) = previous {
                self.down_same_up[(1 + band.cmp(&old) as i8) as usize] += 1;
            }
        } else {
            self.status[2] += 1;
        }
    }

    fn band(field: StarRating) -> Option<u8> {
        field.known.then_some(2 * field.full + u8::from(field.half))
    }
}

#[derive(Default, Debug)]
struct Segment {
    rows: usize,
    fields: [Distribution; 2],
    gaps: [usize; 11],
}

impl Segment {
    fn record(&mut self, fields: [StarRating; 2], previous: Pair) {
        self.rows += 1;
        for ((dist, field), old) in self.fields.iter_mut().zip(fields).zip(previous) {
            dist.record(field, old);
        }
        if let [Some(a), Some(p)] = fields.map(Distribution::band) {
            self.gaps[usize::from(p - a)] += 1;
        }
    }

    fn report(&self, date: NaiveDate, label: &str) {
        for d in &self.fields {
            assert_eq!(self.rows, d.status.iter().sum::<usize>());
            assert_eq!(self.rows, d.status[2] + d.bands.iter().sum::<usize>());
        }
        println!("ratings {date} {label} {self:?}");
    }
}

// Keep the evidence available on the forecast date separately from follow-up.
// Only public club appearances enter this paired comparison.
#[derive(Serialize, Deserialize)]
struct Game {
    date: NaiveDate,
    id: String,
    competition: Option<AppearanceCompetition>,
    slug: String,
    league_slug: String,
    league: Option<u16>,
    opponent: Option<u16>,
    side: Option<u32>,
    kind: Option<TeamType>,
    shirt: Option<PlayerPositionType>,
    minutes: u32,
    line: MatchPerformance,
}

impl Game {
    fn capture(row: &AppearanceEvidence) -> Option<Self> {
        let c = &row.context;
        Some(Self {
            date: c.date?,
            id: c.fixture_id.as_deref()?.to_owned(),
            competition: c.competition,
            slug: c.competition_slug.clone(),
            league_slug: c.side.league_slug.clone(),
            league: c.league_reputation,
            opponent: c.opponent_reputation,
            side: c.team_id,
            kind: c.team_type,
            shirt: row.position,
            minutes: row.minutes?,
            line: row.performance?,
        })
    }
}

#[derive(Serialize, Deserialize)]
struct Forecast {
    id: u32,
    birth: NaiveDate,
    shirt: PlayerPositionType,
    cutoff: NaiveDate,
    opinion: [Option<RoleReading>; 2],
    bands: Pair,
    games: Vec<Game>,
}

impl Forecast {
    fn capture(p: &Player, date: NaiveDate) -> Option<Self> {
        let rows = p
            .public_appearances(date)
            .filter(|r| r.performance.is_some())
            .collect::<Vec<_>>();
        // The replay corpus is club football. Exclude mixed international records.
        if rows.iter().any(|r| r.context.national_side.is_some()) {
            return None;
        }
        let games: Vec<_> = rows.into_iter().filter_map(Game::capture).collect();
        if games.is_empty() {
            return None;
        }
        let shirt = p.position();
        let reading = RoleAssessment::read(
            p,
            shirt,
            TacticalDuty::for_shirt(shirt, None),
            FootballObserver::Public,
            date,
        );
        let view = PotentialStarsView::public(p, date);
        Some(Self {
            id: p.id,
            birth: p.birth_date,
            shirt,
            cutoff: date,
            opinion: [reading.for_shirt(), reading.projection()],
            bands: [view.current, view.potential].map(Distribution::band),
            games,
        })
    }
}

#[derive(Default)]
pub(super) struct RatingCensus {
    previous: BTreeMap<u32, Pair>,
    forecasts: Vec<Forecast>,
}

impl RatingCensus {
    const EXAMPLES: [&str; 4] = ["palermo", "real-madrid", "palermo-u18", "real-madrid-u18"];

    fn read(team: &Team, p: &Player, date: NaiveDate, parent: bool) -> [StarRating; 2] {
        let view = if parent {
            PotentialStarsView::for_club(p, team.staffs.head_coach(), None, None, date)
        } else {
            PotentialStarsView::for_team(p, team, date)
        };
        [view.current, view.potential]
    }

    pub(super) fn sample(&mut self, world: &SimulatorData, day: u32, days: u32) {
        let date = world.date.date();
        let mut segments: BTreeMap<String, Segment> = BTreeMap::new();
        let mut plans = [0usize; 9];
        let mut shares = [0.0f64; 9];
        let mut reports = BTreeMap::<String, usize>::new();
        let mut shortlists = 0;
        let mut checked = false;
        for club in world
            .continents
            .iter()
            .flat_map(|c| &c.countries)
            .flat_map(|c| &c.clubs)
        {
            for r in &club.transfer_plan.scouting_reports {
                *reports
                    .entry(format!("{:?}", r.recommendation))
                    .or_default() += 1;
            }
            shortlists += club.transfer_plan.shortlists.len();
            for team in club.teams.iter() {
                let plan = &team.staffs.head_coach().squad_plan;
                let tier = match team
                    .league_id
                    .and_then(|id| world.league(id))
                    .map(|l| l.reputation)
                {
                    _ if team.team_type.is_youth() => "youth",
                    None => "unrated",
                    Some(0..=3999) => "lower",
                    Some(4000..=7499) => "middle",
                    Some(_) => "top",
                };
                for p in team
                    .players
                    .iter()
                    .filter(|p| !p.statuses.get().contains(&PlayerStatusType::Ret))
                {
                    let fields = Self::read(team, p, date, false);
                    if !checked {
                        let before = format!("{p:?}");
                        assert_eq!(fields, Self::read(team, p, date, false));
                        assert_eq!(before, format!("{p:?}"));
                        checked = true;
                    }
                    if let Some(e) = plan.entry(p.id) {
                        let i = e.role.as_u8() as usize;
                        plans[i] += 1;
                        shares[i] += f64::from(e.share);
                    }
                    let previous = self
                        .previous
                        .insert(p.id, fields.map(Distribution::band))
                        .unwrap_or_default();
                    let age = match p.age(date) {
                        0..=18 => "u19",
                        19..=22 => "19-22",
                        23..=29 => "23-29",
                        _ => "30+",
                    };
                    let pos = format!("{:?}", p.position().position_group());
                    for label in ["all", &pos, tier, age, &format!("{pos}/{tier}/{age}")] {
                        segments
                            .entry(label.to_owned())
                            .or_default()
                            .record(fields, previous);
                    }
                    if Self::EXAMPLES.contains(&team.slug.as_str()) {
                        segments
                            .entry(team.slug.clone())
                            .or_default()
                            .record(fields, previous);
                    }
                    if let Some(parent) = p
                        .contract_loan
                        .as_ref()
                        .and_then(|l| l.loan_from_team_id)
                        .and_then(|id| world.team(id))
                        .filter(|t| Self::EXAMPLES.contains(&t.slug.as_str()))
                    {
                        segments
                            .entry(parent.slug.clone())
                            .or_default()
                            .record(Self::read(parent, p, date, true), [None; 2]);
                    }
                    if day == days / 2
                        && p.id.is_multiple_of(16)
                        && let Some(f) = Forecast::capture(p, date)
                    {
                        self.forecasts.push(f);
                    }
                }
            }
        }
        assert!(checked);
        for (label, segment) in segments {
            segment.report(date, &label);
        }
        println!(
            "plans {date} counts={plans:?} shares={shares:.1?} reports={reports:?} shortlists={shortlists}"
        );
        if day == days {
            self.follow_up(world);
        }
    }

    fn follow_up(&self, world: &SimulatorData) {
        let path = var("OF_RATING_SAMPLE").unwrap_or_else(|_| "target/ratings.jsonl".into());
        let mut output = BufWriter::new(File::create(path).unwrap());
        for f in &self.forecasts {
            let later: Vec<_> = world
                .player(f.id)
                .into_iter()
                .flat_map(|p| p.public_appearances(world.date.date()))
                .filter(|r| {
                    r.context.national_side.is_none()
                        && r.context.date.is_some_and(|d| d > f.cutoff)
                })
                .filter_map(Game::capture)
                .collect();
            serde_json::to_writer(&mut output, &(f, later)).unwrap();
            writeln!(output).unwrap();
        }
        output.flush().unwrap();
        println!("paired_forecasts={}", self.forecasts.len());
    }
}
