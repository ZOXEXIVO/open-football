use crate::continent::Continent;
use crate::continent::national::{CompetitionPhase, NationalTeamCompetition};
use crate::world::SimulatorData;
use crate::{
    HappinessEventCause, HappinessEventContext, HappinessEventScope, HappinessEventSeverity,
    HappinessEventType, NationalTeamEventContext, NationalTeamEventKind, NationalTeamLevel, Player,
    PlayerStatusType,
};
use crate::{InternationalCalendar, NationalSelectionPolicy, NationalTeam};
use chrono::{Datelike, NaiveDate};
use rayon::prelude::*;
use rustc_hash::{FxHashMap, FxHashSet};

struct Callups {
    senior: FxHashSet<u32>,
    youth: FxHashSet<u32>,
    youth_policy: NationalSelectionPolicy,
}

impl Callups {
    fn new(continents: &[Continent], ordinary: bool) -> Self {
        let senior = if ordinary {
            continents
                .iter()
                .flat_map(|c| &c.countries)
                .map(|c| c.id)
                .collect()
        } else {
            FxHashSet::default()
        };
        Self {
            youth: senior.clone(),
            senior,
            youth_policy: NationalSelectionPolicy::under21(),
        }
    }

    fn participants(&mut self, level: NationalTeamLevel) -> &mut FxHashSet<u32> {
        match level {
            NationalTeamLevel::Senior => &mut self.senior,
            NationalTeamLevel::Under21 => &mut self.youth,
        }
    }
}

impl NationalTeam {
    /// Select both squads from clubs worldwide. The opening selection and
    /// international windows share this pass. Only a window puts players on duty.
    pub fn select_world_squads(continents: &mut [Continent], date: NaiveDate) {
        let callups = Callups::new(continents, true);
        Self::select_for(continents, date, &callups);
    }

    fn select_for(continents: &mut [Continent], date: NaiveDate, callups: &Callups) {
        let mut candidates_by_country = Self::collect_all_candidates_by_country(continents, date);
        let senior_work: Vec<_> = continents
            .iter_mut()
            .flat_map(|c| c.countries.iter_mut())
            .filter(|country| callups.senior.contains(&country.id))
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
            .filter(|country| callups.senior.contains(&country.id))
            .flat_map(|c| c.national_team.squad.iter().map(|sp| sp.player_id))
            .collect();

        let mut u21_candidates_by_country = Self::collect_all_candidates_by_country_with_policy(
            continents,
            date,
            &callups.youth_policy,
        );
        for candidates in u21_candidates_by_country.values_mut() {
            candidates.retain(|c| !senior_selected.contains(&c.player_id));
        }
        let u21_work: Vec<_> = continents
            .iter_mut()
            .flat_map(|c| c.countries.iter_mut())
            .filter(|country| callups.youth.contains(&country.id))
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
                &callups.youth_policy,
            );
        });
    }
}

impl NationalTeamCompetition {
    fn needs_squad(&self, date: NaiveDate) -> bool {
        self.phase == CompetitionPhase::GroupStage
            && self.rosters.is_empty()
            && self
                .tournament_groups
                .iter()
                .flat_map(|g| &g.fixtures)
                .map(|f| f.date)
                .min()
                .is_some_and(|first| date >= NationalTeam::preparation_start(first))
    }

    fn obligations(&self) -> FxHashSet<u32> {
        let mut active = FxHashSet::default();
        if self.phase == CompetitionPhase::GroupStage {
            let config = &self.config.tournament;
            let contenders = if config.best_third_placed > 0 {
                3
            } else {
                config.advance_per_group as usize
            };
            for group in &self.tournament_groups {
                if group.is_complete() {
                    active.extend(
                        group
                            .standings
                            .iter()
                            .take(contenders)
                            .map(|s| s.country_id),
                    );
                } else {
                    active.extend(&group.team_country_ids);
                }
            }
        } else if self.phase == CompetitionPhase::Knockout
            && let Some(bracket) = self.knockout.last()
        {
            for tie in &bracket.fixtures {
                if let Some(winner) = tie
                    .result
                    .as_ref()
                    .and_then(|r| r.winner(tie.home_country_id, tie.away_country_id))
                {
                    active.insert(winner);
                } else {
                    active.extend([tie.home_country_id, tie.away_country_id]);
                }
            }
        }
        active
    }
}

struct FinalOutcome {
    country: u32,
    level: NationalTeamLevel,
    won: bool,
}

impl FinalOutcome {
    fn apply(&self, player: &mut Player) {
        let (event, magnitude) = if self.won {
            (HappinessEventType::NationalTeamTriumph, 14.0)
        } else {
            (HappinessEventType::NationalTeamHeartbreak, -8.0)
        };
        let caps = match self.level {
            NationalTeamLevel::Senior => player.player_attributes.international_apps,
            NationalTeamLevel::Under21 => player.player_attributes.under_21_international_apps,
        };
        let mut national =
            NationalTeamEventContext::new(NationalTeamEventKind::NationalTeamRoleGrowing)
                .with_country(self.country)
                .with_previous_caps(caps)
                .with_competition_window(true);
        national.level = self.level;
        let context = HappinessEventContext::new(
            HappinessEventCause::Other,
            HappinessEventSeverity::from_magnitude(magnitude),
            HappinessEventScope::Personal,
        )
        .with_national_team_context(national);
        player
            .happiness
            .add_event_with_context(event, magnitude, None, context);
    }
}

impl SimulatorData {
    fn campaigns_mut(&mut self) -> impl Iterator<Item = &mut NationalTeamCompetition> {
        self.continents
            .iter_mut()
            .flat_map(|c| &mut c.national_team_competitions.competitions)
            .chain(&mut self.global_competitions.tournaments)
    }

    pub fn process_world_national_team_callups(&mut self) {
        let date = self.date.date();
        let ordinary = InternationalCalendar::opens_on(date);
        let mut callups = Callups::new(&self.continents, ordinary);
        let mut register = false;
        for campaign in self
            .continents
            .iter()
            .flat_map(|c| &c.national_team_competitions.competitions)
            .chain(&self.global_competitions.tournaments)
            .filter(|c| c.phase != CompetitionPhase::Completed)
        {
            let level = campaign.config.team_level;
            let finals = campaign.needs_squad(date);
            if finals {
                register = true;
                callups
                    .participants(level)
                    .extend(&campaign.qualified_teams);
            } else if !ordinary {
                continue;
            }
            if level.is_under21()
                && let Some(cutoff) = self
                    .football_rules
                    .national(campaign.config.id, campaign.cycle_year)
                    .and_then(|profile| profile.birth_cutoff(campaign.cycle_year))
            {
                let countries = campaign
                    .qualifying_groups
                    .iter()
                    .flat_map(|g| &g.team_country_ids)
                    .chain(&campaign.qualified_teams);
                callups
                    .youth_policy
                    .birth_cutoffs
                    .extend(countries.map(|&id| (id, cutoff)));
            }
        }
        if ordinary || register || date.day() == 1 {
            self.review_selection_dates(date);
        }
        if !ordinary && !register {
            return;
        }
        NationalTeam::select_for(&mut self.continents, date, &callups);
        if !callups.senior.is_empty() {
            NationalTeam::apply_senior_callups(&mut self.continents, date, &callups.senior);
        }
        if !callups.youth.is_empty() {
            NationalTeam::apply_u21_callups(&mut self.continents, date, &callups.youth);
        }
        if register {
            self.register_finals(date);
            self.review_selection_dates(date);
        }
    }

    fn review_selection_dates(&mut self, date: NaiveDate) {
        let mut routes = FxHashMap::default();
        let mut participants = FxHashSet::default();
        let mut registered = FxHashSet::default();
        for cup in self
            .continents
            .iter()
            .flat_map(|c| &c.national_team_competitions.competitions)
            .chain(&self.global_competitions.tournaments)
            .filter(|c| !c.config.team_level.is_under21())
        {
            let Some(first) = cup
                .config
                .schedule
                .generate_tournament_group_dates(i32::from(cup.cycle_year) - 2)
                .into_iter()
                .min()
            else {
                continue;
            };
            let deadline = NationalTeam::preparation_start(first);
            if deadline < date && cup.rosters.is_empty() {
                continue;
            }
            for &country in cup
                .qualifying_groups
                .iter()
                .flat_map(|g| &g.team_country_ids)
                .chain(&cup.qualified_teams)
                .chain(&cup.hosts)
            {
                participants.insert(country);
                if cup.released.contains(&country) {
                    continue;
                }
                let qualified =
                    cup.qualified_teams.contains(&country) || cup.hosts.contains(&country);
                if !qualified
                    && !matches!(
                        cup.phase,
                        CompetitionPhase::Qualifying | CompetitionPhase::QualifyingPlayoff
                    )
                    && !cup.intercontinental.contains(&country)
                {
                    continue;
                }
                if let Some(squad) = cup.rosters.get(&country) {
                    registered.extend(squad.iter().copied());
                }
                let best = routes.entry(country).or_insert((deadline, qualified));
                if deadline < best.0 || deadline == best.0 && qualified {
                    *best = (deadline, qualified)
                }
            }
        }
        NationalTeam::for_each_world_player(&mut self.continents, |p, _| {
            let evidence = &mut p.mind.career.international;
            if let Some(&(day, qualified)) = routes.get(&p.country_id) {
                evidence.tournament(day, qualified, registered.contains(&p.id));
            } else if evidence.selection.is_some() && participants.contains(&p.country_id) {
                evidence.eliminated(date);
            }
        });
    }

    fn register_finals(&mut self, date: NaiveDate) {
        let mut rosters = FxHashMap::default();
        for country in self.continents.iter().flat_map(|c| &c.countries) {
            for team in [&country.national_team, &country.u21_national_team] {
                let players: Vec<_> = team
                    .squad
                    .iter()
                    .map(|s| s.player_id)
                    .chain(team.generated_squad.players.iter().map(|p| p.id))
                    .collect();
                rosters.insert((country.id, team.level.is_under21()), players);
            }
        }
        for campaign in self.campaigns_mut().filter(|c| c.needs_squad(date)) {
            for &country in &campaign.qualified_teams {
                if let Some(ids) = rosters.get(&(country, campaign.config.team_level.is_under21()))
                {
                    campaign.rosters.insert(country, ids.clone());
                }
            }
        }
    }

    /// Run after both global and continental results have advanced their brackets.
    pub fn process_world_national_team_release(&mut self) {
        let date = self.date.date();
        let ordinary = InternationalCalendar::closes_on(date);
        let mut released = FxHashMap::default();
        let mut outcomes = FxHashMap::default();
        for campaign in self.campaigns_mut().filter(|c| {
            c.released.len() < c.rosters.len() || (!c.reactions_applied && c.champion.is_some())
        }) {
            let level = campaign.config.team_level;
            let active = campaign.obligations();
            for (&country, squad) in &campaign.rosters {
                if !active.contains(&country) && campaign.released.insert(country) {
                    released.extend(squad.iter().map(|&id| (id, level)));
                }
            }
            if !campaign.reactions_applied
                && let Some((winner, loser)) = campaign.finalists()
            {
                for country in [winner, loser] {
                    if let Some(squad) = campaign.rosters.get(&country) {
                        outcomes.extend(squad.iter().map(|&id| {
                            (
                                id,
                                FinalOutcome {
                                    country,
                                    level,
                                    won: country == winner,
                                },
                            )
                        }));
                    }
                }
                campaign.reactions_applied = true;
            }
        }
        if ordinary || !released.is_empty() || !outcomes.is_empty() {
            let settle = |player: &mut Player| {
                if let Some(event) = outcomes.get(&player.id) {
                    event.apply(player);
                }
                let level = released.get(&player.id);
                if level == Some(&NationalTeamLevel::Senior) {
                    let campaign = &mut player.mind.career.international;
                    if outcomes.get(&player.id).is_some_and(|event| event.won) {
                        campaign.champion(date);
                    } else {
                        campaign.eliminated(date);
                    }
                }
                if ordinary || level == Some(&NationalTeamLevel::Senior) {
                    player.statuses.remove(PlayerStatusType::Int);
                }
                if ordinary || level == Some(&NationalTeamLevel::Under21) {
                    player.statuses.remove(PlayerStatusType::IntU21);
                }
            };
            NationalTeam::for_each_world_player(&mut self.continents, |player, _| settle(player));
            self.free_agents.iter_mut().for_each(settle);
        }
    }
}
