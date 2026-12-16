use chrono::NaiveDate;
use simulator_core::r#match::MatchResult;
use simulator_core::r#match::squad::selection::observation::{SelectionObserver, SelectionPool};
use simulator_core::{Person, TeamType};
use std::collections::HashMap;
use std::mem::take;
use std::sync::Mutex;

#[derive(Default)]
pub(super) struct Spell {
    pub start: NaiveDate,
    eligible: u32,
    appearances: u32,
    starts: u32,
    minutes: u64,
    junior: u64,
    missing: u32,
    injured: u32,
    first: Option<NaiveDate>,
}
impl Spell {
    pub fn new(start: NaiveDate) -> Self {
        Self {
            start,
            ..Default::default()
        }
    }
    pub fn print(&self, club: u32, player: u32, day: NaiveDate, closed: bool) {
        println!(
            "usage {} {player} {club} {day} {closed} {} {} {} {} {} {} {:?} {}",
            self.start,
            self.eligible,
            self.appearances,
            self.starts,
            self.minutes,
            self.junior,
            self.missing,
            self.first,
            self.injured
        );
    }
}
struct Sheet {
    club: u32,
    main: bool,
    loans: Vec<u32>,
    injured: Vec<u32>,
    young: Vec<u32>,
    youth_league: Option<u32>,
    residents: Vec<u32>,
    guests: Vec<(u32, bool)>,
}
#[derive(Default)]
pub(super) struct Sheets(Mutex<Vec<Sheet>>);
impl SelectionObserver for Sheets {
    fn selected(&self, pool: SelectionPool<'_>) -> u64 {
        let youth_league = pool
            .team
            .league_id
            .filter(|_| pool.team.team_type.is_youth());
        if pool.context.is_friendly && youth_league.is_none() {
            return 0;
        }
        let club = pool.team.club_id;
        let mut sheets = self.0.lock().unwrap();
        sheets.push(Sheet {
            club,
            injured: pool
                .team
                .players
                .iter()
                .filter(|p| p.is_loaned_in_at(club) && p.player_attributes.is_injured)
                .map(|p| p.id)
                .collect(),
            main: pool.team.team_type == TeamType::Main,
            youth_league,
            residents: if youth_league.is_some() {
                pool.team.players.iter().map(|p| p.id).collect()
            } else {
                Vec::new()
            },
            guests: pool
                .available
                .iter()
                .filter(|p| pool.context.development_guest_ids.contains(&p.id))
                .map(|p| (p.id, p.position().is_goalkeeper()))
                .collect(),
            loans: pool
                .available
                .iter()
                .filter(|p| p.is_loaned_in_at(club))
                .map(|p| p.id)
                .collect(),
            young: pool
                .available
                .iter()
                .filter(|p| p.age(pool.context.date) <= 21 && !p.is_on_loan())
                .map(|p| p.id)
                .collect(),
        });
        sheets.len() as u64
    }
}
impl Sheets {
    /// League match records also cover the youth games outside the loan census.
    fn guest_starts(day: NaiveDate, games: &[MatchResult], sheets: &[Sheet]) {
        let mut sides = HashMap::<u32, usize>::new();
        for raw in games.iter().filter_map(|g| g.details.as_ref()) {
            for side in [&raw.left_team_players, &raw.right_team_players] {
                for &id in side.main.iter().chain(&side.substitutes_used) {
                    *sides.entry(id).or_default() += 1;
                }
            }
        }
        for game in games {
            let Some(raw) = &game.details else { continue };
            for side in [&raw.left_team_players, &raw.right_team_players] {
                let Some(idx) = side.selection.observation.checked_sub(1) else {
                    continue;
                };
                let sheet = &sheets[idx as usize];
                if sheet.youth_league != Some(game.league_id) {
                    continue;
                }
                let resident = side
                    .main
                    .iter()
                    .filter(|id| sheet.residents.contains(id))
                    .count();
                let mut starts = 0;
                let mut keeper = 0;
                let mut minutes = 0;
                let mut repeated = 0;
                for &(id, gloves) in &sheet.guests {
                    if side.main.contains(&id) {
                        starts += 1;
                        keeper += usize::from(gloves);
                        repeated += usize::from(sides.get(&id) != Some(&1));
                        minutes += raw
                            .player_stats
                            .get(&id)
                            .map_or(0, |s| u32::from(s.minutes_played));
                    }
                }
                println!(
                    "development {day} {} {} {} {} {resident} {starts} {keeper} {minutes} {repeated}",
                    sheet.club,
                    side.team_id,
                    side.main.len(),
                    sheet.guests.len()
                );
            }
        }
    }

    pub fn games(
        &self,
        day: NaiveDate,
        games: &[MatchResult],
        active: &mut HashMap<(u32, u32), Spell>,
    ) {
        let sheets = take(&mut *self.0.lock().unwrap());
        Self::guest_starts(day, games, &sheets);
        for game in games.iter().filter(|g| !g.friendly) {
            let Some(raw) = &game.details else {
                println!("missing {day} {} {}", game.home_team_id, game.away_team_id);
                continue;
            };
            for side in [&raw.left_team_players, &raw.right_team_players] {
                let Some(idx) = side.selection.observation.checked_sub(1) else {
                    continue;
                };
                let sheet = &sheets[idx as usize];
                if sheet.main {
                    for &id in &sheet.injured {
                        if let Some(spell) = active.get_mut(&(sheet.club, id)) {
                            spell.injured += 1;
                        }
                    }
                    let youth: u64 = sheet
                        .young
                        .iter()
                        .filter_map(|id| raw.player_stats.get(id))
                        .map(|s| u64::from(s.minutes_played))
                        .sum();
                    println!("youth {day} {} {youth}", sheet.club);
                }
                for &id in &sheet.loans {
                    let Some(spell) = active.get_mut(&(sheet.club, id)) else {
                        continue;
                    };
                    if sheet.main {
                        spell.eligible += 1;
                    }
                    let started = side.main.contains(&id);
                    let Some(stats) = raw.player_stats.get(&id) else {
                        if started || side.substitutes_used.contains(&id) {
                            spell.missing += 1;
                        }
                        continue;
                    };
                    let minutes = u64::from(stats.minutes_played);
                    if !sheet.main {
                        spell.junior += minutes;
                        continue;
                    }
                    spell.minutes += minutes;
                    spell.starts += u32::from(started);
                    if minutes > 0 {
                        spell.first.get_or_insert(day);
                        spell.appearances += 1;
                    }
                }
            }
        }
    }
}
