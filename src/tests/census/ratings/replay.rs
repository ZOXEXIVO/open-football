use super::*;
use chrono::Datelike;
use simulator_core::club::player::builder::PlayerBuilder;
use simulator_core::club::player::statistics::{AppearanceContext, TeamInfo};
use simulator_core::shared::fullname::FullName;
use simulator_core::{
    PersonAttributes, PlayerAttributes, PlayerFieldPositionGroup, PlayerPosition, PlayerPositions,
    PlayerSkills,
};
use std::array::from_fn;
use std::io::{BufRead, BufReader};

impl Game {
    fn evidence(&self) -> AppearanceEvidence {
        AppearanceEvidence {
            context: Arc::new(AppearanceContext {
                fixture_id: Some(self.id.clone().into()),
                date: Some(self.date),
                season: self.date.year() as u16,
                cup_edition: None,
                club_id: None,
                team_id: self.side,
                national_side: None,
                team_type: self.kind,
                side: TeamInfo {
                    name: String::new(),
                    slug: String::new(),
                    reputation: 0,
                    league_name: String::new(),
                    league_slug: self.league_slug.clone(),
                },
                competition: self.competition,
                competition_slug: self.slug.clone(),
                round: None,
                opponent_team_id: None,
                opponent_reputation: self.opponent,
                league_reputation: self.league,
                standard: None,
            }),
            position: self.shirt,
            performance: Some(self.line),
            appearances: 1,
            starts: None,
            minutes: Some(self.minutes),
            is_loan: false,
        }
    }

    // Independent outcome measures. No estimates, reputation bonuses or scout inputs.
    fn events(&self, duty: TacticalDuty) -> (f32, f32) {
        let s = &self.line;
        let n = self.minutes as f32 / 90.0;
        if s.group == PlayerFieldPositionGroup::Goalkeeper {
            return (f32::from(s.saves[0]), f32::from(s.saves[1]));
        }
        let count = match duty {
            TacticalDuty::Defend => {
                f32::from(s.recoveries) + f32::from(s.blocks) + f32::from(s.pressures[0])
                    - f32::from(s.errors)
            }
            TacticalDuty::Support => {
                f32::from(s.progression) + 2.0 * f32::from(s.chances_created) + f32::from(s.assists)
            }
            TacticalDuty::Attack => {
                f32::from(s.goals.saturating_sub(s.penalties[0]))
                    + f32::from(s.assists)
                    + 0.25 * f32::from(s.shots[0])
                    + 0.25 * f32::from(s.crosses[0])
            }
        };
        (count, n)
    }
}

#[derive(Default)]
struct Outcome {
    minutes: f32,
    standing: f32,
    youth: bool,
    grade: f32,
    events: f32,
    chances: f32,
}

impl Outcome {
    fn measure(games: &[Game], shirt: PlayerPositionType) -> Option<Self> {
        let mut o = Self::default();
        let mut youth = 0.0;
        let duty = TacticalDuty::for_shirt(shirt, None);
        for g in games {
            if g.shirt.map_or(g.line.group, |s| s.position_group()) != shirt.position_group() {
                continue;
            }
            let Some(grade) = g.line.rating else { continue };
            let Some(standard) = g.league.or(g.opponent) else {
                continue;
            };
            let minutes = g.minutes as f32;
            o.minutes += minutes;
            o.grade += grade * minutes;
            o.standing += f32::from(standard) * minutes;
            let (events, chances) = g.events(duty);
            o.events += events;
            o.chances += chances;
            if g.kind.is_some_and(|t| t.is_youth()) {
                youth += minutes;
            }
        }
        if o.minutes < 270.0 {
            return None;
        }
        o.youth = youth > o.minutes / 2.0;
        o.grade /= o.minutes;
        o.standing /= o.minutes;
        Some(o)
    }

    fn comparable(&self, b: &Self) -> bool {
        self.youth == b.youth
            && (self.standing - b.standing).abs() <= 400.0
            && self.minutes.max(b.minutes) <= self.minutes.min(b.minutes) * 2.0
    }

    fn results(&self) -> [Option<f32>; 2] {
        [
            Some(self.grade),
            if self.chances > 0.0 {
                Some(self.events / self.chances)
            } else {
                None
            },
        ]
    }
}

struct Subject {
    slot: (PlayerFieldPositionGroup, TacticalDuty),
    prediction: [[Option<f32>; 2]; 4],
    early: Outcome,
    late: Outcome,
}

#[derive(Default)]
struct OrderingScore {
    wins: [f64; 4],
    pairs: usize,
}

impl OrderingScore {
    fn add(&mut self, values: [Option<f32>; 4], result: Option<f32>) {
        let Some(delta) = result.filter(|v| v.abs() > 1e-5) else {
            return;
        };
        if values.iter().any(Option::is_none) {
            return;
        }
        self.pairs += 1;
        for (sum, diff) in self.wins.iter_mut().zip(values) {
            let prediction = diff.unwrap();
            *sum += if prediction.abs() < 1e-5 {
                0.5
            } else if prediction.signum() == delta.signum() {
                1.0
            } else {
                0.0
            };
        }
    }

    fn report(&self, label: &str) {
        println!(
            "{label} pairs={} baseline/public/skilled/weak={:.5?}",
            self.pairs,
            self.wins.map(|x| x / self.pairs as f64)
        );
    }
}

impl Forecast {
    fn reconstruct(&self) -> Player {
        let mut p = PlayerBuilder::new()
            .id(self.id)
            .full_name(FullName::new(String::new(), String::new()))
            .country_id(1)
            .birth_date(self.birth)
            .attributes(PersonAttributes::default())
            .player_attributes(PlayerAttributes::default())
            .skills(PlayerSkills::default())
            .positions(PlayerPositions {
                positions: vec![PlayerPosition {
                    position: self.shirt,
                    level: 20,
                }],
            })
            .build()
            .unwrap();
        for g in &self.games {
            assert!(g.date <= self.cutoff);
            p.statistics.add_appearance_evidence(g.evidence());
        }
        p
    }

    fn ordered(reading: [Option<RoleReading>; 2]) -> [Option<f32>; 2] {
        let [now, peak] = reading;
        [
            now.map(|r| r.level),
            now.zip(peak).map(|(a, b)| (b.level - a.level).max(0.0)),
        ]
    }

    fn predict(&self) -> ([[Option<f32>; 2]; 4], Pair) {
        let p = self.reconstruct();
        let read = |observer| {
            let role = RoleAssessment::read(
                &p,
                self.shirt,
                TacticalDuty::for_shirt(self.shirt, None),
                observer,
                self.cutoff,
            );
            Self::ordered([role.for_shirt(), role.projection()])
        };
        let judge = |accuracy| CoachProfile {
            coach_seed: 17,
            judging_accuracy: accuracy,
            potential_accuracy: accuracy,
            ..CoachProfile::neutral()
        };
        let skilled = judge(0.95);
        let weak = judge(0.20);
        let view = PotentialStarsView::public(&p, self.cutoff);
        let bands = [view.current, view.potential].map(Distribution::band);
        (
            [
                Self::ordered(self.opinion),
                read(FootballObserver::Public),
                read(FootballObserver::External(&skilled)),
                read(FootballObserver::External(&weak)),
            ],
            bands,
        )
    }
}

impl Subject {
    fn compare(&self, b: &Self, scores: &mut [OrderingScore; 4]) {
        if self.slot != b.slot || !self.late.comparable(&b.late) || !self.early.comparable(&b.early)
        {
            return;
        }
        let delta = |i: usize| {
            from_fn(|j| {
                self.prediction[j][i]
                    .zip(b.prediction[j][i])
                    .map(|(x, y)| x - y)
            })
        };
        let change = |a: &Outcome, b: &Outcome| {
            a.results()
                .into_iter()
                .zip(b.results())
                .map(|(x, y)| x.zip(y).map(|(a, b)| a - b))
        };
        let late = change(&self.late, &b.late);
        let early = change(&self.early, &b.early);
        for (i, (future, initial)) in late.zip(early).enumerate() {
            scores[i].add(delta(0), future);
            if (self.early.grade - b.early.grade).abs() <= 0.2 {
                scores[2 + i].add(delta(1), future.zip(initial).map(|(a, b)| a - b));
            }
        }
    }
}

#[test]
#[ignore = "uses the baseline census's dated public evidence"]
fn replay_rating_forecasts() {
    let path = var("OF_RATING_SAMPLE").unwrap_or_else(|_| "target/ratings-before.jsonl".into());
    let mut subjects = Vec::new();
    let mut bands: [[BTreeSet<u8>; 2]; 2] = Default::default();
    let mut missing = [[0; 2]; 2];
    let mut total = 0;
    let mut absent = 0;
    let mut thin = 0;
    for line in BufReader::new(File::open(path).unwrap()).lines() {
        let (f, later): (Forecast, Vec<Game>) = serde_json::from_str(&line.unwrap()).unwrap();
        let (prediction, updated) = f.predict();
        total += 1;
        for (i, pair) in [f.bands, updated].into_iter().enumerate() {
            for (j, band) in pair.into_iter().enumerate() {
                if let Some(band) = band {
                    bands[i][j].insert(band);
                } else {
                    missing[i][j] += 1;
                }
            }
        }
        if later.is_empty() {
            absent += 1;
            continue;
        }
        assert!(later.iter().all(|g| g.date > f.cutoff));
        let Some((early, late)) =
            Outcome::measure(&f.games, f.shirt).zip(Outcome::measure(&later, f.shirt))
        else {
            thin += 1;
            continue;
        };
        subjects.push(Subject {
            slot: (
                f.shirt.position_group(),
                TacticalDuty::for_shirt(f.shirt, None),
            ),
            prediction,
            early,
            late,
        });
    }
    let mut scores: [OrderingScore; 4] = Default::default();
    for (i, subject) in subjects.iter().enumerate() {
        for other in &subjects[..i] {
            subject.compare(other, &mut scores);
        }
    }
    println!(
        "total={total} absent={absent} thin={thin} comparable={} bands={bands:?} missing={missing:?}",
        subjects.len()
    );
    for (label, score) in ["grade", "events", "grade_change", "events_change"]
        .into_iter()
        .zip(&scores)
    {
        score.report(label);
        assert!(score.pairs > 0);
        assert!(score.wins[1] >= score.wins[0], "{label} ordering regressed");
    }
    for i in 0..2 {
        assert!(
            bands[1][i].len() > bands[0][i].len(),
            "lost separation in column {i}"
        );
    }
    assert!(scores[0].wins[2] > scores[0].wins[3] && scores[1].wins[2] > scores[1].wins[3]);
}
