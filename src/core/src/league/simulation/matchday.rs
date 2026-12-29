use crate::club::board::Rivalries;
use crate::club::finance::RevenueModel;
use crate::club::staff::perception::{
    AbilityEstimator, CoachProfile, DevelopmentFormEvidence, SeniorRole, SeniorStandard,
};
use crate::competitions::{AssociationId, CompetitionId, EditionId, FixtureId, RoundId, TeamLevel};
use crate::context::GlobalContext;
use crate::league::simulation::context::MatchdaySide;
use crate::league::{
    KnockoutStakes, KnockoutTieReading, League, LeagueMatch, LeagueMatchResultResult, LeagueTable,
    Schedule, TableStakes,
};
use crate::r#match::squad::selection::PitchLine;
use crate::r#match::squad::selection::helpers::{KeeperAvailability, PlayerAvailability};
use crate::r#match::squad::selection::model::{
    EligibilityDecision, EligibilityEvaluator, SeniorTrial,
};
use crate::r#match::squad::selection::trace::SelectionTrace;
use crate::r#match::{
    CompetitionKind, FixtureContext, Match, MatchResult, MatchSquad, SelectionCompetition,
    SelectionContext,
};
use crate::{Club, MatchRuntime, Player, Team, TeamType};
use chrono::{Datelike, NaiveDate};
use log::debug;
use rayon::prelude::*;
use rustc_hash::{FxHashMap, FxHashSet};
use std::cmp::Reverse;
use std::sync::Arc;

/// Per-matchday snapshot of clubs and teams indexed by id. Built once
/// at the top of `play_scheduled_matches` so `build_match` and friends
/// can fan out lookups in O(1) instead of re-scanning every club's
/// team list per fixture.
struct MatchdayLookup<'a> {
    team_by_id: FxHashMap<u32, &'a Team>,
    club_by_id: FxHashMap<u32, &'a Club>,
}

impl<'a> MatchdayLookup<'a> {
    fn build(clubs: &'a [Club]) -> Self {
        let estimated_teams = clubs.len() * 4;
        let mut team_by_id: FxHashMap<u32, &'a Team> =
            FxHashMap::with_capacity_and_hasher(estimated_teams, Default::default());
        let mut club_by_id: FxHashMap<u32, &'a Club> =
            FxHashMap::with_capacity_and_hasher(clubs.len(), Default::default());
        for club in clubs {
            club_by_id.insert(club.id, club);
            for team in club.teams.iter() {
                team_by_id.insert(team.id, team);
            }
        }
        MatchdayLookup {
            team_by_id,
            club_by_id,
        }
    }

    fn team(&self, id: u32) -> Option<&'a Team> {
        self.team_by_id.get(&id).copied()
    }

    fn club(&self, id: u32) -> Option<&'a Club> {
        self.club_by_id.get(&id).copied()
    }
}

impl League {
    pub(crate) fn prepare_matchday(&mut self, ctx: &GlobalContext<'_>, clubs: &[Club]) {
        debug!("Preparing matchday for {}", self.name);

        let current_date = ctx.simulation.date.date();
        let day_of_week = current_date.weekday();

        self.dynamics
            .update_attendance_predictions(&self.table, day_of_week, current_date.month());

        for club in clubs {
            for team in club.teams.iter() {
                if team.league_id == Some(self.id) {
                    self.check_fixture_congestion(team, current_date);
                }
            }
        }

        self.dynamics.assign_referees();
    }

    fn check_fixture_congestion(&self, team: &Team, current_date: NaiveDate) {
        let upcoming = self
            .schedule
            .count_matches_for_team_in_days(team.id, current_date, 7);
        if upcoming > 2 {
            debug!(
                "⚠️ Fixture congestion for team {}: {} matches in 7 days",
                team.name, upcoming
            );
        }
    }

    /// Build (but do not play) the `Match` objects for today's fixtures.
    /// Pure read of league state — leaves `self.dynamics` untouched, so
    /// many leagues can be built up front and dispatched as one batch
    /// later. `apply_matchday_results` is the matching half: it takes
    /// the played results back and stamps them onto `scheduled_matches`.
    pub(crate) fn build_matchday_matches(
        &self,
        scheduled_matches: &[LeagueMatch],
        clubs: &[Club],
        ctx: &GlobalContext<'_>,
        friendly: bool,
        knockout: bool,
        commitments: &MatchdayCommitments,
    ) -> Vec<Match> {
        let is_cup = self.is_cup;
        let lookup = MatchdayLookup::build(clubs);
        // A table says what a fixture is worth to each side once for the
        // whole matchday; a bracket says it per tie.
        let table_stakes = if friendly || knockout {
            FxHashMap::default()
        } else {
            self.table_stakes()
        };
        // Each fixture's two squads are picked from shared reads only, so a
        // matchday's fixtures are built in parallel; the indexed collect keeps
        // them paired with `scheduled_matches` for `apply_matchday_results`.
        scheduled_matches
            .par_iter()
            .map(|scheduled_match| {
                let mut game = Self::build_match(
                    scheduled_match,
                    clubs,
                    &lookup,
                    ctx,
                    &self.table,
                    &table_stakes,
                    friendly,
                    knockout,
                    is_cup,
                    self.regulations.bench_size,
                    commitments,
                );
                if !friendly {
                    game.fixture.identity =
                        self.fixture_identity(scheduled_match, &lookup, knockout);
                }
                game
            })
            .collect()
    }

    fn fixture_identity(
        &self,
        game: &LeagueMatch,
        lookup: &MatchdayLookup<'_>,
        knockout: bool,
    ) -> Option<FixtureId> {
        let calendar = self.settings.season_calendar();
        let start_year = game.cup_edition.unwrap_or_else(|| {
            let opening = self
                .schedule
                .tours
                .first()
                .and_then(|tour| tour.items.first())
                .map_or(game.date, |item| item.date);
            calendar.season_of(opening.date()).opening_year as u16
        });
        let (competition, round) = if self.is_cup {
            (
                CompetitionId::DomesticCup(game.league_id),
                RoundId::Knockout(game.cup_round?),
            )
        } else if knockout {
            (
                CompetitionId::DomesticLeague(game.league_id),
                RoundId::Playoff(game.cup_round?),
            )
        } else {
            let (index, tour) = self
                .schedule
                .tours
                .iter()
                .enumerate()
                .find(|(_, tour)| tour.items.iter().any(|item| item.id == game.id))?;
            let split = self
                .split_stage_tour_boundary()
                .map(|limit| if index < limit { 1 } else { 2 });
            (
                CompetitionId::DomesticLeague(game.league_id),
                RoundId::League {
                    split,
                    matchday: tour.num,
                },
            )
        };
        Some(FixtureId {
            edition: EditionId {
                competition,
                association: AssociationId::Domestic(self.country_id),
                level: TeamLevel::Senior,
                start_year,
                profile_version: self.profile_version,
            },
            round,
            leg: 1,
            home: lookup.team(game.home_team_id)?.into(),
            away: lookup.team(game.away_team_id)?.into(),
        })
    }

    /// Stamp played results back onto `scheduled_matches` (paired by
    /// index with the order returned from `build_matchday_matches`). Run
    /// after the engine — local or distributed — has returned the matches.
    pub(crate) fn apply_matchday_results(
        &mut self,
        scheduled_matches: &mut [LeagueMatch],
        match_results: &[MatchResult],
    ) {
        for (scheduled_match, result) in scheduled_matches.iter_mut().zip(match_results.iter()) {
            scheduled_match.result = Some(LeagueMatchResultResult::from_score(&result.score));
        }
    }

    /// Backwards-compatible single-call wrapper. The production path
    /// (`Country::simulate_build` + `Continent::simulate_build` +
    /// `FootballSimulator::simulate_with`) calls the
    /// `build_matchday_matches` / `apply_matchday_results` halves
    /// directly so the world's matches dispatch in ONE global batch
    /// per tick. Kept for tests and any future single-league call
    /// site.
    #[allow(dead_code)]
    pub(crate) fn play_scheduled_matches(
        &mut self,
        scheduled_matches: &mut [LeagueMatch],
        clubs: &[Club],
        ctx: &GlobalContext<'_>,
        friendly: bool,
        knockout: bool,
    ) -> Vec<MatchResult> {
        let commitments = MatchdayCommitments::gather([&self.schedule], ctx.simulation.date.date());
        let matches = self.build_matchday_matches(
            scheduled_matches,
            clubs,
            ctx,
            friendly,
            knockout,
            &commitments,
        );
        let match_results = MatchRuntime::engine_pool().play(matches);
        self.apply_matchday_results(scheduled_matches, &match_results);
        match_results
    }

    #[allow(clippy::too_many_arguments)]
    fn build_match(
        scheduled_match: &LeagueMatch,
        clubs: &[Club],
        lookup: &MatchdayLookup<'_>,
        ctx: &GlobalContext<'_>,
        table: &LeagueTable,
        table_stakes: &FxHashMap<u32, f32>,
        friendly: bool,
        knockout: bool,
        is_cup: bool,
        bench_size: u8,
        commitments: &MatchdayCommitments,
    ) -> Match {
        let home_team = lookup
            .team(scheduled_match.home_team_id)
            .expect("Home team not found");

        let away_team = lookup
            .team(scheduled_match.away_team_id)
            .expect("Away team not found");

        let date = ctx.simulation.date.date();
        let home_club = lookup.club(home_team.club_id);
        let away_club = lookup.club(away_team.club_id);
        let is_derby = home_club
            .zip(away_club)
            .is_some_and(|(home, away)| Rivalries::between(home, away, date) >= 0.6);
        let bracket = Self::match_bracket(scheduled_match, knockout);
        let home_rep = home_team.reputation.market_value_score();
        let away_rep = away_team.reputation.market_value_score();
        let cup_slug = (is_cup && !friendly).then_some((
            scheduled_match.league_slug.as_str(),
            scheduled_match.cup_edition,
        ));

        let competition_id = if is_cup {
            CompetitionId::DomesticCup(scheduled_match.league_id)
        } else {
            CompetitionId::DomesticLeague(scheduled_match.league_id)
        };
        let home_side = Self::build_match_side(
            competition_id,
            home_team,
            home_club,
            away_team,
            true,
            home_rep,
            away_rep,
            bracket,
            friendly,
            is_cup,
            is_derby,
            date,
            table,
            table_stakes,
            bench_size,
            cup_slug,
        );
        let away_side = Self::build_match_side(
            competition_id,
            away_team,
            away_club,
            home_team,
            false,
            away_rep,
            home_rep,
            bracket,
            friendly,
            is_cup,
            is_derby,
            date,
            table,
            table_stakes,
            bench_size,
            cup_slug,
        );

        let (home_squad, away_squad) =
            Self::select_match_squads(&home_side, &away_side, clubs, ctx, friendly, commitments);

        let competition = Self::match_competition_kind(friendly, is_cup);
        let mut fixture = Self::build_match_fixture(
            scheduled_match,
            date,
            competition,
            knockout,
            &home_side,
            &away_side,
            home_team,
            is_derby,
            ctx,
        );
        fixture.managers =
            [home_team, away_team].map(|team| team.staffs.social_head_coach().map(|s| s.id));
        Match::make(
            scheduled_match.id.clone(),
            scheduled_match.league_id,
            &scheduled_match.league_slug,
            home_squad,
            away_squad,
            fixture,
        )
    }

    fn match_competition_kind(friendly: bool, is_cup: bool) -> CompetitionKind {
        if friendly {
            CompetitionKind::Friendly
        } else if is_cup {
            CompetitionKind::DomesticCup
        } else {
            CompetitionKind::League
        }
    }

    /// A tie with no round on it is the only one there is.
    fn match_bracket(scheduled_match: &LeagueMatch, knockout: bool) -> Option<(u8, u8)> {
        knockout.then(|| {
            let round = scheduled_match.cup_round.unwrap_or(1);
            (round, scheduled_match.cup_total_rounds.unwrap_or(round))
        })
    }

    /// Build one side's selection context.
    #[allow(clippy::too_many_arguments)]
    fn build_match_side<'a>(
        competition_id: CompetitionId,
        team: &'a Team,
        club: Option<&'a Club>,
        opponent: &'a Team,
        home: bool,
        own_rep: u16,
        other_rep: u16,
        bracket: Option<(u8, u8)>,
        friendly: bool,
        is_cup: bool,
        is_derby: bool,
        date: NaiveDate,
        table: &LeagueTable,
        table_stakes: &FxHashMap<u32, f32>,
        bench_size: u8,
        cup_slug: Option<(&'a str, Option<u16>)>,
    ) -> MatchdaySide<'a> {
        MatchdaySide {
            competition_id: Some(competition_id),
            team,
            club,
            opponent,
            home,
            // What the fixture is worth is read for each side on its own: the
            // two clubs stand at different places in a table and face different
            // opponents in a bracket.
            stakes: Self::match_stakes(
                team.id,
                own_rep,
                other_rep,
                friendly,
                bracket,
                is_derby,
                table_stakes,
            ),
            competition: Self::match_competition(own_rep, other_rep, bracket, friendly, is_cup),
            derby: is_derby,
            friendly,
            date,
            // Exact season length per side for the development minutes plan —
            // the busiest-player fallback under-reads in a rotated squad.
            season_matches_played: Self::table_played(table, team.id),
            cup_slug,
            bench_size,
        }
    }

    fn match_stakes(
        team_id: u32,
        own: u16,
        other: u16,
        friendly: bool,
        bracket: Option<(u8, u8)>,
        is_derby: bool,
        table_stakes: &FxHashMap<u32, f32>,
    ) -> f32 {
        if friendly {
            return MatchdaySide::FRIENDLY_STAKES;
        }
        let stakes = match bracket {
            Some((round, total_rounds)) => KnockoutStakes::of(KnockoutTieReading {
                round,
                total_rounds,
                opponent_ratio: other as f32 / own.max(1) as f32,
                aggregate_lead: None,
            }),
            None => table_stakes
                .get(&team_id)
                .copied()
                .unwrap_or(TableStakes::ROUTINE),
        };
        if is_derby {
            TableStakes::with_rivalry(stakes)
        } else {
            stakes
        }
    }

    fn match_competition(
        own: u16,
        other: u16,
        bracket: Option<(u8, u8)>,
        friendly: bool,
        is_cup: bool,
    ) -> SelectionCompetition {
        match bracket {
            _ if friendly => SelectionCompetition::Friendly,
            Some((round, total_rounds)) if is_cup => SelectionCompetition::DomesticCup {
                round,
                total_rounds,
                own_reputation: own,
                opponent_reputation: other,
            },
            _ => SelectionCompetition::League,
        }
    }

    fn table_played(table: &LeagueTable, team_id: u32) -> Option<f32> {
        table
            .rows
            .iter()
            .find(|r| r.team_id == team_id)
            .map(|r| r.played as f32)
    }

    /// Pick both sides' match squads. Friendlies draw on supplementary,
    /// overage and assigned players; competitive fixtures draw on reserves.
    fn select_match_squads<'a>(
        home_side: &MatchdaySide<'a>,
        away_side: &MatchdaySide<'a>,
        clubs: &'a [Club],
        ctx: &GlobalContext<'_>,
        friendly: bool,
        commitments: &MatchdayCommitments,
    ) -> (MatchSquad, MatchSquad) {
        if friendly {
            Self::select_friendly_match_squads(home_side, away_side, clubs, ctx, commitments)
        } else {
            (
                MatchdayPool::competitive_squad(home_side, commitments),
                MatchdayPool::competitive_squad(away_side, commitments),
            )
        }
    }

    fn select_friendly_match_squads<'a>(
        home_side: &MatchdaySide<'a>,
        away_side: &MatchdaySide<'a>,
        clubs: &'a [Club],
        ctx: &GlobalContext<'_>,
        commitments: &MatchdayCommitments,
    ) -> (MatchSquad, MatchSquad) {
        let home_team = home_side.team;
        let away_team = away_side.team;
        let mut home_ctx = home_side.selection_context();
        let mut away_ctx = away_side.selection_context();
        commitments.apply(home_side, &mut home_ctx);
        commitments.apply(away_side, &mut away_ctx);
        // Scheduled development leagues use rotation and friendly statistics, but
        // their team sheets still observe competition eligibility and forced starts.
        home_ctx.is_friendly = false;
        away_ctx.is_friendly = false;

        let mut home_supplements = Self::collect_supplementary_players(
            clubs,
            home_team.club_id,
            home_team.id,
            true,
            commitments,
        );
        let mut away_supplements = Self::collect_supplementary_players(
            clubs,
            away_team.club_id,
            away_team.id,
            true,
            commitments,
        );

        let home_overage = Self::collect_overage_development_players(
            clubs,
            home_team.club_id,
            home_team.id,
            &home_team.team_type,
            ctx.simulation.date.date(),
            commitments,
        );
        let away_overage = Self::collect_overage_development_players(
            clubs,
            away_team.club_id,
            away_team.id,
            &away_team.team_type,
            ctx.simulation.date.date(),
            commitments,
        );
        // Flag the overage picks as development guests so the rotation
        // selector admits them even when the roster is full — they are
        // here for match practice, not shortfall cover.
        // So are the men the club put with the side the day before.
        let guests = |overage: &[&Player], club: Option<&Club>, team_id: u32| -> Vec<u32> {
            overage
                .iter()
                .map(|p| p.id)
                .chain(
                    club.into_iter()
                        .flat_map(|club| commitments.assigned_to(club, team_id))
                        .map(|p| p.id),
                )
                .collect()
        };
        home_ctx.development_guest_ids = guests(&home_overage, home_side.club, home_team.id);
        away_ctx.development_guest_ids = guests(&away_overage, away_side.club, away_team.id);
        Self::respect_guest_quota(
            home_team,
            &mut home_supplements,
            &home_ctx.development_guest_ids,
            ctx.simulation.date.date(),
        );
        Self::respect_guest_quota(
            away_team,
            &mut away_supplements,
            &away_ctx.development_guest_ids,
            ctx.simulation.date.date(),
        );

        (
            MatchdayPool::select_with_callups(
                home_team,
                &home_supplements,
                home_ctx,
                Team::get_rotation_match_squad_with_reserves,
            ),
            MatchdayPool::select_with_callups(
                away_team,
                &away_supplements,
                away_ctx,
                Team::get_rotation_match_squad_with_reserves,
            ),
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn build_match_fixture(
        scheduled_match: &LeagueMatch,
        date: NaiveDate,
        competition: CompetitionKind,
        knockout: bool,
        home_side: &MatchdaySide<'_>,
        away_side: &MatchdaySide<'_>,
        home_team: &Team,
        is_derby: bool,
        ctx: &GlobalContext<'_>,
    ) -> FixtureContext {
        let rivalry = home_side
            .club
            .zip(away_side.club)
            .map_or(f32::from(u8::from(is_derby)), |(h, a)| {
                Rivalries::between(h, a, date)
            });
        let form = home_team.match_history.recent_wins_ratio(5);
        let factor = ctx
            .country
            .as_ref()
            .map_or(1.0, |c| c.stadium_attendance_factor);
        let mut fixture = FixtureContext::new(&scheduled_match.id, date, competition, knockout)
            .with_importance((home_side.stakes + away_side.stakes) * 0.5)
            .with_gate(RevenueModel::demand(
                home_team.reputation.overall_score(),
                1.0 + (form - 0.5) * 0.4 + rivalry * 0.2,
                factor,
            ))
            .with_rivalry(rivalry);
        fixture.cup_edition = scheduled_match.cup_edition;
        if let Some(continent) = &ctx.continent {
            fixture = fixture.on_continent(continent.id());
        }
        fixture
    }

    /// Cover the starting and substitute goalkeeper shirts with players the
    /// side can actually name in this fixture.
    fn ensure_backup_goalkeeper_candidate<'a>(
        club: &'a Club,
        team: &Team,
        ctx: &SelectionContext,
        spoken_for: &FxHashSet<u32>,
        reserves: &mut Vec<&'a Player>,
    ) {
        const SHIRTS: usize = 2;
        let registered = |p: &Player| team.team_type.can_register_guest(p.birth_date, ctx.date);
        let priority = |p: &Player| KeeperCover::for_fixture(p, ctx);
        let mut counted = FxHashSet::default();
        let borrowed = reserves.iter().copied().filter(|p| registered(p));
        let have = team
            .players
            .iter()
            .chain(borrowed)
            .filter(|p| priority(p) == Some(KeeperCover::Available) && counted.insert(p.id))
            .take(SHIRTS)
            .count();
        if have == SHIRTS {
            return;
        }

        let mut candidates = Vec::new();
        for side in club.teams.iter() {
            if side.id == team.id
                || !matches!(
                    side.team_type,
                    TeamType::U20 | TeamType::U19 | TeamType::U18
                )
            {
                continue;
            }
            for keeper in side.players.iter().filter(|p| p.positions.is_goalkeeper()) {
                if spoken_for.contains(&keeper.id)
                    || !registered(keeper)
                    || reserves.iter().any(|p| p.id == keeper.id)
                {
                    continue;
                }
                if let Some(cover) = priority(keeper) {
                    let rank = (
                        cover,
                        side.team_type.seniority(),
                        Reverse(
                            AbilityEstimator::on(keeper, ctx.date)
                                .for_shirt()
                                .map_or(0, |r| r.level.round() as u8),
                        ),
                        keeper.id,
                    );
                    candidates.push((rank, keeper));
                }
            }
        }
        candidates.sort_by_key(|(rank, _)| *rank);
        reserves.extend(candidates.into_iter().take(SHIRTS - have).map(|(_, p)| p));
    }

    /// Collect supplementary players from other teams in the same club.
    /// Used by non-main teams in friendly leagues to ensure they have enough players.
    fn collect_supplementary_players<'a>(
        clubs: &'a [Club],
        club_id: u32,
        team_id: u32,
        is_friendly: bool,
        commitments: &MatchdayCommitments,
    ) -> Vec<&'a Player> {
        let Some(club) = clubs.iter().find(|c| c.id == club_id) else {
            return Vec::new();
        };
        let spoken_for = commitments.spoken_for(club, team_id);

        club.teams
            .players_outside(team_id)
            .filter(|p| !spoken_for.contains(&p.id))
            .filter(|p| Self::is_player_available(p, is_friendly))
            .collect()
    }

    fn respect_guest_quota(team: &Team, pool: &mut Vec<&Player>, invited: &[u32], date: NaiveDate) {
        if matches!(team.team_type, TeamType::U18 | TeamType::U19) {
            pool.retain(|p| {
                invited.contains(&p.id)
                    || team.team_type.accepts_development_age(p.birth_date, date)
            });
        }
    }

    /// Collect overage players from higher youth teams who need match practice.
    /// Only applies to U18/U19 teams — allows older youth players (from U20/U21/U23)
    /// who aren't getting matches to gain development time, like real overage rules.
    ///
    /// The quota is position-aware: keepers get a dedicated slot instead of
    /// competing with outfielders in one mixed list. A fixture-less older
    /// squad can hold a large idle keeper corps, and there is only one
    /// goalkeeping shirt per match — a keeper who is offered but not picked
    /// never resets his idle clock, so under a mixed quota the longest-idle
    /// keepers would permanently occupy every slot while the outfielders
    /// behind them (and the keepers behind *them*) never rotate in.
    fn collect_overage_development_players<'a>(
        clubs: &'a [Club],
        club_id: u32,
        team_id: u32,
        team_type: &TeamType,
        date: NaiveDate,
        commitments: &MatchdayCommitments,
    ) -> Vec<&'a Player> {
        if !matches!(team_type, TeamType::U18 | TeamType::U19) {
            return Vec::new();
        }
        let Some(club) = clubs.iter().find(|c| c.id == club_id) else {
            return Vec::new();
        };
        let Some(side) = club.teams.find(team_id) else {
            return Vec::new();
        };
        let mut excluded = commitments.spoken_for(club, team_id);
        excluded.extend(commitments.assigned_to(club, team_id).map(|p| p.id));
        club.development_guests(
            side,
            date,
            &excluded,
            commitments.assigned_to(club, team_id),
        )
    }

    fn is_player_available(player: &Player, is_friendly: bool) -> bool {
        if player.player_attributes.is_injured {
            return false;
        }
        if player.statuses.is_on_international_duty() {
            return false;
        }
        if !is_friendly && player.player_attributes.is_banned {
            return false;
        }
        true
    }
}

/// Every team with a fixture on one date, in whichever competitions the
/// caller read. A player whose own team is in here is spoken for that day
/// and is never lent to another of his club's sides.
#[derive(Debug, Clone, Default)]
pub(crate) struct MatchdayCommitments {
    teams: FxHashSet<u32>,
    competitive: FxHashSet<u32>,
    named_earlier: Option<Arc<FxHashSet<u32>>>,
    date: NaiveDate,
}

impl MatchdayCommitments {
    pub(crate) fn gather<'s>(
        schedules: impl IntoIterator<Item = &'s Schedule>,
        date: NaiveDate,
    ) -> Self {
        let teams: FxHashSet<_> = schedules
            .into_iter()
            .flat_map(|s| s.teams_playing_on(date))
            .collect();
        Self {
            competitive: teams.clone(),
            teams,
            date,
            named_earlier: None,
        }
    }

    pub(crate) fn include_development(&mut self, schedule: &Schedule) {
        self.teams.extend(schedule.teams_playing_on(self.date));
    }

    pub(crate) fn reconcile(&mut self, club: &mut Club, continental: bool) {
        if continental && let Some(main) = club.teams.main_team_id() {
            self.teams.insert(main);
            self.competitive.insert(main);
        }
        if club.teams.iter().any(|t| self.plays(t.id)) {
            club.reconcile_first_team_claims(self.date, self.claim(club), |side| self.plays(side));
        }
    }

    pub(crate) fn record_sheets<'a>(&mut self, games: impl Iterator<Item = &'a MatchResult>) {
        let named = games
            .filter_map(|game| game.details.as_ref())
            .filter(|raw| raw.fixture.is_none_or(|f| f.date == self.date))
            .flat_map(|raw| [&raw.left_team_players, &raw.right_team_players])
            .flat_map(|side| {
                side.dressing_room()
                    .chain(side.substitutes_used.iter().copied())
            })
            .collect();
        self.named_earlier = Some(Arc::new(named));
    }

    fn claim(&self, club: &Club) -> Option<u32> {
        club.teams
            .main_team_id()
            .filter(|id| self.competitive.contains(id))
    }

    fn apply(&self, side: &MatchdaySide<'_>, ctx: &mut SelectionContext) {
        let rules = &mut ctx.eligibility;
        rules.first_team_claim = rules
            .first_team_claim
            .or_else(|| side.club.and_then(|c| self.claim(c)));
        rules.named_earlier = self.named_earlier.clone();
    }

    pub(crate) fn plays(&self, team_id: u32) -> bool {
        self.teams.contains(&team_id)
    }

    /// The players of the club's other sides it put with this one the day
    /// before.
    pub(crate) fn assigned_to<'a>(
        &self,
        club: &'a Club,
        team_id: u32,
    ) -> impl Iterator<Item = &'a Player> + use<'a> {
        let date = self.date;
        let claim = self.claim(club);
        club.teams.players_outside(team_id).filter(move |p| {
            claim
                .filter(|_| p.is_force_match_selection)
                .or_else(|| p.assigned_side_on(date))
                == Some(team_id)
        })
    }

    /// The club's players the assembling side may not borrow today: those
    /// whose own side plays, and — when a more senior side of the club
    /// plays too — everyone, because the club lends to one side a day and
    /// the most senior is served first. A player the club assigned the day
    /// before is with that side and no other, whoever else plays.
    pub(crate) fn spoken_for(&self, club: &Club, assembling_team_id: u32) -> FxHashSet<u32> {
        let rank = |t: &Team| (t.team_type.seniority(), t.id);
        let sides = &club.teams;
        let outranked = sides.find(assembling_team_id).is_some_and(|assembling| {
            sides
                .iter()
                .any(|t| self.plays(t.id) && rank(t) < rank(assembling))
        });
        let held = sides
            .find(assembling_team_id)
            .filter(|t| t.team_type != TeamType::Main)
            .map_or_else(FxHashSet::default, |_| {
                club.protected_for_matchday(self.date)
            });
        // The age-eligible supplement pool must respect tomorrow's senior
        // commitments too. The assignment pass has already settled explicit
        // releases and any competition-specific absences.
        let claim = self.claim(club);
        sides
            .players_by_side()
            .filter(|(t, p)| {
                self.named_earlier
                    .as_ref()
                    .is_some_and(|ids| ids.contains(&p.id))
                    || match claim
                        .filter(|_| p.is_force_match_selection)
                        .or_else(|| p.assigned_side_on(self.date))
                    {
                        Some(side) => side != assembling_team_id,
                        None => {
                            t.id != assembling_team_id
                                && (outranked || self.plays(t.id) || held.contains(&p.id))
                        }
                    }
            })
            .map(|(_, p)| p.id)
            .collect()
    }
}

/// Everyone a club may name for one fixture beyond the assembling team's own
/// roster.
///
/// Sweeps the senior reserves and older youth sides (B / Second / Reserve /
/// U21 / U23) in full — the pool a manager raids for matchday cover.
/// On top of that sit the three narrower sweeps, each owning one question:
/// [`YouthSeniorCallUp`] (who has earned a look), [`KeeperCallUp`] and
/// [`League::ensure_backup_goalkeeper_candidate`] (the keeper room), and
/// [`MatchdayShortfall`] (can the selector name eighteen at all).
///
/// Every competition that puts a club on a pitch reads this — the league
/// matchday and the four continental brackets — so a club in an injury crisis
/// gets the same bench in Europe that it gets on a Saturday.
pub(crate) struct MatchdayPool;

impl MatchdayPool {
    pub(crate) fn competitive_squad(
        side: &MatchdaySide<'_>,
        commitments: &MatchdayCommitments,
    ) -> MatchSquad {
        let mut ctx = side.selection_context();
        commitments.apply(side, &mut ctx);
        let trace = SelectionTrace::begin(side.club, side.team, &ctx, side.opponent.id, side.home);
        let reserves = side.club.map_or_else(Vec::new, |club| {
            Self::offer(club, side.team, &ctx, commitments)
        });
        let sheet =
            Self::select_with_callups(side.team, &reserves, ctx, Team::get_enhanced_match_squad);
        if let Some(trace) = trace {
            trace.finish(&sheet);
        }
        sheet
    }

    fn select_with_callups(
        team: &Team,
        offered: &[&Player],
        mut ctx: SelectionContext,
        select: impl Fn(&Team, &[&Player], &SelectionContext) -> MatchSquad,
    ) -> MatchSquad {
        let sheet = select(team, offered, &ctx);
        if ctx.is_friendly {
            return sheet;
        }
        // Only a visitor already named on sporting merit can claim a start here.
        // Freeze the visiting party before rearranging its XI and bench.
        let travelling = |p: &&Player| {
            sheet
                .main_squad
                .iter()
                .chain(&sheet.substitutes)
                .any(|s| s.id == p.id)
        };
        if !offered.iter().any(|p| {
            p.is_force_match_selection
                && p.assigned_side_on(ctx.date) != Some(team.id)
                && sheet.substitutes.iter().any(|s| s.id == p.id)
        }) {
            return sheet;
        }
        let confirmed: Vec<_> = offered.iter().copied().filter(travelling).collect();
        ctx.confirmed_callups = confirmed.iter().map(|p| p.id).collect();
        select(team, &confirmed, &ctx)
    }

    fn can_offer(p: &Player, ctx: &SelectionContext) -> bool {
        !matches!(
            EligibilityEvaluator::evaluate(p, &ctx.eligibility, ctx.date, ctx.is_friendly),
            EligibilityDecision::HardBlocked { .. }
        )
    }

    fn offer<'a>(
        club: &'a Club,
        team: &Team,
        ctx: &SelectionContext,
        commitments: &MatchdayCommitments,
    ) -> Vec<&'a Player> {
        let team_id = team.id;
        let for_main_team = team.team_type == TeamType::Main;
        let spoken_for = commitments.spoken_for(club, team_id);

        let available = |p: &&Player| Self::can_offer(p, ctx);
        let mut reserves: Vec<_> = commitments
            .assigned_to(club, team_id)
            .filter(available)
            .collect();
        if let Some(squad) = &ctx.eligibility.continental {
            for p in club
                .teams
                .players_outside(team_id)
                .filter(|p| squad.covers(p))
                .filter(available)
            {
                if !spoken_for.contains(&p.id) && reserves.iter().all(|other| other.id != p.id) {
                    reserves.push(p);
                }
            }
        }
        for p in club
            .teams
            .reserve_players_outside(team_id)
            .filter(available)
        {
            if spoken_for.contains(&p.id) {
                continue;
            }
            if reserves.iter().any(|r| r.id == p.id) {
                continue;
            }
            reserves.push(p);
        }

        // Academy call-ups: U18-U20 outfielders who have earned a place
        // in the senior matchday pool (near-senior observable level, or
        // breakout youth-league form).
        if for_main_team {
            // A manager's pin is a first-team pin. Offer every flagged player
            // at the club to the first team even when his own side plays —
            // the assignment pass has already settled him with Main, and the
            // direct callers that never ran it still see him here.
            for p in club.teams.pinned_outside(team_id).filter(available) {
                if reserves.iter().all(|r| r.id != p.id) {
                    reserves.push(p);
                }
            }
            YouthSeniorCallUp::sweep(club, team_id, ctx, &spoken_for, &mut reserves);
            // Keepers come up a different way, because the judgement is a
            // different one: not "is he as good as the man ahead of him"
            // — he never is — but "is he ready to be around it". That is
            // the goalkeeping coach's call, and the sweep above stays
            // outfield-only precisely so it does not have to make it.
            KeeperCallUp::sweep(club, team_id, ctx, &spoken_for, &mut reserves);
        }

        League::ensure_backup_goalkeeper_candidate(club, team, ctx, &spoken_for, &mut reserves);
        MatchdayShortfall::sweep(club, team_id, ctx, &spoken_for, &mut reserves);

        reserves
    }
}

/// Which keepers can travel as ordinary cover, and which can only play in an emergency.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum KeeperCover {
    Available,
    LowCondition,
    Withheld,
}

impl KeeperCover {
    fn for_fixture(player: &Player, ctx: &SelectionContext) -> Option<Self> {
        if !KeeperAvailability::fit(player) {
            return None;
        }
        match EligibilityEvaluator::evaluate(player, &ctx.eligibility, ctx.date, ctx.is_friendly) {
            EligibilityDecision::HardBlocked { .. } => None,
            EligibilityDecision::Withheld { .. } => Some(Self::Withheld),
            _ if PlayerAvailability::fit(player) => Some(Self::Available),
            _ => Some(Self::LowCondition),
        }
    }
}

/// Offer at most two available academy outfielders. A run of strong
/// displays can put a close contender on the shortlist. The first-team
/// coach still compares him with eligible alternatives for the job.
struct YouthSeniorCallUp;

impl YouthSeniorCallUp {
    const TIERS: [TeamType; 3] = [TeamType::U20, TeamType::U19, TeamType::U18];
    /// At most this many academy call-ups join the pool per matchday.
    const MAX_PER_MATCHDAY: usize = 2;
    /// Visible-skill band (1..200 scale) below the senior playing standard.
    const LEVEL_BAND: u8 = 15;
    /// Youth results earn a little more latitude, never an ability exemption.
    const BREAKOUT_LEVEL_BAND: u8 = 25;
    /// Breakout-form arm: a real sample of games...
    const FORM_MIN_GAMES: u16 = 6;
    /// ...at a regressed rating clearly above the ~6.6 positional neutral.
    const FORM_MIN_RATING: f32 = 7.0;

    fn sweep<'a>(
        club: &'a Club,
        main_team_id: u32,
        ctx: &SelectionContext,
        spoken_for: &FxHashSet<u32>,
        reserves: &mut Vec<&'a Player>,
    ) {
        let Some(main) = club.teams.find(main_team_id) else {
            return;
        };

        let standard = SeniorStandard::of(main, ctx.date);
        let coach = CoachProfile::from_staff(main.staffs.head_coach());
        let policy = SeniorTrial::for_fixture(&coach, ctx);

        let mut candidates: Vec<(&'a Player, f32)> = Vec::new();
        for p in club.teams.players_in_other_tiers(main_team_id, Self::TIERS) {
            if p.positions.is_goalkeeper() {
                continue;
            }
            if !MatchdayPool::can_offer(p, ctx) {
                continue;
            }
            if spoken_for.contains(&p.id) || reserves.iter().any(|r| r.id == p.id) {
                continue;
            }
            // A transfer back to the academy between senior dates must
            // not erase a scheduled comparison for the same shirt. It
            // competes for the same two places as any other call-up.
            let review = p
                .follow_up_shirt(main.club_id, ctx.date)
                .filter(|shirt| ctx.room() > 0. && main.tactics().positions().contains(shirt));
            let shirt = review.unwrap_or_else(|| p.position());
            let evidence = SeniorRole::read(p, shirt, main, ctx.date);
            let priority = policy.priority(p, main, ctx.date);
            let trial = ctx.room()
                * if review.is_some() {
                    priority.max(0.5)
                } else {
                    priority
                };
            let band = if Self::breakout_form(p) {
                Self::BREAKOUT_LEVEL_BAND
            } else {
                Self::LEVEL_BAND
            };
            if let Some(level) = evidence.level(main, shirt)
                && SeniorStandard::meets_standard(Some(level), band, standard.at(shirt))
            {
                candidates.push((p, f32::from(level) + 5.0 * trial));
            }
        }
        candidates.sort_by(|a, b| b.1.total_cmp(&a.1));
        for (p, _) in candidates.into_iter().take(Self::MAX_PER_MATCHDAY) {
            reserves.push(p);
        }
    }

    /// Breakout youth-league form: judged on the season bucket that
    /// actually carries the player's football (friendly bucket for youth
    /// leagues), reliability-regressed so a hot streak can't trigger it.
    fn breakout_form(player: &Player) -> bool {
        if DevelopmentFormEvidence::games(player) < Self::FORM_MIN_GAMES {
            return false;
        }
        DevelopmentFormEvidence::regressed_rating(player) >= Self::FORM_MIN_RATING
    }
}

/// Fill the matchday pool before optimising it.
///
/// [`YouthSeniorCallUp`] is an *opportunity* mechanism — two academy players
/// a matchday, the ones who have earned a look at the first team. For a club
/// whose only other sides are U18/U20 it is also the only route into a senior
/// matchday squad that exists, and those are not the same job. A first team
/// missing half its squad to injury and international duty does not go out
/// with three substitutes because only two boys were call-up ready; it names
/// whoever is fit and worries about who deserved it afterwards.
///
/// So once every other sweep has run, whatever the pool is still short of a
/// full eighteen is borrowed from the academy, oldest tier first and best
/// first inside a tier — and only the shortfall, so a well-stocked senior
/// squad borrows nobody and a thin one never takes more from the academy side
/// than it actually needs. Same shape as
/// [`ensure_backup_goalkeeper_candidate`](League::ensure_backup_goalkeeper_candidate),
/// which has always done exactly this for the one position where going short
/// was unmissable — and which keeps the keeper question, so this sweep is
/// outfield-only for the same reason [`YouthSeniorCallUp`] is.
struct MatchdayShortfall;

impl MatchdayShortfall {
    /// Borrowing order: the oldest academy tier first, U18 last.
    const TIERS: [TeamType; 5] = [
        TeamType::U23,
        TeamType::U21,
        TeamType::U20,
        TeamType::U19,
        TeamType::U18,
    ];

    fn sweep<'a>(
        club: &'a Club,
        team_id: u32,
        ctx: &SelectionContext,
        spoken_for: &FxHashSet<u32>,
        reserves: &mut Vec<&'a Player>,
    ) {
        let is_friendly = ctx.is_friendly;
        let mut offered: FxHashSet<u32> = reserves.iter().map(|p| p.id).collect();
        let Some(main) = club.teams.find(team_id) else {
            return;
        };
        let selectable = |p: &&Player| {
            PlayerAvailability::fit(p)
                && !matches!(
                    EligibilityEvaluator::evaluate(p, &ctx.eligibility, ctx.date, is_friendly),
                    EligibilityDecision::HardBlocked { .. } | EligibilityDecision::Withheld { .. }
                )
        };
        let eligible: Vec<_> = main
            .players
            .iter()
            .filter(|p| !offered.contains(&p.id))
            .chain(reserves.iter().copied())
            .filter(selectable)
            .collect();
        let size = 11 + ctx.bench_size;
        let keepers = eligible
            .iter()
            .filter(|p| p.positions.is_goalkeeper())
            .count();
        let mut have = eligible
            .len()
            .saturating_sub(keepers.saturating_sub(if ctx.bench_size >= 12 { 3 } else { 2 }));
        let tactics = main.tactics();
        let mut gaps: Vec<_> = PitchLine::on_the_pitch(&tactics)
            .into_iter()
            .map(|line| {
                let shirts = tactics
                    .positions()
                    .iter()
                    .filter(|s| PitchLine::of(**s) == Some(line))
                    .count();
                let available = eligible
                    .iter()
                    .filter(|p| line.covered_in(p, &tactics))
                    .count();
                (line, (shirts + 1).saturating_sub(available))
            })
            .filter(|(_, deficit)| *deficit > 0)
            .collect();
        if have >= size && gaps.is_empty() {
            return;
        }

        for tier in Self::TIERS {
            let mut pool: Vec<&'a Player> = club
                .teams
                .players_in_other_tiers(team_id, [tier])
                .filter(|p| !p.positions.is_goalkeeper())
                .filter(selectable)
                .filter(|p| !offered.contains(&p.id) && !spoken_for.contains(&p.id))
                .collect();
            pool.sort_by_cached_key(|player| {
                (
                    Reverse(
                        AbilityEstimator::on(player, ctx.date)
                            .for_shirt()
                            .map_or(0, |r| r.level.round() as u8),
                    ),
                    player.id,
                )
            });
            for player in pool {
                if have >= size
                    && !gaps
                        .iter()
                        .any(|(line, _)| line.covered_in(player, &tactics))
                {
                    continue;
                }
                if let Some((_, deficit)) = gaps
                    .iter_mut()
                    .find(|(line, _)| line.covered_in(player, &tactics))
                {
                    *deficit -= 1;
                }
                gaps.retain(|(_, deficit)| *deficit > 0);
                offered.insert(player.id);
                reserves.push(player);
                have += 1;
            }
        }
    }
}

/// Academy keepers the goalkeeping department wants around the first team.
///
/// The outfield sweep asks whether a boy is nearly as good as the men ahead
/// of him. For a keeper that question has no useful answer — he is one of
/// three or four in the whole club and he is never nearly as good — so the
/// sweep above leaves keepers alone and this one asks the question a
/// goalkeeping coach actually asks: is he ready to be around it.
///
/// The answer is already in the department's plan, revised monthly across
/// every squad the club owns, so all this does is carry the named keepers
/// into the senior matchday pool. Without a plan it does nothing, and the
/// only route into a senior squad for an academy keeper stays what it was:
/// the emergency borrow below.
struct KeeperCallUp;

impl KeeperCallUp {
    /// At most one academy keeper joins the senior pool per matchday. A
    /// second is of no use to anybody — there is one shirt and one place on
    /// the bench — and it would strip the academy side of its own keeper.
    const MAX_PER_MATCHDAY: usize = 1;

    fn sweep<'a>(
        club: &'a Club,
        main_team_id: u32,
        ctx: &SelectionContext,
        spoken_for: &FxHashSet<u32>,
        reserves: &mut Vec<&'a Player>,
    ) {
        let called_up: Vec<&'a Player> = club
            .keeper_call_ups(main_team_id, ctx.date)
            .into_iter()
            .filter(|p| KeeperCover::for_fixture(p, ctx) == Some(KeeperCover::Available))
            .filter(|p| !spoken_for.contains(&p.id))
            .filter(|p| !reserves.iter().any(|r| r.id == p.id))
            .take(Self::MAX_PER_MATCHDAY)
            .collect();
        reserves.extend(called_up);
    }
}

#[cfg(test)]
mod tests {
    use super::{League, MatchdayCommitments};
    use crate::club::player::statistics::TestDisplay;
    use crate::league::Season;

    // ========== Backup-goalkeeper borrowing ==========
    //
    // The matchday pool already sweeps senior reserves and the older
    // youth sides (B/Second/Reserve/U21/U23). These tests cover the deep-squad
    // keeper rescue layered on top: when the assembling team plus those swept
    // reserves still can't field a substitute keeper, the deeper academy tiers
    // (U20 → U19 → U18) are tapped, oldest first and respecting availability.

    use crate::academy::ClubAcademy;
    use crate::shared::Location;
    use crate::{
        Club, ClubColors, ClubFacilities, ClubFinances, ClubStatus, PeopleNameGeneratorData,
        Player, PlayerCollection, PlayerGenerator, PlayerPositionType, PlayerSkills,
        StaffCollection, Team, TeamBuilder, TeamCollection, TeamReputation, TeamType,
        TrainingSchedule,
    };
    use chrono::{Datelike, NaiveDate, NaiveTime, Utc};

    fn gk_names() -> PeopleNameGeneratorData {
        PeopleNameGeneratorData {
            first_names: vec!["Test".to_string()],
            last_names: vec!["Keeper".to_string()],
            nicknames: Vec::new(),
        }
    }

    fn md_date() -> NaiveDate {
        Utc::now().date_naive()
    }

    fn md_player(id: u32, position: PlayerPositionType, ability: u8) -> Player {
        let mut p =
            PlayerGenerator::generate(1, Utc::now().date_naive(), position, 15, &gk_names());
        p.id = id;
        p.positions.positions = vec![crate::PlayerPosition {
            position,
            level: 18,
        }];
        p.player_attributes.condition = 10000;
        p.player_attributes.current_ability = ability;
        // The generator's academy skills are random — stamp them from the
        // intended ability so observable-level reads (the call-up gate)
        // order fixture players the way the test means them to be ordered.
        p.skills = PlayerSkills::flat_for_ability(ability);
        TestDisplay::at_level(&mut p, Utc::now().date_naive(), ability);
        p
    }

    fn md_training() -> TrainingSchedule {
        TrainingSchedule::new(
            NaiveTime::from_hms_opt(10, 0, 0).unwrap(),
            NaiveTime::from_hms_opt(17, 0, 0).unwrap(),
        )
    }

    fn md_team(id: u32, club_id: u32, team_type: TeamType, players: Vec<Player>) -> Team {
        TeamBuilder::new()
            .id(id)
            .league_id(Some(1))
            .club_id(club_id)
            .name(format!("team-{id}"))
            .slug(format!("team-{id}"))
            .team_type(team_type)
            .players(PlayerCollection::new(players))
            .staffs(StaffCollection::new(Vec::new()))
            .reputation(TeamReputation::new(100, 100, 100))
            .training_schedule(md_training())
            .build()
            .unwrap()
    }

    fn md_club(id: u32, teams: Vec<Team>) -> Club {
        Club::new(
            id,
            "Club".to_string(),
            Location::new(id),
            ClubFinances::new(10_000_000, Vec::new()),
            ClubAcademy::new(3),
            ClubStatus::Professional,
            ClubColors::default(),
            TeamCollection::new(teams),
            ClubFacilities::default(),
        )
    }

    fn md_reserves<'a>(
        club: &'a Club,
        team_id: u32,
        commitments: &MatchdayCommitments,
    ) -> Vec<&'a Player> {
        use crate::r#match::{SelectionContext, squad::selection::model::FixtureEligibility};
        let team = club.teams.by_id(team_id);
        let ctx = SelectionContext {
            date: md_date(),
            eligibility: FixtureEligibility {
                team_id,
                team_slug: team.slug.clone(),
                club_id: Some(club.id),
                ..Default::default()
            },
            ..Default::default()
        };
        super::MatchdayPool::offer(club, team, &ctx, commitments)
    }

    fn reserve_has(reserves: &[&Player], id: u32) -> bool {
        reserves.iter().any(|p| p.id == id)
    }

    #[test]
    fn collect_reserve_players_borrows_youth_keeper_when_team_lacks_backup() {
        // First team carries a lone keeper, no senior reserve keeper exists, but
        // the U19 side has one — it should be borrowed into the reserve pool.
        let main = md_team(
            1,
            100,
            TeamType::Main,
            vec![
                md_player(10, PlayerPositionType::Goalkeeper, 150),
                md_player(11, PlayerPositionType::DefenderCenter, 140),
            ],
        );
        let u19 = md_team(
            2,
            100,
            TeamType::U19,
            vec![md_player(20, PlayerPositionType::Goalkeeper, 90)],
        );
        let club = md_club(100, vec![main, u19]);

        let reserves = md_reserves(&club, 1, &MatchdayCommitments::default());
        assert!(
            reserve_has(&reserves, 20),
            "the U19 keeper is borrowed when the first team lacks a backup"
        );
    }

    #[test]
    fn a_pinned_senior_keeper_counts_once_toward_matchday_cover() {
        let mut main = md_first_team(1, 100, 5000);
        main.players.players.retain(|p| p.id != 101);
        main.players.players[0].is_force_match_selection = true;
        let academy = md_team(
            3,
            100,
            TeamType::U19,
            vec![md_player(300, PlayerPositionType::Goalkeeper, 65)],
        );
        let club = md_club(100, vec![main, academy]);
        let reserves = md_reserves(&club, 1, &MatchdayCommitments::default());
        assert!(
            reserve_has(&reserves, 300),
            "the lone pinned keeper needs a deputy"
        );
    }

    #[test]
    fn collect_reserve_players_prefers_older_youth_keeper_tier() {
        // Both a U20 and a (higher-CA) U18 keeper are available. The older tier
        // is borrowed first, so the U18 is left untouched — tier beats ability.
        let main = md_team(
            1,
            100,
            TeamType::Main,
            vec![md_player(10, PlayerPositionType::Goalkeeper, 150)],
        );
        let u20 = md_team(
            2,
            100,
            TeamType::U20,
            vec![md_player(20, PlayerPositionType::Goalkeeper, 90)],
        );
        let u18 = md_team(
            3,
            100,
            TeamType::U18,
            vec![md_player(30, PlayerPositionType::Goalkeeper, 95)],
        );
        let club = md_club(100, vec![main, u20, u18]);

        let reserves = md_reserves(&club, 1, &MatchdayCommitments::default());
        assert!(reserve_has(&reserves, 20), "the U20 keeper is preferred");
        assert!(
            !reserve_has(&reserves, 30),
            "the U18 keeper is not borrowed once the U20 covers the bench"
        );
    }

    #[test]
    fn collect_reserve_players_skips_youth_keeper_when_reserve_keeper_present() {
        // A B-team keeper is already swept into the reserves, so the bench is
        // covered and no academy keeper is borrowed.
        let main = md_team(
            1,
            100,
            TeamType::Main,
            vec![md_player(10, PlayerPositionType::Goalkeeper, 150)],
        );
        let b = md_team(
            2,
            100,
            TeamType::B,
            vec![
                md_player(20, PlayerPositionType::Goalkeeper, 120),
                md_player(21, PlayerPositionType::DefenderCenter, 130),
            ],
        );
        let u19 = md_team(
            3,
            100,
            TeamType::U19,
            vec![md_player(30, PlayerPositionType::Goalkeeper, 90)],
        );
        let club = md_club(100, vec![main, b, u19]);

        let reserves = md_reserves(&club, 1, &MatchdayCommitments::default());
        assert!(
            reserve_has(&reserves, 20),
            "the B-team keeper is swept into the reserves"
        );
        assert!(
            !reserve_has(&reserves, 30),
            "no academy keeper is borrowed once a reserve keeper covers the bench"
        );
    }

    #[test]
    fn collect_reserve_players_does_not_borrow_unavailable_youth_keeper() {
        // The only academy keeper is injured — it must not be borrowed, leaving
        // the reserve pool keeper-less rather than naming an unavailable player.
        let main = md_team(
            1,
            100,
            TeamType::Main,
            vec![md_player(10, PlayerPositionType::Goalkeeper, 150)],
        );
        let mut injured = md_player(20, PlayerPositionType::Goalkeeper, 90);
        injured.player_attributes.is_injured = true;
        let u19 = md_team(2, 100, TeamType::U19, vec![injured]);
        let club = md_club(100, vec![main, u19]);

        let reserves = md_reserves(&club, 1, &MatchdayCommitments::default());
        assert!(
            !reserves.iter().any(|p| p.positions.is_goalkeeper()),
            "an injured academy keeper is never borrowed"
        );
    }

    // ========== Overage development sweep (U20+ → U18/U19 dev fixtures) ==========

    fn idle_u20_player(
        id: u32,
        position: PlayerPositionType,
        idle_days: u16,
        date: NaiveDate,
    ) -> Player {
        let mut p = md_player(id, position, 100);
        p.player_attributes.days_since_last_match = idle_days;
        p.birth_date = NaiveDate::from_ymd_opt(date.year() - 21, 1, 1).unwrap();
        p
    }

    #[test]
    fn overage_development_sweep_caps_keepers_to_a_dedicated_slot() {
        // A fixture-less U20 squad holding ten idle keepers and four idle
        // outfielders. There is one goalkeeping shirt per match and an
        // offered-but-unpicked keeper never resets his idle clock, so under
        // a mixed longest-idle quota the keeper corps would permanently
        // occupy every slot. The sweep must offer exactly one keeper (the
        // longest-idle) plus three outfielders.
        let date = Utc::now().date_naive();
        let u18 = md_team(1, 100, TeamType::U18, Vec::new());
        let mut u20_players = Vec::new();
        for i in 0..10u32 {
            u20_players.push(idle_u20_player(
                200 + i,
                PlayerPositionType::Goalkeeper,
                60 - i as u16,
                date,
            ));
        }
        for i in 0..4u32 {
            u20_players.push(idle_u20_player(
                300 + i,
                PlayerPositionType::MidfielderCenter,
                30 + i as u16,
                date,
            ));
        }
        let u20 = md_team(2, 100, TeamType::U20, u20_players);
        let clubs = vec![md_club(100, vec![u18, u20])];

        let picked = League::collect_overage_development_players(
            &clubs,
            100,
            1,
            &TeamType::U18,
            date,
            &MatchdayCommitments::default(),
        );

        let keepers = picked
            .iter()
            .filter(|p| p.positions.is_goalkeeper())
            .count();
        assert_eq!(keepers, 1, "exactly one keeper takes the dedicated slot");
        assert_eq!(
            picked.len() - keepers,
            3,
            "three outfield slots are filled despite ten longer-idle keepers"
        );
        assert!(
            picked.iter().any(|p| p.id == 200),
            "the longest-idle keeper is the one offered"
        );
    }

    #[test]
    fn ready_youth_outfielder_joins_main_reserve_pool() {
        // A U19 midfielder within the observable band of the weakest senior
        // peer is called into the senior matchday pool; a clearly-below kid
        // with no form case is not. The first team is a full eighteen so the
        // shortfall sweep stays out of it and the gate is what is measured.
        let main_players: Vec<Player> = (1..=18)
            .map(|id| md_player(id, PlayerPositionType::MidfielderCenter, 100))
            .collect();
        let main = md_team(1, 100, TeamType::Main, main_players);
        let u19 = md_team(
            2,
            100,
            TeamType::U19,
            vec![
                md_player(20, PlayerPositionType::MidfielderCenter, 95),
                md_player(21, PlayerPositionType::MidfielderCenter, 40),
            ],
        );
        let club = md_club(100, vec![main, u19]);

        let reserves = md_reserves(&club, 1, &MatchdayCommitments::default());
        assert!(
            reserve_has(&reserves, 20),
            "a near-senior U19 midfielder earns a call-up to the senior pool"
        );
        assert!(
            !reserve_has(&reserves, 21),
            "a kid far below senior level with no form case stays with the U19s"
        );
    }

    #[test]
    fn youth_call_ups_are_capped_per_matchday() {
        // A full first team: nothing is short, so the only thing bringing
        // academy players in is the opportunity cap this test is about.
        let main_players: Vec<Player> = (1..=18)
            .map(|id| md_player(id, PlayerPositionType::MidfielderCenter, 100))
            .collect();
        let main = md_team(1, 100, TeamType::Main, main_players);
        let u19 = md_team(
            2,
            100,
            TeamType::U19,
            vec![
                md_player(30, PlayerPositionType::MidfielderCenter, 115),
                md_player(31, PlayerPositionType::MidfielderCenter, 116),
                md_player(32, PlayerPositionType::MidfielderCenter, 117),
            ],
        );
        let club = md_club(100, vec![main, u19]);

        let reserves = md_reserves(&club, 1, &MatchdayCommitments::default());
        let called_up = reserves
            .iter()
            .filter(|p| (30..=32).contains(&p.id))
            .count();
        assert_eq!(
            called_up, 2,
            "academy call-ups are capped so the youth side keeps its squad"
        );
    }

    #[test]
    fn a_reviewed_substitute_still_competes_for_a_capped_call_up_after_moving_to_u20() {
        use super::MatchdayPool;
        use crate::club::player::mind::access::campaign::{Decision, NextAction};
        use crate::club::player::mind::access::follow_up::Selection;
        use crate::r#match::SelectionContext;
        use chrono::Duration;
        let role = PlayerPositionType::DefenderLeft;
        let date = md_date();
        let main = md_team(1, 12, TeamType::Main, md_full_squad(100, 110));
        let mut prospect = md_player(43, role, 109);
        let h = &mut prospect.mind.career.history;
        h.senior_selection(
            12,
            date - Duration::days(10),
            Selection::Substitute,
            Some(role),
            17,
        );
        h.home.available = true;
        let review = h.follow_up.as_mut().unwrap();
        review.reviewed = Some(date - Duration::days(5));
        review.decision = Some(Decision {
            action: NextAction::ReviewChoice,
            due: date + Duration::days(2),
        });
        let youth = md_team(
            2,
            12,
            TeamType::U20,
            vec![md_player(41, role, 117), md_player(42, role, 110), prospect],
        );
        let club = md_club(12, vec![main, youth]);
        let pool = |importance, commitments: &MatchdayCommitments| {
            let ctx = SelectionContext {
                date,
                match_importance: importance,
                ..Default::default()
            };
            MatchdayPool::offer(&club, club.teams.by_id(1), &ctx, commitments)
        };
        let single = md_commitments(&[1]);
        let routine = pool(0.1, &single);
        assert_eq!(routine.len(), 2);
        assert!(reserve_has(&routine, 41));
        assert!(reserve_has(&routine, 43));
        assert!(!reserve_has(&pool(1.0, &single), 43));
        assert!(!reserve_has(&pool(0.1, &md_commitments(&[1, 2])), 43));
    }

    #[test]
    fn a_run_can_win_a_limited_call_up_without_borrowing_from_a_busy_side() {
        use super::MatchdayPool;
        use crate::r#match::{PlayerMatchEndStats, SelectionContext};
        use crate::transfers::tests::kit::TestPlayer;
        use chrono::Duration;

        let role = PlayerPositionType::DefenderLeft;
        use crate::club::staff::perception::SeniorRole;
        use crate::{StaffClubContract, StaffPosition, StaffStatus, StaffStub};
        let mut main = md_team(1, 12, TeamType::Main, md_full_squad(100, 116));
        let mut coach = StaffStub::build();
        coach.id = 7;
        coach.contract = Some(StaffClubContract::new(
            50000,
            md_date() + Duration::days(700),
            StaffPosition::Manager,
            StaffStatus::Active,
        ));
        coach.staff_attributes.knowledge.judging_player_ability = 20;
        coach.staff_attributes.knowledge.judging_player_potential = 20;
        coach.staff_attributes.coaching.working_with_youngsters = 20;
        coach.staff_attributes.mental.adaptability = 20;
        main.staffs = StaffCollection::new(vec![coach]);
        let mut prospect = TestPlayer::new(43).position(role).age(19).fit().build();
        let line = PlayerMatchEndStats::neutral(role.position_group(), 90, 8.2);
        for week in 1..=5 {
            TestDisplay::record_for_team(
                &mut prospect,
                md_date() - Duration::weeks(week),
                role,
                &line,
                TeamType::U19,
            );
        }
        let evidence = SeniorRole::read(&prospect, role, &main, md_date());
        let level = evidence.level(&main, role).unwrap();
        let youth = md_team(
            2,
            12,
            TeamType::U19,
            vec![
                md_player(41, role, level + 3),
                md_player(42, role, level + 1),
                prospect,
            ],
        );
        let club = md_club(12, vec![main, youth]);
        let pool = |stakes, commitments: &MatchdayCommitments| {
            let ctx = SelectionContext {
                date: md_date(),
                match_importance: stakes,
                ..Default::default()
            };
            MatchdayPool::offer(&club, club.teams.by_id(1), &ctx, commitments)
        };
        let single = md_commitments(&[1]);
        assert!(!reserve_has(&pool(1.0, &single), 43));
        let routine = pool(0.1, &single);
        assert!(reserve_has(&routine, 43));
        assert_eq!(routine.len(), 2);
        assert!(!reserve_has(&pool(0.1, &md_commitments(&[1, 2])), 43));
    }

    #[test]
    fn breakout_youth_form_earns_call_up() {
        // Breakout youth form modestly widens the skill band; it cannot
        // make a player far below the senior level ready.
        let main_players: Vec<Player> = (1..=18)
            .map(|id| md_player(id, PlayerPositionType::MidfielderCenter, 130))
            .collect();
        let main = md_team(1, 100, TeamType::Main, main_players);
        let mut breakout = md_player(40, PlayerPositionType::MidfielderCenter, 110);
        breakout.friendly_statistics.played = 12;
        for _ in 0..12 {
            breakout
                .friendly_statistics
                .record_match_rating(8.0, 90, true);
        }
        let quiet = md_player(41, PlayerPositionType::MidfielderCenter, 110);
        let mut unready = md_player(42, PlayerPositionType::MidfielderCenter, 60);
        unready.friendly_statistics = breakout.friendly_statistics.clone();
        let u19 = md_team(2, 100, TeamType::U19, vec![breakout, quiet, unready]);
        let club = md_club(100, vec![main, u19]);

        let reserves = md_reserves(&club, 1, &MatchdayCommitments::default());
        assert!(
            reserve_has(&reserves, 40),
            "a breakout youth-league season earns the senior call-up"
        );
        assert!(
            !reserve_has(&reserves, 41),
            "the same level without the form case does not"
        );
        assert!(
            !reserve_has(&reserves, 42),
            "youth form cannot bridge a large skill gap"
        );
    }

    #[test]
    fn a_short_first_team_calls_up_past_the_opportunity_cap() {
        // The reported bench: a first team with twelve fit bodies and an
        // academy that only produced two "ready" boys went out with three
        // substitutes and could make two changes all afternoon. The cap is an
        // opportunity rule, not a rule about how many players a club may name.
        let main_players: Vec<Player> = (1..=12)
            .map(|id| md_player(id, PlayerPositionType::MidfielderCenter, 150))
            .collect();
        let main = md_team(1, 100, TeamType::Main, main_players);
        let u20_players: Vec<Player> = (20..=30)
            .map(|id| md_player(id, PlayerPositionType::MidfielderCenter, 60))
            .collect();
        let u20 = md_team(2, 100, TeamType::U20, u20_players);
        let club = md_club(100, vec![main, u20]);

        let reserves = md_reserves(&club, 1, &MatchdayCommitments::default());
        assert_eq!(
            reserves.len(),
            6,
            "twelve fit seniors plus the borrowed shortfall make an eighteen"
        );
    }

    #[test]
    fn a_full_first_team_borrows_nobody() {
        // The other side of the same rule: a club that can name eighteen of
        // its own takes nothing from the academy beyond the two who earned it.
        let main_players: Vec<Player> = (1..=20)
            .map(|id| md_player(id, PlayerPositionType::MidfielderCenter, 150))
            .collect();
        let main = md_team(1, 100, TeamType::Main, main_players);
        let u20_players: Vec<Player> = (20..=30)
            .map(|id| md_player(id, PlayerPositionType::MidfielderCenter, 60))
            .collect();
        let u20 = md_team(2, 100, TeamType::U20, u20_players);
        let club = md_club(100, vec![main, u20]);

        let reserves = md_reserves(&club, 1, &MatchdayCommitments::default());
        assert!(
            reserves.is_empty(),
            "a stocked first team borrows nobody; got {}",
            reserves.len()
        );
    }

    #[test]
    fn youth_keepers_are_not_called_up_as_outfield_reserves() {
        // Keeper call-ups belong to the emergency-borrow path; the academy
        // sweep must never pull a keeper on the outfield gate. Main already
        // has two fit keepers, so the emergency path stays quiet too.
        let main = md_team(
            1,
            100,
            TeamType::Main,
            vec![
                md_player(1, PlayerPositionType::Goalkeeper, 100),
                md_player(2, PlayerPositionType::Goalkeeper, 100),
                md_player(3, PlayerPositionType::MidfielderCenter, 100),
            ],
        );
        let u19 = md_team(
            2,
            100,
            TeamType::U19,
            vec![md_player(20, PlayerPositionType::Goalkeeper, 99)],
        );
        let club = md_club(100, vec![main, u19]);

        let reserves = md_reserves(&club, 1, &MatchdayCommitments::default());
        assert!(
            !reserve_has(&reserves, 20),
            "a youth keeper is not part of the outfield call-up sweep"
        );
    }

    /// The seam between the club's goalkeeping department and the matchday
    /// squad: the boy the specialist has asked for reaches the senior pool
    /// even though the first team is not short of keepers, which is the one
    /// thing the emergency borrow above can never do.
    #[test]
    fn the_goalkeeping_department_calls_its_prospect_into_the_senior_pool() {
        let mut keeper_one = md_player(10, PlayerPositionType::Goalkeeper, 150);
        keeper_one.birth_date = md_date() - chrono::Duration::days(365 * 34);
        let mut keeper_two = md_player(11, PlayerPositionType::Goalkeeper, 138);
        keeper_two.birth_date = md_date() - chrono::Duration::days(365 * 28);
        let mut keeper_three = md_player(12, PlayerPositionType::Goalkeeper, 118);
        keeper_three.birth_date = md_date() - chrono::Duration::days(365 * 37);
        let mut prospect = md_player(20, PlayerPositionType::Goalkeeper, 108);
        prospect.birth_date = md_date() - chrono::Duration::days(365 * 18);
        prospect.attributes.professionalism = 15.0;
        prospect.attributes.ambition = 15.0;

        let mut main = md_team(
            1,
            100,
            TeamType::Main,
            vec![
                keeper_one,
                keeper_two,
                keeper_three,
                md_player(13, PlayerPositionType::DefenderCenter, 140),
            ],
        );
        main.staffs = StaffCollection::new(vec![md_goalkeeping_coach(900)]);
        let u18 = md_team(2, 100, TeamType::U18, vec![prospect]);

        let mut club = md_club(100, vec![main, u18]);
        club.review_goalkeeping_department(md_date());
        assert_eq!(
            club.keeper_plan().and_then(|p| p.nominated(md_date())),
            Some(20),
            "the department asks for the boy"
        );

        let reserves = md_reserves(&club, 1, &MatchdayCommitments::default());
        assert!(
            reserve_has(&reserves, 20),
            "and he reaches the first team's matchday pool with three fit keepers ahead of him"
        );
    }

    // ========== Same-day commitments ==========

    fn md_commitments(team_ids: &[u32]) -> MatchdayCommitments {
        use crate::league::{Schedule, ScheduleItem, ScheduleTour};
        let kickoff = md_date().and_hms_opt(15, 0, 0).unwrap();
        let mut tour = ScheduleTour::new(1, team_ids.len());
        for (i, team_id) in team_ids.iter().enumerate() {
            tour.items.push(ScheduleItem::new(
                1,
                "l".into(),
                *team_id,
                9_000 + i as u32,
                kickoff,
                None,
            ));
        }
        MatchdayCommitments::gather([&Schedule { tours: vec![tour] }], md_date())
    }

    #[test]
    fn commitments_gather_every_team_playing_that_day_across_schedules() {
        use crate::league::{Schedule, ScheduleItem, ScheduleTour};
        let day = md_date();
        let fixture = |home: u32, away: u32, date: NaiveDate| {
            let mut tour = ScheduleTour::new(1, 1);
            tour.items.push(ScheduleItem::new(
                1,
                "l".into(),
                home,
                away,
                date.and_hms_opt(15, 0, 0).unwrap(),
                None,
            ));
            Schedule { tours: vec![tour] }
        };
        let league = fixture(1, 2, day);
        let cup = fixture(3, 4, day);
        let tomorrow = fixture(5, 6, day + chrono::Duration::days(1));

        let commitments = MatchdayCommitments::gather([&league, &cup, &tomorrow], day);
        for team in [1, 2, 3, 4] {
            assert!(commitments.plays(team), "team {team} plays today");
        }
        assert!(!commitments.plays(5) && !commitments.plays(6));
    }

    fn b_team_club() -> Vec<Club> {
        let main_players: Vec<Player> = (1..=12)
            .map(|id| md_player(id, PlayerPositionType::MidfielderCenter, 150))
            .collect();
        let main = md_team(1, 100, TeamType::Main, main_players);
        let b_players: Vec<Player> = (20..=30)
            .map(|id| md_player(id, PlayerPositionType::MidfielderCenter, 120))
            .collect();
        let b = md_team(2, 100, TeamType::Second, b_players);
        vec![md_club(100, vec![main, b])]
    }

    #[test]
    fn a_b_team_playing_today_lends_nobody_to_the_first_team() {
        let clubs = b_team_club();
        let reserves = md_reserves(&clubs[0], 1, &md_commitments(&[1, 2]));
        assert!(
            !(20..=30).any(|id| reserve_has(&reserves, id)),
            "the second team's men play their own match today"
        );
    }

    #[test]
    fn an_idle_b_team_lends_to_the_first_team_as_before() {
        let clubs = b_team_club();
        let reserves = md_reserves(&clubs[0], 1, &md_commitments(&[1]));
        assert!(
            (20..=30).all(|id| reserve_has(&reserves, id)),
            "a second team with no fixture is the first team's reserve pool"
        );
    }

    #[test]
    fn the_shortfall_borrow_skips_a_youth_side_playing_today() {
        let main_players: Vec<Player> = (1..=10)
            .map(|id| md_player(id, PlayerPositionType::MidfielderCenter, 150))
            .collect();
        let main = md_team(1, 100, TeamType::Main, main_players);
        let u19_players: Vec<Player> = (20..=30)
            .map(|id| md_player(id, PlayerPositionType::MidfielderCenter, 70))
            .collect();
        let u19 = md_team(3, 100, TeamType::U19, u19_players);
        let u18_players: Vec<Player> = (40..=50)
            .map(|id| md_player(id, PlayerPositionType::MidfielderCenter, 60))
            .collect();
        let u18 = md_team(4, 100, TeamType::U18, u18_players);
        let club = md_club(100, vec![main, u19, u18]);

        let reserves = md_reserves(&club, 1, &md_commitments(&[1, 3]));
        assert!(
            !(20..=30).any(|id| reserve_has(&reserves, id)),
            "the U19 plays its own fixture today"
        );
        assert_eq!(
            reserves.len(),
            8,
            "ten fit seniors plus eight idle U18s make the eighteen"
        );
        assert!(reserves.iter().all(|p| (40..=50).contains(&p.id)));
    }

    fn first_and_second_with_an_idle_u20() -> Vec<Club> {
        let main_players: Vec<Player> = (1..=10)
            .map(|id| md_player(id, PlayerPositionType::MidfielderCenter, 150))
            .collect();
        let main = md_team(1, 100, TeamType::Main, main_players);
        let second_players: Vec<Player> = (20..=29)
            .map(|id| md_player(id, PlayerPositionType::MidfielderCenter, 120))
            .collect();
        let second = md_team(2, 100, TeamType::Second, second_players);
        let u20_players: Vec<Player> = (40..=50)
            .map(|id| md_player(id, PlayerPositionType::MidfielderCenter, 70))
            .collect();
        let u20 = md_team(3, 100, TeamType::U20, u20_players);
        vec![md_club(100, vec![main, second, u20])]
    }

    #[test]
    fn on_a_shared_day_only_the_first_team_borrows_the_idle_academy() {
        let clubs = first_and_second_with_an_idle_u20();
        let both_play = md_commitments(&[1, 2]);

        let first = md_reserves(&clubs[0], 1, &both_play);
        assert!(
            (40..=50).any(|id| reserve_has(&first, id)),
            "the first team fills its bench from the idle U20"
        );

        let second = md_reserves(&clubs[0], 2, &both_play);
        assert!(
            second.is_empty(),
            "the second side plays with its own men when the first team plays too"
        );
    }

    #[test]
    fn a_pinned_u20_keeper_reaches_the_first_team_pool_on_a_shared_day() {
        const PINNED: u32 = 210;
        const MAIN_PIN: u32 = 114;
        let mut main = md_first_team(1, 100, 5000);
        main.players
            .find_mut(MAIN_PIN)
            .unwrap()
            .is_force_match_selection = true;
        let mut u20 = md_team(2, 100, TeamType::U20, md_full_squad(200, 80));
        let mut keeper = md_player(PINNED, PlayerPositionType::Goalkeeper, 130);
        keeper.is_force_match_selection = true;
        *u20.players.find_mut(PINNED).unwrap() = keeper;
        let club = md_club(100, vec![main, u20]);
        // The U20 plays its own fixture on the same day, so its men are
        // ordinarily spoken for.
        let reserves = md_reserves(&club, 1, &md_commitments(&[1, 2]));

        assert!(
            reserve_has(&reserves, PINNED),
            "the pin brings the U20 keeper into the first team pool anyway"
        );
        let mut ids: Vec<u32> = reserves.iter().map(|p| p.id).collect();
        let offered = ids.len();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), offered, "the pool names nobody twice");
        assert!(
            !reserve_has(&reserves, MAIN_PIN),
            "a pinned first-team player is already on the first-team roster"
        );
    }

    #[test]
    fn a_second_side_playing_alone_borrows_the_idle_academy() {
        let clubs = first_and_second_with_an_idle_u20();
        let second = md_reserves(&clubs[0], 2, &md_commitments(&[2]));
        assert!(
            (40..=50).any(|id| reserve_has(&second, id)),
            "with the first team idle, the second side's shortfall reaches the U20"
        );
    }

    #[test]
    fn a_youth_supplement_cannot_take_tomorrows_senior_loan_or_regular() {
        use crate::club::staff::coach::projection::BorrowerPlayingTime;
        use crate::club::team::fitness::fixture_window::FixtureRun;
        use crate::{PlayerClubContract, PlayerSquadStatus};
        use chrono::Duration;
        let day = md_date();
        let position = PlayerPositionType::MidfielderRight;
        let mut main = md_team(
            1,
            100,
            TeamType::Main,
            (1..=35).map(|id| md_player(id, position, 110)).collect(),
        );
        main.fixture_window.domestic = FixtureRun::dated(&[day + Duration::days(1)], &[], 0.6);
        let mut contract =
            PlayerClubContract::new_loan(20_000, day + Duration::days(180), 300, 770, 100)
                .starting_on(day - Duration::days(7));
        contract.loan_min_appearances = Some(10);
        contract.loan_playing_time = Some(BorrowerPlayingTime {
            position,
            position_slot: 0,
            share: 0.77,
            status: PlayerSquadStatus::FirstTeamRegular,
        });
        main.players.find_mut(35).unwrap().contract_loan = Some(contract);
        let side = md_team(3, 100, TeamType::U18, vec![md_player(42, position, 75)]);
        let mut clubs = vec![md_club(100, vec![main, side])];
        let supplements =
            League::collect_supplementary_players(&clubs, 100, 3, true, &md_commitments(&[3]));
        assert!(!reserve_has(&supplements, 1));
        assert!(!reserve_has(&supplements, 35));
        assert!(reserve_has(&supplements, 34));
        clubs[0].teams.main_mut().unwrap().fixture_window.domestic =
            FixtureRun::dated(&[day + Duration::days(7)], &[], 0.6);
        let later =
            League::collect_supplementary_players(&clubs, 100, 3, true, &md_commitments(&[3]));
        assert!(reserve_has(&later, 1));
        assert!(reserve_has(&later, 35));
    }

    #[test]
    fn a_youth_side_gets_no_first_team_supplement_on_a_first_team_matchday() {
        let main_players: Vec<Player> = (1..=18)
            .map(|id| md_player(id, PlayerPositionType::MidfielderCenter, 150))
            .collect();
        let main = md_team(1, 100, TeamType::Main, main_players);
        let u20_players: Vec<Player> = (20..=25)
            .map(|id| md_player(id, PlayerPositionType::MidfielderCenter, 80))
            .collect();
        let u20 = md_team(2, 100, TeamType::U20, u20_players);
        let u18 = md_team(
            3,
            100,
            TeamType::U18,
            vec![md_player(40, PlayerPositionType::MidfielderCenter, 60)],
        );
        let clubs = vec![md_club(100, vec![main, u20, u18])];

        let supplements =
            League::collect_supplementary_players(&clubs, 100, 3, true, &md_commitments(&[1, 3]));
        assert!(
            supplements.is_empty(),
            "the first team plays today, so it alone borrows; the U18 plays with its own"
        );

        let idle_day =
            League::collect_supplementary_players(&clubs, 100, 3, true, &md_commitments(&[3]));
        assert!((1..=18).all(|id| reserve_has(&idle_day, id)));
        assert!(
            (20..=25).all(|id| reserve_has(&idle_day, id)),
            "on its own matchday the U18 is supplemented from every idle squad"
        );
    }

    /// A goalkeeping coach good enough to be listened to, plus the manager
    /// whose seat the plan otherwise falls back to.
    fn md_goalkeeping_coach(id: u32) -> crate::Staff {
        use crate::{StaffClubContract, StaffPosition, StaffStatus, StaffStub};
        let mut staff = StaffStub::build();
        staff.id = id;
        staff.contract = Some(StaffClubContract::new(
            50_000,
            md_date() + chrono::Duration::days(900),
            StaffPosition::GoalkeeperCoach,
            StaffStatus::Active,
        ));
        let gk = &mut staff.staff_attributes.goalkeeping;
        gk.shot_stopping = 18;
        gk.handling = 18;
        gk.distribution = 16;
        let knowledge = &mut staff.staff_attributes.knowledge;
        knowledge.judging_player_ability = 17;
        knowledge.judging_player_potential = 17;
        let mental = &mut staff.staff_attributes.mental;
        mental.man_management = 16;
        mental.adaptability = 15;
        staff
    }

    // ========== What each side's selection is told ==========

    use super::MatchdayLookup;
    use crate::context::{GlobalContext, SimulationContext};
    use crate::league::{
        KnockoutStakes, KnockoutTieReading, LeagueMatch, LeagueTable, LeagueTableRow, TableStakes,
    };
    use crate::r#match::{FieldSquad, Match};
    use rustc_hash::FxHashMap;

    fn md_full_squad(base: u32, ability: u8) -> Vec<Player> {
        use PlayerPositionType::*;
        [
            Goalkeeper,
            Goalkeeper,
            DefenderLeft,
            DefenderCenterLeft,
            DefenderCenterRight,
            DefenderRight,
            DefenderCenter,
            MidfielderLeft,
            MidfielderCenterLeft,
            MidfielderCenterRight,
            MidfielderRight,
            MidfielderCenter,
            ForwardLeft,
            ForwardRight,
            Striker,
            Striker,
            DefenderLeft,
            MidfielderCenter,
        ]
        .iter()
        .enumerate()
        .map(|(i, &position)| md_player(base + i as u32, position, ability))
        .collect()
    }

    fn md_first_team(id: u32, club_id: u32, reputation: u16) -> Team {
        let mut team = md_team(id, club_id, TeamType::Main, md_full_squad(id * 100, 120));
        team.reputation = TeamReputation::new(reputation, reputation, reputation);
        team
    }

    fn md_fixture(home: u32, away: u32, cup_round: Option<(u8, u8)>) -> LeagueMatch {
        LeagueMatch {
            id: format!("md_{home}_{away}"),
            league_id: 1,
            league_slug: "league".to_string(),
            date: md_date().and_hms_opt(15, 0, 0).unwrap(),
            home_team_id: home,
            away_team_id: away,
            result: None,
            cup_round: cup_round.map(|(round, _)| round),
            cup_edition: None,
            cup_total_rounds: cup_round.map(|(_, total)| total),
        }
    }

    fn md_row(team_id: u32, played: u8, points: u8) -> LeagueTableRow {
        LeagueTableRow {
            team_id,
            played,
            win: points / 3,
            draft: points % 3,
            lost: played.saturating_sub(points / 3 + points % 3),
            goal_scored: 0,
            goal_concerned: 0,
            points,
            points_deduction: 0,
        }
    }

    /// A top division of twenty with three relegated and seven continental
    /// places, `rounds_left` of its 38 rounds still to play.
    fn md_league(table: LeagueTable, rounds_left: u8) -> League {
        use crate::league::{
            DayMonthPeriod, LeagueSettings, Schedule, ScheduleItem, ScheduleTour, TableLine,
        };
        let mut league = League::new(
            1,
            "League".to_string(),
            "league".to_string(),
            1,
            7000,
            LeagueSettings {
                season_starting_half: DayMonthPeriod::new(1, 8, 31, 12),
                season_ending_half: DayMonthPeriod::new(1, 1, 31, 5),
                tier: 1,
                promotion_spots: 0,
                relegation_spots: 3,
                league_group: None,
                split_season: false,
            },
            false,
        );
        league.continental_lines = vec![TableLine::below(4, 0.95), TableLine::below(7, 0.8)];
        let teams: Vec<u32> = table.rows.iter().map(|r| r.team_id).collect();
        let mut tours = Vec::new();
        for round in 0..rounds_left {
            let mut tour = ScheduleTour::new(round + 1, teams.len() / 2);
            for pair in teams.chunks(2) {
                tour.items.push(ScheduleItem::new(
                    1,
                    "league".into(),
                    pair[0],
                    pair[1],
                    (md_date() + chrono::Duration::days(i64::from(round) * 7))
                        .and_hms_opt(15, 0, 0)
                        .unwrap(),
                    None,
                ));
            }
            tours.push(tour);
        }
        league.schedule = Schedule { tours };
        league.table = table;
        league
    }

    fn md_build(clubs: &[Club], fixture: &LeagueMatch, league: &League, cup: bool) -> Match {
        let ctx = GlobalContext::new(SimulationContext::new(
            md_date().and_hms_opt(0, 0, 0).unwrap(),
        ));
        League::build_match(
            fixture,
            clubs,
            &MatchdayLookup::build(clubs),
            &ctx,
            &league.table,
            &league.table_stakes(),
            false,
            cup,
            cup,
            league.regulations.bench_size,
            &MatchdayCommitments::default(),
        )
    }

    #[test]
    fn a_player_assigned_the_day_before_is_named_by_that_side_only() {
        // First team and "2" side share a Saturday. The club put one of the
        // first team's men with the "2" side on Friday.
        const RELEASED: u32 = 117;
        let mut main = md_first_team(1, 100, 5000);
        let released = main
            .players
            .players
            .iter_mut()
            .find(|p| p.id == RELEASED)
            .expect("the first team's last man");
        released.on_matchday_assigned(md_date(), 2);
        let second = md_team(2, 100, TeamType::Second, md_full_squad(200, 90));
        let clubs = vec![
            md_club(100, vec![main, second]),
            md_club(300, vec![md_first_team(3, 300, 5000)]),
            md_club(400, vec![md_first_team(4, 400, 5000)]),
        ];
        let commitments = md_commitments(&[1, 2]);

        let pool = |team_id| md_reserves(&clubs[0], team_id, &commitments);
        assert!(
            reserve_has(&pool(2), RELEASED),
            "offered to the side he was put with"
        );
        assert!(!reserve_has(&pool(1), RELEASED));

        let league = md_league(LeagueTable::default(), 10);
        let build = |home: u32, away: u32| {
            let ctx = GlobalContext::new(SimulationContext::new(
                md_date().and_hms_opt(0, 0, 0).unwrap(),
            ));
            League::build_match(
                &md_fixture(home, away, None),
                &clubs,
                &MatchdayLookup::build(&clubs),
                &ctx,
                &league.table,
                &league.table_stakes(),
                false,
                false,
                false,
                league.regulations.bench_size,
                &commitments,
            )
        };
        let named = |built: &Match| {
            built
                .home_squad
                .main_squad
                .iter()
                .chain(built.home_squad.substitutes.iter())
                .any(|p| p.id == RELEASED)
        };
        assert!(!named(&build(1, 3)), "his own side does not name him");
        assert!(named(&build(2, 4)), "the side he was released to does");
    }

    #[test]
    fn selection_trace_includes_a_filtered_visitor_and_the_setting_at_kickoff() {
        use crate::transfers::pipeline::TransferTrace;
        let mut youth = md_team(2, 100, TeamType::U20, md_full_squad(200, 90));
        let p = youth.players.find_mut(210).unwrap();
        p.is_force_match_selection = true;
        p.record_registration(999, 1, md_date());
        let mut clubs = vec![
            md_club(100, vec![md_first_team(1, 100, 5000), youth]),
            md_club(300, vec![md_first_team(3, 300, 5000)]),
        ];
        let league = md_league(LeagueTable::default(), 10);
        let build = |clubs: &[Club]| {
            TransferTrace::capture(210, || {
                md_build(clubs, &md_fixture(1, 3, None), &league, false)
            })
            .1
        };
        let blocked = build(&clubs);
        let [line] = blocked.as_slice() else {
            panic!("{blocked:?}");
        };
        for fact in [
            "selection fixture=",
            "regular=2",
            "assigned=Some(1)",
            "force=true",
            "offered=false",
            "pool=false",
            "outcome=absent",
            "reason=Unregistered",
        ] {
            assert!(line.contains(fact), "{line}");
        }
        let p = clubs[0]
            .teams
            .find_mut(2)
            .unwrap()
            .players
            .find_mut(210)
            .unwrap();
        p.record_registration(100, 1, md_date());
        let start = build(&clubs);
        assert!(
            start[0].contains("outcome=start reason=forced_start"),
            "{start:?}"
        );
        clubs[0]
            .teams
            .find_mut(2)
            .unwrap()
            .players
            .find_mut(210)
            .unwrap()
            .is_force_match_selection = false;
        let off = build(&clubs);
        assert!(off[0].contains("force=false") && off[0].contains("reason=setting_off"));
    }

    #[test]
    fn selection_trace_reports_a_competing_keeper_once_after_both_passes() {
        use crate::transfers::pipeline::TransferTrace;
        let mut main = md_first_team(1, 100, 5000);
        main.players
            .players
            .retain(|p| !p.positions.is_goalkeeper());
        let mut starter = md_player(100, PlayerPositionType::Goalkeeper, 175);
        starter.is_force_match_selection = true;
        main.players.add(starter);
        let mut visitor = md_player(210, PlayerPositionType::Goalkeeper, 70);
        visitor.is_force_match_selection = true;
        let youth = md_team(2, 100, TeamType::U20, vec![visitor]);
        let clubs = vec![
            md_club(100, vec![main, youth]),
            md_club(300, vec![md_first_team(3, 300, 5000)]),
        ];
        let league = md_league(LeagueTable::default(), 10);
        let (game, lines) = TransferTrace::capture(210, || {
            md_build(&clubs, &md_fixture(1, 3, None), &league, false)
        });
        assert!(
            game.home_squad.substitutes.iter().any(|p| p.id == 210),
            "{lines:?}"
        );
        let [line] = lines.as_slice() else {
            panic!("{lines:?}");
        };
        assert!(
            line.contains("pins=2 places=1 passes=2 outcome=bench reason=excess_pins"),
            "{line}"
        );
    }

    #[test]
    fn a_late_pin_wins_both_orders_and_preserves_the_independent_release() {
        const RELEASED: u32 = 117;
        let mut main = md_first_team(1, 100, 5000);
        let player = main.players.find_mut(RELEASED).unwrap();
        player.on_matchday_assigned(md_date(), 2);
        player.is_force_match_selection = true;
        let second = md_team(2, 100, TeamType::Second, md_full_squad(200, 90));
        let mut clubs = vec![
            md_club(100, vec![main, second]),
            md_club(300, vec![md_first_team(3, 300, 5000)]),
            md_club(400, vec![md_first_team(4, 400, 5000)]),
        ];
        let mut day = md_commitments(&[1, 2]);
        let league = md_league(LeagueTable::default(), 10);
        let ctx = GlobalContext::new(SimulationContext::new(
            md_date().and_hms_opt(0, 0, 0).unwrap(),
        ));
        for reconcile in [false, true] {
            if reconcile {
                day.reconcile(&mut clubs[0], false);
            }
            for order in [[1, 2], [2, 1]] {
                for (knockout, cup) in [(false, false), (true, true), (true, false)] {
                    for home in order {
                        let senior = home == 1;
                        let fixture =
                            md_fixture(home, home + 2, (senior && knockout).then_some((1, 3)));
                        let sheet = League::build_match(
                            &fixture,
                            &clubs,
                            &MatchdayLookup::build(&clubs),
                            &ctx,
                            &league.table,
                            &league.table_stakes(),
                            !senior,
                            senior && knockout,
                            senior && cup,
                            league.regulations.bench_size,
                            &day,
                        )
                        .home_squad;
                        assert_eq!(sheet.main_squad.iter().any(|p| p.id == RELEASED), senior);
                        assert!(sheet.substitutes.iter().all(|p| p.id != RELEASED));
                    }
                }
            }
        }
        clubs[0]
            .teams
            .main_mut()
            .unwrap()
            .players
            .find_mut(RELEASED)
            .unwrap()
            .is_force_match_selection = false;
        day.reconcile(&mut clubs[0], false);
        assert!(reserve_has(&md_reserves(&clubs[0], 2, &day), RELEASED));
    }

    #[test]
    fn a_moved_first_team_fixture_releases_the_youth_pin_until_the_new_day() {
        use crate::club::team::fitness::fixture_window::FixtureRun;
        use chrono::Duration;
        let date = md_date();
        let mut main = md_first_team(1, 100, 5000);
        main.fixture_window.domestic = FixtureRun::dated(&[date], &[], 0.6);
        let mut youth = md_team(2, 100, TeamType::U20, md_full_squad(200, 90));
        youth
            .players
            .find_mut(210)
            .unwrap()
            .is_force_match_selection = true;
        let mut club = md_club(100, vec![main, youth]);
        club.assign_matchday_sides(date - Duration::days(1));
        let assigned = |club: &Club, day| {
            club.teams
                .by_id(2)
                .players
                .find(210)
                .unwrap()
                .assigned_side_on(day)
        };
        assert_eq!(assigned(&club, date), Some(1));
        // A second player was independently called up to the same game.
        // His ordinary call-up also expires when the fixture moves.
        let other = club
            .teams
            .find_mut(2)
            .unwrap()
            .players
            .find_mut(211)
            .unwrap();
        other.on_matchday_assigned(date, 1);
        other.is_force_match_selection = true;
        md_commitments(&[2]).reconcile(&mut club, false);
        assert_eq!(assigned(&club, date), None);
        assert_eq!(
            club.teams
                .by_id(2)
                .players
                .find(211)
                .unwrap()
                .assigned_side_on(date),
            None
        );
        let mut moved = md_commitments(&[1, 2]);
        moved.date = date + Duration::days(1);
        moved.reconcile(&mut club, false);
        assert_eq!(assigned(&club, moved.date), Some(1));
        club.teams
            .find_mut(2)
            .unwrap()
            .players
            .find_mut(210)
            .unwrap()
            .is_force_match_selection = false;
        moved.reconcile(&mut club, false);
        assert_eq!(assigned(&club, moved.date), None);
    }

    #[test]
    fn a_continental_claim_respects_earlier_sheets_and_tomorrows_assignment() {
        use crate::continent::competitions::ChampionsLeague;
        use chrono::Duration;
        let date = md_date();
        let tomorrow = date + Duration::days(1);
        let mut youth = md_team(2, 100, TeamType::U20, md_full_squad(200, 90));
        let player = youth.players.find_mut(210).unwrap();
        player.is_force_match_selection = true;
        let mut club = md_club(100, vec![md_first_team(1, 100, 5000), youth]);
        let mut day = md_commitments(&[2]);
        day.reconcile(&mut club, true);
        assert!(day.spoken_for(&club, 2).contains(&210));
        let player = club
            .teams
            .find_mut(2)
            .unwrap()
            .players
            .find_mut(210)
            .unwrap();
        assert_eq!(player.assigned_side_on(date), Some(1));
        player.on_matchday_assigned(tomorrow, 2);
        let clubs = [club, md_club(300, vec![md_first_team(3, 300, 5000)])];
        let mut competition = ChampionsLeague::new();
        let mut tie = md_continental_tie(100, 300, CompetitionStage::GroupStage);
        tie.date = date;
        competition.matches.push(tie);
        let by_id = clubs.iter().map(|c| (c.id, c)).collect();
        let mut later = md_commitments(&[2]);
        let first = competition.prepare_matchday(&by_id, date, &later);
        assert!(
            first.matches[0]
                .home_squad
                .main_squad
                .iter()
                .any(|p| p.id == 210)
        );
        let mut result = first.matches.into_iter().next().unwrap().play();
        let raw = result.details.as_mut().unwrap();
        raw.left_team_players.team_id = 2;
        raw.left_team_players.main = vec![110];
        raw.left_team_players.substitutes = vec![210];
        raw.left_team_players.substitutes_used.clear();
        raw.right_team_players = Default::default();
        later.record_sheets([&result].into_iter());
        let after = competition.prepare_matchday(&by_id, date, &later);
        let sheet = &after.matches[0].home_squad;
        assert!(
            sheet
                .main_squad
                .iter()
                .chain(&sheet.substitutes)
                .all(|p| ![110, 210].contains(&p.id))
        );
        assert_eq!(
            clubs[0]
                .teams
                .by_id(2)
                .players
                .find(210)
                .unwrap()
                .assigned_side_on(tomorrow),
            Some(2)
        );
    }

    #[test]
    fn concurrent_first_team_and_u20_sheets_follow_the_first_team_pin() {
        use crate::club::team::fitness::fixture_window::FixtureRun;
        use chrono::Duration;
        const WINGER: u32 = 210;
        let date = md_date();
        for short in [false, true] {
            for forced in [false, true] {
                let mut main = md_first_team(1, 100, 5000);
                main.fixture_window.domestic = FixtureRun::dated(&[date], &[], 0.6);
                if short {
                    main.players
                        .players
                        .retain(|p| (100..110).contains(&p.id) || p.id == 114);
                }
                let mut u20 = md_team(2, 100, TeamType::U20, md_full_squad(200, 80));
                u20.fixture_window.development = FixtureRun::dated(&[date], &[], 0.1);
                let mut winger = md_player(WINGER, PlayerPositionType::MidfielderRight, 175);
                winger.is_force_match_selection = forced;
                *u20.players.find_mut(WINGER).unwrap() = winger;
                let mut club = md_club(100, vec![main, u20]);
                club.assign_matchday_sides(date - Duration::days(1));
                let player = club.teams.teams[1].players.find(WINGER).unwrap();
                if forced {
                    assert_eq!(
                        player.assigned_side_on(date),
                        Some(1),
                        "forced={forced} short={short}: the pin is settled with the first team"
                    );
                }
                assert_eq!(player.assigned_side_on(date + Duration::days(1)), None);
                assert!(
                    player
                        .decision_history
                        .items
                        .iter()
                        .all(|d| !d.decision.starts_with("dec_squad_"))
                );
                let clubs = vec![
                    club,
                    md_club(300, vec![md_first_team(3, 300, 5000)]),
                    md_club(400, vec![md_first_team(4, 400, 5000)]),
                ];
                let commitments = md_commitments(&[1, 2]);
                let league = md_league(LeagueTable::default(), 0);
                let ctx =
                    GlobalContext::new(SimulationContext::new(date.and_hms_opt(0, 0, 0).unwrap()));
                let mut named_sides = Vec::new();
                for (home, away) in [(1, 3), (2, 4)] {
                    let built = League::build_match(
                        &md_fixture(home, away, None),
                        &clubs,
                        &MatchdayLookup::build(&clubs),
                        &ctx,
                        &league.table,
                        &league.table_stakes(),
                        home == 2,
                        false,
                        false,
                        league.regulations.bench_size,
                        &commitments,
                    );
                    let sheet = &built.home_squad;
                    let starts = sheet.main_squad.iter().any(|p| p.id == WINGER);
                    let named = starts || sheet.substitutes.iter().any(|p| p.id == WINGER);
                    if named {
                        named_sides.push(home);
                    }
                    if forced {
                        assert_eq!(
                            named,
                            home == 1,
                            "forced={forced} short={short}: the pin belongs to the first team"
                        );
                    }
                    if forced && home == 1 {
                        assert!(starts, "the pinned winger starts for the first team");
                        let raw = built
                            .play()
                            .details
                            .expect("the engine returns both team sheets");
                        assert_eq!(raw.left_team_players.team_id, home);
                        assert_eq!(
                            raw.left_team_players
                                .main
                                .iter()
                                .filter(|&&id| id == WINGER)
                                .count(),
                            1
                        );
                    }
                }
                assert!(
                    named_sides.len() <= 1,
                    "forced={forced} short={short}: one team sheet only, got {named_sides:?}"
                );
            }
        }
    }

    #[test]
    fn an_idle_first_team_leaves_the_pin_with_his_own_side() {
        use crate::club::team::fitness::fixture_window::FixtureRun;
        use chrono::Duration;
        const PINNED: u32 = 210;
        let date = md_date();
        let main = md_first_team(1, 100, 5000);
        let mut u20 = md_team(2, 100, TeamType::U20, md_full_squad(200, 80));
        u20.fixture_window.domestic = FixtureRun::dated(&[date], &[], 0.4);
        let mut pinned = md_player(PINNED, PlayerPositionType::MidfielderRight, 175);
        pinned.is_force_match_selection = true;
        *u20.players.find_mut(PINNED).unwrap() = pinned;
        let mut club = md_club(100, vec![main, u20]);
        club.assign_matchday_sides(date - Duration::days(1));
        let player = club.teams.teams[1].players.find(PINNED).unwrap();
        assert_eq!(
            player.assigned_side_on(date),
            None,
            "with no first-team fixture the pin moves nobody"
        );

        let clubs = vec![club, md_club(400, vec![md_first_team(4, 400, 5000)])];
        let commitments = md_commitments(&[2]);
        let league = md_league(LeagueTable::default(), 0);
        let ctx = GlobalContext::new(SimulationContext::new(date.and_hms_opt(0, 0, 0).unwrap()));
        let built = League::build_match(
            &md_fixture(2, 4, None),
            &clubs,
            &MatchdayLookup::build(&clubs),
            &ctx,
            &league.table,
            &league.table_stakes(),
            false,
            false,
            false,
            league.regulations.bench_size,
            &commitments,
        );
        assert!(
            built.home_squad.main_squad.iter().any(|p| p.id == PINNED),
            "the U20 side picks the pinned man by its ordinary rules"
        );
    }

    #[test]
    fn a_hard_blocked_pin_is_named_by_neither_club_side() {
        use crate::club::player::events::discipline::CompetitionFamily;
        use crate::club::team::fitness::fixture_window::FixtureRun;
        use crate::league::Season;
        use crate::{
            PlayerClubContract, PlayerStatCompetitionKind, PlayerStatLedgerEntry, PlayerStatistics,
        };
        use chrono::Duration;

        #[derive(Clone, Copy, Debug)]
        enum Block {
            Injured,
            Suspended,
            CupTied,
            LoanBarred,
        }

        const PINNED: u32 = 210;
        let date = md_date();
        let season = Season::from_date(date).start_year;
        for block in [
            Block::Injured,
            Block::Suspended,
            Block::CupTied,
            Block::LoanBarred,
        ] {
            let mut main = md_first_team(1, 100, 5000);
            main.fixture_window.domestic = FixtureRun::dated(&[date], &[], 0.6);
            let mut u20 = md_team(2, 100, TeamType::U20, md_full_squad(200, 80));
            u20.fixture_window.domestic = FixtureRun::dated(&[date], &[], 0.4);
            let mut pinned = md_player(PINNED, PlayerPositionType::MidfielderRight, 175);
            pinned.is_force_match_selection = true;
            match block {
                Block::Injured => pinned.player_attributes.is_injured = true,
                Block::Suspended => {
                    pinned.on_match_disciplinary_result(0, 1, 5, CompetitionFamily::Domestic);
                }
                Block::CupTied => {
                    pinned
                        .statistics_history
                        .season_ledger
                        .push(PlayerStatLedgerEntry {
                            seq_id: 0,
                            season_start_year: season,
                            team_slug: "old-club".into(),
                            team_name: "Old Club".into(),
                            team_reputation: 5_000,
                            league_slug: "the-cup".into(),
                            league_name: "The Cup".into(),
                            competition_kind: PlayerStatCompetitionKind::DomesticCup,
                            competition_slug: "the-cup".into(),
                            is_loan: false,
                            transfer_fee: None,
                            coverage_days: None,
                            spell_end: None,
                            statistics: PlayerStatistics {
                                played: 1,
                                ..Default::default()
                            },
                        })
                }
                Block::LoanBarred => {
                    pinned.contract_loan = Some(PlayerClubContract::new_loan(
                        1000,
                        date + Duration::days(200),
                        300,
                        770,
                        1,
                    ));
                }
            }
            *u20.players.find_mut(PINNED).unwrap() = pinned;
            let mut club = md_club(100, vec![main, u20]);
            club.assign_matchday_sides(date - Duration::days(1));

            let mut first_fixture = md_fixture(1, 3, None);
            let cup = matches!(block, Block::CupTied);
            if cup {
                first_fixture.league_slug = "the-cup".into();
                first_fixture.cup_edition = Some(season);
                first_fixture.cup_round = Some(1);
                first_fixture.cup_total_rounds = Some(1);
            }
            let clubs = vec![
                club,
                md_club(300, vec![md_first_team(3, 300, 5000)]),
                md_club(400, vec![md_first_team(4, 400, 5000)]),
            ];
            let commitments = md_commitments(&[1, 2]);
            let league = md_league(LeagueTable::default(), 0);
            let ctx =
                GlobalContext::new(SimulationContext::new(date.and_hms_opt(0, 0, 0).unwrap()));
            let lookup = MatchdayLookup::build(&clubs);
            let build = |fixture, is_cup: bool| {
                League::build_match(
                    fixture,
                    &clubs,
                    &lookup,
                    &ctx,
                    &league.table,
                    &league.table_stakes(),
                    false,
                    is_cup,
                    is_cup,
                    league.regulations.bench_size,
                    &commitments,
                )
            };
            let first = build(&first_fixture, cup);
            let youth = build(&md_fixture(2, 4, None), false);
            for (label, sheet) in [
                ("first team", &first.home_squad),
                ("U20", &youth.home_squad),
            ] {
                assert!(
                    !sheet.main_squad.iter().any(|p| p.id == PINNED)
                        && !sheet.substitutes.iter().any(|p| p.id == PINNED),
                    "{block:?}: the {label} named the pinned player"
                );
            }
        }
    }

    #[test]
    fn a_built_match_carries_what_each_selection_was_told() {
        let giant = md_first_team(1, 100, 9000);
        let minnow = md_first_team(2, 200, 2000);
        let (giant_rep, minnow_rep) = (
            giant.reputation.market_value_score(),
            minnow.reputation.market_value_score(),
        );
        let clubs = vec![md_club(100, vec![giant]), md_club(200, vec![minnow])];
        let built = md_build(
            &clubs,
            &md_fixture(1, 2, Some((1, 5))),
            &md_league(LeagueTable::default(), 0),
            true,
        );
        let worth = |own: u16, other: u16| {
            KnockoutStakes::of(KnockoutTieReading {
                round: 1,
                total_rounds: 5,
                opponent_ratio: f32::from(other) / f32::from(own),
                aggregate_lead: None,
            })
        };

        let home = FieldSquad::from_team(&built.home_squad);
        let away = FieldSquad::from_team(&built.away_squad);
        assert_eq!(home.selection.importance, worth(giant_rep, minnow_rep));
        assert_eq!(away.selection.importance, worth(minnow_rep, giant_rep));
        assert!(
            away.selection.importance > home.selection.importance + 0.4,
            "the minnow has far more riding on the tie than the giant"
        );
        assert_eq!(home.selection.room, 1.0 - home.selection.importance);
        assert_eq!(
            home.selection.days_to_next, None,
            "no other fixture in sight"
        );
    }

    /// A twenty-team table after 34 of 38 rounds: the leaders far clear, a
    /// mid-table side that can neither reach the top seven nor be caught by
    /// the bottom three, and a side one point above the drop.
    fn md_late_season_table(mid_table: u32, in_danger: u32) -> LeagueTable {
        let mut rows: Vec<LeagueTableRow> = (0..20u32)
            .map(|place| {
                let points = match place {
                    0..=6 => 80 - place as u8 * 2,
                    7..=13 => 50 - (place as u8 - 7),
                    14..=16 => 33 - (place as u8 - 14),
                    _ => 30 - (place as u8 - 17),
                };
                md_row(1000 + place, 34, points)
            })
            .collect();
        rows[9].team_id = mid_table;
        rows[16].team_id = in_danger;
        LeagueTable {
            rows,
            ..LeagueTable::default()
        }
    }

    #[test]
    fn visitors_fighting_relegation_are_told_their_own_stakes() {
        let settled = md_first_team(1, 100, 5000);
        let threatened = md_first_team(2, 200, 5000);
        let clubs = vec![md_club(100, vec![settled]), md_club(200, vec![threatened])];
        let league = md_league(md_late_season_table(1, 2), 4);
        let built = md_build(&clubs, &md_fixture(1, 2, None), &league, false);

        let home = built.home_squad.selection.importance;
        let away = built.away_squad.selection.importance;
        assert!(
            away >= 0.85,
            "one point above the drop with four to play is near a must-win: {away}"
        );
        assert_eq!(
            home,
            TableStakes::PROFESSIONAL_FLOOR,
            "the home side has nothing left to play for"
        );
    }

    #[test]
    fn cup_tied_keepers_leave_room_for_legal_academy_cover() {
        use crate::{PlayerClubContract, PlayerStatistics, PlayerStatusType};
        use PlayerPositionType::Goalkeeper;

        let away = md_first_team(2, 200, 5000);
        let old_side = away.history_info();
        let edition = Season::from_date(md_date()).start_year;
        let mut cup = md_fixture(1, 2, Some((4, 6)));
        cup.cup_edition = Some(edition);
        let tie_keeper = |player: &mut Player| {
            player.statistics_history.record_domestic_cup(
                edition,
                &old_side,
                cup.league_slug.clone(),
                PlayerStatistics {
                    played: 1,
                    ..Default::default()
                },
            );
            assert!(player.cup_tied_for(
                &cup.league_slug,
                Some(edition),
                Some(100),
                "team-1",
                md_date()
            ));
        };
        let mut home = md_first_team(1, 100, 5000);
        for keeper in home
            .players
            .players
            .iter_mut()
            .filter(|p| p.positions.is_goalkeeper())
        {
            tie_keeper(keeper);
        }
        let mut injured = md_player(180, Goalkeeper, 150);
        injured.player_attributes.is_injured = true;
        home.players.add(injured);
        let mut reserve = md_player(300, Goalkeeper, 130);
        tie_keeper(&mut reserve);
        let mut barred = md_player(400, Goalkeeper, 95);
        barred.contract_loan = Some(PlayerClubContract::new_loan(
            1000,
            md_date() + chrono::Duration::days(200),
            200,
            2,
            100,
        ));
        let mut leaving = md_player(401, Goalkeeper, 90);
        leaving.statuses.add(md_date(), PlayerStatusType::Bid);
        let mut clubs = vec![
            md_club(
                100,
                vec![
                    home,
                    md_team(3, 100, TeamType::B, vec![reserve]),
                    md_team(4, 100, TeamType::U20, vec![barred, leaving]),
                    md_team(5, 100, TeamType::U19, vec![md_player(500, Goalkeeper, 65)]),
                    md_team(6, 100, TeamType::U18, vec![md_player(600, Goalkeeper, 60)]),
                ],
            ),
            md_club(200, vec![away]),
        ];
        let league = md_league(LeagueTable::default(), 0);
        let check = |fixture: &LeagueMatch, is_cup: bool, keepers: &[u32]| {
            let built = md_build(&clubs, fixture, &league, is_cup);
            let squad = &built.home_squad;
            let starter = squad
                .main_squad
                .iter()
                .find(|p| p.tactical_position.current_position == Goalkeeper)
                .unwrap()
                .id;
            assert!(
                keepers.contains(&starter),
                "player {starter} started in goal, eligible keepers {keepers:?}"
            );
            assert!(
                squad.substitutes.iter().any(|p| keepers.contains(&p.id)),
                "the other eligible keeper travels"
            );
            let named = FieldSquad::from_team(squad);
            assert!(
                !named
                    .dressing_room()
                    .any(|id| [180, 400, 401].contains(&id))
            );
            if is_cup && fixture.cup_edition == Some(edition) {
                assert!(
                    !named
                        .dressing_room()
                        .any(|id| [100, 101, 300].contains(&id))
                );
            } else {
                assert!(!named.dressing_room().any(|id| [500, 600].contains(&id)));
            }
        };
        check(&cup, true, &[500, 600]);
        cup.cup_edition = Some(edition + 1);
        check(&cup, true, &[100, 101, 300]);
        check(&md_fixture(1, 2, None), false, &[100, 101, 300]);

        cup.cup_edition = Some(edition);
        for side in &mut clubs[0].teams.teams {
            for keeper in &mut side.players.players {
                if matches!(keeper.id, 500 | 600) {
                    keeper.player_attributes.is_injured = true;
                }
            }
        }
        let built = md_build(&clubs, &cup, &league, true);
        let emergency = built
            .home_squad
            .main_squad
            .iter()
            .find(|p| p.tactical_position.current_position == Goalkeeper)
            .unwrap();
        assert_eq!(
            emergency.id, 401,
            "the only legal keeper can cover an agreed move emergency"
        );
    }

    #[test]
    fn a_loanee_is_not_named_against_his_parent_club() {
        use crate::PlayerClubContract;

        let mut borrower = md_first_team(1, 100, 5000);
        let mut loanee = md_player(190, PlayerPositionType::Striker, 180);
        loanee.contract_loan = Some(PlayerClubContract::new_loan(
            50_000,
            md_date() + chrono::Duration::days(200),
            200,
            2,
            100,
        ));
        borrower.players.add(loanee);
        let owner = md_first_team(2, 200, 5000);
        let clubs = vec![md_club(100, vec![borrower]), md_club(200, vec![owner])];
        let built = md_build(
            &clubs,
            &md_fixture(1, 2, None),
            &md_league(md_late_season_table(1, 2), 4),
            false,
        );

        let sheet = FieldSquad::from_team(&built.home_squad);
        assert!(
            !sheet.dressing_room().any(|id| id == 190),
            "the best player in the squad is on loan from today's opponent and was named"
        );
    }

    #[test]
    fn a_deputy_starts_the_cup_and_returns_to_the_league_bench_after_a_ban() {
        use crate::club::player::events::discipline::CompetitionFamily;
        use PlayerPositionType::Goalkeeper;
        let mut main = md_first_team(1, 100, 7500);
        main.players
            .players
            .retain(|p| !p.positions.is_goalkeeper());
        for (id, level) in [(180, 150), (181, 142)] {
            let mut keeper = md_player(id, Goalkeeper, level);
            keeper.birth_date = md_date() - chrono::Duration::days(28 * 365);
            main.players.add(keeper);
        }
        main.staffs = StaffCollection::new(vec![md_goalkeeping_coach(900)]);
        let youth = md_team(3, 100, TeamType::U19, vec![md_player(310, Goalkeeper, 80)]);
        let mut clubs = vec![
            md_club(100, vec![main, youth]),
            md_club(200, vec![md_first_team(2, 200, 7500)]),
        ];
        clubs[0].review_goalkeeping_department(md_date());
        let league = md_league(md_late_season_table(1, 2), 4);
        let gloves = |clubs: &[Club], cup: bool| {
            let built = md_build(
                clubs,
                &md_fixture(1, 2, cup.then_some((1, 5))),
                &league,
                cup,
            );
            let sheet = &built.home_squad;
            let ids = |id| [180, 181, 310].contains(&id);
            assert!(sheet.substitutes.len() <= usize::from(league.regulations.bench_size));
            (
                sheet.main_squad.iter().find(|p| ids(p.id)).unwrap().id,
                sheet.substitutes.iter().find(|p| ids(p.id)).unwrap().id,
            )
        };
        assert_eq!(gloves(&clubs, true), (181, 180));
        assert_eq!(gloves(&clubs, false), (180, 181));
        clubs[0].teams.teams[0]
            .players
            .find_mut(181)
            .unwrap()
            .is_force_match_selection = true;
        assert_eq!(gloves(&clubs, false), (181, 180));
        let deputy = clubs[0].teams.teams[0].players.find_mut(181).unwrap();
        deputy.is_force_match_selection = false;
        deputy
            .player_attributes
            .discipline
            .domestic
            .suspension_matches = 1;
        deputy.on_next_fixture_family(CompetitionFamily::Domestic);
        assert_eq!(gloves(&clubs, false), (180, 310));
        assert!(clubs[0].teams.teams[1].players.find(310).is_some());
        clubs[0].teams.teams[0]
            .players
            .find_mut(181)
            .unwrap()
            .serve_suspension_match(CompetitionFamily::Domestic);
        assert_eq!(gloves(&clubs, false), (180, 181));
    }

    #[test]
    fn a_continental_tie_hears_the_declared_keeper_order() {
        use crate::continent::competitions::ChampionsLeague;

        // The department sees the better goalkeeper; hidden ability says
        // the other man.
        let mut home = md_first_team(1, 100, 8000);
        let mut declared = md_player(180, PlayerPositionType::Goalkeeper, 150);
        declared.player_attributes.current_ability = 128;
        declared.birth_date = md_date() - chrono::Duration::days(365 * 28);
        let mut hidden_better = md_player(181, PlayerPositionType::Goalkeeper, 130);
        hidden_better.player_attributes.current_ability = 134;
        hidden_better.birth_date = md_date() - chrono::Duration::days(365 * 28);
        let outfield: Vec<Player> = home
            .players
            .players
            .drain(..)
            .filter(|p| !p.positions.is_goalkeeper())
            .collect();
        home.players = PlayerCollection::new(
            outfield
                .into_iter()
                .chain([declared, hidden_better])
                .collect(),
        );
        home.staffs = StaffCollection::new(vec![md_goalkeeping_coach(900)]);
        let mut home_club = md_club(100, vec![home]);
        home_club.review_goalkeeping_department(md_date());
        assert_eq!(
            home_club.keeper_plan().and_then(|p| p.number_one()),
            Some(180)
        );

        let clubs = vec![home_club, md_club(200, vec![md_first_team(2, 200, 8000)])];
        let keeper = |built: &Match| {
            built
                .home_squad
                .main_squad
                .iter()
                .find(|p| p.tactical_position.current_position == PlayerPositionType::Goalkeeper)
                .map(|p| p.id)
        };

        let league = md_build(
            &clubs,
            &md_fixture(1, 2, None),
            &md_league(md_late_season_table(1, 2), 4),
            false,
        );
        assert_eq!(
            keeper(&league),
            Some(180),
            "the league fixture plays the declared one"
        );

        let mut competition = ChampionsLeague::new();
        competition.matches.push(ContinentalMatch {
            home_team: 100,
            away_team: 200,
            date: md_date(),
            stage: CompetitionStage::GroupStage,
            match_id: String::new(),
            result: None,
        });
        let by_id: FxHashMap<u32, &Club> = clubs.iter().map(|c| (c.id, c)).collect();
        let matchday =
            competition.prepare_matchday(&by_id, md_date(), &MatchdayCommitments::default());
        assert_eq!(
            keeper(&matchday.matches[0]),
            Some(180),
            "the continental tie was not given the declared order"
        );
    }

    // ========== What a continental tie is worth, and where a club sees it ==========

    use crate::continent::competitions::{
        CompetitionStage, CompetitionTier, ContinentalCompetitions, ContinentalFixture,
        ContinentalMatch, GroupTable, KnockoutTie,
    };

    fn md_continental_tie(home: u32, away: u32, stage: CompetitionStage) -> ContinentalMatch {
        ContinentalMatch {
            home_team: home,
            away_team: away,
            date: md_date() + chrono::Duration::days(3),
            stage,
            match_id: String::new(),
            result: None,
        }
    }

    /// Clubs 100, 200, 300 and 400 after five of six group matches.
    fn md_group(points: [u8; 4]) -> GroupTable {
        let mut group = GroupTable::new(&[100, 200, 300, 400]);
        for (row, points) in group.rows.iter_mut().zip(points) {
            row.played = 5;
            row.points = points;
        }
        group
    }

    fn md_continental_stakes(
        tie: &ContinentalMatch,
        groups: &[GroupTable],
        knockout: &[KnockoutTie],
    ) -> (f32, f32) {
        let home = md_first_team(1, tie.home_team, 8000);
        let away = md_first_team(2, tie.away_team, 8000);
        ContinentalFixture {
            tier: CompetitionTier::ChampionsLeague,
            tie,
            groups,
            knockout,
        }
        .stakes(&home, &away)
    }

    #[test]
    fn a_group_already_won_is_worth_little_to_the_winner_and_a_lot_to_a_chaser() {
        // First is settled; third is a point behind second with one to play.
        let groups = [md_group([15, 7, 6, 1])];
        let tie = md_continental_tie(100, 300, CompetitionStage::GroupStage);
        let (winner, chaser) = md_continental_stakes(&tie, &groups, &[]);
        assert_eq!(winner, TableStakes::PROFESSIONAL_FLOOR);
        assert!(
            chaser >= 0.8,
            "a point off qualifying with one to play: {chaser}"
        );
    }

    #[test]
    fn a_second_leg_reads_the_aggregate_for_both_sides() {
        let tie = md_continental_tie(200, 100, CompetitionStage::RoundOf16);
        let mut level = KnockoutTie::new(100, 200);
        level.record_leg1(1, 1);
        assert_eq!(md_continental_stakes(&tie, &[], &[level]), (1.0, 1.0));

        let mut settled = KnockoutTie::new(100, 200);
        settled.record_leg1(4, 0);
        let (trailing, leading) = md_continental_stakes(&tie, &[], &[settled]);
        assert!(leading < 0.5, "four goals ahead on aggregate: {leading}");
        assert_eq!(trailing, leading);

        let first_leg = md_continental_tie(100, 200, CompetitionStage::RoundOf16);
        let (home, away) = md_continental_stakes(&first_leg, &[], &[KnockoutTie::new(100, 200)]);
        assert!(
            home > 0.6 && home < 0.9 && home == away,
            "an even first leg: {home}"
        );
    }

    #[test]
    fn a_club_in_a_continental_group_has_the_tie_in_its_window() {
        let clubs = [
            md_club(100, vec![md_first_team(1, 100, 8000)]),
            md_club(200, vec![md_first_team(2, 200, 8000)]),
        ];
        let by_id: FxHashMap<u32, &Club> = clubs.iter().map(|c| (c.id, c)).collect();
        let mut competitions = ContinentalCompetitions::new();
        competitions.champions_league.groups = vec![md_group([7, 7, 7, 3])];
        let mut played = md_continental_tie(200, 100, CompetitionStage::GroupStage);
        played.date = md_date() - chrono::Duration::days(14);
        played.result = Some((1, 1));
        competitions.champions_league.matches = vec![
            played,
            md_continental_tie(100, 200, CompetitionStage::GroupStage),
        ];

        let runs = competitions.fixture_runs(md_date(), &by_id);
        let run = &runs[&100].0;
        assert_eq!(run.recent, vec![md_date() - chrono::Duration::days(14)]);
        assert_eq!(run.upcoming.len(), 1);
        assert_eq!(run.upcoming[0].date, md_date() + chrono::Duration::days(3));
        assert!(
            run.upcoming[0].importance > 0.8,
            "three sides level for two places with one to play"
        );

        let mut team = md_first_team(1, 100, 8000);
        team.fixture_window.continental = run.clone();
        let week = team.fixture_window.week(md_date());
        assert_eq!(week.to_next, Some(3));
        assert_eq!(week.next_importance, run.upcoming[0].importance);
    }
}
