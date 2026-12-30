use super::Monitor;
use crate::r#match::engine::result::{CardKind, ExitReason, KickOutcome, PlayerMatchEndStats};
use crate::r#match::player::statistics::MatchStatisticType;
use crate::r#match::{MATCH_EXTRA_TIME_MS, MATCH_TIME_MS, MatchResultRaw};
use std::collections::{BTreeMap, BTreeSet};

impl Monitor {
    pub(super) fn check_result(&mut self, r: &MatchResultRaw) {
        let tally = &r.tally;
        let elapsed = tally.ball_in_play_ms + tally.dead_ms.iter().sum::<u64>();
        let base = r
            .match_time_ms
            .saturating_sub(tally.added_time_ms.iter().sum());
        let extra = base == MATCH_TIME_MS + 2 * MATCH_EXTRA_TIME_MS;
        // The last increment of each timed period closes its loop.
        if self.ticks * 10 != elapsed
            || (base != MATCH_TIME_MS && !extra)
            || elapsed + if extra { 40 } else { 20 } != r.match_time_ms
            || self.free == 0
            || self.contacts == 0
            || self.player_ticks == 0
            || !(0.0..=1.0).contains(&r.standard_of_football)
            || tally
                .regains
                .iter()
                .any(|g| g.high > g.total || g.rapid_entries > g.total)
        {
            self.fail("clock and coverage", || {
                format!(
                    "elapsed={elapsed} clock={} base={base} standard={}",
                    r.match_time_ms, r.standard_of_football
                )
            });
        }
        self.check_participation(r);
        self.check_score(r);
        self.check_teams(r);
        for (&id, p) in &r.player_stats {
            self.check_stats(id, p);
            let cards = r.participation.cards.iter().filter(|c| c.player_id == id);
            let cautions = cards
                .clone()
                .filter(|c| c.kind != CardKind::DirectRed)
                .count();
            let reds = cards.filter(|c| c.kind != CardKind::Caution).count();
            if cautions != usize::from(p.yellow_cards) || reds != usize::from(p.red_cards) {
                self.fail("card totals", || {
                    format!("player={id} cautions={cautions} reds={reds}")
                });
            }
            // Only selected attempts make the highlight reel. Their
            // on_target flag measures aim at the moment of striking.
            let clips = r.chances.iter().filter(|c| c.player_id == id);
            if clips.clone().count() > usize::from(p.shots_total)
                || clips.map(|c| c.xg).sum::<f32>() > p.xg + 1e-5
            {
                self.fail("shot highlights", || {
                    format!("player={id} shots={} xg={}", p.shots_total, p.xg)
                });
            }
            if r.physical_snapshots.get(&id).is_none_or(|s| {
                s.player_id != id
                    || !(0..=10000).contains(&s.starting_condition)
                    || !(0..=10000).contains(&s.final_match_energy)
                    || !(0.0..=1.0).contains(&s.high_intensity_load_hint)
                    || !(0.0..=120.).contains(&s.minutes_played)
                    || s.minutes_played.floor() as u16 != p.minutes_played
            }) {
                self.fail("physical report", || {
                    format!(
                        "id={id} minutes={} snapshot={:?}",
                        p.minutes_played,
                        r.physical_snapshots.get(&id)
                    )
                });
            }
        }
        println!(
            "  minutes={:.1} live={:.1} added={:.1} subs={} restarts={} fouls={} shots={} on_target={} xg={:.2} passes={} completed={} tackles={} saves={}",
            r.match_time_ms as f32 / 60000.,
            tally.ball_in_play_ms as f32 / 60000.,
            r.additional_time_ms as f32 / 60000.,
            r.substitutions.len(),
            tally.restarts.iter().sum::<u16>(),
            tally.offences.iter().map(|o| o.whistled).sum::<u16>(),
            r.player_stats.values().map(|p| p.shots_total).sum::<u16>(),
            r.player_stats
                .values()
                .map(|p| p.shots_on_target)
                .sum::<u16>(),
            r.player_stats.values().map(|p| p.xg).sum::<f32>(),
            r.player_stats
                .values()
                .map(|p| p.passes_attempted)
                .sum::<u16>(),
            r.player_stats
                .values()
                .map(|p| p.passes_completed)
                .sum::<u16>(),
            r.player_stats.values().map(|p| p.tackles).sum::<u16>(),
            r.player_stats.values().map(|p| p.saves).sum::<u16>()
        );
    }

    fn check_teams(&mut self, r: &MatchResultRaw) {
        let mut roster = BTreeSet::new();
        for (team, coach) in [
            (&r.left_team_players, &r.coach_home),
            (&r.right_team_players, &r.coach_away),
        ] {
            let used = r
                .substitutions
                .iter()
                .filter(|s| s.team_id == team.team_id)
                .map(|s| s.player_in_id)
                .collect::<BTreeSet<_>>();
            if team.main.len() != 11
                || !team
                    .main
                    .iter()
                    .chain(&team.substitutes)
                    .all(|&id| roster.insert(id))
                || !used.iter().all(|id| team.substitutes.contains(id))
                || used != team.substitutes_used.iter().copied().collect()
                || team
                    .main
                    .iter()
                    .chain(&used)
                    .any(|&id| r.participation.duration_ms(team.team_id, id).is_none())
            {
                self.fail("team sheet", || {
                    format!("team={} used={used:?}", team.team_id)
                });
            }
            for plan in coach.kickoff_plan.iter().chain(
                coach
                    .changes
                    .iter()
                    .flat_map(|c| [&c.plan_before, &c.plan_after]),
            ) {
                if plan.dials().iter().any(|d| !(0.0..=1.0).contains(d)) {
                    self.fail("tactics", || format!("team={} plan={plan:?}", team.team_id));
                }
            }
        }
        if r.player_stats.keys().any(|id| !roster.contains(id))
            || r.penalty_saves
                .iter()
                .chain(&r.penalty_misses)
                .any(|id| !r.player_stats.contains_key(id))
        {
            self.fail("unlisted participant", || format!("roster={roster:?}"));
        }
    }

    fn check_participation(&mut self, r: &MatchResultRaw) {
        let mut last = BTreeMap::new();
        let mut used = BTreeSet::new();
        for stint in &r.participation.stints {
            let prev = last.insert(stint.player_id, stint);
            if !r.player_stats.contains_key(&stint.player_id)
                || stint.from_ms > stint.to_ms
                || stint.to_ms > r.match_time_ms
                || prev.is_some_and(|p| {
                    p.to_ms != stint.from_ms
                        || p.team_id != stint.team_id
                        || p.exit != ExitReason::RoleChange
                })
                || (stint.exit == ExitReason::FullTime && stint.to_ms != r.match_time_ms)
            {
                self.fail("appearance", || format!("{stint:?} previous={prev:?}"));
            }
        }
        if last.len() != r.player_stats.len()
            || last.len() != r.physical_snapshots.len()
            || r.player_of_the_match_id
                .is_some_and(|id| !last.contains_key(&id))
        {
            self.fail("lineup", || {
                format!(
                    "players={} stats={} snapshots={}",
                    last.len(),
                    r.player_stats.len(),
                    r.physical_snapshots.len()
                )
            });
        }
        for sub in &r.substitutions {
            if !used.insert(sub.player_in_id)
                || sub.player_in_id == sub.player_out_id
                || last.get(&sub.player_out_id).is_none_or(|p| {
                    p.team_id != sub.team_id
                        || p.exit != ExitReason::Substitution
                        || p.to_ms != sub.match_time_ms
                })
                || !r.participation.stints.iter().any(|p| {
                    p.player_id == sub.player_in_id
                        && p.team_id == sub.team_id
                        && p.from_ms == sub.match_time_ms
                })
            {
                self.fail("substitution", || format!("{sub:?}"));
            }
        }
        for c in &r.participation.cards {
            if c.time_ms > r.match_time_ms
                || last
                    .get(&c.player_id)
                    .is_none_or(|p| p.team_id != c.team_id)
            {
                self.fail("card", || format!("{c:?}"));
            }
        }
        for c in &r.chances {
            if c.time > r.match_time_ms
                || !(0.0..=1.0).contains(&c.xg)
                || last
                    .get(&c.player_id)
                    .is_none_or(|p| p.team_id != c.team_id)
            {
                self.fail("chance", || format!("{c:?}"));
            }
        }
    }

    fn check_score(&mut self, r: &MatchResultRaw) {
        let s = r.score.as_ref().unwrap();
        for kick in &r.penalty_shootout {
            if kick.round == 0
                || kick.scored != (kick.outcome == Some(KickOutcome::Goal))
                || r.participation
                    .duration_ms(kick.team_id, kick.taker_id)
                    .is_none()
                || kick.goalkeeper_id.is_some_and(|id| {
                    !r.player_stats.contains_key(&id)
                        || r.participation.duration_ms(kick.team_id, id).is_some()
                })
            {
                self.fail("shootout", || format!("{kick:?}"));
            }
        }
        for (team, shootout) in [
            (&s.home_team, s.home_shootout),
            (&s.away_team, s.away_shootout),
        ] {
            let scored = r
                .player_stats
                .iter()
                .map(|(&id, p)| {
                    if r.participation.duration_ms(team.team_id, id).is_some() {
                        p.goals
                    } else {
                        p.own_goals
                    }
                })
                .sum::<u16>();
            let kicks = r
                .penalty_shootout
                .iter()
                .filter(|k| k.team_id == team.team_id && k.scored)
                .count();
            if scored != u16::from(team.get()) || kicks != usize::from(shootout) {
                self.fail("score", || {
                    format!(
                        "team={} goals={scored}/{} kicks={kicks}/{shootout}",
                        team.team_id,
                        team.get()
                    )
                });
            }
        }
        let goals = s
            .details
            .iter()
            .filter(|d| d.stat_type == MatchStatisticType::Goal)
            .count();
        if goals != usize::from(s.home_team.get()) + usize::from(s.away_team.get())
            || s.details
                .iter()
                .any(|d| d.time > r.match_time_ms || !r.player_stats.contains_key(&d.player_id))
        {
            self.fail("score events", || format!("{:?}", s.details));
        }
    }

    fn check_stats(&mut self, id: u32, p: &PlayerMatchEndStats) {
        let z = &p.zone_stats;
        for (label, hits, attempts) in [
            ("shots", p.shots_on_target, p.shots_total),
            ("goals", p.goals, p.shots_on_target),
            ("saves", p.saves, p.shots_faced),
            ("passes", p.passes_completed, p.passes_attempted),
            ("key passes", p.key_passes, p.passes_completed),
            (
                "progressive passes",
                p.progressive_passes,
                p.passes_completed,
            ),
            ("box passes", p.passes_into_box, p.passes_completed),
            (
                "box channels",
                z.half_space_passes_into_box + z.central_passes_into_box,
                p.passes_into_box,
            ),
            ("switches", z.switches_of_play, p.passes_completed),
            ("crosses", p.crosses_completed, p.crosses_attempted),
            ("dribbles", p.successful_dribbles, p.attempted_dribbles),
            ("pressures", p.successful_pressures, p.pressures),
            (
                "final third pressures",
                z.pressures_won_final_third,
                p.successful_pressures,
            ),
            (
                "final third passes",
                z.progressive_passes_into_final_third,
                p.progressive_passes,
            ),
            (
                "final third carries",
                z.progressive_carries_into_final_third,
                p.progressive_carries,
            ),
            (
                "zone blocks",
                z.blocks_own_box + z.blocks_own_six_yard,
                p.blocks,
            ),
            (
                "zone tackles",
                z.tackles_own_box + z.tackles_own_six_yard + z.tackles_final_third,
                p.tackles,
            ),
            (
                "zone interceptions",
                z.interceptions_own_box
                    + z.interceptions_own_six_yard
                    + z.interceptions_middle_third,
                p.interceptions,
            ),
            (
                "zone clearances",
                z.clearances_own_box + z.clearances_own_six_yard,
                p.clearances,
            ),
            ("errors", p.errors_leading_to_goal, p.errors_leading_to_shot),
            (
                "box errors",
                z.errors_to_goal_own_box,
                p.errors_leading_to_goal,
            ),
            (
                "failed claims",
                z.gk_failed_claims_to_goal,
                z.gk_failed_claims_to_shot,
            ),
            ("penalty fouls", z.penalty_fouls_conceded, p.fouls),
            ("defensive fouls", z.own_third_def_fouls, p.fouls),
            ("dismissals", p.red_cards, 1),
            ("cautions", p.yellow_cards, 2),
        ] {
            if hits > attempts {
                self.fail(label, || format!("player={id} {hits}/{attempts}"));
            }
        }
        if p.aerial_duels.is_none_or(|a| a.wins > a.attempts)
            || !(0.0..=10.).contains(&p.match_rating)
            || !p.raw_match_rating.is_finite()
            || p.xg > f32::from(p.shots_total)
            || ![p.xg, p.xg_chain, p.xg_buildup, p.xg_faced]
                .iter()
                .all(|v| v.is_finite() && *v >= 0.)
            || !p.xg_prevented.is_finite()
        {
            self.fail("statistics", || format!("id={id} {p:?}"));
        }
    }
}
