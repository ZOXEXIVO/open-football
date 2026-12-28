use super::Report;
use super::report::Survey;
use chrono::NaiveDate;
use simulator_core::club::player::development::{MatchFootball, SessionWork};
use simulator_core::club::player::mind::observation::{CareerObserver, CareerReading};
use simulator_core::club::player::model::settlement::AssuranceOutcome;
use simulator_core::club::player::training::observation::{
    TrainingAvailability, TrainingDelivery, TrainingObserver, TrainingOpportunity, TrainingPlace,
};
use simulator_core::r#match::MatchResult;
use simulator_core::r#match::squad::selection::model::EligibilityReason;
use simulator_core::r#match::squad::selection::observation::{
    CandidateEligibility, SelectionObserver, SelectionPool,
};
use simulator_core::{Person, Player, TeamType};
use std::collections::{BTreeMap, HashMap};
use std::mem::take;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard};

#[derive(Default)]
struct Activity {
    possible: u32,
    training_checks: u32,
    training_absent: u32,
    inactive: u32,
    delivered: u32,
    assessed: u32,
    work: f64,
    effort: f64,
    focus: f64,
    example: Option<(u32, u32, NaiveDate)>,
    last: Option<(u32, u32)>,
}
#[derive(Default)]
struct Updates {
    practice: HashMap<u32, Activity>,
    reflections: Vec<CareerReading>,
    moves: Vec<CareerReading>,
    answers: Vec<AssuranceOutcome>,
}
struct Candidate {
    id: u32,
    young: bool,
    keeper: bool,
    role: usize,
    guest: bool,
    pinned: bool,
    advised: bool,
    loan: bool,
}
struct Sheet {
    club: u32,
    coach: u32,
    stakes: &'static str,
    senior: bool,
    youth_league: Option<u32>,
    trust: Option<f32>,
    available: Vec<Candidate>,
    wrong_block: Vec<u32>,
}
#[derive(Default)]
pub(super) struct Witness {
    events: [Mutex<Updates>; 32],
    sheets: Mutex<HashMap<u64, Sheet>>,
    serial: AtomicU64,
}
impl Witness {
    pub(super) fn allowed(&self, observation: u64, player: u32) -> Option<bool> {
        self.sheets
            .lock()
            .unwrap()
            .get(&observation)
            .map(|s| s.available.iter().any(|candidate| candidate.id == player))
    }
    fn batch(&self, id: u32) -> MutexGuard<'_, Updates> {
        self.events[id as usize % self.events.len()].lock().unwrap()
    }
}
impl CareerObserver for Witness {
    fn reflected(&self, r: CareerReading) {
        self.batch(r.player).reflections.push(r);
    }
    fn registered(&self, r: CareerReading) {
        self.batch(r.player).moves.push(r);
    }
    fn settled(&self, row: AssuranceOutcome) {
        self.batch(row.id.player).answers.push(row);
    }
}
impl TrainingObserver for Witness {
    fn planned(&self, p: &Player, slot: TrainingOpportunity<'_>) {
        let mut batch = self.batch(p.id);
        let work = batch.practice.entry(p.id).or_default();
        if slot.status != TrainingAvailability::NoSession {
            work.training_checks += 1;
            work.training_absent += u32::from(slot.status != TrainingAvailability::Eligible);
        }
        if slot.status == TrainingAvailability::Eligible {
            work.possible += u32::from(slot.count);
        } else {
            work.inactive += 1;
        }
    }
    fn academy_games(&self, _: &Player, _: TrainingPlace, _: &MatchFootball) {}
    fn delivered(
        &self,
        p: &Player,
        day: NaiveDate,
        work: &SessionWork,
        delivery: TrainingDelivery<'_>,
    ) {
        let TrainingDelivery::Squad { attribution, .. } = delivery else {
            return;
        };
        let mut batch = self.batch(p.id);
        let a = batch.practice.entry(p.id).or_default();
        a.delivered += 1;
        a.work += f64::from(work.quality());
        if let Some(report) = p
            .training_history
            .session_reports()
            .next_back()
            .filter(|r| r.date == day)
            && let Some(score) = report.drill
        {
            a.assessed += 1;
            a.effort += f64::from(score.effort);
            a.focus += f64::from(score.focus);
            a.last = Some((report.registration, attribution.coach));
        }
        if let Some(example) = p
            .mind
            .professional
            .examples
            .iter()
            .flatten()
            .find(|r| r.observed == day)
        {
            a.example = Some((example.teammate, example.club, day));
        }
    }
}
impl SelectionObserver for Witness {
    fn selected(&self, pool: SelectionPool<'_>) -> u64 {
        let ctx = pool.context;
        let id = self.serial.fetch_add(1, Ordering::Relaxed) + 1;
        let stakes = if ctx.is_friendly {
            "friendly"
        } else if ctx.room() == 0.0 {
            "must_win"
        } else if ctx.match_importance >= 0.65 {
            "high"
        } else {
            "routine"
        };
        let mut seen = Sheet {
            club: pool.team.club_id,
            coach: pool.staff.id,
            stakes,
            senior: pool.team.team_type == TeamType::Main,
            youth_league: pool
                .team
                .league_id
                .filter(|_| pool.team.team_type.is_youth()),
            trust: ctx
                .game_model
                .as_ref()
                .map(|m| m.coach_tendencies.academy_trust),
            available: Vec::new(),
            wrong_block: Vec::new(),
        };
        for p in pool.available {
            let young = p.age(ctx.date) <= 21;
            seen.available.push(Candidate {
                id: p.id,
                young,
                keeper: p.positions.is_goalkeeper(),
                role: p.position().position_group().index(),
                guest: seen.senior && pool.team.players.find(p.id).is_none(),
                pinned: p.is_force_match_selection,
                advised: ctx
                    .game_model
                    .as_ref()
                    .is_some_and(|m| m.board_advice.recommends(p.id, young)),
                loan: p.is_on_loan(),
            });
        }
        for p in pool.offered {
            if p.future_purchase.is_some()
                && !Report::eligible_after_bid(
                    true,
                    p.move_is_agreed(),
                    matches!(
                        CandidateEligibility::of(&pool, p, true, false),
                        CandidateEligibility::Blocked(EligibilityReason::MoveAgreed)
                    ),
                )
            {
                seen.wrong_block.push(p.id);
            }
        }
        self.sheets.lock().unwrap().insert(id, seen);
        id
    }
}
impl Report {
    fn senior_usage(&mut self, sheet: &Sheet, player: &Candidate, started: bool, played: bool) {
        let stakes = sheet.stakes;
        self.rate("senior_starts", stakes, started);
        if player.young {
            self.rate("young_senior_starts", stakes, started);
        }
        if player.loan {
            self.rate("borrower_usage", stakes, played);
        }
        if !player.guest {
            return;
        }
        self.rate("call_up_starts", stakes, started);
        if player.pinned {
            self.rate("pinned_starts", stakes, started);
        } else if player.young && !player.keeper {
            self.rate("young_guest_starts", stakes, started);
            let advice = if player.advised {
                "advised"
            } else {
                "independent"
            };
            let trust = match sheet.trust {
                Some(t) if t >= 0.65 => "high",
                Some(t) if t <= 0.35 => "low",
                Some(_) => "medium",
                None => "unknown",
            };
            self.rate(
                "young_guest_decision",
                &format!("{stakes}-{trust}-{advice}"),
                started,
            );
        }
    }

    pub(super) fn games(&mut self, day: NaiveDate, games: &[MatchResult], reader: &Witness) {
        self.survey.day(day);
        let mut pending = take(&mut *reader.sheets.lock().unwrap());
        for game in games {
            self.matches += 1;
            let Some(raw) = &game.details else {
                self.missing_games += 1;
                continue;
            };
            let league = Survey::league(raw.fixture.and_then(|f| f.identity));
            if let Some(edition) = league {
                self.survey.draw(edition, game.score.is_tied());
            }
            self.lines += raw.player_stats.len();
            for side in [&raw.left_team_players, &raw.right_team_players] {
                let Some(sheet) = pending.remove(&side.selection.observation) else {
                    continue;
                };
                for &p in &sheet.wrong_block {
                    self.failure(
                        day,
                        p,
                        "future_block",
                        format!("fixture={} club={}", game.id, sheet.club),
                    );
                }
                for candidate in &sheet.available {
                    let id = candidate.id;
                    let started = side.main.contains(&id);
                    let played = raw
                        .player_stats
                        .get(&id)
                        .is_some_and(|s| s.minutes_played > 0);
                    if !game.friendly || sheet.youth_league == Some(game.league_id) {
                        let minutes =
                            raw.player_stats
                                .get(&id)
                                .map(|p| p.minutes_played)
                                .or_else(|| {
                                    if started || side.substitutes_used.contains(&id) {
                                        raw.minutes_from_sheet(side.team_id, id, started)
                                    } else {
                                        Some(0)
                                    }
                                });
                        if sheet.senior && !game.friendly {
                            self.survey
                                .involvement(league, id, candidate.role, started, minutes);
                        }
                        self.competitive_use(
                            day,
                            id,
                            sheet.club,
                            sheet.senior,
                            candidate.loan,
                            started,
                            minutes,
                        );
                    }
                    self.rate("starts", sheet.stakes, started);
                    if candidate.young {
                        self.rate("young_starts", sheet.stakes, started);
                    }
                    if candidate.keeper {
                        self.rate("keeper_starts", sheet.stakes, started);
                    }
                    if sheet.senior {
                        self.senior_usage(&sheet, candidate, started, played);
                    }
                    let line = self.exposure.entry(id).or_default();
                    line[0] += 1;
                    line[1] += u32::from(started);
                    line[2] += u32::from(played);
                    if self.focused(id) || candidate.guest || candidate.loan {
                        self.event(
                            day,
                            id,
                            "selection",
                            format!(
                                "fixture={} club={} coach={} stakes={} start={} played={} senior={} guest={} pinned={} board={} trust={:?} minutes={:?}",
                                game.id, sheet.club, sheet.coach, sheet.stakes, started, played,
                                sheet.senior, candidate.guest, candidate.pinned, candidate.advised, sheet.trust,
                                raw.player_stats.get(&id).map(|p|p.minutes_played)
                            ),
                        );
                    }
                }
            }
        }
        self.unpaired += pending.len();
    }

    pub(super) fn drain(&mut self, day: NaiveDate, reader: &Witness) {
        let mut moves = Vec::new();
        let mut thinking = BTreeMap::new();
        let mut answers = Vec::new();
        for shard in &reader.events {
            let mut rows = shard.lock().unwrap();
            moves.append(&mut rows.moves);
            for r in rows.reflections.drain(..) {
                thinking.insert(r.player, r);
            }
            answers.append(&mut rows.answers);
        }
        moves.sort_by_key(|r| (r.date, r.player, r.registration));
        for row in moves {
            self.event(
                row.date,
                row.player,
                "registration",
                format!(
                    "registration={} club={:?} goal={:?}",
                    row.registration, row.club, row.leading
                ),
            );
        }
        for (id, r) in thinking {
            self.paths.review(r);
            let key = (
                r.registration,
                r.leading,
                r.objective.map(|a| (a.action, a.chosen, a.review)),
            );
            if self.goals.insert(id, key) != Some(key) {
                self.event(
                    day,
                    id,
                    "review",
                    format!(
                        "registration={} club={:?} goal={:?} objective={:?}",
                        r.registration, r.club, r.leading, r.objective
                    ),
                );
            }
        }
        answers.sort_by_key(|r| (r.reviewed, r.id.player, r.id.made_on, r.id.speaker));
        for outcome in answers {
            self.assurance(outcome);
        }
    }

    pub(super) fn training(&mut self, day: NaiveDate, reader: &Witness) {
        for shard in &reader.events {
            let mut rows = shard.lock().unwrap();
            for (id, a) in rows.practice.drain() {
                self.survey.training(a.training_checks, a.training_absent);
                self.sessions += u64::from(a.delivered);
                self.scored += u64::from(a.assessed);
                self.effort += a.effort;
                if let Some(pressure) = self.arrivals.get(&id).map(|a| a.pressure)
                    && a.assessed > 0
                {
                    self.rate(
                        "effort_above_ten",
                        pressure,
                        a.effort / f64::from(a.assessed) > 10.0,
                    );
                }
                if self.focused(id) || a.example.is_some() || self.arrivals.contains_key(&id) {
                    self.event(day,id,"practice",format!("offered={} unavailable={} delivered={} assessed={} quality_sum={:.2} effort_sum={:.2} focus_sum={:.2} last_registration_coach={:?} partner={:?}",a.possible,a.inactive,a.delivered,a.assessed,a.work,a.effort,a.focus,a.last,a.example));
                }
            }
        }
    }
}
