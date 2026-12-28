//! Diagnostic observations for the completed matches in one input cohort.
//! The acceptance bands are printed independently by MatchCalibrationStats.
use core::delivery_diag::{DeliveryCensus, DeliveryTally};
use core::r#match::engine::PassOriginRestart;
use core::r#match::engine::ball::ball::PossessionSource;
use core::r#match::engine::flow::result::PossessionEnd;
use core::r#match::{MatchCalibrationStats, MatchResultRaw};

struct Sample<'a> {
    raw: &'a MatchResultRaw,
    stats: MatchCalibrationStats,
    clock: bool,
    events: bool,
    timeline: bool,
}

impl<'a> Sample<'a> {
    fn new(raw: &'a MatchResultRaw) -> Self {
        let mut stats = MatchCalibrationStats::new();
        stats.record(raw);
        let clock = raw.tally.ball_in_play_ms + raw.tally.dead_total_ms() > 0;
        let events = !raw.player_stats.is_empty();
        let timeline = raw.score.is_some()
            && raw.match_time_ms > 0
            && raw.goal_timeline().len() as u64 == stats.home_goals + stats.away_goals;
        Self {
            raw,
            stats,
            clock,
            events,
            timeline,
        }
    }

    fn observed(&self) -> bool {
        self.raw.tally.team_census.ledger[0]
            .iter()
            .any(|l| l.ticks > 0)
    }

    fn attempts(&self, side: usize) -> u64 {
        let squad = if side == 0 {
            &self.raw.left_team_players
        } else {
            &self.raw.right_team_players
        };
        squad
            .main
            .iter()
            .chain(&squad.substitutes)
            .filter_map(|id| self.raw.player_stats.get(id))
            .map(|s| u64::from(s.passes_attempted))
            .sum()
    }

    fn exits(tally: &DeliveryTally, end: usize) -> u32 {
        tally.end.iter().flatten().map(|r| r[end]).sum()
    }
}

#[derive(Debug)]
struct Estimate {
    numerator: f64,
    denominator: f64,
    clusters: usize,
    se: Option<f64>,
}

impl Estimate {
    /// Ratio-of-sums standard error. Keep both home orders and every
    /// event in each fixture together in the seed's contribution.
    fn read(data: impl Iterator<Item = Option<(f64, f64)>>, paired: bool) -> Option<Self> {
        let observations: Vec<_> = data.collect();
        let size = if paired { 2 } else { 1 };
        let rows: Vec<_> = observations
            .chunks_exact(size)
            .filter_map(|cluster| {
                cluster
                    .iter()
                    .copied()
                    .try_fold((0.0, 0.0), |(x, y), row| row.map(|(a, b)| (a + x, b + y)))
            })
            .collect();
        Self::from_rows(&rows)
    }

    fn from_rows(rows: &[(f64, f64)]) -> Option<Self> {
        let (numerator, denominator) = rows.iter().fold((0., 0.), |(n, d), (a, b)| (n + a, d + b));
        if denominator <= 0.0 {
            return None;
        }
        let clusters = rows.len();
        let se = (clusters > 1).then(|| {
            let rate = numerator / denominator;
            let ss = rows
                .iter()
                .map(|(n, d)| (n - rate * d).powi(2))
                .sum::<f64>();
            (ss * clusters as f64 / (clusters - 1) as f64).sqrt() / denominator
        });
        Some(Self {
            numerator,
            denominator,
            clusters,
            se,
        })
    }

    fn print(&self, label: &str, reference: Option<f64>) {
        let rate = self.numerator / self.denominator;
        let se = self
            .se
            .map_or_else(|| "n/a".to_string(), |v| format!("{v:.4}"));
        let difference = reference.map_or_else(
            || "n/a".to_string(),
            |r| format!("{r:.4}  {:+.1}%", 100.0 * (rate / r - 1.0)),
        );
        println!(
            "  {label:<34} {:>10.2} / {:>10.2} = {rate:>9.4}  SE {se:>7}  seeds {:>4}  ref {difference}",
            self.numerator, self.denominator, self.clusters
        );
    }
}

pub struct ObservationReport<'a> {
    data: Vec<Sample<'a>>,
    paired: bool,
}

impl<'a> ObservationReport<'a> {
    pub fn print(matches: &[&'a MatchResultRaw], paired: bool) {
        let data = matches.iter().map(|&m| Sample::new(m)).collect();
        let report = Self { data, paired };
        println!(
            "\n--- OBSERVATIONS | {} games, fixtures per independent seed {} ---",
            matches.len(),
            if paired { 2 } else { 1 }
        );
        println!(
            "  Reference means from calibration.md, 2023/24 to 2025/26, 1140 matches, 2280 team appearances."
        );
        println!(
            "  SE measures simulated sampling error by seed. Rare event SE can be zero without ruling out unseen outcomes."
        );
        println!(
            "  Pass attempts estimated, completion pooled here. Provider definitions differ for passes, tackles, interceptions and xG."
        );
        println!(
            "  Missing measurements or zero exposure give n/a. Reference n/a means no comparable mean."
        );
        report.rates();
        report.tempo();
        report.turnovers();
        report.exits();
        report.scores();
    }

    fn line(
        &self,
        label: &str,
        reference: Option<f64>,
        observation: impl Fn(&Sample<'a>) -> Option<(f64, f64)>,
    ) {
        match Estimate::read(self.data.iter().map(observation), self.paired) {
            Some(e) => e.print(label, reference),
            None => println!("  {label:<34} n/a"),
        }
    }

    fn rates(&self) {
        let event = |label: &str,
                     reference: Option<f64>,
                     denominator: f64,
                     read: fn(&MatchCalibrationStats) -> f64| {
            self.line(label, reference, |s| {
                s.events.then(|| (read(&s.stats), denominator))
            });
        };
        event("passes/team", Some(451.4), 2., |s| {
            s.passes_attempted as f64
        });
        self.line("completed/attempted", Some(0.830), |s| {
            s.events.then_some((
                s.stats.passes_completed as f64,
                s.stats.passes_attempted as f64,
            ))
        });
        event("credited tackles/team", Some(17.31), 2., |s| {
            s.tackles as f64
        });
        event("controlled interceptions/team", Some(8.17), 2., |s| {
            s.interceptions as f64
        });
        self.line("goals including own goals/match", Some(2.988), |s| {
            s.raw
                .score
                .as_ref()
                .map(|_| ((s.stats.home_goals + s.stats.away_goals) as f64, 1.))
        });
        event("xG/match", Some(2.944), 1., |s| s.xg_total);
        event("shots/match", Some(26.166), 1., |s| s.shots as f64);
        event("on target/match", Some(9.114), 1., |s| {
            s.shots_on_target as f64
        });
        event("saves/team", Some(3.05), 2., |s| s.saves as f64);
        self.line("corners taken/match", Some(10.377), |s| {
            s.clock.then_some((
                f64::from(s.raw.tally.restarts_of(PassOriginRestart::Corner)),
                1.,
            ))
        });
        event("fouls/match", Some(21.933), 1., |s| s.fouls as f64);
        event("yellow cards/match", Some(3.990), 1., |s| {
            s.yellow_cards as f64
        });
        event("red cards/match", Some(0.130), 1., |s| s.red_cards as f64);
        self.line("own goals/match", None, |s| {
            (s.events && s.observed()).then_some((s.stats.own_goals as f64, 1.))
        });
    }

    fn tempo(&self) {
        self.line("elapsed minutes/match", None, |s| {
            (s.raw.match_time_ms > 0).then_some((s.raw.match_time_ms as f64 / 60000., 1.))
        });
        self.line("live minutes/match", None, |s| {
            s.clock
                .then_some((s.raw.tally.ball_in_play_ms as f64 / 60000., 1.))
        });
        self.line("player minutes/match", None, |s| {
            let stints = &s.raw.participation.stints;
            (!stints.is_empty()).then(|| {
                (
                    stints
                        .iter()
                        .map(|r| r.to_ms.saturating_sub(r.from_ms))
                        .sum::<u64>() as f64
                        / 60000.,
                    1.,
                )
            })
        });
        self.line("pass attempts/live minute", None, |s| {
            (s.clock && s.events).then_some((
                s.stats.passes_attempted as f64,
                s.raw.tally.ball_in_play_ms as f64 / 60000.,
            ))
        });
    }

    fn turnovers(&self) {
        println!(
            "  Live possessions include passes in flight. Turnover causes are the opponent's recorded acquisitions."
        );
        for (side, label) in ["home", "away"].into_iter().enumerate() {
            let minutes = |s: &Sample| s.raw.tally.team_census.live_ticks[side] as f64 / 6000.;
            self.line(&format!("{label} possession min/match"), None, |s| {
                s.observed().then_some((minutes(s), 1.))
            });
            self.line(&format!("{label} attempts/possession min"), None, |s| {
                (s.observed() && s.events).then(|| (s.attempts(side) as f64, minutes(s)))
            });
            self.line(&format!("{label} secs/possession"), None, |s| {
                s.observed().then_some((
                    minutes(s) * 60.,
                    f64::from(s.raw.tally.team_census.possessions[side].possessions),
                ))
            });
            for (end, name) in PossessionEnd::NAMES.iter().enumerate() {
                self.line(&format!("{label} ended {name}/match"), None, |s| {
                    s.observed().then_some((
                        f64::from(s.raw.tally.team_census.possessions[side].ended[end]),
                        1.,
                    ))
                });
            }
            for (cause, name) in PossessionSource::NAMES.iter().enumerate() {
                self.line(&format!("{label} lost to {name}/match"), None, |s| {
                    s.observed().then_some((
                        f64::from(s.raw.tally.team_census.turnovers[side][cause]),
                        1.,
                    ))
                });
            }
        }
    }

    fn exits(&self) {
        println!(
            "  Contacts can precede an exit or recovery. Awarded exits, crosses and shot contacts overlap."
        );
        let count = |name: &str, f: fn(&DeliveryTally) -> u32| {
            self.line(name, None, |s| {
                s.observed()
                    .then(|| (f64::from(f(&s.raw.tally.delivery)), 1.))
            })
        };
        count("touchline exits/match", |t| {
            t.throw_ins.iter().flatten().sum()
        });
        count("behind off defender/match", |t| t.corners.iter().sum());
        count("behind off attacker/match", |t| t.goal_kicks);
        count("cross behind for corner/match", |t| {
            Sample::exits(t, DeliveryCensus::BEHIND_CORNER)
        });
        count("cross behind for goal kick/match", |t| {
            Sample::exits(t, DeliveryCensus::BEHIND_GOAL_KICK)
        });
        count("pass blocks loose/match", |t| t.pass_blocks[0]);
        count("pass blocks controlled/match", |t| t.pass_blocks[1]);
        count("misplaced to opposition/match", |t| t.misplaced);
        count("missed challenges/match", |t| t.missed_challenges);
        count("shot blocks/match", |t| t.shot_blocks);
        self.line("shots off target incl blocks", None, |s| {
            s.events.then_some((
                s.stats.shots.saturating_sub(s.stats.shots_on_target) as f64,
                1.,
            ))
        });
        self.line("deliveries incomplete/match", None, |s| {
            s.events.then_some((
                s.stats
                    .passes_attempted
                    .saturating_sub(s.stats.passes_completed) as f64,
                1.,
            ))
        });
    }

    fn scores(&self) {
        self.line("home goal margin/match", None, |s| {
            s.raw
                .score
                .as_ref()
                .map(|_| (s.stats.home_goals as f64 - s.stats.away_goals as f64, 1.))
        });
        self.line("home wins/match", Some(0.432), |s| {
            s.raw.score.as_ref().map(|_| (s.stats.home_wins as f64, 1.))
        });
        self.line("draws/match", Some(0.245), |s| {
            s.raw.score.as_ref().map(|_| (s.stats.draws as f64, 1.))
        });
        for cohort in 0..if self.paired { 2 } else { 1 } {
            self.home_order(cohort);
        }
        for (era, time) in ["before 62", "from 62"].into_iter().enumerate() {
            for (state, name) in ["leading", "level", "trailing"].into_iter().enumerate() {
                self.line(&format!("goals/team min {name} {time}"), None, |s| {
                    let t = &s.stats.timeline;
                    s.timeline.then_some((
                        f64::from(t.state_goals[state][era]),
                        t.state_ms[state][era] / 60000.,
                    ))
                });
            }
        }
    }

    fn home_order(&self, cohort: usize) {
        let mut aggregate = MatchCalibrationStats::new();
        for s in self
            .data
            .iter()
            .skip(cohort)
            .step_by(if self.paired { 2 } else { 1 })
        {
            aggregate.scores.extend_from_slice(&s.stats.scores);
        }
        if !aggregate.scores.is_empty() {
            let actual = aggregate.scores.iter().filter(|(h, a)| h == a).count() as f64
                / aggregate.scores.len() as f64;
            let excess = aggregate.draw_surplus();
            println!(
                "  {} (n={}) home margin {:+.3}  independent draws {:.3}%   actual {:.3}%   surplus {:+.3} pp",
                ["AB", "BA"][cohort],
                aggregate.scores.len(),
                aggregate
                    .scores
                    .iter()
                    .map(|&(h, a)| f64::from(h) - f64::from(a))
                    .sum::<f64>()
                    / aggregate.scores.len() as f64,
                100. * (actual - excess),
                100. * actual,
                100. * excess
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_clock_and_unrecorded_actions_are_distinct_from_observed_zero() {
        let absent = MatchResultRaw::with_match_time(90 * 60_000);
        let sample = Sample::new(&absent);
        assert!(!sample.observed());
        assert!(!sample.clock);
        assert!(!sample.events);
        assert!(!sample.timeline);
        assert!(Estimate::read([None, Some((0., 0.))].into_iter(), false).is_none());
        let zero = Estimate::read([None, Some((0., 1.))].into_iter(), false).unwrap();
        assert_eq!((zero.numerator, zero.denominator, zero.se), (0., 1., None));
    }

    #[test]
    fn venue_swaps_stay_together_in_the_sampling_error_and_missing_pairs_are_excluded() {
        let fixtures = [
            Some((1., 1.)),
            Some((3., 1.)),
            Some((3., 1.)),
            Some((5., 1.)),
            Some((99., 1.)),
            None,
        ];
        let sample = Estimate::read(fixtures.into_iter(), true).unwrap();
        assert_eq!(sample.clusters, 2);
        assert_eq!(sample.numerator, 12.);
        assert_eq!(sample.denominator, 4.);
        assert_eq!(sample.se, Some(1.));
    }
}
