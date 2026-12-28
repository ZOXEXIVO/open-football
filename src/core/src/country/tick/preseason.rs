use crate::league::{LeagueCollection, SeasonPhase};
use crate::{Country, Team};
use chrono::NaiveDate;

impl Country {
    pub(crate) fn team_phase(
        leagues: &LeagueCollection,
        team: &Team,
        today: NaiveDate,
    ) -> Option<SeasonPhase> {
        let id = team.league_id?;
        let league = leagues.leagues.iter().find(|l| l.id == id)?;
        let window = &team.fixture_window;
        let next = if window.previous_before(today) == Some(today) {
            Some(today)
        } else {
            window.next_after(today)
        };
        Some(SeasonPhase::for_campaign(&league.settings, today, next))
    }

    /// Local preseason camps stop for a club still preparing for a final.
    pub(crate) fn on_preseason_activities(&mut self, today: NaiveDate) {
        for club in &mut self.clubs {
            let main = club
                .teams
                .main()
                .and_then(|team| Self::team_phase(&self.leagues, team, today));
            let training_quality = club.facilities.training.multiplier();
            for team in &mut club.teams.teams {
                if Self::team_phase(&self.leagues, team, today).or(main)
                    != Some(SeasonPhase::PreSeason)
                {
                    continue;
                }
                for player in &mut team.players.players {
                    player.on_offseason_camp_day(training_quality);
                }
            }
        }
    }
}
