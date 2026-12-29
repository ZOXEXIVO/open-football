use super::{ContinentResult, ContinentalCompetitionResults};
use crate::club::team::reputation::{Achievement, AchievementType};
use crate::competitions::rules::FootballRules;
use crate::competitions::{ParticipantId, RoundId};
use crate::continent::Continent;
use crate::continent::{
    CompetitionStage, CompetitionTier, ContinentalCompetitions, ContinentalMatchResult,
    ContinentalMatchday, ContinentalQualification, EuropeanLeague, EuropeanLeagueProfile,
};
use crate::continent::{ContinentalAllocation, ContinentalEntry, ContinentalRankings, FieldAccess};
use crate::league::LeagueResult;
use crate::league::simulation::matchday::MatchdayCommitments;
use crate::r#match::{Match, MatchResult};
use crate::utils::SimulationProfiler;
use crate::world::SimulatorData;
use crate::{Club, Country, MatchRuntime, SimulationResult};
use chrono::{Datelike, Duration, NaiveDate};
use log::debug;
use rustc_hash::FxHashMap;
use std::sync::Arc;

/// A draw is separate from the preceding qualifying fixtures. A successful
/// main-stage draw commits both the admitted field and the payment trigger.
struct DrawPlan;

impl DrawPlan {
    fn open(
        continent: &mut Continent,
        rules: &FootballRules,
        date: NaiveDate,
    ) -> Option<ContinentalAllocation> {
        let year = date.year() as u16;
        if let Some(record) = continent.continental_rankings.allocations.last()
            && record.year == year
        {
            if record
                .fields
                .iter()
                .all(|f| f.deferred.is_some() || !f.confirmed.is_empty())
            {
                return None;
            }
            return continent.continental_rankings.allocations.pop();
        }
        let first = ContinentalQualification::tiers(continent)
            .iter()
            .map(|tier| FieldAccess::new(tier.clone(), year, rules).draw_on)
            .min()?;
        if date < first - Duration::days(42) {
            return None;
        }
        // Wait for this source campaign's certification if a late fixture
        // or a pending decision still holds the domestic table open.
        if continent
            .countries
            .iter()
            .flat_map(ContinentalQualification::top_flights)
            .any(|l| {
                let Some(first_game) = l.schedule.tours.first().and_then(|t| t.items.first())
                else {
                    return false;
                };
                let calendar = l.settings.season_calendar();
                let source = calendar.season_of(first_game.date.date()).opening_year as u16;
                calendar.playing_window(source).1 < first
                    && l.last_settlement
                        .as_ref()
                        .is_none_or(|s| s.opening_year != source)
                    && l.final_table.is_none()
            })
        {
            return None;
        }
        ContinentResult::update_continental_rankings(continent);
        continent.continental_rankings.publish_order();
        ContinentalAllocation::freeze(continent, rules, date)
    }

    fn advance<P: EuropeanLeagueProfile>(
        field: &mut FieldAccess,
        league: &mut EuropeanLeague<P>,
        rankings: &ContinentalRankings,
        associations: &FxHashMap<u32, u32>,
        date: NaiveDate,
    ) -> bool {
        if field.deferred.is_some() || !field.confirmed.is_empty() {
            return false;
        }
        let year = field.draw_on.year() as u16;
        if year > league.season_year {
            if !league.participating_clubs.is_empty() && league.final_result().is_none() {
                return false;
            }
            league.start_qualifying(year);
            league.profile_version = field.version;
            league.rules = field.rules;
        }
        if league.season_year != year || !league.participating_clubs.is_empty() {
            return false;
        }
        league
            .matches
            .extend(field.progress(date, &league.qualifying_winners));
        if date < field.draw_on || !field.ready() {
            return false;
        }
        let entrants = field.entrants();
        let before = league.matches.len();
        let accepted = if field.league_phase {
            league.conduct_league_draw(&entrants, associations, rankings, date)
        } else {
            league.conduct_draw(&entrants, rankings, date)
        };
        if !accepted {
            field.deferred = Some(
                league
                    .draw_error
                    .clone()
                    .unwrap_or_else(|| format!("Rejected {:?} draw for {year}", field.tier)),
            );
            return false;
        }
        if league.matches.len() == before || league.matches[before..].iter().any(|m| m.date <= date)
        {
            league.matches.truncate(before);
            league.participating_clubs.clear();
            league.groups.clear();
            league.current_stage = CompetitionStage::Qualifying;
            league.draw_error = Some(format!(
                "{:?} {year} cannot schedule a complete stage after {date}",
                field.tier
            ));
            field.deferred.clone_from(&league.draw_error);
            return false;
        }
        field.confirmed.clone_from(&league.participating_clubs);
        true
    }

    fn conduct(
        edition: &mut ContinentalAllocation,
        continent: &mut Continent,
        date: NaiveDate,
    ) -> Vec<(CompetitionTier, Vec<u32>, bool)> {
        let mut payments = Vec::new();
        let cups = &mut continent.continental_competitions;
        let ranks = &continent.continental_rankings;
        for index in 0..edition.fields.len() {
            let (earlier, later) = edition.fields.split_at_mut(index);
            let field = &mut later[0];
            if field.deferred.is_some() || !field.confirmed.is_empty() {
                continue;
            }
            if !field.started {
                let mut exits = &[][..];
                if let Some(feeder) = &field.feeder {
                    let Some(source) = earlier.iter().find(|f| &f.tier == feeder) else {
                        continue;
                    };
                    if !source.ready() && source.deferred.is_none() {
                        continue;
                    }
                    exits = &source.eliminated;
                }
                field.enter(exits);
            }
            let associations = &edition.associations;
            let accepted = match field.tier {
                CompetitionTier::ChampionsLeague => {
                    Self::advance(field, &mut cups.champions_league, ranks, associations, date)
                }
                CompetitionTier::EuropaLeague => {
                    Self::advance(field, &mut cups.europa_league, ranks, associations, date)
                }
                CompetitionTier::ConferenceLeague => Self::advance(
                    field,
                    &mut cups.conference_league,
                    ranks,
                    associations,
                    date,
                ),
                CompetitionTier::CopaLibertadores => Self::advance(
                    field,
                    &mut cups.copa_libertadores,
                    ranks,
                    associations,
                    date,
                ),
            };
            if accepted {
                payments.push((
                    field.tier.clone(),
                    field.confirmed.clone(),
                    field.league_phase,
                ));
            }
        }
        payments
    }
}

impl ContinentResult {
    pub(crate) fn conduct_competition_draws(&self, data: &mut SimulatorData, date: NaiveDate) {
        let rules = Arc::clone(&data.football_rules);
        let Some(continent) = data.continent_mut(self.get_continent_id()) else {
            return;
        };
        let Some(mut allocation) = DrawPlan::open(continent, &rules, date) else {
            return;
        };
        let payments = DrawPlan::conduct(&mut allocation, continent, date);
        continent.continental_rankings.allocations.push(allocation);
        for (tier, clubs, league_phase) in payments {
            self.distribute_competition_tier_rewards(&clubs, tier, league_phase, data);
        }
    }

    pub(crate) fn simulate_continental_competitions(
        &self,
        data: &mut SimulatorData,
        date: NaiveDate,
    ) -> Option<ContinentalCompetitionResults> {
        let continent_id = self.get_continent_id();

        let rules = data.football_rules.clone();
        let continent = data.continent_mut(continent_id)?;
        let mut results = ContinentalCompetitionResults::new();

        // Domestic fixtures dated today were played in the morning's batch;
        // a squad playing one lends nobody to a continental tie.
        let mut commitments = MatchdayCommitments::gather(
            continent.countries.iter().flat_map(|c| c.schedules()),
            date,
        );
        commitments.record_sheets(self.countries.iter().flat_map(|country| {
            country
                .processed_match_results
                .iter()
                .flat_map(|(_, games)| games)
        }));

        // Every competition builds today's ties from the same club state,
        // then the continent plays all of them in one dispatch: a Thursday
        // with two competitions costs one match's length, not two.
        let competitions = &mut continent.continental_competitions;
        competitions.register_matchday(&mut continent.countries, date, &commitments, &rules);
        let clubs_map = Self::get_clubs_map(&continent.countries);
        let mut days =
            Self::prepare_continental_matchdays(competitions, &clubs_map, date, &commitments);

        let (batch, sizes) = Self::drain_continental_batch(&mut days);
        let mut played = if batch.is_empty() {
            Vec::new()
        } else {
            SimulationProfiler::stage("Dispatch continental fixtures", 2, || {
                MatchRuntime::engine_pool().play(batch)
            })
        }
        .into_iter();

        let [champions, europa, conference, libertadores] = days;
        Self::record_european_day(
            &mut competitions.champions_league,
            champions,
            sizes[0],
            &mut played,
            &mut results,
            |r| &mut r.champions_league_results,
        );
        Self::record_european_day(
            &mut competitions.europa_league,
            europa,
            sizes[1],
            &mut played,
            &mut results,
            |r| &mut r.europa_league_results,
        );
        Self::record_european_day(
            &mut competitions.conference_league,
            conference,
            sizes[2],
            &mut played,
            &mut results,
            |r| &mut r.conference_league_results,
        );
        Self::record_libertadores_day(
            competitions,
            libertadores,
            sizes[3],
            &mut played,
            &mut results,
        );

        // Only return Some when there are actual match results to process
        if results.match_results.is_empty() {
            return None;
        }

        Some(results)
    }

    /// Build every competition's matchday for today from one shared club
    /// snapshot.
    fn prepare_continental_matchdays(
        competitions: &ContinentalCompetitions,
        clubs_map: &FxHashMap<u32, &Club>,
        date: NaiveDate,
        commitments: &MatchdayCommitments,
    ) -> [Option<ContinentalMatchday>; 4] {
        [
            competitions
                .champions_league
                .has_matches_today(date)
                .then(|| {
                    competitions
                        .champions_league
                        .prepare_matchday(clubs_map, date, commitments)
                }),
            competitions.europa_league.has_matches_today(date).then(|| {
                competitions
                    .europa_league
                    .prepare_matchday(clubs_map, date, commitments)
            }),
            competitions
                .conference_league
                .has_matches_today(date)
                .then(|| {
                    competitions
                        .conference_league
                        .prepare_matchday(clubs_map, date, commitments)
                }),
            competitions
                .copa_libertadores
                .has_matches_today(date)
                .then(|| {
                    competitions
                        .copa_libertadores
                        .prepare_matchday(clubs_map, date, commitments)
                }),
        ]
    }

    /// Concatenate every competition's matches into one engine batch and
    /// record the per-competition sizes for the result split afterwards.
    fn drain_continental_batch(
        days: &mut [Option<ContinentalMatchday>; 4],
    ) -> (Vec<Match>, [usize; 4]) {
        let mut sizes = [0usize; 4];
        let mut batch: Vec<Match> = Vec::new();
        for (day, size) in days.iter_mut().zip(sizes.iter_mut()) {
            if let Some(day) = day {
                *size = day.matches.len();
                batch.append(&mut day.matches);
            }
        }
        (batch, sizes)
    }

    /// Record one European competition's day and file its per-tier
    /// results. All three share a format and a result slot, so the walk
    /// is written once; only the archive field differs.
    fn record_european_day<P: EuropeanLeagueProfile>(
        competition: &mut EuropeanLeague<P>,
        day: Option<ContinentalMatchday>,
        size: usize,
        played: &mut impl Iterator<Item = MatchResult>,
        results: &mut ContinentalCompetitionResults,
        slot: fn(&mut ContinentalCompetitionResults) -> &mut Option<Vec<ContinentalMatchResult>>,
    ) {
        let Some(day) = day else {
            return;
        };
        let real_results = match size {
            0 => Vec::new(),
            n => competition.record_matchday(day.todays, played.by_ref().take(n).collect()),
        };
        *slot(results) = Some(Self::tier_results(&real_results, P::TIER));
        results.match_results.extend(real_results);
    }

    fn record_libertadores_day(
        competitions: &mut ContinentalCompetitions,
        day: Option<ContinentalMatchday>,
        size: usize,
        played: &mut impl Iterator<Item = MatchResult>,
        results: &mut ContinentalCompetitionResults,
    ) {
        if let Some(day) = day {
            let real_results = match size {
                0 => Vec::new(),
                n => competitions
                    .copa_libertadores
                    .record_matchday(day.todays, played.by_ref().take(n).collect()),
            };
            results.copa_libertadores_results = Some(Self::tier_results(
                &real_results,
                CompetitionTier::CopaLibertadores,
            ));
            results.match_results.extend(real_results);
        }
    }

    /// Write every first team's continental run into its fixture window,
    /// beside the domestic run its country keeps there.
    pub(crate) fn refresh_continental_fixture_windows(
        &self,
        data: &mut SimulatorData,
        date: NaiveDate,
    ) {
        let Some(continent) = data.continent_mut(self.get_continent_id()) else {
            return;
        };
        let mut runs = {
            let clubs = Self::get_clubs_map(&continent.countries);
            continent
                .continental_competitions
                .fixture_runs(date, &clubs)
        };
        for club in continent
            .countries
            .iter_mut()
            .flat_map(|country| country.clubs.iter_mut())
        {
            let (run, next) = runs.remove(&club.id).unwrap_or_default();
            club.continental_squads.next = next;
            let Some(team) = club.teams.main_mut() else {
                continue;
            };
            if team.fixture_window.continental != run {
                team.fixture_window.continental = run;
            }
            // Both runs of the window are current now, so the squad can
            // be told which competitions its next fixture belongs to.
            let family = team.fixture_window.next_family(date);
            for player in team.players.iter_mut() {
                if player.player_attributes.discipline.awaiting != family {
                    player.on_next_fixture_family(family);
                }
            }
        }
    }

    fn tier_results(
        results: &[MatchResult],
        competition: CompetitionTier,
    ) -> Vec<ContinentalMatchResult> {
        results
            .iter()
            .filter_map(|r| {
                let fixture = r.details.as_ref()?.fixture?;
                let id = fixture.identity?;
                let (
                    ParticipantId::Club {
                        club_id: home_team,
                        team_id: home_id,
                    },
                    ParticipantId::Club {
                        club_id: away_team,
                        team_id: away_id,
                    },
                ) = (id.home, id.away)
                else {
                    return None;
                };
                let final_winner = match id.round {
                    RoundId::Knockout(6) => match r.details.as_ref()?.advancing_team()? {
                        team if team == home_id => Some(home_team),
                        team if team == away_id => Some(away_team),
                        _ => return None,
                    },
                    _ => None,
                };
                Some(ContinentalMatchResult {
                    fixture: id,
                    final_winner,
                    home_team,
                    away_team,
                    home_score: r.score.home_team.get(),
                    away_score: r.score.away_team.get(),
                    competition: competition.clone(),
                })
            })
            .collect()
    }

    pub(crate) fn process_competition_results(
        &self,
        comp_results: ContinentalCompetitionResults,
        data: &mut SimulatorData,
        result: &mut SimulationResult,
    ) {
        debug!("Processing continental competition results");

        let mut payments = [
            comp_results.champions_league_results,
            comp_results.europa_league_results,
            comp_results.conference_league_results,
            comp_results.copa_libertadores_results,
        ]
        .into_iter()
        .flatten()
        .flatten()
        .map(|r| (r.fixture, r))
        .collect::<FxHashMap<_, _>>();
        let today = data.date.date();
        for mut match_result in comp_results.match_results {
            let Some(id) = match_result
                .details
                .as_ref()
                .and_then(|r| r.fixture?.identity)
            else {
                continue;
            };
            let Some(payment) = payments.remove(&id) else {
                continue;
            };
            let Some(continent) = data.continent_mut(self.get_continent_id()) else {
                break;
            };
            if !continent
                .continental_competitions
                .settled_fixtures
                .insert(id)
            {
                continue;
            }
            if !matches!(id.round, RoundId::Qualifying { .. }) {
                self.process_single_match(payment, data, result);
            }
            LeagueResult::process_cup_match(&mut match_result, data);
            data.match_store
                .push(match_result.copy_without_data_positions(), today);
            result.match_results.push(match_result);
        }
        self.settle_finals(data);
    }

    fn process_single_match(
        &self,
        match_result: ContinentalMatchResult,
        data: &mut SimulatorData,
        _result: &mut SimulationResult,
    ) {
        debug!(
            "Processing match: {} vs {} ({}-{})",
            match_result.home_team,
            match_result.away_team,
            match_result.home_score,
            match_result.away_score
        );

        // Update statistics for home team
        self.update_club_continental_stats(match_result.home_team, &match_result, true, data);

        // Update statistics for away team
        self.update_club_continental_stats(match_result.away_team, &match_result, false, data);
    }

    fn update_club_continental_stats(
        &self,
        club_id: u32,
        match_result: &ContinentalMatchResult,
        is_home: bool,
        data: &mut SimulatorData,
    ) {
        if let Some(club) = data.club_mut(club_id) {
            let (goals_for, goals_against) = if is_home {
                (match_result.home_score, match_result.away_score)
            } else {
                (match_result.away_score, match_result.home_score)
            };

            let won = match_result
                .final_winner
                .map_or(goals_for > goals_against, |id| id == club_id);
            let drawn = match_result.final_winner.is_none() && goals_for == goals_against;

            // Update finances with match revenue — categorised as
            // continental prize money so the finance page and audits can
            // attribute it (plain `push_income` showed up as "other").
            let match_revenue = self.calculate_match_revenue(match_result);
            club.finance
                .balance
                .push_income_continental_prize(match_revenue as i64);

            // Win bonus
            if won {
                let win_bonus = self.calculate_win_bonus(match_result);
                club.finance
                    .balance
                    .push_income_continental_prize(win_bonus as i64);
            }

            // Update club reputation based on result
            self.update_club_reputation(club, match_result, won, drawn);

            debug!("Club {} stats updated: revenue +{}", club_id, match_revenue);
        }
    }

    fn calculate_match_revenue(&self, match_result: &ContinentalMatchResult) -> f64 {
        let base_revenue = match match_result.competition {
            CompetitionTier::ChampionsLeague => 3_000_000.0,
            CompetitionTier::EuropaLeague => 1_000_000.0,
            CompetitionTier::ConferenceLeague => 500_000.0,
            CompetitionTier::CopaLibertadores => 1_250_000.0,
        };

        let ticket_revenue = match match_result.competition {
            CompetitionTier::CopaLibertadores => 180_000.0,
            _ => 200_000.0,
        };
        base_revenue + ticket_revenue
    }

    fn calculate_win_bonus(&self, match_result: &ContinentalMatchResult) -> f64 {
        match match_result.competition {
            CompetitionTier::ChampionsLeague => 2_800_000.0,
            CompetitionTier::EuropaLeague => 570_000.0,
            CompetitionTier::ConferenceLeague => 500_000.0,
            CompetitionTier::CopaLibertadores => 650_000.0,
        }
    }

    fn update_club_reputation(
        &self,
        club: &mut Club,
        match_result: &ContinentalMatchResult,
        won: bool,
        drawn: bool,
    ) {
        let reputation_change = if won {
            match match_result.competition {
                CompetitionTier::ChampionsLeague => 5,
                CompetitionTier::EuropaLeague => 3,
                CompetitionTier::ConferenceLeague => 2,
                CompetitionTier::CopaLibertadores => 4,
            }
        } else if drawn {
            1
        } else {
            -2
        };

        if let Some(team) = club.teams.main_mut() {
            team.reputation.world =
                (i32::from(team.reputation.world) + reputation_change).clamp(0, 10000) as u16;
        }
    }

    fn distribute_competition_tier_rewards(
        &self,
        participating_clubs: &[u32],
        tier: CompetitionTier,
        league_phase: bool,
        data: &mut SimulatorData,
    ) {
        let date = data.date.date();
        let participation_bonus = match tier {
            CompetitionTier::ChampionsLeague => 15_640_000.0,
            CompetitionTier::EuropaLeague => 3_630_000.0,
            CompetitionTier::ConferenceLeague => 2_940_000.0,
            CompetitionTier::CopaLibertadores => 3_000_000.0,
        };

        for &club_id in participating_clubs {
            if let Some(club) = data.club_mut(club_id) {
                club.finance
                    .balance
                    .push_income_continental_prize(participation_bonus as i64);
                Self::confirm_entry(club, &tier, league_phase, date);

                debug!(
                    "Club {} received participation bonus: {:.2}M",
                    club_id,
                    participation_bonus / 1_000_000.0
                );
            }
        }
    }

    fn confirm_entry(club: &mut Club, tier: &CompetitionTier, league_phase: bool, date: NaiveDate) {
        let entry = ContinentalEntry {
            club: club.id,
            year: date.year() as u16,
            tier: tier.clone(),
            league_phase,
        };
        if let Some(team) = club.teams.main_mut() {
            team.reputation.process_achievement(Achievement::new(
                AchievementType::ContinentalQualification,
                date,
                5,
            ));
            for player in team.players.iter_mut() {
                player.on_confirmed_entry(&entry, date);
            }
        }
    }

    fn get_clubs_map(countries: &[Country]) -> FxHashMap<u32, &Club> {
        countries
            .iter()
            .flat_map(|c| &c.clubs)
            .map(|club| (club.id, club))
            .collect()
    }
}

#[cfg(test)]
mod qualification_tests {
    use super::*;
    use crate::continent::DomesticSource;
    use crate::continent::{EntryRoute, Nomination};
    use crate::country::country::fixture_calendar_tests::country_with_first_teams;
    use crate::league::LeagueTableRow;
    use rustc_hash::FxHashSet;

    #[test]
    fn a_brazilian_group_place_fires_only_the_libertadores_event() {
        use crate::HappinessEventType;
        let mut country = country_with_first_teams(1);
        country.code = "br".into();
        let club = &mut country.clubs[0];
        let day = NaiveDate::from_ymd_opt(2026, 8, 16).unwrap();
        ContinentResult::confirm_entry(club, &CompetitionTier::CopaLibertadores, false, day);
        let player = club.teams.main().unwrap().players.iter().next().unwrap();
        let events = &player.happiness.recent_events;
        assert!(
            events
                .iter()
                .all(|e| e.event_type != HappinessEventType::QualifiedForEurope)
        );
        let entry = events
            .iter()
            .find(|e| e.event_type == HappinessEventType::QualifiedForLibertadores)
            .unwrap()
            .context
            .as_ref()
            .unwrap()
            .continental_entry
            .as_deref()
            .unwrap();
        assert_eq!(entry.tier, CompetitionTier::CopaLibertadores);
        assert_eq!(
            (entry.club, entry.year, entry.league_phase),
            (club.id, 2026, false)
        );
    }

    fn legacy_entry(count: u32) -> ContinentalAllocation {
        let mut field = FieldAccess::new(
            CompetitionTier::ChampionsLeague,
            2023,
            &FootballRules::default(),
        );
        field.nominations = (1..=count)
            .map(|id| Nomination {
                club: id,
                route: EntryRoute::League(1),
            })
            .collect();
        ContinentalAllocation {
            year: 2023,
            sources: Vec::new(),
            associations: (1..=count).map(|id| (id, id)).collect(),
            fields: vec![field],
        }
    }

    #[test]
    fn fifty_two_nominations_need_twenty_qualifying_exits_before_thirty_two_payments() {
        let mut allocation = legacy_entry(52);
        let mut europe = Continent::new(1, "Europe".into(), vec![], vec![]);
        let date = NaiveDate::from_ymd_opt(2023, 8, 2).unwrap();
        assert!(DrawPlan::conduct(&mut allocation, &mut europe, date).is_empty());
        let cl = &europe.continental_competitions.champions_league;
        assert_eq!(cl.matches.len(), 20);
        assert!(cl.participating_clubs.is_empty());
        let results: Vec<_> = cl
            .matches
            .iter()
            .map(|m| (m.away_team, m.home_team))
            .collect();
        let due = allocation.fields[0].draw_on;
        europe
            .continental_competitions
            .champions_league
            .qualifying_winners
            .extend_from_slice(&results[..19]);
        assert!(DrawPlan::conduct(&mut allocation, &mut europe, due).is_empty());
        europe
            .continental_competitions
            .champions_league
            .qualifying_winners
            .push(results[19]);
        let paid = DrawPlan::conduct(&mut allocation, &mut europe, due + Duration::days(1));
        assert_eq!(paid.len(), 1);
        assert_eq!(paid[0].1.len(), 32);
        assert!(
            results
                .iter()
                .all(|(winner, loser)| paid[0].1.contains(winner) && !paid[0].1.contains(loser))
        );
        assert_eq!(
            europe
                .continental_competitions
                .champions_league
                .matches
                .len(),
            116
        );
        assert!(
            DrawPlan::conduct(&mut allocation, &mut europe, due + Duration::days(2)).is_empty()
        );
    }

    #[test]
    fn no_partial_draw_or_payout_when_the_field_is_incomplete() {
        let mut allocation = legacy_entry(31);
        let mut europe = Continent::new(1, "Europe".into(), vec![], vec![]);
        let date = allocation.fields[0].draw_on;
        assert!(DrawPlan::conduct(&mut allocation, &mut europe, date).is_empty());
        assert!(allocation.fields[0].deferred.is_some());
        assert!(
            europe
                .continental_competitions
                .champions_league
                .participating_clubs
                .is_empty()
        );
        assert!(
            europe
                .continental_competitions
                .champions_league
                .matches
                .is_empty()
        );
    }

    #[test]
    fn the_cup_winner_keeps_the_higher_route_and_the_next_club_steps_in() {
        let source = DomesticSource {
            association: 1,
            source_year: 2022,
            league_ids: vec![1],
            clubs: (1..=10).collect(),
            cup: Some(3),
            preliminary: false,
        };
        let mut cl = FieldAccess::new(
            CompetitionTier::ChampionsLeague,
            2023,
            &FootballRules::default(),
        );
        let mut el = FieldAccess::new(
            CompetitionTier::EuropaLeague,
            2023,
            &FootballRules::default(),
        );
        let mut taken = FxHashSet::default();
        cl.domestic(0, &source, &mut taken);
        el.domestic(0, &source, &mut taken);
        assert_eq!(
            cl.nominations.iter().map(|n| n.club).collect::<Vec<_>>(),
            [1, 2, 3, 4]
        );
        assert_eq!(
            el.nominations.iter().map(|n| n.club).collect::<Vec<_>>(),
            [5, 6, 7]
        );
    }

    #[test]
    fn an_empty_opening_table_never_creates_a_champion_or_direct_place() {
        let country = country_with_first_teams(10);
        let date = NaiveDate::from_ymd_opt(2026, 8, 1).unwrap();
        let source = DomesticSource::freeze(&country, date).unwrap();
        assert!(source.preliminary && source.cup.is_none());
        let mut field = FieldAccess::new(
            CompetitionTier::ChampionsLeague,
            2026,
            &FootballRules::default(),
        );
        field.domestic(0, &source, &mut FxHashSet::default());
        assert_eq!(field.nominations.len(), 4);
        assert!(
            field
                .nominations
                .iter()
                .all(|n| n.route == EntryRoute::Preliminary)
        );
        field.enter(&[]);
        assert!(field.direct.is_empty() && field.deferred.is_some());
    }

    #[test]
    fn a_club_already_in_europe_passes_its_conference_place_down_the_table() {
        // The continent's top-ranked country: its Conference League place
        // is eighth. Clubs finish in id order, club n*100 in place n.
        let mut country = country_with_first_teams(10);
        country.leagues.leagues[0].final_table = Some(
            (1..=10u32)
                .map(|n| LeagueTableRow {
                    team_id: n * 10,
                    played: 3,
                    win: 0,
                    draft: 0,
                    lost: 0,
                    goal_scored: 0,
                    goal_concerned: 0,
                    points: (30 - n) as u8,
                    points_deduction: 0,
                })
                .collect(),
        );
        let date = NaiveDate::from_ymd_opt(2026, 8, 15).unwrap();
        let source = DomesticSource::freeze(&country, date).unwrap();
        // August reset cannot affect this edition's next two draws.
        country.leagues.leagues[0].final_table = None;
        country.leagues.leagues[0].table.rows.clear();
        for (excluded, expected) in [(0, 800), (800, 900)] {
            let mut field = FieldAccess::new(
                CompetitionTier::ConferenceLeague,
                2026,
                &FootballRules::default(),
            );
            let mut claimed: FxHashSet<_> = [excluded].into_iter().collect();
            field.domestic(0, &source, &mut claimed);
            assert_eq!(field.nominations[0].club, expected);
        }
    }
}
