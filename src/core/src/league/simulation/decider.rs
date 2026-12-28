use crate::league::schedule::cup::CupCalendar;
use crate::league::{FixtureRest, KickoffClock, League, ScheduleItem, ScheduleTour};
use crate::r#match::MatchResult;
use chrono::{Duration, NaiveDate};

/// A separate knockout fixture deciding an otherwise tied league place.
#[derive(Clone, Debug)]
pub struct TableDecider {
    pub fixture: String,
    pub round: u8,
    pub places_above: usize,
}

impl League {
    pub(crate) fn accept_result(&mut self, result: &MatchResult) -> bool {
        if self
            .schedule
            .tours
            .iter()
            .flat_map(|t| &t.items)
            .any(|game| game.id == result.id && game.result.is_some())
        {
            return false;
        }
        if let Some(decider) = self.deciders.iter().find(|d| d.fixture == result.id) {
            return self.table.decide(decider.places_above, &result.score);
        }
        true
    }

    pub(crate) fn schedule_decider(&mut self, day: NaiveDate) {
        if self.friendly
            || self.is_cup
            || self.pending_points_case()
            || !self.schedule.fully_played()
        {
            return;
        }
        let Some((places_above, (home, away))) = self
            .table_lines()
            .into_iter()
            .filter(|line| line.places_above != 1 || !self.playoff_crowned(&[]))
            .find_map(|line| {
                self.table
                    .decider(line.places_above)
                    .map(|teams| (line.places_above, teams))
            })
        else {
            return;
        };
        let date = CupCalendar::next_midweek(day + Duration::days(FixtureRest::MIN_REST_DAYS));
        let item = ScheduleItem::new(
            self.id,
            self.slug.clone(),
            home,
            away,
            KickoffClock::at(date, self.competition_level(), 0),
            None,
        );
        self.deciders.push(TableDecider {
            fixture: item.id.clone(),
            round: (self.deciders.len() + 1) as u8,
            places_above,
        });
        self.schedule.tours.push(ScheduleTour {
            num: (self.schedule.tours.len() + 1) as u8,
            items: vec![item],
        });
    }
}
