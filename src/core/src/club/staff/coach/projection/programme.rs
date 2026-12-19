use super::ShareClimate;
use crate::club::staff::CoachProfile;
use crate::club::staff::perception::SeniorRole;
use crate::club::team::ClubWeek;
use crate::r#match::squad::selection::FixtureRoom;
use crate::r#match::squad::selection::helpers::PlayerAvailability;
use crate::r#match::squad::selection::model::CoachSelectionTendencies;
use crate::{Country, Player, PlayerClubContract, Team, TeamType};
use chrono::{Days, NaiveDate};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct LoanAccess {
    pub assessed: NaiveDate,
    pub fit: NaiveDate,
    pub parent_team: Option<u32>,
    pub misses_opener: bool,
    pub developmental: bool,
    /// The keeper coach can use even a short first-team appearance.
    /// A B team's league match still belongs to the reserve record.
    pub first_team_minutes: bool,
    pub private: bool,
    /// Two separately witnessed drills can support a longer forecast.
    /// The recruit still needs a handover to the signing coach.
    pub confirmed: bool,
}

impl LoanAccess {
    pub fn read(p: &Player, date: NaiveDate) -> Self {
        let health = &p.player_attributes;
        let recovery = health.days_until_available();
        let fit = if recovery == 0 && health.is_injured {
            NaiveDate::MAX
        } else {
            date.checked_add_days(Days::new(u64::from(recovery)))
                .unwrap_or(NaiveDate::MAX)
        };
        Self {
            assessed: date,
            fit,
            parent_team: None,
            // A known suspension, call-up or failed condition check rules
            // out the next game. Injuries have a separate recovery date.
            misses_opener: health.is_banned
                || (!health.is_injured && !PlayerAvailability::is_available(p, false)),
            // The same admission rule applies to older players still in
            // development. Carry only the gate, never a parent's rating.
            developmental: SeniorRole::developmental(p, date),
            first_team_minutes: p.career_appearance_evidence().any(|a| {
                a.appearances > 0
                    && a.minutes != Some(0)
                    && a.context.team_type.is_none_or(|t| t == TeamType::Main)
                    && a.context.date.is_some_and(|d| d <= date)
            }),
            private: false,
            confirmed: false,
        }
    }

    pub fn eligible(self, programme: &LoanProgramme, game: &Opportunity, index: usize) -> bool {
        !game.registration_closed
            && (self.parent_team.is_none() || self.parent_team != game.opponent)
            && !(index == 0 && self.misses_opener)
            && (self.fit - programme.today).num_days() <= i64::from(game.day)
    }

    pub fn supported(self, today: NaiveDate, day: u16) -> bool {
        !self.private
            || self.confirmed
            || (today - self.assessed).num_days() + i64::from(day)
                <= PlayerClubContract::ARRIVAL_DAYS
    }
}

/// One competitive date, even if it is in both the league and the short window.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Opportunity {
    pub day: u16,
    pub pressure: f32,
    pub opponent: Option<u32>,
    pub registration_closed: bool,
}

#[derive(Default)]
pub(crate) struct LoanProgramme {
    pub today: NaiveDate,
    pub dates: Vec<Opportunity>,
    /// A full double round robin can be known before any kick-offs are drawn.
    pub undated: u16,
    pub published: bool,
}

impl LoanProgramme {
    pub fn read(
        country: &Country,
        team: &Team,
        today: NaiveDate,
        start: NaiveDate,
        end: NaiveDate,
    ) -> Self {
        let league = team
            .league_id
            .and_then(|id| country.league(id))
            .filter(|l| !l.friendly);
        let mut dates = BTreeMap::new();
        let mut published = false;
        for competition in league
            .into_iter()
            .chain(country.domestic_cup.as_ref().map(|c| &c.league))
        {
            if competition.friendly {
                continue;
            }
            for game in competition.schedule.tours.iter().flat_map(|t| &t.items) {
                let opponent = if game.home_team_id == team.id {
                    game.away_team_id
                } else if game.away_team_id == team.id {
                    game.home_team_id
                } else {
                    continue;
                };
                let day = game.date.date();
                if Some(competition.id) == team.league_id
                    && competition.settings.next_season_end(day)
                        == competition.settings.next_season_end(start)
                {
                    published = true;
                }
                if game.result.is_none() && start < day && day < end {
                    dates.insert(day, (0.7, Some(opponent), false));
                }
            }
        }
        let window = &team.fixture_window;
        for (run, continental) in [(&window.domestic, false), (&window.continental, true)] {
            for f in &run.upcoming {
                if start < f.date && f.date < end {
                    dates
                        .entry(f.date)
                        .or_insert((f.importance, None, continental))
                        .0 = f.importance;
                }
            }
        }
        let schedule: Vec<_> = dates.into_iter().collect();
        let coach = CoachProfile::from_staff(team.staffs.head_coach());
        let policy = CoachSelectionTendencies::from_profile(&coach, None);
        let closed = country
            .club(team.club_id)
            .is_some_and(|c| c.continental_squads.open_to_signing() == Some(false));
        let dates = schedule
            .iter()
            .enumerate()
            .map(|(index, &(date, (importance, opponent, continental)))| {
                let previous = index.checked_sub(1).map(|i| schedule[i].0);
                let next = schedule.get(index + 1);
                let week = ClubWeek {
                    since_last: previous
                        .map(|d| (date - d).num_days())
                        .or_else(|| window.week(date).since_last),
                    to_next: next.map(|(d, _)| (*d - date).num_days()),
                    next_importance: next.map_or(0.0, |(_, (stakes, _, _))| *stakes),
                };
                Opportunity {
                    day: (date - today).num_days().clamp(0, i64::from(u16::MAX)) as u16,
                    pressure: 1.0 - FixtureRoom::of(importance, &week, &policy),
                    opponent,
                    registration_closed: continental && closed,
                }
            })
            .collect::<Vec<_>>();
        let supported = Self::preseason(country, team, start, end).unwrap_or_default();
        Self {
            today,
            undated: supported.saturating_sub(dates.len() as u16),
            dates,
            published,
        }
    }

    // Unpublished schedules retain the workload estimate for initial market
    // screening. A specific loan duty always needs the supported count.
    pub fn workload(&self, start: NaiveDate, end: NaiveDate, climate: &ShareClimate) -> f32 {
        if self.published || self.count() > 0 {
            f32::from(self.count())
        } else {
            (end - start).num_days().max(0) as f32 / 7.0 * climate.fixtures_per_week
        }
    }

    pub fn count(&self) -> u16 {
        self.undated.saturating_add(self.dates.len() as u16)
    }
    /// Before the draw a full season in a home-and-away league already
    /// carries two games per opponent. No dates can yet be allocated to
    /// shorter spells, and no cup progression is implied.
    fn preseason(country: &Country, team: &Team, start: NaiveDate, end: NaiveDate) -> Option<u16> {
        let league = country.league(team.league_id?)?;
        if league.friendly
            || league.is_cup
            || league.settings.split_season
            || league.settings.next_season_end(start)? != end
        {
            return None;
        }
        let calendar = league.settings.season_calendar();
        let (open, _) = calendar.playing_window(calendar.season_of(end).opening_year as u16);
        if start >= open
            || league
                .schedule
                .tours
                .iter()
                .flat_map(|t| &t.items)
                .any(|g| {
                    let day = g.date.date();
                    open <= day && day <= end
                })
        {
            return None;
        }
        let opponents = country
            .clubs
            .iter()
            .filter_map(|club| club.teams.main())
            .filter(|t| t.id != team.id && t.league_id == Some(league.id))
            .count();
        Some((opponents * 2) as u16)
    }
}
