//! Both the owner's calendar and the borrower's selection can be in another
//! country. Account for the day's competitive results after the ordered drain.
use super::SimulatorData;
use crate::Team;
use crate::club::player::events::discipline::CompetitionFamily;
use crate::club::player::mind::access::campaign::CampaignDates;
use crate::league::SeasonCalendar;
use crate::r#match::MatchResult;
use chrono::NaiveDate;
use rayon::prelude::*;
use rustc_hash::FxHashMap;

#[derive(Clone, Copy)]
struct Fixture {
    family: CompetitionFamily,
    recorded: bool,
}

impl Team {
    fn campaign_on(
        &self,
        day: NaiveDate,
        calendar: SeasonCalendar,
        finished: bool,
        game: Option<Fixture>,
    ) -> Option<CampaignDates> {
        let year = calendar.season_of(day).opening_year;
        let mut dates = self.campaign;
        if dates.is_none() {
            // A loaded schedule can prove a match happened. It cannot prove
            // that an absent player was fit for it.
            for row in self.match_history.items().iter().filter(|r| {
                r.date.date() < day
                    && Some(r.league_id) == self.league_id
                    && calendar.season_of(r.date.date()).opening_year >= year - 1
            }) {
                let date = row.date.date();
                let opening = calendar.season_of(date).opening_year;
                if dates.is_none_or(|d| d.year < opening) {
                    dates = Some(CampaignDates::first(opening, date));
                }
                if let Some(run) = &mut dates {
                    run.played(date, false);
                }
            }
        }
        if let Some(game) = game {
            if dates.is_none_or(|d| d.year != year) {
                dates = Some(CampaignDates::first(year, day));
            }
            dates.as_mut()?.played(day, game.recorded);
        }
        let mut run = dates?;
        let more = self
            .fixture_window
            .next_after(day.succ_opt()?)
            .is_some_and(|next| calendar.season_of(next).opening_year == run.year);
        let close = calendar.playing_window(run.year as u16).1;
        if run.year < year || !more && (day >= close || finished) {
            run.closed = true;
        }
        Some(run)
    }
}

impl SimulatorData {
    pub(super) fn account_for_campaigns(&mut self, day: NaiveDate, games: &[MatchResult]) {
        let mut played = FxHashMap::default();
        for game in games.iter().filter(|g| !g.friendly) {
            for id in [game.home_team_id, game.away_team_id] {
                played.insert(id, (game.league_id, game.details.is_some()));
            }
        }
        let mut updates = FxHashMap::default();
        for country in self.continents.iter().flat_map(|area| &area.countries) {
            for club in &country.clubs {
                let Some(team) = club.teams.main() else {
                    continue;
                };
                let Some(league) = team.league_id.and_then(|id| country.league(id)) else {
                    continue;
                };
                let game = played.get(&team.id).map(|&(id, recorded)| Fixture {
                    recorded,
                    family: if country.league(id).is_some() {
                        CompetitionFamily::Domestic
                    } else {
                        CompetitionFamily::Continental
                    },
                });
                if team.campaign.is_some_and(|d| d.closed) && game.is_none() {
                    continue;
                }
                let calendar = league.settings.season_calendar();
                let finished = league.schedule.fully_played();
                if let Some(run) = team.campaign_on(day, calendar, finished, game)
                    && team.campaign != Some(run)
                {
                    updates.insert(club.id, (run, game));
                }
            }
        }
        if updates.is_empty() {
            return;
        }
        // A loanee can play in a different country from his owner. Finish
        // the calendar lookup first, then update each squad independently.
        self.continents
            .par_iter_mut()
            .flat_map(|area| area.countries.par_iter_mut())
            .flat_map(|country| country.clubs.par_iter_mut())
            .for_each(|club| {
                if let Some(&(run, _)) = updates.get(&club.id)
                    && let Some(main) = club.teams.main_mut()
                {
                    main.campaign = Some(run);
                }
                for team in &mut club.teams.teams {
                    for p in &mut team.players.players {
                        let owner = p
                            .contract_loan
                            .as_ref()
                            .map_or(club.id, |c| c.loan_from_club_id.unwrap_or(0));
                        let Some(&(run, game)) = updates.get(&owner) else {
                            continue;
                        };
                        let fit = !p.player_attributes.is_injured
                            && !p.player_attributes.is_banned
                            && !game.is_some_and(|g| p.is_suspended_in(g.family))
                            && !p.statuses.is_on_international_duty()
                            && !p.is_retired();
                        p.account_for_season(
                            owner,
                            day,
                            run,
                            fit,
                            game.is_some_and(|g| !g.recorded),
                        );
                    }
                }
            });
    }
}
