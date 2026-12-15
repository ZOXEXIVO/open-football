use super::{PlayerStatCompetitionKind as Kind, PlayerStatisticsHistory};
use crate::league::{League, Season, SeasonCalendar};
use crate::{Player, SimulatorData, Team, TeamInfo, TeamType};
use chrono::NaiveDate;
use rustc_hash::FxHashMap;

#[derive(Clone)]
pub(super) struct Side {
    pub main: String,
    pub kind: TeamType,
    pub info: TeamInfo,
    divisions: Vec<(u16, String, String)>,
    last: Option<u16>,
}

impl Side {
    pub fn division(&self, year: u16) -> (&str, &str) {
        if self.last.is_some_and(|last| year <= last)
            && let Some((_, slug, name)) = self.divisions.iter().rev().find(|(y, _, _)| *y <= year)
        {
            return (slug, name);
        }
        (&self.info.league_slug, &self.info.league_name)
    }
}

/// A single interval can have several squad and division stamps. Its effective
/// end comes from the move, independently of the original contract expiry.
#[derive(Clone, Debug)]
pub(super) struct Interval {
    pub borrower: String,
    pub owner: Option<String>,
    pub start: Option<NaiveDate>,
    pub end: Option<NaiveDate>,
    pub seq: Option<u32>,
}

#[derive(Default)]
pub(super) struct HistoryContext {
    pub sides: FxHashMap<String, Side>,
    pub calendars: FxHashMap<String, SeasonCalendar>,
    pub intervals: Vec<Interval>,
    pub current: Option<String>,
    pub known_current: bool,
    pub active_loan: bool,
}

impl HistoryContext {
    #[cfg(test)]
    pub fn add_test_team(&mut self, info: TeamInfo, main: &str, kind: TeamType) {
        self.sides.insert(
            info.slug.clone(),
            Side {
                main: main.into(),
                kind,
                info,
                divisions: Vec::new(),
                last: None,
            },
        );
    }

    pub fn recorded(history: &PlayerStatisticsHistory) -> Self {
        let mut context = Self::default();
        context
            .calendars
            .extend(history.registrations.calendars.iter().cloned());
        for event in &history.registrations.loans {
            context.intervals.push(Interval {
                borrower: event.borrower.slug.clone(),
                owner: Some(event.owner.clone()),
                start: Some(event.start),
                end: event.end,
                seq: Some(event.seq),
            });
        }
        context
    }

    pub fn for_player(player: &Player, current: Option<&Team>, data: &SimulatorData) -> Self {
        let history = &player.statistics_history;
        let mut context = Self::recorded(history);
        context.known_current = true;
        if let Some(team) = current {
            context.add_side(team, data);
            context.current = Some(context.identity(&team.slug).to_owned());
            if let Some(spell) = player.loan_spell_id(team.club_id) {
                context.active_loan = spell.started.is_none_or(|start| start <= data.date.date())
                    && data.date.date() <= spell.expires;
                context.contract(
                    data,
                    spell.borrower,
                    spell.owner,
                    spell.started,
                    (!context.active_loan).then_some(spell.expires),
                );
            }
        }
        for loan in &history.completed_loans {
            context.contract(
                data,
                loan.borrower_club_id,
                Some(loan.parent_club_id),
                loan.started,
                Some(loan.ended),
            );
        }
        for (slug, league) in history
            .season_ledger
            .iter()
            .map(|e| (&e.team_slug, &e.league_slug))
            .chain(history.items.iter().map(|e| (&e.team_slug, &e.league_slug)))
            .chain(
                history
                    .current
                    .iter()
                    .map(|e| (&e.team_slug, &e.league_slug)),
            )
            .chain(
                history
                    .current_secondary
                    .iter()
                    .map(|e| (&e.team_slug, &e.league_slug)),
            )
            .chain(history.registrations.loans.iter().flat_map(|l| {
                [
                    (&l.source.slug, &l.source.league_slug),
                    (&l.borrower.slug, &l.borrower.league_slug),
                ]
            }))
        {
            context.lookup(data, slug, league);
        }
        // A squad change can leave the closing registration and the
        // fielding side different, including after the spell is filed.
        for game in player
            .cup_statistics_by_competition
            .iter()
            .map(|s| &s.statistics)
            .chain(history.current_friendlies.iter().map(|s| &s.statistics))
            .chain([&player.friendly_statistics])
            .chain(
                history
                    .season_ledger
                    .iter()
                    .filter(|s| s.competition_kind == Kind::Friendly)
                    .map(|s| &s.statistics),
            )
            .filter_map(|stats| stats.fielding_side())
        {
            context.lookup(data, &game.side.slug, &game.side.league_slug);
        }
        context
    }

    fn lookup(&mut self, data: &SimulatorData, slug: &str, league: &str) {
        let Some(index) = data.indexes.as_ref().map(|i| &i.slug_indexes) else {
            return;
        };
        if !self.sides.contains_key(slug)
            && let Some(team) = index.get_team_by_slug(slug).and_then(|id| data.team(id))
        {
            self.add_side(team, data);
        }
        if !self.calendars.contains_key(league)
            && let Some(division) = index
                .get_league_by_slug(league)
                .and_then(|id| data.league(id))
        {
            self.add_league(division);
        }
    }

    fn add_league(&mut self, division: &League) {
        self.calendars
            .entry(division.slug.clone())
            .or_insert_with(|| division.settings.season_calendar());
    }

    fn add_side(&mut self, team: &Team, data: &SimulatorData) {
        if self.sides.contains_key(&team.slug) {
            return;
        }
        let main = data
            .club(team.club_id)
            .and_then(|club| club.teams.main())
            .unwrap_or(team);
        if team.slug != main.slug {
            self.add_side(main, data);
        }
        let mut info = team.history_info();
        if let Some(league) = team.league_id.and_then(|id| data.league(id)) {
            self.add_league(league);
            info.league_slug.clone_from(&league.slug);
            info.league_name.clone_from(&league.name);
        }
        let divisions = team
            .league_history
            .spells()
            .iter()
            .filter_map(|spell| {
                let league = data.league(spell.league_id)?;
                self.add_league(league);
                Some((
                    spell.season_start_year,
                    league.slug.clone(),
                    league.name.clone(),
                ))
            })
            .collect();
        self.sides.insert(
            team.slug.clone(),
            Side {
                main: main.slug.clone(),
                kind: team.team_type,
                info,
                divisions,
                last: team.league_history.last_recorded_season(),
            },
        );
    }

    fn contract(
        &mut self,
        data: &SimulatorData,
        borrower: u32,
        owner: Option<u32>,
        start: Option<NaiveDate>,
        end: Option<NaiveDate>,
    ) {
        let Some(team) = data.club(borrower).and_then(|club| club.teams.main()) else {
            return;
        };
        self.add_side(team, data);
        let owner = owner
            .and_then(|id| data.club(id))
            .and_then(|club| club.teams.main())
            .map(|t| {
                self.add_side(t, data);
                t.slug.clone()
            });
        if let Some(event) = self.intervals.iter_mut().rev().find(|event| {
            event.borrower == team.slug
                && (start.is_some() && start == event.start || start.is_none() && event.end == end)
        }) {
            event.owner = owner.or_else(|| event.owner.take());
            event.end = event.end.or(end);
        } else {
            self.intervals.push(Interval {
                borrower: team.slug.clone(),
                owner,
                start,
                end,
                seq: None,
            });
        }
    }

    pub fn identity<'a>(&'a self, slug: &'a str) -> &'a str {
        self.sides
            .get(slug)
            .filter(|s| !s.kind.is_own_team())
            .map_or(slug, |s| s.main.as_str())
    }

    pub fn club<'a>(&'a self, slug: &'a str) -> &'a str {
        self.sides.get(slug).map_or(slug, |s| s.main.as_str())
    }

    pub fn year(&self, league: &str, date: NaiveDate) -> u16 {
        self.calendars.get(league).map_or_else(
            || Season::from_date(date).start_year,
            |calendar| calendar.season_of(date).opening_year as u16,
        )
    }

    pub fn window(&self, league: &str, year: u16) -> (NaiveDate, NaiveDate) {
        self.calendars.get(league).map_or_else(
            || {
                let season = Season::new(year);
                (season.start_date(), season.end_date())
            },
            |calendar| calendar.playing_window(year),
        )
    }
}
