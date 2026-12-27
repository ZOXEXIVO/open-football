use crate::continent::Continent;
use crate::world::SimulatorData;
use crate::{InternationalCalendar, NationalSelectionPolicy, NationalTeam};
use chrono::NaiveDate;
use rayon::prelude::*;
use rustc_hash::FxHashSet;

impl NationalTeam {
    /// Select both squads from clubs worldwide. The opening selection and
    /// international windows share this pass. Only a window puts players on duty.
    pub fn select_world_squads(continents: &mut [Continent], date: NaiveDate) {
        // --- Senior selection -------------------------------------------------
        // Build a global senior candidate pool (main teams only) and run
        // the per-country call-up in parallel. Pre-distribute candidates
        // so each rayon worker owns its own slice — no shared HashMap.
        let mut candidates_by_country = Self::collect_all_candidates_by_country(continents, date);
        let senior_work: Vec<_> = continents
            .iter_mut()
            .flat_map(|c| c.countries.iter_mut())
            .map(|country| {
                let candidates = candidates_by_country
                    .remove(&country.id)
                    .unwrap_or_default();
                (country, candidates)
            })
            .collect();
        senior_work
            .into_par_iter()
            .for_each(|(country, candidates)| {
                country.national_team.country_name = country.name.clone();
                country.national_team.reputation = country.reputation;
                country.national_team.call_up_squad(
                    candidates,
                    date,
                    country.id,
                    &country.generator_data.national_team_names,
                );
            });

        // --- U21 selection ----------------------------------------------------
        // Collect every player already taken by a senior squad in this
        // window — they're excluded from the U21 pool so the youth side
        // is a genuinely separate set of players, not a senior shadow.
        let senior_selected: FxHashSet<u32> = continents
            .iter()
            .flat_map(|c| c.countries.iter())
            .flat_map(|c| c.national_team.squad.iter().map(|sp| sp.player_id))
            .collect();

        let u21_policy = NationalSelectionPolicy::under21();
        let mut u21_candidates_by_country =
            Self::collect_all_candidates_by_country_with_policy(continents, date, &u21_policy);
        for candidates in u21_candidates_by_country.values_mut() {
            candidates.retain(|c| !senior_selected.contains(&c.player_id));
        }
        let u21_work: Vec<_> = continents
            .iter_mut()
            .flat_map(|c| c.countries.iter_mut())
            .map(|country| {
                let candidates = u21_candidates_by_country
                    .remove(&country.id)
                    .unwrap_or_default();
                (country, candidates)
            })
            .collect();
        u21_work.into_par_iter().for_each(|(country, candidates)| {
            country.u21_national_team.country_name = country.name.clone();
            country.u21_national_team.reputation = country.reputation;
            country.u21_national_team.call_up_squad_with_policy(
                candidates,
                date,
                country.id,
                &country.generator_data.national_team_names,
                &u21_policy,
            );
        });
    }
}

impl SimulatorData {
    /// Release players from their clubs only when an international window opens.
    pub fn process_world_national_team_callups(&mut self) {
        let date = self.date.date();
        if !InternationalCalendar::opens_on(date) && !NationalTeam::is_tournament_start(date) {
            return;
        }
        NationalTeam::select_world_squads(&mut self.continents, date);

        // Apply Int / IntU21 statuses across every club in every continent.
        // Senior first, then U21 — the U21 pass only toggles IntU21, so
        // the two never clash on the same player (the pools are disjoint).
        NationalTeam::apply_callup_statuses_across_world(&mut self.continents, date);
        NationalTeam::apply_u21_callup_statuses_across_world(&mut self.continents, date);
    }

    /// World-level Int release. Runs after all matches (continent
    /// matches + global tournament matches) so a tournament final
    /// landing on a release date is played with squad statuses still
    /// attached. Squad data itself is preserved for the squad UI; only
    /// the per-player Int flag is cleared.
    pub fn process_world_national_team_release(&mut self) {
        let date = self.date.date();
        let need_release =
            InternationalCalendar::closes_on(date) || NationalTeam::is_tournament_end(date);
        if !need_release {
            return;
        }
        NationalTeam::release_callup_statuses_across_world(&mut self.continents);
        NationalTeam::release_u21_callup_statuses_across_world(&mut self.continents);
    }
}
