use super::BoardPressure;
use crate::Club;
use crate::r#match::{CompetitionKind, FixtureContext};
use chrono::NaiveDate;
use rustc_hash::FxHashMap;

#[derive(Clone, Copy, Debug)]
pub struct SportingRivalry {
    pub intensity: f32,
    pub date: NaiveDate,
}

impl SportingRivalry {
    fn intensity(self, date: NaiveDate) -> f32 {
        self.intensity * 0.5_f32.powf((date - self.date).num_days().max(0) as f32 / 365.0)
    }
}

#[derive(Clone, Debug, Default)]
pub struct Rivalries {
    pub contests: FxHashMap<u32, SportingRivalry>,
}

impl Rivalries {
    pub fn intensity(&self, rival: u32, date: NaiveDate) -> f32 {
        self.contests.get(&rival).map_or(0.0, |s| s.intensity(date))
    }

    pub fn contest(&mut self, rival: u32, date: NaiveDate, importance: f32) {
        let intensity = (self.intensity(rival, date) + 0.4 * importance).min(1.0);
        self.contests
            .insert(rival, SportingRivalry { intensity, date });
    }

    pub fn between(home: &Club, away: &Club, date: NaiveDate) -> f32 {
        let shared_city =
            home.location.city_id > 0 && home.location.city_id == away.location.city_id;
        let local = if home.is_rival(away.id) || away.is_rival(home.id) {
            1.0
        } else if shared_city {
            0.7
        } else {
            0.0_f32
        };
        local
            .max(home.board.rivalries.intensity(away.id, date))
            .max(away.board.rivalries.intensity(home.id, date))
    }
}

#[derive(Clone, Copy)]
pub(crate) struct SupporterResult {
    pub home: bool,
    pub strength_gap: f32,
    pub result: i8,
    pub cup_ambition: bool,
}

impl BoardPressure {
    pub(crate) fn fixture(&mut self, fixture: FixtureContext, view: SupporterResult) {
        let venue = if fixture.neutral {
            0.0
        } else if view.home {
            1.0
        } else {
            -1.0
        };
        let expected = (view.strength_gap * 1.6 + venue * 0.15).clamp(-1.0, 1.0);
        let upset = (expected - f32::from(view.result)) * 4.0;
        let derby = -f32::from(view.result) * fixture.rivalry * 14.0;
        let cup = if matches!(fixture.competition, CompetitionKind::DomesticCup)
            && fixture.knockout
            && view.result < 0
        {
            if view.cup_ambition { 13.0 } else { 4.0 }
        } else {
            0.0
        };
        let reaction = (upset + derby + cup).round() as i16;
        Self::apply_signed(&mut self.supporter_pressure, reaction);
        Self::apply_signed(&mut self.media_pressure, reaction / 2);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::club::board::{OwnershipType, SupporterEvent};
    use chrono::Duration;
    #[test]
    fn rivalry_is_costlier_than_a_comparable_defeat_and_sporting_interest_decays() {
        let date = NaiveDate::from_ymd_opt(2027, 3, 1).unwrap();
        let fixture = FixtureContext::new("x", date, CompetitionKind::League, false);
        let loss = SupporterResult {
            home: false,
            strength_gap: 0.0,
            result: -1,
            cup_ambition: false,
        };
        let mut derby = BoardPressure::default();
        let mut ordinary = BoardPressure::default();
        derby.fixture(fixture.with_rivalry(1.0), loss);
        ordinary.fixture(fixture, loss);
        assert!(derby.supporter_pressure > ordinary.supporter_pressure);
        derby.story(SupporterEvent::InRelegationZone, true);
        let hit = derby.supporter_pressure;
        derby.story(SupporterEvent::InRelegationZone, true);
        assert_eq!(derby.supporter_pressure, hit);
        assert!(
            derby.confidence_drag(OwnershipType::MemberOwned)
                > derby.confidence_drag(OwnershipType::Consortium)
        );
        let mut rivalry = Rivalries::default();
        rivalry.contest(7, date, 1.0);
        rivalry.contest(7, date + Duration::days(60), 1.0);
        assert!(rivalry.intensity(7, date + Duration::days(60)) > 0.6);
        assert!(rivalry.intensity(7, date + Duration::days(790)) < 0.25);
    }
}
