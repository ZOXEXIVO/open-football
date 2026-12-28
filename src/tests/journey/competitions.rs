//! Read completed results before the journey observer drains selection evidence.
use super::{Report, Run, Witness};
use chrono::{Datelike, NaiveDate, Weekday};
use simulator_core::continent::competitions::{
    CompetitionStage, CompetitionTier, ContinentalArchive, ContinentalMatchweek,
    ContinentalQualification, FieldAccess, KnockoutTie,
};
use simulator_core::continent::national::{KnockoutRound, NationalTeamCompetition};
use simulator_core::league::{League, Season};
use simulator_core::r#match::MatchResult;
use simulator_core::world::SimulatorData;
use simulator_core::{
    AssociationId, CompetitionId, Country, EditionId, FixtureId, HappinessEventType, ParticipantId,
    PlayerStatusType, RoundId, TeamLevel,
};
use std::collections::{BTreeMap, BTreeSet};
use std::env::var;
use std::fs::File;
use std::io::{BufWriter, Write};

#[derive(Default)]
struct Evidence {
    seen: BTreeSet<FixtureId>,
    first: Option<String>,
    errors: Vec<String>,
    overdue: BTreeSet<EditionId>,
    latest: BTreeMap<EditionId, FixtureId>,
    booked: BTreeMap<(TeamLevel, u32), (NaiveDate, FixtureId)>,
    expected: BTreeMap<EditionId, NaiveDate>,
    completed: BTreeSet<EditionId>,
    awards: BTreeMap<EditionId, u32>,
    released: BTreeSet<(EditionId, u32)>,
    global_cycles: BTreeSet<EditionId>,
}
impl Evidence {
    fn check(&mut self, seed: u64, day: NaiveDate, fixture: FixtureId, eligible: bool) {
        for side in [fixture.home, fixture.away] {
            if let ParticipantId::National(team) = side
                && let Some((date, earlier)) = self
                    .booked
                    .insert((fixture.edition.level, team), (day, fixture))
                && date == day
            {
                self.fail(
                    seed,
                    day,
                    fixture.edition,
                    format!("schedule team={team} fixture={fixture:?} already={earlier:?}"),
                );
            }
        }
        self.latest.insert(fixture.edition, fixture);
        let kind = if fixture.home == fixture.away || !self.seen.insert(fixture) {
            "schedule"
        } else if !eligible {
            "registration"
        } else {
            return;
        };
        self.fail(
            seed,
            day,
            fixture.edition,
            format!("{kind} fixture={fixture:?}"),
        );
    }

    fn fail(&mut self, seed: u64, day: NaiveDate, edition: EditionId, detail: String) {
        self.problem(seed, day, format!("edition={edition:?} {detail}"));
    }

    fn problem(&mut self, seed: u64, day: NaiveDate, detail: String) {
        let line = format!("seed={seed} date={day} {detail}");
        self.first.get_or_insert_with(|| line.clone());
        self.errors.push(line);
    }

    fn expired(&mut self, seed: u64, day: NaiveDate) {
        let mut missing: Vec<_> = self
            .expected
            .iter()
            .filter(|(id, date)| **date < day && !self.completed.contains(id))
            .filter(|(id, _)| !self.overdue.contains(id))
            .map(|(&id, &due)| (due, id))
            .collect();
        missing.sort_unstable();
        for (due, edition) in missing {
            self.overdue.insert(edition);
            self.fail(
                seed,
                due,
                edition,
                format!(
                    "missing_final fixture=final last={:?}",
                    self.latest.get(&edition)
                ),
            );
        }
    }

    fn champion(&mut self, seed: u64, day: NaiveDate, id: EditionId, winner: u32) -> bool {
        if let Some(previous) = self.awards.insert(id, winner) {
            if previous != winner {
                self.fail(
                    seed,
                    day,
                    id,
                    format!("changed champion fixture=final old={previous} new={winner}"),
                );
            }
            return false;
        }
        self.completed.insert(id)
    }

    fn cycle_check(&mut self, seed: u64, day: NaiveDate, long_run: bool) {
        if long_run && self.global_cycles.len() < 2 {
            self.problem(
                seed,
                day,
                format!(
                    "incomplete senior global cycles expected=2 completed={:?}",
                    self.global_cycles
                ),
            );
        }
    }
}

pub(super) struct Audit {
    seed: u64,
    events: BufWriter<File>,
    evidence: Evidence,
    start: NaiveDate,
    fields: BTreeMap<EditionId, BTreeSet<u32>>,
    deferred: BTreeSet<EditionId>,
    previous: BTreeMap<u32, Option<u32>>,
    cup_history: BTreeMap<u32, usize>,
    reported: bool,
}

impl Audit {
    pub fn open(run: &Run, world: &SimulatorData) -> Option<Self> {
        if !run.observe || var("JOURNEY_FOOTBALL").as_deref() != Ok("1") {
            return None;
        }
        let mut events = BufWriter::new(File::create(run.output.join("competitions.tsv")).unwrap());
        let mut evidence = Evidence::default();
        writeln!(
            events,
            "world\t{}\t{}\t{}",
            run.seed,
            Run::mode(),
            var("JOURNEY_DOMESTIC").as_deref().unwrap_or("all")
        )
        .unwrap();
        for start in run.start.year()..run.through.year() {
            for area in &world.continents {
                for tier in ContinentalQualification::tiers(area) {
                    let opening = start as u16;
                    let field = FieldAccess::new(tier.clone(), opening, &world.football_rules);
                    let due = ContinentalMatchweek::day(
                        &Season::new(opening),
                        ContinentalMatchweek::FINAL,
                        &[Weekday::Sat],
                        0,
                    );
                    if due >= run.through || field.draw_on < run.start {
                        continue;
                    }
                    let competition = CompetitionId::Continental(tier.league_id());
                    let Some(id) = world.football_rules.edition(competition, opening) else {
                        continue;
                    };
                    writeln!(events, "expected\t{id:?}\t{due}\t{}", field.places).unwrap();
                    evidence.expected.insert(id, due);
                }
            }
            let year = (start + 2) as u16;
            for config in world
                .football_rules
                .national_configs(year)
                .filter(|c| c.should_start_cycle(start))
            {
                let Some(last) = config
                    .schedule
                    .generate_tournament_knockout_dates(start)
                    .into_iter()
                    .max()
                else {
                    continue;
                };
                if last >= run.through {
                    continue;
                }
                let id = config.edition_id(year);
                writeln!(
                    events,
                    "expected\t{id:?}\t{last}\t{}",
                    config.tournament.total_teams
                )
                .unwrap();
                evidence.expected.insert(id, last);
            }
        }
        Some(Self {
            seed: run.seed,
            events,
            evidence,
            start: run.start,
            fields: BTreeMap::new(),
            deferred: BTreeSet::new(),
            previous: BTreeMap::new(),
            cup_history: BTreeMap::new(),
            reported: false,
        })
    }

    pub fn observe(
        &mut self,
        day: NaiveDate,
        world: &SimulatorData,
        games: &[MatchResult],
        reader: &Witness,
        report: &mut Report,
    ) {
        for game in games {
            let Some(raw) = game.details.as_ref() else {
                if !game.friendly {
                    self.evidence.problem(
                        self.seed,
                        day,
                        format!("missing details fixture={}", game.id),
                    );
                }
                continue;
            };
            let Some(id) = raw.fixture.and_then(|f| f.identity) else {
                if !game.friendly {
                    self.evidence.problem(
                        self.seed,
                        day,
                        format!("missing identity fixture={}", game.id),
                    );
                }
                continue;
            };
            let mut legal = true;
            let mut players = BTreeSet::new();
            for (participant, side) in [
                (id.home, &raw.left_team_players),
                (id.away, &raw.right_team_players),
            ] {
                for &player in side.main.iter().chain(&side.substitutes) {
                    let allowed = match participant {
                        ParticipantId::National(country) => {
                            Self::called_up(world, country, id, player)
                        }
                        ParticipantId::Club { .. } => {
                            reader.allowed(side.selection.observation, player) == Some(true)
                        }
                    };
                    // Only club fixtures issue or serve sanctions. Generated
                    // national players need no fallback lookup in club indexes.
                    let banned = matches!(participant, ParticipantId::Club { .. })
                        && world.player(player).is_some_and(|p| {
                            p.disciplinary_record.sanctions.iter().any(|ban| {
                                // The result has already been applied. A ban just issued
                                // today was not in force at kickoff. A completed ban
                                // served today still applied to this squad.
                                ban.issued != id
                                    && (ban.served.contains(&id)
                                        || ban.applies(
                                            id.edition.competition,
                                            id.edition.association,
                                        ))
                            })
                        });
                    if !players.insert(player) || !allowed || banned {
                        legal = false;
                        writeln!(self.events, "ineligible\t{day}\t{id:?}\t{player}\tallowed={allowed}\tsuspended={banned}").unwrap();
                        if banned {
                            self.evidence.fail(
                                self.seed,
                                day,
                                id.edition,
                                format!("suspension fixture={id:?} player={player}"),
                            );
                        }
                    }
                }
            }
            self.evidence.check(self.seed, day, id, legal);
            let mut end = BTreeMap::new();
            for s in &raw.participation.stints {
                let old = end.insert(s.player_id, s.to_ms).unwrap_or_default();
                if s.from_ms < old
                    || s.to_ms < s.from_ms
                    || s.to_ms > raw.match_time_ms
                    || !players.contains(&s.player_id)
                {
                    self.evidence.fail(
                        self.seed,
                        day,
                        id.edition,
                        format!("invalid_time fixture={id:?} stint={s:?}"),
                    );
                }
            }
            if !matches!(id.home, ParticipantId::Club { .. })
                || raw.fixture.is_some_and(|f| f.knockout)
            {
                writeln!(
                    self.events,
                    "fixture\t{day}\t{id:?}\t{}-{}\t{:?}",
                    game.score.home_team.get(),
                    game.score.away_team.get(),
                    raw.advancing_team()
                )
                .unwrap();
            }
        }
        self.editions(day, world);
        self.evidence.expired(self.seed, day);
        if day.day() == 1 {
            self.month(day, world);
        }
        self.report_failure(day, report);
    }

    fn called_up(world: &SimulatorData, country: u32, id: FixtureId, player: u32) -> bool {
        if matches!(id.round, RoundId::Group(_) | RoundId::Knockout(_)) {
            return world
                .continents
                .iter()
                .flat_map(|area| &area.national_team_competitions.competitions)
                .chain(&world.global_competitions.tournaments)
                .filter(|cup| cup.edition_id() == id.edition)
                .any(|cup| {
                    cup.rosters
                        .get(&country)
                        .is_some_and(|squad| squad.contains(&player))
                });
        }
        let Some(nation) = world.country(country) else {
            return false;
        };
        let squad = if id.edition.level == TeamLevel::Under21 {
            &nation.u21_national_team
        } else {
            &nation.national_team
        };
        squad.squad.iter().any(|entry| entry.player_id == player)
            || squad.generated_squad.players.iter().any(|p| p.id == player)
    }

    fn editions(&mut self, day: NaiveDate, world: &SimulatorData) {
        let tournaments = world
            .continents
            .iter()
            .flat_map(|area| &area.national_team_competitions.competitions)
            .chain(&world.global_competitions.tournaments);
        let mut finals = BTreeSet::new();
        for cup in tournaments {
            let id = cup.edition_id();
            self.releases(day, world, cup);
            let Some(champion) = cup.champion else {
                continue;
            };
            if !finals.insert(id) {
                self.evidence.fail(
                    self.seed,
                    day,
                    id,
                    format!("duplicate national final fixture=final winner={champion}"),
                );
                continue;
            }
            if !self.evidence.champion(self.seed, day, id, champion) {
                continue;
            }
            let entrants: Vec<_> = cup
                .tournament_groups
                .iter()
                .flat_map(|g| &g.team_country_ids)
                .copied()
                .collect();
            let unique = entrants.iter().copied().collect::<BTreeSet<_>>();
            if !Self::valid_final(cup, champion, &unique, world)
                || !unique.contains(&champion)
                || unique.len() != entrants.len()
                || entrants.len() != cup.config.tournament.total_teams as usize
                || cup.released != unique
                || !cup.reactions_applied
            {
                self.evidence.fail(
                    self.seed,
                    day,
                    id,
                    format!("field fixture=final champion={champion} entrants={entrants:?} released={:?} reacted={}",cup.released,cup.reactions_applied),
                );
            } else if id.association == AssociationId::Global
                && id.level == TeamLevel::Senior
                && self.complete_cycle(id, world)
            {
                self.evidence.global_cycles.insert(id);
            }
            writeln!(
                self.events,
                "final\t{day}\t{id:?}\t{champion}\t{entrants:?}\t{:?}",
                cup.knockout
            )
            .unwrap();
        }
        self.club_fields(day, world);
        for country in world.continents.iter().flat_map(|area| &area.countries) {
            self.domestic(day, country);
        }
    }

    fn domestic_edition(&mut self, league: &League, opening: u16) -> EditionId {
        let id = EditionId {
            competition: if league.is_cup {
                CompetitionId::DomesticCup(league.id)
            } else {
                CompetitionId::DomesticLeague(league.id)
            },
            association: AssociationId::Domestic(league.country_id),
            level: TeamLevel::Senior,
            start_year: opening,
            profile_version: league.profile_version,
        };
        if self.evidence.expected.contains_key(&id) || self.deferred.contains(&id) {
            return id;
        }
        let calendar = league.settings.season_calendar();
        let starts = calendar.playing_window(opening).0;
        // A postponement or title playoff may delay certification beyond
        // the nominal closing day. It must precede the next campaign.
        let due = calendar.playing_window(opening + 1).0.pred_opt().unwrap();
        let fixtures = league.schedule.tours.iter().flat_map(|t| &t.items);
        let teams = fixtures
            .clone()
            .flat_map(|f| [f.home_team_id, f.away_team_id])
            .collect::<BTreeSet<_>>();
        let first = fixtures.map(|f| f.date.date()).min().unwrap_or(starts);
        if starts < self.start || first < self.start {
            // A new world may lack July's results at an August kickoff.
            // Retain any later settlement but do not require a full season.
            self.deferred.insert(id);
            writeln!(
                self.events,
                "partial_domestic\t{id:?}\t{starts}\t{first}\t{teams:?}"
            )
            .unwrap();
        } else {
            self.evidence.expected.insert(id, due);
            writeln!(self.events, "expected_domestic\t{id:?}\t{due}\t{teams:?}").unwrap();
        }
        id
    }

    fn domestic(&mut self, day: NaiveDate, country: &Country) {
        for league in country
            .leagues
            .leagues
            .iter()
            .filter(|l| !l.friendly && !l.is_cup)
        {
            let Some(first) = league.schedule.tours.first().and_then(|t| t.items.first()) else {
                continue;
            };
            let calendar = league.settings.season_calendar();
            let opening = calendar.season_of(first.date.date()).opening_year as u16;
            let id = self.domestic_edition(league, opening);
            let Some(end) = league
                .last_settlement
                .as_ref()
                .filter(|s| s.closed_on == day)
            else {
                continue;
            };
            let teams: Vec<_> = end.table.iter().map(|row| row.team_id).collect();
            // The title playoff may crown a side from another zone.
            let certified = end.champion.is_some_and(|winner| {
                country
                    .clubs
                    .iter()
                    .any(|club| club.teams.find(winner).is_some())
                    && self.evidence.champion(self.seed, day, id, winner)
            });
            if opening != end.opening_year
                || !certified
                || !league.schedule.fully_played()
                || teams.is_empty()
                || teams.iter().collect::<BTreeSet<_>>().len() != teams.len()
            {
                self.evidence.fail(
                    self.seed,
                    day,
                    id,
                    format!(
                        "league settlement fixture=final winner={:?} teams={teams:?}",
                        end.champion
                    ),
                );
            }
            writeln!(
                self.events,
                "domestic_final\t{day}\t{id:?}\t{:?}\t{teams:?}",
                end.champion
            )
            .unwrap();
        }

        let Some(cup) = &country.domestic_cup else {
            return;
        };
        if cup.season_start_year <= 0 || cup.entrants.len() < 2 {
            return;
        }
        let id = self.domestic_edition(&cup.league, cup.season_start_year as u16);
        let count = self.cup_history.entry(cup.id()).or_default();
        for entry in cup.past_champions.iter().skip(*count) {
            let archived = self.evidence.awards.iter().find(|(key, _)| {
                key.competition == id.competition
                    && key.association == id.association
                    && i32::from(key.start_year) == entry.season_start_year
            });
            let duplicate = cup
                .past_champions
                .iter()
                .filter(|e| e.season_start_year == entry.season_start_year)
                .count()
                > 1;
            if duplicate
                || archived.is_some_and(|(_, winner)| *winner != entry.champion_team_id)
                || (archived.is_none()
                    && self.evidence.expected.keys().any(|key| {
                        key.competition == id.competition
                            && key.association == id.association
                            && i32::from(key.start_year) == entry.season_start_year
                    }))
                || entry.runner_up_team_id == Some(entry.champion_team_id)
            {
                self.evidence.fail(
                    self.seed,
                    day,
                    EditionId {
                        start_year: entry.season_start_year as u16,
                        ..id
                    },
                    format!("cup archive fixture=final duplicate={duplicate} record={entry:?}"),
                );
            }
            writeln!(
                self.events,
                "domestic_archive\t{day}\t{}\t{entry:?}",
                cup.id()
            )
            .unwrap();
        }
        *count = cup.past_champions.len();
        if cup.award_emitted_on != Some(day) {
            return;
        }
        let winner = cup.champion(&country.clubs);
        let final_pair = cup.champion_final_pairing(&country.clubs);
        if cup.award_emitted_season_start_year != Some(cup.season_start_year)
            || cup.award_emitted_winner_team_id != winner
            || !winner.is_some_and(|w| {
                cup.entrants.contains(&w)
                    && final_pair.is_some_and(|(a, b)| a != b && (a == w || b == w))
                    && self.evidence.champion(self.seed, day, id, w)
            })
        {
            self.evidence.fail(
                self.seed,
                day,
                id,
                format!("cup award fixture=final winner={winner:?} pairing={final_pair:?}"),
            );
        }
        writeln!(
            self.events,
            "domestic_final\t{day}\t{id:?}\t{winner:?}\t{:?}\t{final_pair:?}",
            cup.entrants
        )
        .unwrap();
    }

    fn complete_cycle(&self, id: EditionId, world: &SimulatorData) -> bool {
        let sources: Vec<_> = world
            .continents
            .iter()
            .flat_map(|area| &area.national_team_competitions.competitions)
            .filter(|cup| cup.edition_id() == id)
            .collect();
        let wanted = world
            .football_rules
            .national_configs(id.start_year)
            .find(|c| c.edition_id(id.start_year) == id)
            .map_or(0, |c| c.qualifying.zones.len());
        wanted > 0
            && sources.len() == wanted
            && sources.iter().all(|c| {
                !c.qualifying_groups.is_empty()
                    && c.qualifying_groups
                        .iter()
                        .all(|g| g.is_complete() && g.fixtures.iter().all(|f| f.date >= self.start))
            })
    }

    fn releases(&mut self, day: NaiveDate, world: &SimulatorData, cup: &NationalTeamCompetition) {
        let id = cup.edition_id();
        let duty = if id.level == TeamLevel::Under21 {
            PlayerStatusType::IntU21
        } else {
            PlayerStatusType::Int
        };
        for &country in &cup.released {
            if !self.evidence.released.insert((id, country)) {
                continue;
            }
            let Some(squad) = cup.rosters.get(&country) else {
                self.evidence.fail(
                    self.seed,
                    day,
                    id,
                    format!("release without roster team={country}"),
                );
                continue;
            };
            let mut rewards = 0;
            for &player in squad {
                let Some(p) = world.player(player) else {
                    continue;
                };
                if p.statuses.has(duty) {
                    self.evidence.fail(
                        self.seed,
                        day,
                        id,
                        format!("duty after release team={country} player={player}"),
                    );
                }
                let events = p
                    .happiness
                    .recent_events
                    .iter()
                    .filter(|e| {
                        e.days_ago == 0
                            && matches!(
                                e.event_type,
                                HappinessEventType::NationalTeamTriumph
                                    | HappinessEventType::NationalTeamHeartbreak
                            )
                            && e.context
                                .as_ref()
                                .and_then(|ctx| ctx.national_team_context.as_ref())
                                .is_some_and(|ctx| {
                                    ctx.country_id == Some(country)
                                        && ctx.level == cup.config.team_level
                                })
                    })
                    .count();
                rewards += events;
                if events > 1 {
                    self.evidence.fail(self.seed,day,id,format!("duplicate reward fixture=final team={country} player={player} count={events}"));
                }
            }
            writeln!(
                self.events,
                "release\t{day}\t{id:?}\t{country}\t{}\t{rewards}",
                squad.len()
            )
            .unwrap();
        }
    }

    fn club_fields(&mut self, day: NaiveDate, world: &SimulatorData) {
        for area in &world.continents {
            if let Some(draw) = area.continental_rankings.allocations.last() {
                for field in &draw.fields {
                    let competition = CompetitionId::Continental(field.tier.league_id());
                    let Some(id) = world.football_rules.edition(competition, draw.year) else {
                        continue;
                    };
                    if let Some(reason) = &field.deferred {
                        if self.deferred.insert(id) {
                            self.evidence.expected.remove(&id);
                            writeln!(self.events, "deferred\t{day}\t{id:?}\t{reason}").unwrap();
                        }
                        continue;
                    }
                    if field.confirmed.is_empty() || self.fields.contains_key(&id) {
                        continue;
                    }
                    let entrants: BTreeSet<_> = field.confirmed.iter().copied().collect();
                    if entrants.len() != field.places || entrants.len() != field.confirmed.len() {
                        self.evidence.fail(
                            self.seed,
                            day,
                            id,
                            format!(
                                "invalid club field expected={} entrants={:?}",
                                field.places, field.confirmed
                            ),
                        );
                    }
                    writeln!(self.events, "confirmed\t{day}\t{id:?}\t{entrants:?}").unwrap();
                    self.fields.insert(id, entrants);
                }
            }
            let c = &area.continental_competitions;
            for (tier, archives) in [
                (
                    CompetitionTier::ChampionsLeague,
                    &c.champions_league.archive,
                ),
                (CompetitionTier::EuropaLeague, &c.europa_league.archive),
                (
                    CompetitionTier::ConferenceLeague,
                    &c.conference_league.archive,
                ),
                (
                    CompetitionTier::CopaLibertadores,
                    &c.copa_libertadores.archive,
                ),
            ] {
                let mut years = BTreeSet::new();
                for cup in archives {
                    let competition = CompetitionId::Continental(tier.league_id());
                    let Some(id) = world.football_rules.edition(competition, cup.year) else {
                        continue;
                    };
                    if !years.insert(cup.year) {
                        self.evidence.fail(
                            self.seed,
                            day,
                            id,
                            format!("duplicate archive fixture=final champion={}", cup.champion),
                        );
                    }
                    if self.evidence.champion(self.seed, day, id, cup.champion) {
                        self.club_final(day, id, cup, world);
                    }
                }
            }
        }
    }

    fn club_final(
        &mut self,
        day: NaiveDate,
        id: EditionId,
        cup: &ContinentalArchive,
        world: &SimulatorData,
    ) {
        let final_rounds: Vec<_> = cup
            .rounds
            .iter()
            .filter(|(stage, _)| *stage == CompetitionStage::Final)
            .collect();
        let winner = final_rounds
            .first()
            .and_then(|(stage, ties)| KnockoutTie::final_result(stage, ties));
        let teams: Vec<_> = cup
            .groups
            .iter()
            .flat_map(|g| g.rows.iter().map(|r| r.team_id))
            .collect();
        let participants: BTreeSet<_> = teams.iter().copied().collect();
        if final_rounds.len() != 1
            || final_rounds[0].1.len() != 1
            || winner != Some((cup.champion, cup.runner_up))
            || cup.champion == cup.runner_up
            || !cup.settled
            || id.profile_version != cup.profile_version
            || !participants.contains(&cup.champion)
            || !participants.contains(&cup.runner_up)
            || participants.len() != teams.len()
            || self.fields.get(&id) != Some(&participants)
        {
            self.evidence.fail(self.seed,day,id,format!("club final fixture=final field={participants:?} champion={} runner={} settled={} winner={winner:?}",cup.champion,cup.runner_up,cup.settled));
        }
        for &(club, player) in cup.contributions.players.keys() {
            if club != cup.champion {
                continue;
            }
            let Some(p) = world.player(player) else {
                continue;
            };
            let count = p
                .happiness
                .recent_events
                .iter()
                .filter(|e| {
                    e.days_ago == 0
                        && e.event_type == HappinessEventType::TrophyWon
                        && e.context
                            .as_ref()
                            .and_then(|ctx| ctx.trophy_context.as_ref())
                            .and_then(|t| t.competition_id)
                            .map(CompetitionId::Continental)
                            == Some(id.competition)
                })
                .count();
            if count > 1 {
                self.evidence.fail(
                    self.seed,
                    day,
                    id,
                    format!(
                        "duplicate reward fixture=final player={player} club={club} count={count}"
                    ),
                );
            }
        }
        writeln!(
            self.events,
            "club_final\t{}\t{id:?}\t{}\t{}\t{}\t{:?}\t{:?}",
            cup.final_date, cup.year, cup.profile_version, cup.champion, cup.groups, cup.rounds
        )
        .unwrap();
    }

    fn valid_final(
        cup: &NationalTeamCompetition,
        champion: u32,
        entrants: &BTreeSet<u32>,
        world: &SimulatorData,
    ) -> bool {
        let routes: BTreeSet<_> = cup.qualified_teams.iter().copied().collect();
        let mut finals = cup
            .knockout
            .iter()
            .filter(|b| b.round == KnockoutRound::Final)
            .flat_map(|b| &b.fixtures);
        let Some(game) = finals.next() else {
            return false;
        };
        let winner = game
            .result
            .as_ref()
            .and_then(|r| r.winner(game.home_country_id, game.away_country_id));
        if finals.next().is_some()
            || winner != Some(champion)
            || &routes != entrants
            || routes.len() != cup.qualified_teams.len()
        {
            return false;
        }
        if cup.edition_id().association != AssociationId::Global {
            return true;
        }
        let qualified: Vec<_> = world
            .continents
            .iter()
            .flat_map(|area| &area.national_team_competitions.competitions)
            .chain(&world.global_competitions.feeder_playoffs)
            .filter(|c| c.edition_id() == cup.edition_id())
            .flat_map(|c| &c.qualified_teams)
            .copied()
            .collect();
        qualified.len() == entrants.len()
            && qualified.into_iter().collect::<BTreeSet<_>>() == *entrants
    }

    fn month(&mut self, day: NaiveDate, world: &SimulatorData) {
        let mut rows = 0;
        for country in world.continents.iter().flat_map(|a| &a.countries) {
            for club in &country.clubs {
                let b = &club.finance.balance;
                let ledger = &club.finance.registrations;
                let mut paid = BTreeMap::new();
                let mut entries = BTreeSet::new();
                let mut reconciled = true;
                for p in &ledger.payments {
                    let duplicate = !entries.insert((p.player, p.signed, p.clause, p.occurrence));
                    if duplicate || p.date > day {
                        reconciled = false;
                        self.evidence.problem(
                            self.seed,
                            day,
                            format!(
                                "registration payment club={} duplicate={duplicate} payment={p:?}",
                                club.id
                            ),
                        );
                    }
                    if !p.conditional {
                        *paid.entry((p.player, p.signed)).or_insert(0i64) += p.amount;
                    }
                }
                for cost in &ledger.purchases {
                    let instalments = paid
                        .get(&(cost.player, Some(cost.signed)))
                        .copied()
                        .unwrap_or(0);
                    let delta = cost.guaranteed - cost.upfront - instalments - cost.outstanding;
                    if delta != 0
                        || !(0..=cost.guaranteed).contains(&cost.book_value)
                        || (cost.disposal.is_some() && cost.book_value != 0)
                    {
                        reconciled = false;
                        let charges: Vec<_> = ledger
                            .payments
                            .iter()
                            .filter(|p| p.player == cost.player)
                            .collect();
                        self.evidence.problem(self.seed,day,format!(
                            "registration ledger imbalance club={} player={} signed={} paid_instalments={instalments} delta={delta} purchase={cost:?} player_payments={charges:?}",club.id,cost.player,cost.signed));
                    }
                }
                writeln!(
                    self.events,
                    "ledger\t{day}\t{}\t{}\t{}\t{}\t{reconciled}",
                    club.id,
                    ledger.purchases.len(),
                    entries.len(),
                    club.finance.outstanding_transfer_debt()
                )
                .unwrap();
                let team = club.teams.main();
                let league = team.and_then(|t| t.league_id);
                if let Some(old) = self.previous.insert(club.id, league)
                    && old != league
                {
                    writeln!(
                        self.events,
                        "exchange\t{day}\t{}\t{old:?}\t{league:?}",
                        club.id
                    )
                    .unwrap();
                }
                rows += club
                    .teams
                    .iter()
                    .map(|t| t.match_history.items().len())
                    .sum::<usize>();
                writeln!(
                    self.events,
                    "club\t{day}\t{}\t{league:?}\t{}\t{}\t{}\t{}\t{}",
                    club.id,
                    b.balance,
                    b.income,
                    b.outcome,
                    b.expense_amortization,
                    b.income_continental_prize
                )
                .unwrap();
            }
        }
        writeln!(
            self.events,
            "history\t{day}\t{rows}\t{}",
            self.evidence.seen.len()
        )
        .unwrap();
        self.events.flush().unwrap();
    }
    fn report_failure(&mut self, day: NaiveDate, report: &mut Report) {
        let dirty = !self.evidence.errors.is_empty();
        for message in self.evidence.errors.drain(..) {
            writeln!(self.events, "error\t{message}").unwrap();
        }
        if dirty {
            self.events.flush().unwrap();
        }
        if !self.reported
            && let Some(message) = &self.evidence.first
        {
            report.failure(day, 0, "football", message.clone());
            self.reported = true;
        }
    }
    pub fn close(&mut self, day: NaiveDate, report: &mut Report) {
        self.evidence.expired(self.seed, day);
        let decade = self.start.with_year(self.start.year() + 10).unwrap();
        self.evidence.cycle_check(self.seed, day, day >= decade);
        writeln!(
            self.events,
            "senior_global_cycles\t{}\t{:?}",
            self.evidence.global_cycles.len(),
            self.evidence.global_cycles
        )
        .unwrap();
        self.report_failure(day, report);
        self.events.flush().unwrap();
    }
}

#[test]
fn first_violation_names_seed_date_fixture_and_edition() {
    use simulator_core::{CompetitionId, RoundId};
    let day = NaiveDate::from_ymd_opt(2030, 7, 9).unwrap();
    let edition = EditionId {
        competition: CompetitionId::National(8),
        association: AssociationId::Global,
        level: TeamLevel::Senior,
        start_year: 2030,
        profile_version: 2,
    };
    let id = FixtureId {
        edition,
        round: RoundId::Knockout(2),
        leg: 1,
        home: ParticipantId::National(1),
        away: ParticipantId::National(2),
    };
    for fault in ["schedule", "registration", "missing_final"] {
        let mut evidence = Evidence::default();
        evidence.expected.insert(edition, day);
        evidence.check(11, day, id, fault != "registration");
        if fault == "schedule" {
            let mut other = id;
            other.away = ParticipantId::National(3);
            evidence.check(11, day, other, true);
        }
        evidence.expired(11, day.succ_opt().unwrap());
        let report = evidence.first.unwrap();
        for part in ["seed=11", "2030-07-09", "edition=", "fixture=", fault] {
            assert!(report.contains(part), "{report}");
        }
    }
}

#[test]
fn every_overdue_edition_is_recorded_once_even_after_the_first_ledger_failure() {
    let day = NaiveDate::from_ymd_opt(2029, 9, 1).unwrap();
    let cup = EditionId {
        competition: CompetitionId::Continental(4),
        association: AssociationId::Confederation(1),
        level: TeamLevel::Senior,
        start_year: 2028,
        profile_version: 2,
    };
    let league = EditionId {
        competition: CompetitionId::DomesticLeague(1),
        association: AssociationId::Domestic(3),
        ..cup
    };
    let mut evidence = Evidence::default();
    evidence.problem(17, day, "ledger imbalance club=7 player=1".into());
    evidence.expected.insert(cup, day);
    evidence.expected.insert(league, day);
    evidence.expired(17, day);
    assert_eq!(evidence.errors.len(), 1);
    for _ in 0..2 {
        evidence.expired(17, day.succ_opt().unwrap());
    }
    assert_eq!(evidence.errors.len(), 3);
    assert_eq!(evidence.first.as_ref(), evidence.errors.first());
    assert!(
        evidence.errors[1..]
            .iter()
            .all(|row| row.contains("missing_final"))
    );
    assert_eq!(evidence.overdue, BTreeSet::from([cup, league]));
}

#[test]
fn revisiting_an_archive_does_not_count_an_extra_cycle_or_hide_a_changed_winner() {
    let date = NaiveDate::from_ymd_opt(2036, 8, 1).unwrap();
    let first = EditionId {
        competition: CompetitionId::National(8),
        association: AssociationId::Global,
        level: TeamLevel::Senior,
        start_year: 2030,
        profile_version: 2,
    };
    let next = EditionId {
        start_year: 2034,
        ..first
    };
    let mut evidence = Evidence::default();
    for _ in 0..2 {
        if evidence.champion(53, date, first, 99) {
            evidence.global_cycles.insert(first);
        }
    }
    evidence.cycle_check(53, date, false);
    assert!(evidence.errors.is_empty());
    evidence.cycle_check(53, date, true);
    assert!(evidence.errors[0].contains("incomplete senior global cycles"));
    evidence.global_cycles.insert(next);
    evidence.cycle_check(53, date, true);
    assert_eq!(evidence.errors.len(), 1);
    assert!(!evidence.champion(53, date, first, 7));
    assert!(evidence.errors[1].contains("changed champion"));
}
