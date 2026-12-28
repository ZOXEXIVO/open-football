//! National-team simulation, split by concern. The `NationalTeam`
//! struct lives here along with the squad/match-squad lifecycle; every
//! larger pass has been moved to a sibling module:
//!
//! | Submodule        | Concern                                                    |
//! |------------------|------------------------------------------------------------|
//! | [`types`]        | Free types and constants (staff/squad records, fixture/result, candidate, tournament window) |
//! | [`callup`]       | Candidate collection, scoring, balanced selection, reason derivation |
//! | [`synthetic`]    | Synthetic-squad and synthetic-player generation             |
//! | [`world_status`] | World-wide `PlayerStatusType::Int` apply/release passes     |
//! | [`calendar`]     | International windows and tournament-window predicates      |

use std::cmp::Reverse;
mod calendar;
mod callup;
mod matchday;
mod synthetic;
mod types;
mod world_status;

pub use calendar::{InternationalCalendar, InternationalWindow};
pub use callup::{
    NationalCallupConstraints, NationalEligibilityIssue, NationalSquadStage,
    NationalTournamentRequirements,
};
pub use types::*;

use crate::HappinessEventType;
use crate::club::team::MatchdayLeadership;
use crate::continent::national::world::{InternationalAppearances, InternationalMatchContext};
use crate::country::PeopleNameGeneratorData;
use crate::r#match::{MatchPlayer, MatchResultRaw, MatchSquad};
use crate::utils::IntegerUtils;
use crate::{
    Club, MatchTacticType, Player, PlayerCollection, PlayerPositionType, RecognitionEventContext,
    RecognitionEventKind, Tactics,
};
use chrono::NaiveDate;
use log::debug;

#[derive(Clone)]
pub struct NationalTeam {
    pub country_id: u32,
    pub country_name: String,
    /// Which level this team represents (Senior or Under21). A `Country`
    /// owns one `NationalTeam` per level; the field lets shared squad /
    /// match / stats helpers branch without the caller passing it in.
    pub level: NationalTeamLevel,
    pub staff: Vec<NationalTeamStaffMember>,
    pub squad: Vec<NationalSquadPlayer>,
    pub generated_squad: PlayerCollection,
    pub tactics: Tactics,
    pub reputation: u16,
    pub elo_rating: u16,
    pub schedule: Vec<NationalTeamFixture>,
}

impl NationalTeam {
    /// Build a senior national team (the historical default).
    pub fn new(country_id: u32, names: &PeopleNameGeneratorData) -> Self {
        Self::new_with_level(country_id, names, NationalTeamLevel::Senior)
    }

    /// Build a national team at an explicit level. Senior callers keep
    /// using [`NationalTeam::new`]; the U21 container is created via this
    /// with `NationalTeamLevel::Under21`.
    pub fn new_with_level(
        country_id: u32,
        names: &PeopleNameGeneratorData,
        level: NationalTeamLevel,
    ) -> Self {
        let staff = Self::generate_staff(country_id, names);

        NationalTeam {
            country_id,
            country_name: String::new(),
            level,
            staff,
            squad: Vec::new(),
            generated_squad: PlayerCollection::new(Vec::new()),
            tactics: Tactics::new(MatchTacticType::T442),
            reputation: 0,
            elo_rating: 1500,
            schedule: Vec::new(),
        }
    }

    fn generate_staff(
        country_id: u32,
        names: &PeopleNameGeneratorData,
    ) -> Vec<NationalTeamStaffMember> {
        DEFAULT_STAFF_ROLES
            .iter()
            .map(|&role| {
                let first_name = Self::random_name(&names.first_names);
                let last_name = Self::random_name(&names.last_names);
                let birth_year = IntegerUtils::random(1960, 1990);

                NationalTeamStaffMember {
                    first_name,
                    last_name,
                    role,
                    country_id,
                    birth_year,
                }
            })
            .collect()
    }

    fn random_name(names: &[String]) -> String {
        if names.is_empty() {
            return "Unknown".to_string();
        }
        let idx = IntegerUtils::random(0, names.len() as i32) as usize;
        names
            .get(idx)
            .cloned()
            .unwrap_or_else(|| "Unknown".to_string())
    }

    /// Unified iterator over squad picks: real players first (squad
    /// list), then synthetic depth players (from generated_squad).
    /// UI code should call this so synthetic players appear in the
    /// same surfaces as real call-ups, with reason `SyntheticDepth`.
    pub fn squad_picks(&self) -> Vec<SquadPick<'_>> {
        let mut picks: Vec<SquadPick<'_>> = self.squad.iter().map(SquadPick::Real).collect();
        picks.extend(self.generated_squad.iter().map(SquadPick::Synthetic));
        picks
    }

    /// Returns the fixture index of a pending friendly for today, if any.
    pub fn pending_friendly(&self, date: NaiveDate) -> Option<usize> {
        self.schedule
            .iter()
            .position(|f| f.date == date && f.result.is_none())
    }

    /// Apply the result of a friendly match that was played externally (in parallel).
    pub fn apply_friendly_result(
        &mut self,
        clubs: &mut [Club],
        fixture_idx: usize,
        match_result: &MatchResultRaw,
        date: NaiveDate,
    ) {
        let fixture = &self.schedule[fixture_idx];
        if fixture.result.is_some() {
            return;
        }
        let opponent_id = fixture.opponent_country_id;
        let opponent_name = fixture.opponent_country_name.clone();
        let is_home = fixture.is_home;

        let score = match_result
            .score
            .as_ref()
            .expect("match should have score");
        let home_score = score.home_team.get();
        let away_score = score.away_team.get();

        let result = NationalTeamMatchResult {
            home_score,
            away_score,
            date,
            opponent_country_id: opponent_id,
        };

        // Update player stats — only the players who actually appeared
        // in the match (starters + subs used) get an international cap
        // bumped and the debut transition. Squad members who travelled
        // but didn't get on the pitch are not "capped" — call-up alone
        // already emits `NationalTeamCallup`.
        let countries = if is_home {
            [self.country_id, opponent_id]
        } else {
            [opponent_id, self.country_id]
        };
        let appearances = InternationalAppearances::collect(
            match_result,
            countries[0],
            countries[1],
            home_score,
            away_score,
        );
        let context = InternationalMatchContext::new(date, self.level, &fixture.competition_name);
        let context = if fixture.match_id.is_empty() {
            context
        } else {
            context.fixture(&fixture.match_id)
        };
        let side = context.side(
            self.country_id,
            self.country_name.clone(),
            opponent_id,
            None,
        );

        for club in clubs.iter_mut() {
            for team in club.teams.iter_mut() {
                for player in team.players.iter_mut() {
                    let Some(appearance) = appearances.get(&player.id) else {
                        continue;
                    };
                    if appearance.country_id != self.country_id
                        || !appearance.record(player, &side, true)
                    {
                        continue;
                    }
                    if self.level.is_under21() {
                        player.player_attributes.under_21_international_apps += 1;
                        player.player_attributes.under_21_international_goals +=
                            appearance.stats.goals;
                        continue;
                    }
                    let was_uncapped = player.player_attributes.international_apps == 0;
                    player.player_attributes.international_apps += 1;

                    player.player_attributes.international_goals += appearance.stats.goals;

                    if was_uncapped {
                        // First international cap — the actual on-pitch
                        // appearance, not selection.
                        let ctx =
                            RecognitionEventContext::new(RecognitionEventKind::NationalTeamDebut)
                                .with_country(self.country_id)
                                .with_first_time(true)
                                .with_previous_caps(0);
                        player.on_recognition_award(
                            HappinessEventType::NationalTeamDebut,
                            ctx,
                            3650,
                        );
                    }
                }
            }
        }

        // Update Elo rating
        let (our_score, opp_score) = if is_home {
            (home_score, away_score)
        } else {
            (away_score, home_score)
        };
        self.update_elo(our_score, opp_score, 1500);

        self.schedule[fixture_idx].result = Some(result);

        debug!(
            "International friendly: {} vs {} - {}:{}",
            self.country_name, opponent_name, home_score, away_score
        );
    }

    /// Update Elo rating after a match
    pub fn update_elo(&mut self, our_score: u8, opponent_score: u8, opponent_elo: u16) {
        let k: f32 = 20.0;
        let expected =
            1.0 / (1.0 + 10.0_f32.powf((opponent_elo as f32 - self.elo_rating as f32) / 400.0));

        let actual = if our_score > opponent_score {
            1.0
        } else if our_score == opponent_score {
            0.5
        } else {
            0.0
        };

        let change = (k * (actual - expected)) as i16;
        self.elo_rating = (self.elo_rating as i16 + change).clamp(500, 2500) as u16;
    }

    /// Build a MatchSquad from the called-up squad + generated players.
    /// `date` drives the matchday-armband age read. Rotation defaults to
    /// [`NationalMatchImportance::Competitive`] — the historical callers
    /// are all competitive fixtures.
    pub fn build_match_squad(&self, clubs: &[Club], date: NaiveDate) -> MatchSquad {
        let club_refs: Vec<&Club> = clubs.iter().collect();
        self.build_match_squad_from_refs(&club_refs, date)
    }

    /// Build a MatchSquad searching across all provided clubs (including foreign).
    /// This variant accepts refs so the caller can collect clubs from multiple
    /// countries. `date` is plumbed through to the matchday-armband resolver so
    /// the senior leader is picked against the player's age at kickoff rather
    /// than a guessed "now". Rotation defaults to
    /// [`NationalMatchImportance::Competitive`]; callers that know the stakes
    /// should use [`build_match_squad_from_refs_with_importance`](Self::build_match_squad_from_refs_with_importance).
    pub fn build_match_squad_from_refs(&self, clubs: &[&Club], date: NaiveDate) -> MatchSquad {
        self.build_match_squad_from_refs_with_importance(
            clubs,
            date,
            NationalMatchImportance::Competitive,
        )
    }

    /// Rotation-aware match-squad builder. `importance` decides how far
    /// the XI drifts from the strongest-available eleven: knockouts field
    /// the best fit XI, group qualifiers rotate for fatigue and blood the
    /// odd uncapped youngster, friendlies experiment freely. The per-slot
    /// picks below select on the rotation-aware scores from
    /// [`super::matchday`] instead of raw ability, so a tired regular
    /// yields to a fresher deputy and fringe players earn low-stakes
    /// minutes — the previous builder always fielded the identical XI.
    pub fn build_match_squad_from_refs_with_importance(
        &self,
        clubs: &[&Club],
        date: NaiveDate,
        importance: NationalMatchImportance,
    ) -> MatchSquad {
        let team_id = self.country_id;
        let team_name = self.country_name.clone();
        let all_players = self.collect_match_pool(clubs);
        let readings = matchday::NationalMatchday::new(&all_players, importance, date);
        let (main_squad, mut used_ids) = self.select_starting_squad(&all_players, &readings);
        let substitutes = self.select_substitutes(&all_players, &mut used_ids, &readings);
        let (captain_id, vice_captain_id) =
            MatchdayLeadership::from_match_squad_at(None, None, &main_squad, date);

        MatchSquad {
            team_id,
            team_name,
            tactics: self.tactics.clone(),
            main_squad,
            substitutes,
            captain_id,
            vice_captain_id,
            penalty_taker_id: None,
            free_kick_taker_id: None,
            selection_omissions: Vec::new(),
            overlooked: Vec::new(),
            selection: Default::default(),
            coach_snapshot: None,
            coach_card: None,
            familiarity: None,
        }
    }

    fn collect_match_pool<'a>(&'a self, clubs: &[&'a Club]) -> Vec<&'a Player> {
        let mut all_players: Vec<&Player> = Vec::new();
        for pick in &self.squad {
            // Search the selected club first. A loan or a transfer after the
            // call-up can move a player across a border without ending duty.
            let locate = |club: &&'a Club| {
                club.teams
                    .iter()
                    .find_map(|team| team.players.find(pick.player_id))
            };
            let player = clubs
                .iter()
                .find(|c| c.id == pick.club_id)
                .and_then(locate)
                .or_else(|| clubs.iter().find_map(locate));
            if let Some(player) = player
                && !player.player_attributes.is_injured
                && !player.international_retired
                && !player.retired
            {
                all_players.push(player);
            }
        }
        for player in &self.generated_squad {
            all_players.push(player);
        }
        all_players
    }

    fn select_starting_squad(
        &self,
        all_players: &[&Player],
        readings: &matchday::NationalMatchday,
    ) -> (Vec<MatchPlayer>, Vec<u32>) {
        let team_id = self.country_id;
        let required_positions = self.tactics.positions();
        let mut main_squad: Vec<MatchPlayer> = Vec::with_capacity(11);
        let mut used_ids: Vec<u32> = Vec::new();

        let natural_gk = all_players
            .iter()
            .filter(|player| {
                player
                    .positions
                    .positions
                    .iter()
                    .any(|position| position.position == PlayerPositionType::Goalkeeper)
            })
            .max_by(|a, b| readings.compare(a, b, None));
        let gk_choice = natural_gk.copied().or_else(|| {
            all_players
                .iter()
                .max_by(|a, b| readings.compare(a, b, Some(PlayerPositionType::Goalkeeper)))
                .copied()
        });
        if let Some(gk) = gk_choice {
            main_squad.push(MatchPlayer::from_player(
                team_id,
                gk,
                PlayerPositionType::Goalkeeper,
                false,
                None,
            ));
            used_ids.push(gk.id);
        }

        for &position in required_positions.iter() {
            if position == PlayerPositionType::Goalkeeper {
                continue;
            }
            if main_squad.len() >= 11 {
                break;
            }
            let best = all_players
                .iter()
                .filter(|player| !used_ids.contains(&player.id))
                .filter(|player| {
                    !player
                        .positions
                        .positions
                        .iter()
                        .any(|slot| slot.position == PlayerPositionType::Goalkeeper)
                })
                .max_by(|a, b| readings.compare(a, b, Some(position)));
            if let Some(player) = best {
                main_squad.push(MatchPlayer::from_player(
                    team_id, player, position, false, None,
                ));
                used_ids.push(player.id);
            }
        }

        while main_squad.len() < 11 {
            let best = all_players
                .iter()
                .filter(|player| !used_ids.contains(&player.id))
                .max_by(|a, b| readings.compare(a, b, None));
            let Some(player) = best else {
                break;
            };
            main_squad.push(MatchPlayer::from_player(
                team_id,
                player,
                player.position(),
                false,
                None,
            ));
            used_ids.push(player.id);
        }
        (main_squad, used_ids)
    }

    fn select_substitutes(
        &self,
        all_players: &[&Player],
        used_ids: &mut Vec<u32>,
        readings: &matchday::NationalMatchday,
    ) -> Vec<MatchPlayer> {
        let team_id = self.country_id;
        let mut substitutes: Vec<MatchPlayer> = Vec::with_capacity(7);
        let remaining: Vec<&&Player> = all_players
            .iter()
            .filter(|player| !used_ids.contains(&player.id))
            .collect();

        if let Some(gk) = remaining
            .iter()
            .filter(|player| {
                player
                    .positions
                    .positions
                    .iter()
                    .any(|position| position.position == PlayerPositionType::Goalkeeper)
            })
            .max_by(|a, b| readings.compare(a, b, None))
        {
            substitutes.push(MatchPlayer::from_player(
                team_id,
                gk,
                PlayerPositionType::Goalkeeper,
                false,
                None,
            ));
            used_ids.push(gk.id);
        }

        let mut bench_remaining: Vec<&&Player> = remaining
            .iter()
            .filter(|player| !used_ids.contains(&player.id))
            .copied()
            .collect();
        bench_remaining.sort_by(|a, b| readings.compare(b, a, None));
        for player in bench_remaining.iter().take(6) {
            substitutes.push(MatchPlayer::from_player(
                team_id,
                player,
                player.position(),
                false,
                None,
            ));
        }
        substitutes
    }

    /// Build a synthetic opponent squad for friendly matches
    pub fn build_synthetic_opponent_squad(
        opponent_country_id: u32,
        opponent_name: &str,
    ) -> MatchSquad {
        let team_id = opponent_country_id;

        // Generate 18 synthetic players with moderate ability
        let now = NaiveDate::from_ymd_opt(2024, 1, 1).unwrap();
        let positions = &SYNTHETIC_POSITIONS[..18];

        let mut players: Vec<Player> = Vec::new();
        for (idx, &pos) in positions.iter().enumerate() {
            let ability = IntegerUtils::random(80, 140) as u8;
            let player = Self::generate_synthetic_player(
                opponent_country_id,
                now,
                pos,
                ability,
                idx as u32 + 50, // offset to avoid ID collision
            );
            players.push(player);
        }

        let tactics = Tactics::new(MatchTacticType::T442);
        let required_positions = tactics.positions();

        let mut main_squad: Vec<MatchPlayer> = Vec::with_capacity(11);
        let mut used_ids: Vec<u32> = Vec::new();

        // GK — fall back to any player if no natural keeper so we never
        // field an empty goal (see `build_match_squad_from_refs` for the
        // same bug when natural pool was exhausted).
        let gk_choice = players
            .iter()
            .find(|p| {
                p.positions
                    .positions
                    .iter()
                    .any(|pos| pos.position == PlayerPositionType::Goalkeeper)
            })
            .or_else(|| players.first());
        if let Some(gk) = gk_choice {
            main_squad.push(MatchPlayer::from_player(
                team_id,
                gk,
                PlayerPositionType::Goalkeeper,
                false,
                None,
            ));
            used_ids.push(gk.id);
        }

        // Outfield
        for &pos in required_positions.iter() {
            if pos == PlayerPositionType::Goalkeeper || main_squad.len() >= 11 {
                continue;
            }
            if let Some(player) = players
                .iter()
                .filter(|p| !used_ids.contains(&p.id))
                .max_by_key(|p| (p.positions.get_level(pos), Reverse(p.id)))
            {
                main_squad.push(MatchPlayer::from_player(team_id, player, pos, false, None));
                used_ids.push(player.id);
            }
        }

        // Subs
        let substitutes: Vec<MatchPlayer> = players
            .iter()
            .filter(|p| !used_ids.contains(&p.id))
            .take(7)
            .map(|p| {
                let pos = p.position();
                MatchPlayer::from_player(team_id, p, pos, false, None)
            })
            .collect();

        // Synthetic opponents have no persistent hierarchy either; pick the
        // best leader from the generated XI for the armband. `now` is the
        // anchor every synthetic player's birth date was generated against,
        // so age reads here line up with how the squad was built.
        let (captain_id, vice_captain_id) =
            MatchdayLeadership::from_match_squad_at(None, None, &main_squad, now);

        MatchSquad {
            team_id,
            team_name: opponent_name.to_string(),
            tactics,
            main_squad,
            substitutes,
            captain_id,
            vice_captain_id,
            penalty_taker_id: None,
            free_kick_taker_id: None,
            selection_omissions: Vec::new(),
            overlooked: Vec::new(),
            selection: Default::default(),
            coach_snapshot: None,
            coach_card: None,
            familiarity: None,
        }
    }
}

#[cfg(test)]
mod tests;
