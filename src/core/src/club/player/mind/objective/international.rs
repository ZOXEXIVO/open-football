use super::{Action, Deliberation, GoalKind, Measure, Objective};
use crate::club::player::mind::observation::CareerComparison;
use crate::club::player::mind::{ActorRef, EpisodeKind};
use crate::league::Season;
use crate::{InternationalCalendar, NationalTeamLevel, Player, PlayerPositionType};
use crate::{Person, PlayerStatusType};
use chrono::{Duration, NaiveDate};

/// National selection survives a change of employer. Only a fresh
/// appearance can establish the position actually played for his country.
#[derive(Clone, Copy, Debug, Default)]
pub struct InternationalEvidence {
    youth_cap: Option<NaiveDate>,
    senior_call: Option<NaiveDate>,
    last_role: Option<PlayerPositionType>,
    dropped: Option<NaiveDate>,
    pub first_call: Option<NaiveDate>,
    pub recall: Option<NaiveDate>,
    pub last_cap: Option<NaiveDate>,
    pub tournament_appearance: Option<NaiveDate>,
    pub selection: Option<NaiveDate>,
    pub qualified: bool,
    pub registered: bool,
    pub eliminated: Option<NaiveDate>,
    pub champion: Option<NaiveDate>,
    pub competition: u8,
    pub omissions: u8,
    pub confidence: f32,
    last_decision: Option<NaiveDate>,
}

impl InternationalEvidence {
    pub(crate) fn called(&mut self, date: NaiveDate) {
        if CareerComparison::enabled() && self.senior_call.is_none_or(|last| last <= date) {
            self.first_call.get_or_insert(date);
            if self.dropped.is_some() {
                self.recall = Some(date);
            }
            self.senior_call = Some(date);
            self.dropped = None;
        }
    }

    pub(crate) fn overlooked(&mut self, date: NaiveDate) -> bool {
        if !CareerComparison::enabled()
            || self.dropped.is_some()
            || !self
                .senior_call
                .is_some_and(|last| (10..=210).contains(&(date - last).num_days()))
        {
            return false;
        }
        self.dropped = Some(date);
        true
    }

    pub(crate) fn selection_decision(&mut self, date: NaiveDate, selected: bool, rivals: u8) {
        if self.last_decision.is_some_and(|last| last >= date) {
            return;
        }
        self.last_decision = Some(date);
        self.competition = rivals;
        self.confidence = (self.confidence * 0.6 + if selected { 0.4 } else { 0.0 }).min(1.0);
        self.omissions = if selected {
            0
        } else {
            self.omissions.saturating_add(1)
        };
    }

    pub(crate) fn tournament(&mut self, deadline: NaiveDate, qualified: bool, registered: bool) {
        if self
            .eliminated
            .max(self.champion)
            .is_some_and(|old| deadline <= old)
        {
            return;
        }
        self.selection = Some(deadline);
        self.qualified = qualified;
        self.registered = registered;
    }

    pub(crate) fn eliminated(&mut self, day: NaiveDate) {
        self.eliminated = Some(self.selection.unwrap_or(day).max(day));
        self.close_tournament();
    }

    pub(crate) fn champion(&mut self, day: NaiveDate) {
        self.champion = Some(day);
        self.close_tournament();
    }

    fn close_tournament(&mut self) {
        self.selection = None;
        self.qualified = false;
        self.registered = false;
    }

    fn next_window(date: NaiveDate) -> Option<NaiveDate> {
        let season = Season::from_date(date);
        InternationalCalendar::windows(&season)
            .map(|w| w.opens)
            .find(|open| *open > date)
            .or_else(|| {
                InternationalCalendar::windows(&Season::new(season.start_year + 1))
                    .next()
                    .map(|w| w.opens)
            })
    }
}

impl Player {
    pub(crate) fn considering_international_retirement(&self, day: NaiveDate) -> bool {
        let record = self.mind.career.international;
        let age = self.age(day);
        let line = if self.position().is_goalkeeper() {
            36
        } else {
            34
        };
        if age + 2 < line
            || self.player_attributes.international_apps == 0
            || self.statuses.has(PlayerStatusType::Int)
            || record.registered
        {
            return false;
        }
        let recent = record
            .last_cap
            .is_some_and(|date| (day - date).num_days() < 150);
        let in_reach = record
            .selection
            .is_some_and(|d| (0..=365).contains(&(d - day).num_days()));
        let in_contention = recent || record.confidence >= 0.4;
        if in_reach && record.qualified && in_contention && record.omissions < 2 {
            return false;
        }
        let pressure = (i16::from(age) - i16::from(line)) as f32 * 0.6
            + record.omissions.min(4) as f32 * 0.8
            + f32::from(record.competition.saturating_sub(2).min(4)) * 0.25
            + if self.load.minutes_last_30 >= 360.0 {
                1.4
            } else {
                0.0
            }
            + if self.happiness.starter_ratio >= 0.65 {
                0.4
            } else {
                0.0
            }
            + if record.eliminated > record.champion && !in_reach {
                1.0
            } else {
                0.0
            }
            - if in_contention { 1.1 } else { 0.0 }
            - if in_reach { 0.7 } else { 0.0 }
            - (self.attributes.ambition - 10.0) * 0.08;
        pressure >= 2.8
    }

    pub(crate) fn international_appearance(
        &mut self,
        date: NaiveDate,
        level: NationalTeamLevel,
        position: Option<PlayerPositionType>,
    ) {
        if !CareerComparison::enabled() {
            return;
        }
        let career = &mut self.mind.career;
        if level.is_under21() {
            career.international.youth_cap = Some(date);
            return;
        }
        career.international.called(date);
        career.international.last_cap = Some(date);
        if career.international.registered {
            career.international.tournament_appearance = Some(date);
        }
        if position.is_some() {
            career.international.last_role = position;
        }
        if let Some(aim) = &mut career.objective
            && (matches!(aim.measure, Measure::Caps | Measure::CallUp)
                || aim.measure == Measure::Tournament && career.international.registered)
            && date >= aim.chosen
        {
            aim.progress = aim.target;
            aim.review = date;
        }
        if self.player_attributes.international_apps == 0 {
            let ctx = self.mind_context(date, None);
            self.mind
                .remember(EpisodeKind::FirstCap, ActorRef::NONE, &ctx);
        }
    }
}

impl Deliberation<'_> {
    pub(super) fn international(&self) -> Option<Objective> {
        let p = self.player;
        let record = p.mind.career.international;
        let recent = |last: Option<NaiveDate>, days| {
            last.is_some_and(|day| (0..=days).contains(&(self.date - day).num_days()))
        };
        let caps = p.player_attributes.international_apps;
        if p.international_retired
            || p.retired
            || p.player_attributes.is_injured
            || p.country_id == 0
            || p.player_attributes.condition < 5000
        {
            return None;
        }
        let deadline = record.selection.filter(|d| *d >= self.date);
        let tournament = record.qualified
            && caps > 0
            && (record.registered || deadline.is_some_and(|d| (d - self.date).num_days() <= 150));
        let dropped = caps > 0
            && recent(record.dropped, 120)
            && (self.situation.is_on_loan
                || self.situation.has_playing_view() && self.situation.starter_ratio < 0.35);
        let first = caps == 0
            && (recent(record.senior_call, 180)
                || recent(record.youth_cap, 180)
                    && (self.situation.ambition >= 12.0
                        || p.mind
                            .goals()
                            .live()
                            .any(|g| g.kind == GoalKind::GetIntoTheNationalSquad)));
        if !dropped && !first && !tournament {
            return None;
        }
        let ordinary = InternationalEvidence::next_window(self.date)?;
        let next = deadline.map_or(ordinary, |d| d.min(ordinary));
        if !dropped && next > self.date + Duration::days(56) && record.senior_call.is_none() {
            return None;
        }
        let measure = if dropped || record.senior_call.is_none() {
            Measure::CallUp
        } else if tournament {
            Measure::Tournament
        } else {
            Measure::Caps
        };
        let mut aim = self.nominate(
            GoalKind::GetIntoTheNationalSquad,
            Action::PlayForSelection(record.last_role),
            measure,
            1,
            if tournament && self.situation.age >= 31 {
                0.96
            } else if dropped {
                (0.91 + record.confidence * 0.05
                    - f32::from(record.competition.saturating_sub(2)) * 0.02)
                    .clamp(0.7, 0.96)
            } else {
                0.76
            },
        );
        aim.review = next;
        aim.baseline = u32::from(caps);
        if !self.situation.is_regular_here() && !self.situation.is_on_loan {
            aim.fallback = Some(Action::SeekPlacement);
        }
        Some(aim)
    }
}
