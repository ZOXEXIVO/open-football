//! Personal ambitions survive a change of priority. A review names only
//! one leading reason and the route it would displace.
use super::objective::OfferPriority;
use super::{EpochDay, GoalKind, MindClock, MindSituation};
use crate::{Player, PlayerPositionType};
use chrono::NaiveDate;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ambition {
    FavouriteDebut,
    InternationalSelection,
    Captaincy,
    Legacy,
    ContinentalFootball,
    Reunion,
    Return,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Ambitions {
    pub favourite: u32,
    pub debut: Option<EpochDay>,
    pub first_captaincy: Option<EpochDay>,
    pub distinction: Option<(u32, EpochDay)>,
    pub first_continental: Option<EpochDay>,
    pub former: u32,
    pub leadership: f32,
    pub legacy: f32,
    pub continental: f32,
    pub attachment: f32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TradeOff {
    pub leading: Option<Ambition>,
    pub displaced: Option<Ambition>,
    pub value: f32,
}

pub(crate) struct Opportunity {
    pub club: u32,
    pub priority: Option<OfferPriority>,
    pub start_share: f32,
    pub available: Option<NaiveDate>,
    pub position: Option<PlayerPositionType>,
    pub continental: bool,
    pub reunion: f32,
}

impl Ambitions {
    pub(crate) fn compare(self, route: Opportunity) -> TradeOff {
        let share = route.start_share.clamp(0.0, 1.0);
        let role = (share / 0.6).min(1.0);
        let mut scores = [(Ambition::FavouriteDebut, 0.0); 7];
        let favourite = self.favourite != 0 && route.club == self.favourite && self.debut.is_none();
        if favourite {
            scores[0].1 = 0.22 * role;
        }
        if let Some(OfferPriority::BeforeSelection { on, position }) = route.priority {
            let in_time = route.available.is_some_and(|d| d < on);
            let relevant = position.is_none() || route.position == position;
            if relevant && in_time {
                scores[1] = (Ambition::InternationalSelection, 0.6 * (share - 0.4));
            }
        }
        scores[2] = (Ambition::Captaincy, -self.leadership);
        scores[3] = (Ambition::Legacy, -self.legacy);
        if route.continental && self.first_continental.is_none() {
            scores[4] = (Ambition::ContinentalFootball, self.continental * role);
        }
        scores[5] = (Ambition::Reunion, route.reunion * role * 0.32);
        if route.club != 0 && route.club == self.former {
            scores[6] = (Ambition::Return, self.attachment * role);
        }
        scores.sort_by(|a, b| b.1.abs().total_cmp(&a.1.abs()));
        let mut choices = scores.into_iter().filter(|(_, v)| v.abs() > 0.0);
        let Some((lead, value)) = choices.next() else {
            return TradeOff::default();
        };
        let alternative = choices
            .find(|(_, v)| v.signum() != value.signum())
            .or_else(|| scores.get(1).copied().filter(|(_, v)| v.abs() > 0.0));
        TradeOff {
            leading: Some(lead),
            displaced: alternative.map(|(aim, _)| aim),
            value,
        }
    }
}

impl Player {
    pub(crate) fn review_ambitions(
        &mut self,
        situation: &MindSituation,
        day: NaiveDate,
        club: u32,
    ) {
        let regular = situation.is_regular_here();
        let selection = self.mind.pressure_of(GoalKind::BecomeAClubLegend);
        let continental = self.mind.pressure_of(GoalKind::PlayContinentalFootball);
        let goals = &mut self.mind.career.ambitions;
        goals.favourite = self
            .favorite_clubs
            .first()
            .copied()
            .unwrap_or(situation.heart_club);
        goals.former = self
            .playing_record
            .spells
            .iter()
            .rev()
            .find(|s| s.club != club && s.through.is_some_and(|d| d < day))
            .map_or(0, |s| s.club);
        let loyal = (self.attributes.loyalty / 20.0).clamp(0.0, 1.0);
        goals.attachment = if goals.former != 0 {
            0.12 + loyal * 0.15
        } else {
            0.0
        };
        goals.leadership = if regular && situation.is_vice_captain && !situation.is_captain {
            0.25 + 0.12 * loyal
        } else {
            0.0
        };
        let service = self
            .playing_record
            .current()
            .is_some_and(|s| s.club == club && (day - s.from).num_days() >= 1095);
        if service
            && regular
            && self
                .statistics_history
                .current_club_career_apps(self.statistics.played, self.statistics.played_subs)
                >= 150
        {
            goals.distinction.get_or_insert((club, MindClock::day(day)));
        }
        goals.legacy = if regular && service && goals.distinction.is_none() {
            0.16 * loyal + selection * 0.2
        } else {
            0.0
        };
        goals.continental =
            (continental * 0.32 + (situation.ambition - 10.0).max(0.0) * 0.02).min(0.42);
    }

    pub(crate) fn ambition_appearance(&mut self, club: u32, date: NaiveDate, continental: bool) {
        let goals = &mut self.mind.career.ambitions;
        let day = MindClock::day(date);
        if club != 0 && (goals.favourite == club || self.favorite_clubs.contains(&club)) {
            goals.debut.get_or_insert(day);
        }
        if continental {
            goals.first_continental.get_or_insert(day);
        }
    }
}
