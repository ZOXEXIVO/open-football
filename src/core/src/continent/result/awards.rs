use super::ContinentResult;
use crate::awards::annual::AnnualPerformance;
use crate::continent::Continent;
use crate::world::SimulatorData;
use crate::{AwardReputationInput, AwardReputationKind, HappinessEventType};
use chrono::Datelike;
use chrono::NaiveDate;
use log::debug;

/// Finalists receive their awards at the final whistle. The annual vote
/// is independent of whichever clubs now employ them.
pub(crate) struct ContinentAwardOutcome {
    pub continent: u32,
    pub top_three: Vec<u32>,
    pub winner: Option<u32>,
}

impl ContinentResult {
    /// Rank the candidates for the annual player award.
    pub(crate) fn build_continental_award_outcome(
        continent: &mut Continent,
        date: NaiveDate,
    ) -> ContinentAwardOutcome {
        debug!("Processing continental awards");

        let ranking = Self::rank_continent(continent, date);
        let top_three: Vec<u32> = ranking.iter().take(3).map(|(id, _)| *id).collect();
        let winner = ranking.first().map(|(id, _)| *id);

        ContinentAwardOutcome {
            continent: continent.id,
            top_three,
            winner,
        }
    }

    /// Apply the cross-continent player events for a year-end award
    /// outcome. Runs serially after the parallel pass because
    /// `data.player_mut` resolves against every continent.
    pub(crate) fn apply_continental_award_outcome(
        data: &mut SimulatorData,
        outcome: ContinentAwardOutcome,
        date: NaiveDate,
    ) {
        let key = (date.year() as u16, Some(outcome.continent));
        if data.annual_awards.contains_key(&key) {
            return;
        }
        data.annual_awards.insert(key, outcome.top_three.clone());
        // Nomination events for the top 3 — guard with cooldowns so a
        // back-to-back year-end recompute doesn't double-emit.
        for pid in &outcome.top_three {
            if let Some(player) = data.player_mut(*pid) {
                player.happiness.add_event_default_with_cooldown(
                    HappinessEventType::ContinentalPlayerOfYearNomination,
                    330,
                );
            }
        }

        if let Some(id) = outcome.winner
            && let Some(player) = data.player_mut(id)
        {
            player
                .happiness
                .add_event_default_with_cooldown(HappinessEventType::ContinentalPlayerOfYear, 330);
            player.apply_award_reputation_impact(
                AwardReputationKind::ContinentalPlayerOfYear,
                AwardReputationInput::new(),
                date,
            );
        }
    }

    pub(crate) fn rank_continent(continent: &Continent, date: NaiveDate) -> Vec<(u32, f32)> {
        let players = continent.countries.iter().flat_map(|country| {
            country
                .clubs
                .iter()
                .flat_map(|club| club.teams.iter())
                .flat_map(|team| team.players.iter())
                .chain(country.retired_players.iter())
        });
        AnnualPerformance::ranked(
            players.filter_map(|player| AnnualPerformance::candidate(player, date)),
        )
    }
}
