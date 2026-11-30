use super::cache::MondayAwardCache;
use crate::league::awards::WeeklyAggregate;
use crate::league::player_of_week::{PlayerOfTheWeekAward, PlayerOfTheWeekSelector};
use crate::world::SimulatorData;
use crate::{AwardReputationInput, AwardReputationKind, Player};
use chrono::NaiveDate;
use rayon::prelude::*;

/// Which weekly player honour is being applied. The senior and young
/// ticks differ only in the celebration event and the reputation kind;
/// the award row and its reputation maths are shared.
#[derive(Clone, Copy)]
pub(super) enum WeeklyPlayerHonour {
    Senior,
    Young,
}

impl WeeklyPlayerHonour {
    fn celebrate(self, player: &mut Player) {
        match self {
            Self::Senior => {
                player.on_player_of_the_week();
            }
            Self::Young => {
                player.on_young_player_of_the_week();
            }
        }
    }

    fn reputation_kind(self) -> AwardReputationKind {
        match self {
            Self::Senior => AwardReputationKind::PlayerOfTheWeek,
            Self::Young => AwardReputationKind::YoungPlayerOfTheWeek,
        }
    }
}

/// Monday-only orchestration that walks every non-friendly league, picks
/// its Player of the Week from last calendar week's matches, and applies
/// the side effects (player happiness event + league archive). Two-pass
/// design avoids overlapping `&` and `&mut` borrows of `SimulatorData`.
pub(crate) struct WeeklyAwardsTick;

impl WeeklyAwardsTick {
    pub(crate) fn run(data: &mut SimulatorData, cache: &MondayAwardCache) {
        let week_end = data.date.date();
        let pending = Self::collect_pending(data, week_end, cache);
        Self::apply_pending(data, pending);
    }

    fn collect_pending(
        data: &SimulatorData,
        week_end: NaiveDate,
        cache: &MondayAwardCache,
    ) -> Vec<PendingWeeklyAward> {
        data.continents
            .par_iter()
            .flat_map(|c| c.countries.par_iter())
            .flat_map(|country| country.leagues.leagues.par_iter())
            .filter_map(|league| {
                if league.friendly {
                    return None;
                }
                if league.player_of_week.has_award_for_week(week_end) {
                    return None;
                }

                let scores = cache.weekly_for(league.id)?;
                let (winner_id, agg) = PlayerOfTheWeekSelector::pick_winner(scores)?;
                let award = Self::build_award(data, week_end, winner_id, &agg)?;

                Some(PendingWeeklyAward {
                    league_id: league.id,
                    winner_id,
                    award,
                })
            })
            .collect()
    }

    /// The denormalised award row both weekly ticks archive. Keeping it
    /// here means the senior and young awards can never disagree about
    /// which fields are copied or how the average is rounded.
    pub(super) fn build_award(
        data: &SimulatorData,
        week_end: NaiveDate,
        winner_id: u32,
        agg: &WeeklyAggregate,
    ) -> Option<PlayerOfTheWeekAward> {
        let player = data.player(winner_id)?;
        let (club_id, club_name, club_slug) = Self::resolve_club_card(data, winner_id);
        Some(PlayerOfTheWeekAward {
            week_end_date: week_end,
            player_id: winner_id,
            player_name: format!(
                "{} {}",
                player.full_name.display_first_name(),
                player.full_name.display_last_name()
            ),
            player_slug: player.slug(),
            club_id,
            club_name,
            club_slug,
            score: agg.score,
            goals: agg.goals,
            assists: agg.assists,
            matches_played: agg.matches_played,
            average_rating: agg.average_rating(),
        })
    }

    /// Happiness event plus reputation impact for a weekly winner. The
    /// caller records the award on the right archive afterwards, which is
    /// the only thing the two ticks do differently.
    pub(super) fn apply_honour(
        data: &mut SimulatorData,
        league_id: u32,
        winner_id: u32,
        award: &PlayerOfTheWeekAward,
        honour: WeeklyPlayerHonour,
    ) {
        let now = data.date.date();
        let league_rep = data.league(league_id).map(|l| l.reputation);
        let Some(player) = data.player_mut(winner_id) else {
            return;
        };
        honour.celebrate(player);
        let mut input = AwardReputationInput::new()
            .with_avg_rating(award.average_rating)
            .with_matches_played(award.matches_played as u16)
            .with_league_id(league_id);
        if let Some(rep) = league_rep {
            input = input.with_league_reputation(rep);
        }
        player.apply_award_reputation_impact(honour.reputation_kind(), input, now);
    }

    fn apply_pending(data: &mut SimulatorData, pending: Vec<PendingWeeklyAward>) {
        for entry in pending {
            Self::apply_honour(
                data,
                entry.league_id,
                entry.winner_id,
                &entry.award,
                WeeklyPlayerHonour::Senior,
            );
            if let Some(league) = data.league_mut(entry.league_id) {
                league.player_of_week.record(entry.award);
            }
        }
    }

    /// Resolve the active-club card (id, display name, slug) for a
    /// winning player. Falls back to empty values if the player isn't on
    /// a roster (free agent at award time — extremely unlikely
    /// Monday-morning, but guarded against).
    pub(super) fn resolve_club_card(data: &SimulatorData, player_id: u32) -> (u32, String, String) {
        let location = data
            .indexes
            .as_ref()
            .and_then(|i| i.get_player_location(player_id));
        let Some((_, _, club_id, _)) = location else {
            return (0, String::new(), String::new());
        };
        let Some(club) = data.club(club_id) else {
            return (club_id, String::new(), String::new());
        };
        let main_team = club.teams.main();
        let club_name = main_team
            .map(|t| t.name.clone())
            .unwrap_or_else(|| club.name.clone());
        let club_slug = main_team
            .map(|t| t.slug.clone())
            .unwrap_or_else(String::new);
        (club_id, club_name, club_slug)
    }
}

struct PendingWeeklyAward {
    league_id: u32,
    winner_id: u32,
    award: PlayerOfTheWeekAward,
}
