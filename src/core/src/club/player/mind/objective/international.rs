use super::{Action, Deliberation, GoalKind, Measure, Objective};
use crate::club::player::mind::observation::CareerComparison;
use crate::club::player::mind::{ActorRef, EpisodeKind};
use crate::league::Season;
use crate::{InternationalCalendar, NationalTeamLevel, Player, PlayerPositionType};
use chrono::{Duration, NaiveDate};

/// National selection survives a change of employer. Only a fresh
/// appearance can establish the position actually played for his country.
#[derive(Clone, Copy, Debug, Default)]
pub struct InternationalEvidence {
    youth_cap: Option<NaiveDate>,
    senior_call: Option<NaiveDate>,
    last_role: Option<PlayerPositionType>,
    dropped: Option<NaiveDate>,
}

impl InternationalEvidence {
    pub(crate) fn called(&mut self, date: NaiveDate) {
        if CareerComparison::enabled() && self.senior_call.is_none_or(|last| last <= date) {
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
        if position.is_some() {
            career.international.last_role = position;
        }
        if let Some(aim) = &mut career.objective
            && matches!(aim.measure, Measure::Caps | Measure::CallUp)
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
        let dropped = caps > 0
            && recent(record.dropped, 120)
            && self.situation.has_playing_view()
            && self.situation.starter_ratio < 0.35;
        let first = caps == 0
            && (recent(record.senior_call, 180)
                || recent(record.youth_cap, 180)
                    && (self.situation.ambition >= 12.0
                        || p.mind
                            .goals()
                            .live()
                            .any(|g| g.kind == GoalKind::GetIntoTheNationalSquad)));
        if !dropped && !first {
            return None;
        }
        let next = InternationalEvidence::next_window(self.date)?;
        if !dropped && next > self.date + Duration::days(56) && record.senior_call.is_none() {
            return None;
        }
        let measure = if dropped || record.senior_call.is_none() {
            Measure::CallUp
        } else {
            Measure::Caps
        };
        let mut aim = self.nominate(
            GoalKind::GetIntoTheNationalSquad,
            Action::PlayForSelection(record.last_role),
            measure,
            1,
            if dropped { 0.91 } else { 0.76 },
        );
        aim.review = next;
        aim.baseline = u32::from(caps);
        if !self.situation.is_regular_here() && !self.situation.is_on_loan {
            aim.fallback = Some(Action::SeekPlacement);
        }
        Some(aim)
    }
}
