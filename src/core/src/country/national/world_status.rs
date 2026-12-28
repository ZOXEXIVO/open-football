//! World-wide passes that toggle `PlayerStatusType::Int` across every
//! club in every continent based on the current squads. Foreign-based
//! call-ups (a Brazilian playing in Spain, …) only get the right flag
//! when this scans every continent's clubs — the per-country call-up
//! can't reach them without breaking borrows.

use super::NationalTeam;
use crate::NationalSelectionPolicy;
use crate::club::player::mind::objective::Measure;
use crate::club::player::mind::observation::CareerComparison;
use crate::club::player::mind::{ActorRef, EpisodeKind};
use crate::continent::Continent;
use crate::{
    Country, HappinessEventCause, HappinessEventContext, HappinessEventScope,
    HappinessEventSeverity, HappinessEventType, NationalSquadPlayer, NationalTeamEventContext,
    NationalTeamEventKind, Player, PlayerStatusType,
};
use chrono::NaiveDate;
use rayon::iter::ParallelIterator;
use rayon::prelude::IntoParallelRefMutIterator;
use rustc_hash::{FxHashMap, FxHashSet};

impl NationalTeam {
    /// Every squad member's id across the world, read through `squad`.
    fn squad_ids(
        continents: &[Continent],
        squad: impl for<'a> Fn(&'a Country) -> &'a [NationalSquadPlayer],
    ) -> FxHashSet<u32> {
        let mut ids = FxHashSet::default();
        for continent in continents {
            for country in continent.countries.iter() {
                for pick in squad(country) {
                    ids.insert(pick.player_id);
                }
            }
        }
        ids
    }

    /// Run `visit` for every club player in the world, in parallel by
    /// country. `club_id` travels with the player because the memory
    /// episode needs somewhere to file the moment.
    pub(crate) fn for_each_world_player(
        continents: &mut [Continent],
        visit: impl Fn(&mut Player, u32) + Sync + Send,
    ) {
        continents
            .par_iter_mut()
            .flat_map(|continent| continent.countries.par_iter_mut())
            .for_each(|country| {
                for club in country.clubs.iter_mut() {
                    let club_id = club.id;
                    for player in club.teams.players_mut() {
                        visit(player, club_id);
                    }
                }
            });
    }

    /// Apply / release `PlayerStatusType::Int` across every club in
    /// every continent, based on each country's current squad.
    ///
    /// Fires happiness events on transitions: a fresh call-up is a big
    /// moment for a young pro; being dropped after a run of caps hurts
    /// pride. Keeping events here (not in the per-country call-up)
    /// means each player only sees one event per cycle even if their
    /// nation has already been processed before their club's continent.
    #[cfg(test)]
    pub(crate) fn apply_callup_statuses_across_world(
        continents: &mut [Continent],
        date: NaiveDate,
    ) {
        let ids = continents
            .iter()
            .flat_map(|c| &c.countries)
            .map(|c| c.id)
            .collect();
        Self::apply_senior_callups(continents, date, &ids);
    }

    pub(crate) fn apply_senior_callups(
        continents: &mut [Continent],
        date: NaiveDate,
        nations: &FxHashSet<u32>,
    ) {
        let called_up = Self::squad_ids(continents, |country| &country.national_team.squad);
        let mut counts = FxHashMap::default();
        for player in continents
            .iter()
            .flat_map(|c| &c.countries)
            .flat_map(|c| &c.clubs)
            .flat_map(|c| c.teams.iter())
            .flat_map(|t| t.players.iter())
        {
            if called_up.contains(&player.id) {
                *counts
                    .entry((player.country_id, player.position().position_group()))
                    .or_insert(0_u8) += 1;
            }
        }
        let selected: FxHashSet<_> = continents
            .iter()
            .flat_map(|c| &c.countries)
            .filter(|c| !c.national_team.squad.is_empty())
            .map(|c| c.id)
            .collect();

        Self::for_each_world_player(continents, |player, club_id| {
            if !nations.contains(&player.country_id) {
                return;
            }
            let is_called_up = called_up.contains(&player.id);
            let was_in = player.statuses.has(PlayerStatusType::Int);
            let eligible = !player.retired
                && !player.international_retired
                && !player.player_attributes.is_injured
                && player.player_attributes.condition
                    >= NationalSelectionPolicy::senior().min_condition()
                && selected.contains(&player.country_id);
            if is_called_up || eligible {
                let peers = counts
                    .get(&(player.country_id, player.position().position_group()))
                    .copied()
                    .unwrap_or_default();
                player.mind.career.international.selection_decision(
                    date,
                    is_called_up,
                    peers.saturating_sub(u8::from(is_called_up)),
                );
            }

            if is_called_up {
                player.statuses.add(date, PlayerStatusType::Int);
                if !was_in {
                    Self::record_callup(player, date, club_id);
                }
            } else {
                if was_in {
                    player.statuses.remove(PlayerStatusType::Int);
                }
                let dropped = player.player_attributes.international_apps > 0
                    && eligible
                    && player.mind.career.international.overlooked(date);
                if was_in || dropped {
                    Self::record_drop(player, date, club_id);
                }
            }
        });
    }

    /// A fresh call-up's happiness event and memory episode.
    fn record_callup(player: &mut Player, date: NaiveDate, club_id: u32) {
        let caps = player.player_attributes.international_apps;
        let mag = if caps == 0 {
            10.0
        } else if caps < 10 {
            6.0
        } else {
            3.0
        };
        let kind = if caps == 0 {
            NationalTeamEventKind::FirstCallup
        } else {
            NationalTeamEventKind::Recall
        };
        let nctx = NationalTeamEventContext::new(kind).with_previous_caps(caps);
        let happiness_ctx = HappinessEventContext::new(
            HappinessEventCause::Other,
            HappinessEventSeverity::from_magnitude(mag),
            HappinessEventScope::Personal,
        )
        .with_national_team_context(nctx);
        player.happiness.add_event_with_context(
            HappinessEventType::NationalTeamCallup,
            mag,
            None,
            happiness_ctx,
        );
        // A first cap is a flashbulb night in anybody's career; a recall
        // after months out is a lesser but real one. Filed with no actor --
        // the country picked him, and the country is not somebody he has a
        // standing account with.
        if CareerComparison::enabled() {
            player.mind.career.international.called(date);
            if let Some(aim) = &mut player.mind.career.objective
                && aim.measure == Measure::CallUp
                && aim.chosen <= date
            {
                if caps == 0 {
                    aim.measure = Measure::Caps;
                } else {
                    aim.progress = aim.target;
                }
                aim.review = date;
            }
            return;
        }
        let mctx = player.mind_context(date, Some(club_id));
        player.mind.remember(
            if caps == 0 {
                EpisodeKind::FirstCap
            } else {
                EpisodeKind::MajorTournamentSquad
            },
            ActorRef::NONE,
            &mctx,
        );
    }

    /// Being dropped after a run of caps: happiness event, plus the memory
    /// a player carries into club decisions when he had a real international
    /// record to lose.
    fn record_drop(player: &mut Player, date: NaiveDate, club_id: u32) {
        let caps = player.player_attributes.international_apps;
        let mag = if caps >= 20 {
            -6.0
        } else if caps >= 5 {
            -4.0
        } else {
            -2.0
        };
        let nctx = NationalTeamEventContext::new(NationalTeamEventKind::DroppedDueToCompetition)
            .with_previous_caps(caps);
        let happiness_ctx = HappinessEventContext::new(
            HappinessEventCause::Other,
            HappinessEventSeverity::from_magnitude(mag),
            HappinessEventScope::Personal,
        )
        .with_national_team_context(nctx);
        player.happiness.add_event_with_context(
            HappinessEventType::NationalTeamDropped,
            mag,
            None,
            happiness_ctx,
        );
        if caps >= 5 {
            let mctx = player.mind_context(date, Some(club_id));
            player
                .mind
                .remember(EpisodeKind::NationalSnub, ActorRef::NONE, &mctx);
        }
    }

    /// Apply / release `PlayerStatusType::IntU21` across every club based
    /// on each country's current U21 squad. Mirrors the senior pass but
    /// toggles only the U21 status, so it never disturbs a senior `Int`
    /// flag — important because senior and U21 windows overlap. Happiness
    /// events are intentionally omitted for the first pass (the senior
    /// pass owns the national-team morale events).
    pub(crate) fn apply_u21_callups(
        continents: &mut [Continent],
        date: NaiveDate,
        nations: &FxHashSet<u32>,
    ) {
        let called_up = Self::squad_ids(continents, |country| &country.u21_national_team.squad);

        Self::for_each_world_player(continents, |player, _| {
            if !nations.contains(&player.country_id) {
                return;
            }
            let is_called_up = called_up.contains(&player.id);
            let was_in = player.statuses.has(PlayerStatusType::IntU21);
            if is_called_up && !was_in {
                player.statuses.add(date, PlayerStatusType::IntU21);
            } else if !is_called_up && was_in {
                player.statuses.remove(PlayerStatusType::IntU21);
            }
        });
    }

    /// World-wide release of `PlayerStatusType::IntU21` for U21-selected
    /// players. Removes only the U21 status — a player who is also a
    /// senior international keeps their `Int` flag untouched.
    #[cfg(test)]
    pub(crate) fn release_u21_callup_statuses_across_world(continents: &mut [Continent]) {
        let released_ids = Self::squad_ids(continents, |country| &country.u21_national_team.squad);

        Self::for_each_world_player(continents, |player, _| {
            if released_ids.contains(&player.id) {
                player.statuses.remove(PlayerStatusType::IntU21);
            }
        });
    }

    /// World-wide variant of `release_callup_statuses_across_continent`.
    #[cfg(test)]
    pub(crate) fn release_callup_statuses_across_world(continents: &mut [Continent]) {
        let released_ids = Self::squad_ids(continents, |country| &country.national_team.squad);

        Self::for_each_world_player(continents, |player, _| {
            if released_ids.contains(&player.id) {
                player.statuses.remove(PlayerStatusType::Int);
            }
        });
    }
}
