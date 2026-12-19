//! An independent ledger. Read registrations before the day's matches and
//! transfer tail. Join the actual fielding sides afterwards, including guests.
use super::Spell;
use chrono::NaiveDate;
use simulator_core::TeamType;
use simulator_core::league::SeasonCalendar;
use simulator_core::r#match::MatchResult;
use simulator_core::world::SimulatorData;
use std::collections::{BTreeMap, HashMap, HashSet};
mod follow;
mod trials;

type Day = NaiveDate;
type Side = (u32, TeamType, Option<u32>);

#[derive(Default)]
pub(super) struct Campaigns {
    people: HashMap<u32, Career>,
    seasons: BTreeMap<(u32, i32), Campaign>,
    calendars: HashMap<u32, SeasonCalendar>,
    sides: HashMap<u32, Side>,
    manual: HashSet<(u32, u32, Day)>,
}

#[derive(Default)]
struct Career {
    registered_side: Option<u32>,
    inactive: Option<bool>,
    spells: Vec<Ownership>,
    unavailable: Vec<Day>,
    away: Option<u32>,
    games: Vec<Game>,
    missing: Vec<Day>,
}

#[derive(Debug, Clone, Copy)]
struct Ownership {
    owner: u32,
    first: Day,
    last: Day,
    keeper: bool,
    route: &'static str,
}

#[derive(Default)]
struct Campaign {
    dates: Vec<Day>,
    closed: bool,
    missing: bool,
}

#[derive(Clone, Copy)]
struct Game {
    date: Day,
    club: u32,
    side: TeamType,
    start: bool,
    minutes: Option<u32>,
    loan: bool,
}

#[derive(Default, Debug, PartialEq)]
struct SeasonUse {
    first_team: usize,
    other: usize,
    youth: usize,
    available: usize,
    coverage: &'static str,
}

impl Career {
    fn registered(&mut self, day: Day, owner: u32, keeper: bool, fit: bool, route: &'static str) {
        if let Some(last) = self.spells.last_mut()
            && last.owner == owner
            && last.last.succ_opt() == Some(day)
        {
            last.last = day;
        } else {
            if let Some(last) = self.spells.last()
                && last.last.succ_opt() != Some(day)
            {
                self.missing.extend([last.last, day]);
            }
            self.spells.push(Ownership {
                owner,
                first: day,
                last: day,
                keeper,
                route,
            });
        }
        if !fit {
            self.unavailable.push(day);
        }
    }

    fn season(&self, spell: Ownership, season: &Campaign) -> Option<SeasonUse> {
        let first = *season.dates.first()?;
        let last = *season.dates.last()?;
        if spell.last < first || spell.first > last {
            return None;
        }
        let range = first.max(spell.first)..=last.min(spell.last);
        let mut usage = SeasonUse {
            available: season
                .dates
                .iter()
                .filter(|d| range.contains(d) && self.unavailable.binary_search(d).is_err())
                .count(),
            coverage: if season.missing || self.missing.iter().any(|d| range.contains(d)) {
                "unknown"
            } else if !season.closed || spell.first > first || spell.last < last {
                "partial"
            } else {
                "complete"
            },
            ..Default::default()
        };
        for game in self.games.iter().filter(|g| range.contains(&g.date)) {
            if game.side == TeamType::Main {
                usage.first_team += 1;
            } else if game.side.is_youth() {
                usage.youth += 1;
            } else {
                usage.other += 1;
            }
        }
        Some(usage)
    }
}

impl Campaigns {
    pub fn arrival(&mut self, player: u32, owner: u32, day: Day, manual: bool) {
        if manual {
            self.manual.insert((player, owner, day));
        }
    }

    pub fn snapshot(&mut self, world: &SimulatorData, opening: bool) {
        let day = world.date.date();
        for country in world.continents.iter().flat_map(|area| &area.countries) {
            for club in &country.clubs {
                if let Some(league) = country.club_league(club.id) {
                    let calendar = league.settings.season_calendar();
                    self.calendars.insert(club.id, calendar);
                    let year = calendar.season_of(day).opening_year;
                    if let Some(c) = self.seasons.get_mut(&(club.id, year - 1)) {
                        c.closed = true;
                    }
                }
                for team in club.teams.iter() {
                    self.sides
                        .insert(team.id, (club.id, team.team_type, team.league_id));
                    for p in team.players.iter() {
                        let owner = p
                            .contract_loan
                            .as_ref()
                            .map_or(club.id, |c| c.loan_from_club_id.unwrap_or(0));
                        let fit = !p.player_attributes.is_injured
                            && !p.player_attributes.is_banned
                            && !p.is_suspended_in(team.fixture_window.next_family(day))
                            && !p.statuses.is_on_international_duty()
                            && !p.is_retired();
                        let route = if self.manual.contains(&(p.id, owner, day)) {
                            "manual"
                        } else if opening {
                            "initial"
                        } else if self
                            .manual
                            .contains(&(p.id, owner, day.pred_opt().unwrap()))
                        {
                            "manual"
                        } else {
                            "automatic"
                        };
                        let career = self.people.entry(p.id).or_default();
                        let home = p.mind.career.history.home;
                        let inactive = (home.team == team.id)
                            .then_some(home.fixtures)
                            .flatten()
                            .map(|n| n == 0);
                        if career.registered_side != Some(team.id) || career.inactive != inactive {
                            println!(
                                "programme {day} {} {owner} {} {:?} {inactive:?} {route}",
                                p.id, team.id, team.team_type
                            );
                            career.registered_side = Some(team.id);
                            career.inactive = inactive;
                        }
                        career.away = p.is_on_loan().then_some(club.id);
                        if owner == 0 {
                            career.missing.push(day);
                        }
                        career.registered(day, owner, p.position().is_goalkeeper(), fit, route);
                    }
                }
            }
        }
        for p in &world.free_agents {
            self.people.entry(p.id).or_default().registered(
                day,
                0,
                p.position().is_goalkeeper(),
                false,
                "free",
            );
        }
    }

    pub fn results(
        &mut self,
        day: Day,
        games: &[MatchResult],
        active: &mut HashMap<(u32, u32), Spell>,
    ) {
        let mut seen = HashSet::new();
        for game in games {
            if !seen.insert((
                &game.id,
                game.league_id,
                game.home_team_id,
                game.away_team_id,
            )) {
                continue;
            }
            for team in [game.home_team_id, game.away_team_id] {
                let Some(&(club, side, league)) = self.sides.get(&team) else {
                    continue;
                };
                if game.friendly && !(side.is_youth() && league == Some(game.league_id)) {
                    continue;
                }
                let sheet = game.details.as_ref().and_then(|raw| {
                    [&raw.left_team_players, &raw.right_team_players]
                        .into_iter()
                        .find(|s| s.team_id == team)
                        .map(|s| (raw, s))
                });
                if side == TeamType::Main
                    && let Some(calendar) = self.calendars.get(&club)
                {
                    let year = calendar.season_of(day).opening_year;
                    let season = self.seasons.entry((club, year)).or_default();
                    println!(
                        "main_game {day} {club} {} {}",
                        game.league_id,
                        sheet.is_some()
                    );
                    season.dates.push(day);
                    season.missing |= sheet.is_none();
                }
                if side == TeamType::Main && sheet.is_none_or(|(_, s)| s.selection.observation == 0)
                {
                    for (&(borrower, _), spell) in active.iter_mut() {
                        if borrower == club {
                            spell.missed();
                        }
                    }
                }
                let Some((raw, sheet)) = sheet else {
                    if side == TeamType::Main {
                        for career in self.people.values_mut() {
                            if career.spells.last().is_some_and(|s| {
                                s.last == day && (s.owner == club || career.away == Some(club))
                            }) {
                                career.missing.push(day);
                            }
                        }
                    }
                    continue;
                };
                for &player in sheet.main.iter().chain(&sheet.substitutes_used) {
                    let career = self.people.entry(player).or_default();
                    let loan = career.away == Some(club);
                    if career.registered_side.is_some_and(|id| id != team) {
                        println!(
                            "guest {day} {player} {club} {team} {side:?} {}",
                            game.league_id
                        );
                    }
                    if side == TeamType::Main {
                        let starter = sheet.main.contains(&player);
                        let minutes = raw
                            .player_stats
                            .get(&player)
                            .map_or(-1, |s| i64::from(s.minutes_played));
                        println!("field {day} {player} {club} {loan} {starter} {minutes}");
                    }
                    career.games.push(Game {
                        date: day,
                        club,
                        side,
                        start: sheet.main.contains(&player),
                        loan,
                        minutes: raw
                            .player_stats
                            .get(&player)
                            .map(|s| u32::from(s.minutes_played)),
                    });
                }
            }
        }
    }

    pub fn report(&self) {
        let mut players: Vec<_> = self.people.keys().copied().collect();
        players.sort_unstable();
        for player in players {
            let career = &self.people[&player];
            // An unused senior can already have played for a reserve or
            // youth side. Keep the first recorded game at any level too.
            if let Some(first) = career.games.first() {
                println!(
                    "first_game {} {player} {} {:?}",
                    first.date, first.club, first.side
                );
            }
            for &spell in &career.spells {
                let owner = spell.owner;
                if owner == 0 {
                    continue;
                }
                for (&(_, year), season) in
                    self.seasons.range((owner, i32::MIN)..=(owner, i32::MAX))
                {
                    let Some(u) = career.season(spell, season) else {
                        continue;
                    };
                    println!(
                        "campaign {year} {owner} {player} {} {} {} {} {} {} {} {} {} {} {} {}",
                        spell.first,
                        spell.last,
                        spell.keeper,
                        spell.route,
                        season.dates[0],
                        season.dates.last().unwrap(),
                        u.coverage,
                        season.dates.len(),
                        u.available,
                        u.first_team,
                        u.other,
                        u.youth
                    );
                    if u.coverage == "complete" && u.first_team == 0 {
                        self.follow("follow", player, owner, year, career);
                    }
                    for game in career.games.iter().filter(|g| {
                        g.side == TeamType::Main
                            && (spell.first..=spell.last).contains(&g.date)
                            && (season.dates[0]..=*season.dates.last().unwrap()).contains(&g.date)
                    }) {
                        println!(
                            "appearance {} {player} {owner} {} {} {} {:?}",
                            game.date, game.club, game.loan, game.start, game.minutes
                        );
                    }
                }
            }
            for spell in &career.spells {
                println!(
                    "tenure {player} {} {} {} {}",
                    spell.owner, spell.first, spell.last, spell.route
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Duration;

    #[test]
    fn coverage_does_not_depend_on_an_advertisement_or_review() {
        let day = Day::from_ymd_opt(2026, 8, 8).unwrap();
        let mut season = Campaign {
            closed: true,
            ..Default::default()
        };
        let mut idle = Career::default();
        let mut injured = Career::default();
        for i in 0..210 {
            let date = day + Duration::days(i);
            idle.registered(date, 1, true, true, "manual");
            injured.registered(date, 1, false, false, "automatic");
            if i % 7 == 0 {
                season.dates.push(date)
            }
        }
        let full = idle.spells[0];
        let usage = idle.season(full, &season).unwrap();
        assert_eq!(
            (usage.coverage, usage.available, usage.first_team),
            ("complete", 30, 0)
        );
        assert_eq!(
            injured
                .season(injured.spells[0], &season)
                .unwrap()
                .available,
            0
        );
        let january = Ownership {
            first: day + Duration::days(155),
            ..full
        };
        assert_eq!(idle.season(january, &season).unwrap().coverage, "partial");
        for &date in &season.dates {
            idle.games.push(Game {
                date,
                club: 1,
                side: TeamType::U18,
                start: true,
                minutes: Some(90),
                loan: false,
            });
        }
        let usage = idle.season(full, &season).unwrap();
        assert_eq!((usage.youth, usage.first_team), (30, 0));
        season.missing = true;
        assert_eq!(idle.season(full, &season).unwrap().coverage, "unknown");
    }
}
