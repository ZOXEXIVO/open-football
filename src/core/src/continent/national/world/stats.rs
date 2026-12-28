//! Post-match world-wide writes: caps/goals/reputation, Elo, schedule.
//!
//! Each helper walks every continent so foreign-based squad members
//! receive their stat bumps regardless of where the match was played
//! or which competition it belonged to. Reused by both the
//! continental qualifier orchestrator and the global tournament
//! processor — single source of truth for "what happens after a
//! national-team match".

use chrono::NaiveDate;
use rustc_hash::{FxHashMap, FxHashSet};
use std::sync::Arc;

use super::lookups::WorldCountryLookup;
use crate::club::player::events::match_exertion::MatchWork;
use crate::club::player::statistics::{
    AppearanceContext, AppearanceEvidence, MatchPerformance, NationalAppearanceSide,
};
use crate::competitions::RoundId;
use crate::continent::Continent;
use crate::continent::competitions::CompetitionStage;
use crate::country::national::{NationalTeamFixture, NationalTeamMatchResult};
use crate::r#match::FieldSquad;
use crate::r#match::{MatchResultRaw, PlayerMatchEndStats};
use crate::{
    HappinessEventType, InternationalStatistics, NationalTeamLevel, Player, PlayerPositionType,
    TeamInfo,
};

/// A performance plus its original physical evidence and role stints.
pub struct InternationalAppearance<'a> {
    pub stats: &'a PlayerMatchEndStats,
    result: &'a MatchResultRaw,
    team: u32,
    performance: MatchPerformance,
    pub position: Option<PlayerPositionType>,
    pub is_starter: bool,
    pub is_motm: bool,
    /// Goals his own side conceded — the GK clean-sheet input.
    pub team_goals_against: u8,
    /// The country he turned out for, read from the squad that named
    /// him rather than from his passport.
    pub country_id: u32,
}

impl InternationalAppearance<'_> {
    pub(crate) fn record(
        &self,
        player: &mut Player,
        context: &Arc<AppearanceContext>,
        friendly: bool,
    ) -> bool {
        let side = context.national_side.expect("international side");
        let is_keeper = self
            .position
            .map_or_else(|| player.position().is_goalkeeper(), |p| p.is_goalkeeper());
        let id = player.id;
        let stats = player.international_statistics_mut(
            context.season,
            side.level,
            side.country,
            &context.competition_slug,
        );
        let fresh = stats.add_appearance_evidence(AppearanceEvidence {
            context: Arc::clone(context),
            position: self.position,
            performance: Some(self.performance),
            appearances: 1,
            starts: Some(u16::from(self.is_starter)),
            minutes: Some(
                self.result
                    .participation
                    .duration_ms(self.team, id)
                    .map_or_else(
                        || u32::from(self.stats.minutes_played),
                        |ms| (ms / 60_000) as u32,
                    ),
            ),
            is_loan: false,
        });
        if fresh {
            stats.record_match_line(
                self.stats,
                self.stats.match_rating,
                self.is_starter,
                self.is_motm,
                is_keeper,
                self.team_goals_against,
            );
            if let Some(date) = context.date {
                let work = if friendly {
                    MatchWork::Friendly
                } else if side.level.is_under21() {
                    MatchWork::Development
                } else {
                    MatchWork::Competitive
                };
                self.develop(player, date);
                player.apply_match_exposure(
                    self.result,
                    self.team,
                    self.is_starter,
                    date,
                    context.fixture_id.as_deref().unwrap_or_default(),
                    work,
                );
                player.international_appearance(date, side.level, self.position);
            }
        }
        fresh
    }

    fn develop(&self, player: &mut Player, date: NaiveDate) {
        let standard = self.result.standard_of_football;
        let id = player.id;
        let mut stints = self
            .result
            .participation
            .stints
            .iter()
            .filter(|s| s.team_id == self.team && s.player_id == id)
            .peekable();
        if stints.peek().is_none() {
            let minutes = self.result.physical_snapshots.get(&id).map_or_else(
                || f32::from(self.stats.minutes_played),
                |s| s.minutes_played,
            );
            player.develop_from_football(
                minutes,
                standard,
                self.position.unwrap_or_else(|| player.position()),
                date,
            );
        }
        for stint in stints {
            let minutes = stint.to_ms.saturating_sub(stint.from_ms) as f32 / 60_000.0;
            player.develop_from_football(minutes, standard, stint.position, date);
        }
    }
}

/// Which national fixture the appearances belong to. Carried alongside
/// the appearance map so the per-season stat slices can be labelled
/// with the competition that actually produced them.
pub struct InternationalMatchContext<'a> {
    round: Option<CompetitionStage>,
    pub date: NaiveDate,
    fixture: Option<&'a str>,
    pub season_start_year: u16,
    pub level: NationalTeamLevel,
    /// Competition name as configured ("UEFA U21 Championship",
    /// "FIFA World Cup"). Empty for a fixture with no competition
    /// behind it; the slice then renders under the generic label.
    pub competition_name: &'a str,
}

impl<'a> InternationalMatchContext<'a> {
    pub fn new(date: NaiveDate, level: NationalTeamLevel, competition_name: &'a str) -> Self {
        Self {
            date,
            fixture: None,
            round: None,
            season_start_year: InternationalStatistics::season_of(date),
            level,
            competition_name,
        }
    }

    pub fn fixture(mut self, id: &'a str) -> Self {
        self.fixture = Some(id);
        self
    }

    pub(crate) fn played(mut self, raw: &MatchResultRaw) -> Self {
        self.round = raw
            .fixture
            .and_then(|fixture| fixture.identity)
            .and_then(|identity| match identity.round {
                RoundId::Qualifying { .. } | RoundId::Playoff(_) => {
                    Some(CompetitionStage::Qualifying)
                }
                RoundId::Group(_) => Some(CompetitionStage::GroupStage),
                RoundId::Knockout(32) => Some(CompetitionStage::RoundOf32),
                RoundId::Knockout(16) => Some(CompetitionStage::RoundOf16),
                RoundId::Knockout(8) => Some(CompetitionStage::QuarterFinals),
                RoundId::Knockout(4) => Some(CompetitionStage::SemiFinals),
                RoundId::Knockout(2) => Some(CompetitionStage::Final),
                _ => None,
            });
        self
    }

    pub(crate) fn side(
        &self,
        country: u32,
        name: String,
        opponent: u32,
        opponent_reputation: Option<u16>,
    ) -> Arc<AppearanceContext> {
        let id = self.fixture.map(Arc::from).unwrap_or_else(|| {
            Arc::from(format!(
                "int-{}-{}-{}-{}",
                self.date,
                country,
                opponent,
                self.level.as_i18n_key()
            ))
        });
        Arc::new(AppearanceContext {
            fixture_id: Some(id),
            date: Some(self.date),
            season: self.season_start_year,
            cup_edition: None,
            club_id: None,
            team_id: None,
            team_type: None,
            national_side: Some(NationalAppearanceSide {
                country,
                opponent,
                level: self.level,
            }),
            side: TeamInfo {
                name,
                slug: String::new(),
                reputation: 0,
                league_name: String::new(),
                league_slug: String::new(),
            },
            competition: None,
            competition_slug: self.competition_name.to_owned(),
            round: self.round,
            opponent_team_id: None,
            opponent_reputation,
            league_reputation: None,
            standard: None,
        })
    }
}

/// Turn a played national-team match into the per-player appearance map
/// the world sweep consumes.
///
/// The engine writes a stat line only for players it had on the pitch,
/// so `player_stats` is the appearance set — an unused substitute is
/// named in a squad and absent here, which is what keeps him from
/// collecting a phantom cap. Starter-vs-substitute and the side a
/// player turned out for both come from the match squads.
pub struct InternationalAppearances;

impl InternationalAppearances {
    pub fn collect<'a>(
        raw: &'a MatchResultRaw,
        home_country_id: u32,
        away_country_id: u32,
        home_score: u8,
        away_score: u8,
    ) -> FxHashMap<u32, InternationalAppearance<'a>> {
        raw.player_stats
            .iter()
            .filter_map(|(&player_id, stats)| {
                let played = |side: &FieldSquad| {
                    side.main.contains(&player_id)
                        || side.substitutes_used.contains(&player_id)
                        || (side.substitutes.contains(&player_id)
                            && (raw.substitutions.iter().any(|change| {
                                change.team_id == side.team_id && change.player_in_id == player_id
                            }) || (raw.substitutions.is_empty()
                                && side.substitutes_used.is_empty()
                                && stats.minutes_played > 0)))
                };
                let is_home = played(&raw.left_team_players);
                if !is_home && !played(&raw.right_team_players) {
                    return None;
                }
                let squad = if is_home {
                    &raw.left_team_players
                } else {
                    &raw.right_team_players
                };
                let appearance = InternationalAppearance {
                    result: raw,
                    team: squad.team_id,
                    stats,
                    performance: MatchPerformance::from_result(stats, raw, player_id),
                    position: squad.played_slot(player_id),
                    is_starter: squad.main.contains(&player_id),
                    is_motm: raw.player_of_the_match_id == Some(player_id),
                    team_goals_against: if is_home { away_score } else { home_score },
                    country_id: if is_home {
                        home_country_id
                    } else {
                        away_country_id
                    },
                };
                Some((player_id, appearance))
            })
            .collect()
    }
}

/// World-wide post-match stat writes: appearance ledgers, caps, goals and
/// reputation.
pub struct WorldInternationalStats;

/// Update apps/goals/reputation for every player who actually appeared
/// in the match, no matter which continent their club sits on.
/// `appearances` is the on-pitch appearance set (starters + subs used)
/// — squad members who didn't play are absent from it, so they don't
/// get a fake cap or a fake `NationalTeamDebut` event.
///
/// Country-weighted reputation gains: stronger nations push the
/// reputation needle further (a goal at a World Cup for Brazil counts
/// for more than the same goal for a Tier-3 nation), bounded at 0.5x
/// to 2.0x so the curve doesn't explode at extremes.
impl WorldInternationalStats {
    pub fn apply(
        continents: &mut [Continent],
        home_country_id: u32,
        away_country_id: u32,
        appearances: &FxHashMap<u32, InternationalAppearance<'_>>,
        ctx: &InternationalMatchContext<'_>,
    ) {
        Self::apply_for_level(
            continents,
            home_country_id,
            away_country_id,
            appearances,
            ctx,
        );
    }

    /// Level-aware post-match write. Every appearance books its stat line
    /// into the player's own national-team ledger
    /// ([`Player::international_statistics_mut`](crate::Player::international_statistics_mut))
    /// — the club career ledger is untouched, because a cap is earned for a
    /// country and not for an employer.
    ///
    /// On top of that, `ctx.level` decides the caps side: Senior bumps
    /// `international_apps` / `international_goals`, reputation, and fires
    /// the first-cap debut event; U21 bumps only
    /// `under_21_international_apps` / `under_21_international_goals` — it
    /// never touches senior caps or fires the senior debut event, so a
    /// player's senior record is built solely by senior appearances.
    pub fn apply_for_level(
        continents: &mut [Continent],
        home_country_id: u32,
        away_country_id: u32,
        appearances: &FxHashMap<u32, InternationalAppearance<'_>>,
        ctx: &InternationalMatchContext<'_>,
    ) {
        let is_senior = ctx.level == NationalTeamLevel::Senior;
        let side = |country, opponent| {
            ctx.side(
                country,
                WorldCountryLookup::name(continents, country),
                opponent,
                WorldCountryLookup::find(continents, opponent).map(|nation| nation.reputation),
            )
        };
        let sides = [
            side(home_country_id, away_country_id),
            side(away_country_id, home_country_id),
        ];
        let mut clubs = FxHashSet::default();
        let mut pending = appearances.keys().copied().collect::<FxHashSet<_>>();
        let mut weights = FxHashMap::default();
        for id in [home_country_id, away_country_id] {
            let Some(country) = WorldCountryLookup::find(continents, id) else {
                continue;
            };
            let team = if is_senior {
                &country.national_team
            } else {
                &country.u21_national_team
            };
            let weight = (0.4 + 1.6 * (f32::from(country.reputation) / 10_000.0)).clamp(0.4, 2.0);
            weights.insert(id, weight);
            for player in &team.generated_squad {
                pending.remove(&player.id);
            }
            clubs.extend(
                team.squad
                    .iter()
                    .filter(|pick| pending.contains(&pick.player_id))
                    .map(|pick| pick.club_id),
            );
        }

        // Usually only the selected players' clubs need visiting. A move since
        // selection (or a legacy result without club ids) needs a second pass.
        for registered in [true, false] {
            for club in continents
                .iter_mut()
                .flat_map(|c| &mut c.countries)
                .flat_map(|c| &mut c.clubs)
                .filter(|club| clubs.contains(&club.id) == registered)
            {
                if pending.is_empty() {
                    return;
                }
                for player in club.teams.players_mut() {
                    if pending.remove(&player.id) {
                        let appearance = &appearances[&player.id];
                        let side = &sides[usize::from(appearance.country_id != home_country_id)];
                        let weight = weights.get(&appearance.country_id).copied().unwrap_or(1.0);
                        Self::apply_player(player, appearance, side, is_senior, weight);
                    }
                }
            }
        }
    }

    fn apply_player(
        player: &mut Player,
        appearance: &InternationalAppearance<'_>,
        side: &Arc<AppearanceContext>,
        senior: bool,
        country_weight: f32,
    ) {
        if !appearance.record(player, side, false) {
            return;
        }
        let goals = appearance.stats.goals;
        if !senior {
            player.player_attributes.under_21_international_apps += 1;
            player.player_attributes.under_21_international_goals += goals;
            return;
        }
        let was_uncapped = player.player_attributes.international_apps == 0;
        player.player_attributes.international_apps += 1;
        player.player_attributes.international_goals += goals;

        let raw = (15.0 + f32::from(goals.min(3)) * 20.0) * country_weight;
        player.player_attributes.update_reputation(
            (raw * 0.6) as i16,
            (raw * 0.8) as i16,
            raw as i16,
        );
        if was_uncapped {
            player
                .happiness
                .add_event_default_with_cooldown(HappinessEventType::NationalTeamDebut, 3650);
        }
    }
}

/// World-wide Elo update for both countries after a national-team match.
pub struct WorldElo;

/// Update Elo for both countries after a national-team match.
/// Operates across the entire world so a continental qualifier and a
/// global tournament both go through the same Elo path.
impl WorldElo {
    pub fn apply(
        continents: &mut [Continent],
        home_country_id: u32,
        away_country_id: u32,
        home_score: u8,
        away_score: u8,
        level: NationalTeamLevel,
    ) {
        let rating = |id| {
            WorldCountryLookup::find(continents, id).map_or(1500, |country| match level {
                NationalTeamLevel::Senior => country.national_team.elo_rating,
                NationalTeamLevel::Under21 => country.u21_national_team.elo_rating,
            })
        };
        let (home, away) = (rating(home_country_id), rating(away_country_id));
        for (id, scored, conceded, opponent) in [
            (home_country_id, home_score, away_score, away),
            (away_country_id, away_score, home_score, home),
        ] {
            if let Some(country) = WorldCountryLookup::find_mut(continents, id) {
                let team = match level {
                    NationalTeamLevel::Senior => &mut country.national_team,
                    NationalTeamLevel::Under21 => &mut country.u21_national_team,
                };
                team.update_elo(scored, conceded, opponent);
            }
        }
    }
}
/// World-wide national-team schedule write.
pub struct WorldCountrySchedule;

/// Push a fixture entry into each country's national-team schedule so
/// the web layer can render the match in both teams' fixture lists.
impl WorldCountrySchedule {
    #[allow(clippy::too_many_arguments)]
    pub fn record(
        continents: &mut [Continent],
        date: NaiveDate,
        home_country_id: u32,
        away_country_id: u32,
        home_name: &str,
        away_name: &str,
        home_score: u8,
        away_score: u8,
        competition_name: &str,
        match_id: &str,
        level: NationalTeamLevel,
    ) -> bool {
        let mut fresh = true;
        for continent in continents.iter_mut() {
            for country in continent.countries.iter_mut() {
                // Route the fixture into the schedule of the matching level —
                // U21 fixtures must not appear in the senior fixture list.
                let is_home = country.id == home_country_id;
                let is_away = country.id == away_country_id;
                if !is_home && !is_away {
                    continue;
                }
                let schedule = match level {
                    NationalTeamLevel::Senior => &mut country.national_team.schedule,
                    NationalTeamLevel::Under21 => &mut country.u21_national_team.schedule,
                };
                if let Some(existing) = schedule.iter_mut().find(|f| f.match_id == match_id) {
                    if existing.result.is_some() {
                        fresh = false;
                    } else {
                        existing.result = Some(NationalTeamMatchResult {
                            home_score: if is_home { home_score } else { away_score },
                            away_score: if is_home { away_score } else { home_score },
                            date,
                            opponent_country_id: existing.opponent_country_id,
                        });
                    }
                    continue;
                }
                if is_home {
                    schedule.push(NationalTeamFixture {
                        date,
                        opponent_country_id: away_country_id,
                        opponent_country_name: away_name.to_string(),
                        is_home: true,
                        competition_name: competition_name.to_string(),
                        match_id: match_id.to_string(),
                        result: Some(NationalTeamMatchResult {
                            home_score,
                            away_score,
                            date,
                            opponent_country_id: away_country_id,
                        }),
                    });
                } else {
                    schedule.push(NationalTeamFixture {
                        date,
                        opponent_country_id: home_country_id,
                        opponent_country_name: home_name.to_string(),
                        is_home: false,
                        competition_name: competition_name.to_string(),
                        match_id: match_id.to_string(),
                        result: Some(NationalTeamMatchResult {
                            home_score: away_score,
                            away_score: home_score,
                            date,
                            opponent_country_id: home_country_id,
                        }),
                    });
                }
            }
        }
        fresh
    }
}
