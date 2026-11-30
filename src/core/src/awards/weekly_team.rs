use super::cache::MondayAwardCache;
use crate::league::League;
use crate::league::awards::{
    CandidateAggregate, TeamOfTheWeekAward, TeamOfTheWeekSelector, TeamOfTheWeekSlot,
    YOUNG_WEEKLY_MAX_AGE, YOUNG_WEEKLY_TOTW_MIN_SCORE,
};
use crate::utils::DateUtils;
use crate::world::SimulatorData;
use crate::{
    AwardReputationInput, AwardReputationKind, HappinessEventType, PlayerFieldPositionGroup,
};
use chrono::NaiveDate;
use rayon::prelude::*;
use rustc_hash::FxHashMap;

/// Which weekly XI is being selected. Senior and Young differ only in the
/// eligibility gate, the happiness event, the reputation kind and the
/// archive they land in; the collection and application walks are shared.
#[derive(Clone, Copy)]
pub(super) enum TeamHonour {
    Senior,
    Young,
}

pub(super) struct PendingTeamAward {
    pub league_id: u32,
    pub award: TeamOfTheWeekAward,
}

impl TeamHonour {
    fn already_awarded(self, league: &League, week_end: NaiveDate) -> bool {
        match self {
            Self::Senior => league.awards.has_team_of_week_for(week_end),
            Self::Young => league.awards.has_young_team_of_week_for(week_end),
        }
    }

    fn select(
        self,
        data: &SimulatorData,
        scores: &FxHashMap<u32, CandidateAggregate>,
        today: NaiveDate,
    ) -> Vec<(u32, PlayerFieldPositionGroup, f32, CandidateAggregate)> {
        match self {
            Self::Senior => TeamOfTheWeekSelector::pick(scores),
            Self::Young => {
                let young: FxHashMap<u32, CandidateAggregate> = scores
                    .iter()
                    .filter(|(id, _)| {
                        data.player(**id)
                            .map(|p| DateUtils::age(p.birth_date, today) <= YOUNG_WEEKLY_MAX_AGE)
                            .unwrap_or(false)
                    })
                    .map(|(id, agg)| (*id, *agg))
                    .collect();
                // Gate by min candidate score (not min appearances):
                // most leagues only have one fixture per week, so an
                // apps gate would silently kill the young XI outside
                // congested rounds.
                TeamOfTheWeekSelector::pick_with_gates(&young, 1, YOUNG_WEEKLY_TOTW_MIN_SCORE)
            }
        }
    }

    fn happiness_event(self) -> HappinessEventType {
        match self {
            Self::Senior => HappinessEventType::TeamOfTheWeekSelection,
            Self::Young => HappinessEventType::YoungTeamOfTheWeekSelection,
        }
    }

    fn reputation_kind(self) -> AwardReputationKind {
        match self {
            Self::Senior => AwardReputationKind::TeamOfTheWeekSelection,
            Self::Young => AwardReputationKind::YoungTeamOfTheWeekSelection,
        }
    }

    fn record(self, league: &mut League, award: TeamOfTheWeekAward) {
        match self {
            Self::Senior => league.awards.record_team_of_week(award),
            Self::Young => league.awards.record_young_team_of_week(award),
        }
    }

    pub(super) fn collect(
        self,
        data: &SimulatorData,
        week_end: NaiveDate,
        cache: &MondayAwardCache,
    ) -> Vec<PendingTeamAward> {
        data.continents
            .par_iter()
            .flat_map(|c| c.countries.par_iter())
            .flat_map(|country| country.leagues.leagues.par_iter())
            .filter_map(|league| {
                if league.friendly || self.already_awarded(league, week_end) {
                    return None;
                }
                let scores = cache.candidate_for(league.id)?;
                let team = self.select(data, scores, week_end);
                if team.is_empty() {
                    return None;
                }

                let mut slots: Vec<TeamOfTheWeekSlot> = Vec::with_capacity(team.len());
                for (pid, pos, score, agg) in team {
                    if let Some(slot) =
                        TeamOfTheWeekSlot::from_candidate(data, pid, pos, score, &agg)
                    {
                        slots.push(slot);
                    }
                }
                Some(PendingTeamAward {
                    league_id: league.id,
                    award: TeamOfTheWeekAward {
                        week_end_date: week_end,
                        slots,
                    },
                })
            })
            .collect()
    }

    pub(super) fn apply(self, data: &mut SimulatorData, pending: Vec<PendingTeamAward>) {
        let now = data.date.date();
        for entry in pending {
            let league_rep = data.league(entry.league_id).map(|l| l.reputation);
            for slot in &entry.award.slots {
                let avg_rating = slot.average_rating;
                let matches_played = slot.matches_played;
                if let Some(player) = data.player_mut(slot.player_id) {
                    player
                        .happiness
                        .add_event_default_with_cooldown(self.happiness_event(), 6);
                    let mut input = AwardReputationInput::new()
                        .with_avg_rating(avg_rating)
                        .with_matches_played(matches_played as u16)
                        .with_league_id(entry.league_id);
                    if let Some(rep) = league_rep {
                        input = input.with_league_reputation(rep);
                    }
                    player.apply_award_reputation_impact(self.reputation_kind(), input, now);
                }
            }
            if let Some(league) = data.league_mut(entry.league_id) {
                self.record(league, entry.award);
            }
        }
    }
}
