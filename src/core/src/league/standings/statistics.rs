use crate::league::LeagueTable;
use crate::r#match::MatchResult;
use crate::{Club, PlayerPositionType};
use log::debug;
use rustc_hash::{FxHashMap, FxHashSet};

#[derive(Debug, Clone)]
pub struct LeagueStatistics {
    completed: FxHashSet<(u32, String)>,
    keeper_starts: FxHashMap<u32, u16>,
    pub total_goals: u32,
    pub total_matches: u32,
    pub top_scorer: Option<(u32, u16)>,
    pub top_assists: Option<(u32, u16)>,
    pub clean_sheets: FxHashMap<u32, u16>,
    pub competitive_balance_index: f32,
    pub average_attendance: u32,
    pub highest_scoring_match: Option<(u32, u32, u8, u8)>,
    pub biggest_win: Option<(u32, u32, u8)>,
    pub longest_unbeaten_run: Option<(u32, u8)>,
}

impl Default for LeagueStatistics {
    fn default() -> Self {
        Self::new()
    }
}

impl LeagueStatistics {
    pub fn new() -> Self {
        LeagueStatistics {
            completed: FxHashSet::default(),
            keeper_starts: FxHashMap::default(),
            total_goals: 0,
            total_matches: 0,
            top_scorer: None,
            top_assists: None,
            clean_sheets: FxHashMap::default(),
            competitive_balance_index: 1.0,
            average_attendance: 0,
            highest_scoring_match: None,
            biggest_win: None,
            longest_unbeaten_run: None,
        }
    }

    pub fn process_match_result(&mut self, result: &MatchResult) {
        if result.friendly || !self.completed.insert((result.league_id, result.id.clone())) {
            return;
        }
        let home = result.score.home_team.get();
        let away = result.score.away_team.get();
        let total = u32::from(home) + u32::from(away);
        self.total_goals += total;
        self.total_matches += 1;
        if self
            .highest_scoring_match
            .is_none_or(|(_, _, h, a)| total > u32::from(h) + u32::from(a))
        {
            self.highest_scoring_match =
                Some((result.home_team_id, result.away_team_id, home, away));
        }
        let margin = home.abs_diff(away);
        if margin > 0 && self.biggest_win.is_none_or(|(_, _, diff)| margin > diff) {
            let (winner, loser) = if home > away {
                (result.home_team_id, result.away_team_id)
            } else {
                (result.away_team_id, result.home_team_id)
            };
            self.biggest_win = Some((winner, loser, margin));
        }
        self.observe_keepers(result);
    }

    fn observe_keepers(&mut self, result: &MatchResult) {
        let Some(raw) = result.details.as_ref() else {
            return;
        };
        let goals = raw.goal_timeline();
        let mut keepers = FxHashMap::<u32, (u64, bool, bool)>::default();
        for stint in raw
            .participation
            .stints
            .iter()
            .filter(|s| s.position == PlayerPositionType::Goalkeeper)
        {
            let home = stint.team_id == result.home_team_id;
            let conceded = if home {
                result.score.away_team.get()
            } else {
                result.score.home_team.get()
            };
            let line = keepers.entry(stint.player_id).or_default();
            line.0 += stint.to_ms.saturating_sub(stint.from_ms);
            line.1 |= stint.from_ms == 0;
            let mut observed = 0usize;
            for &(time, scored_by_home) in &goals {
                if scored_by_home != home {
                    observed += 1;
                    line.2 |= (stint.from_ms..stint.to_ms).contains(&time);
                }
            }
            // An incomplete scoring timeline cannot establish that a
            // concession fell outside this goalkeeper's stint.
            line.2 |= observed != usize::from(conceded);
        }
        for (keeper, (duration, started, conceded)) in keepers {
            if started {
                *self.keeper_starts.entry(keeper).or_default() += 1;
            }
            if duration >= 60 * 60_000 && !conceded {
                *self.clean_sheets.entry(keeper).or_default() += 1;
            }
        }
    }

    pub(crate) fn golden_glove(&self) -> Option<u32> {
        self.clean_sheets
            .iter()
            .filter(|(id, _)| self.keeper_starts.get(*id).copied().unwrap_or_default() >= 10)
            .max_by(|(a, ca), (b, cb)| ca.cmp(cb).then(b.cmp(a)))
            .map(|(id, _)| *id)
    }

    /// Refresh top-scorer / top-assist rankings from clubs.
    /// `league_id` confines the candidate set to teams that compete in
    /// this league — without the gate, a country with multiple divisions
    /// would award the lower-tier top scorer to the upper-tier league.
    pub fn update_player_rankings(&mut self, league_id: u32, clubs: &[Club]) {
        let mut scorer_stats: FxHashMap<u32, u16> = FxHashMap::default();
        let mut assist_stats: FxHashMap<u32, u16> = FxHashMap::default();

        for club in clubs {
            for team in &club.teams.teams {
                if team.league_id != Some(league_id) {
                    continue;
                }
                for player in &team.players.players {
                    if player.statistics.goals > 0 {
                        scorer_stats.insert(player.id, player.statistics.goals);
                    }
                    if player.statistics.assists > 0 {
                        assist_stats.insert(player.id, player.statistics.assists);
                    }
                }
            }
        }

        // Deterministic tiebreak by lower id so a recompute at a fixed
        // game state always names the same winner.
        self.top_scorer = scorer_stats
            .iter()
            .max_by(|(la, ga), (lb, gb)| ga.cmp(gb).then(lb.cmp(la)))
            .map(|(id, goals)| (*id, *goals));

        self.top_assists = assist_stats
            .iter()
            .max_by(|(la, aa), (lb, ab)| aa.cmp(ab).then(lb.cmp(la)))
            .map(|(id, assists)| (*id, *assists));
    }

    pub fn update_competitive_balance(&mut self, table: &LeagueTable) {
        if table.rows.len() < 2 {
            self.competitive_balance_index = 1.0;
            return;
        }

        let mean_points =
            table.rows.iter().map(|r| r.points as f32).sum::<f32>() / table.rows.len() as f32;

        let variance = table
            .rows
            .iter()
            .map(|r| {
                let diff = r.points as f32 - mean_points;
                diff * diff
            })
            .sum::<f32>()
            / table.rows.len() as f32;

        let std_dev = variance.sqrt();
        self.competitive_balance_index = 1.0 / (1.0 + std_dev / 10.0);
    }

    pub fn archive_season_stats(&mut self) {
        debug!("📊 Season Statistics Archived:");
        debug!("  Total Goals: {}", self.total_goals);
        debug!("  Total Matches: {}", self.total_matches);
        debug!(
            "  Goals per Match: {:.2}",
            self.total_goals as f32 / self.total_matches.max(1) as f32
        );
        debug!(
            "  Competitive Balance: {:.2}",
            self.competitive_balance_index
        );

        if let Some((player_id, goals)) = self.top_scorer {
            debug!("  Top Scorer: Player {} with {} goals", player_id, goals);
        }

        self.total_goals = 0;
        self.total_matches = 0;
        self.top_scorer = None;
        self.top_assists = None;
        self.clean_sheets.clear();
        self.keeper_starts.clear();
        self.completed.clear();
        self.highest_scoring_match = None;
        self.biggest_win = None;
        self.longest_unbeaten_run = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::academy::ClubAcademy;
    use crate::club::player::builder::PlayerBuilder;
    use crate::shared::Location;
    use crate::shared::fullname::FullName;
    use crate::{
        ClubColors, ClubFinances, ClubStatus, PersonAttributes, PlayerAttributes, PlayerCollection,
        PlayerPosition, PlayerPositionType, PlayerPositions, PlayerSkills, StaffCollection,
        TeamBuilder, TeamCollection, TeamReputation, TeamType, TrainingSchedule,
    };
    use chrono::{NaiveDate, NaiveTime};

    fn d(y: i32, m: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, day).unwrap()
    }

    #[test]
    fn five_beats_three_and_only_the_keepers_own_minutes_count() {
        use crate::r#match::engine::flow::result::{ExitReason, GoalDetail, RoleStint};
        use crate::r#match::player::statistics::MatchStatisticType;
        use crate::r#match::{MatchResultRaw, Score};
        let fixture = |id: &str, home: u8, away: u8| {
            let score = Score::new(1, 2);
            for _ in 0..home {
                score.increment_home_goals();
            }
            for _ in 0..away {
                score.increment_away_goals();
            }
            let mut raw = MatchResultRaw::with_match_time(90 * 60_000);
            raw.left_team_players.team_id = 1;
            raw.right_team_players.team_id = 2;
            raw.right_team_players.main.push(23);
            raw.score = Some(Score::new(1, 2));
            if away > 0 {
                raw.score.as_mut().unwrap().add_goal_detail(GoalDetail {
                    player_id: 23,
                    stat_type: MatchStatisticType::Goal,
                    is_auto_goal: false,
                    time: 75 * 60_000,
                    origin: Default::default(),
                });
            }
            for (keeper, from, to) in [(7, 0, 65), (8, 65, 90)] {
                raw.participation.stints.push(RoleStint {
                    team_id: 1,
                    player_id: keeper,
                    position: PlayerPositionType::Goalkeeper,
                    from_ms: from * 60_000,
                    to_ms: to * 60_000,
                    exit: ExitReason::FullTime,
                });
            }
            MatchResult {
                id: id.into(),
                league_id: 1,
                league_slug: "division".into(),
                home_team_id: 1,
                away_team_id: 2,
                details: Some(raw),
                friendly: false,
                score,
            }
        };
        let mut league = LeagueStatistics::new();
        let mut cup = LeagueStatistics::new();
        for game in [fixture("a", 5, 0), fixture("b", 2, 1)] {
            for _ in 0..2 {
                league.process_match_result(&game);
                league.update_player_rankings(1, &[]);
            }
        }
        cup.process_match_result(&fixture("cup", 1, 0));
        assert_eq!(league.highest_scoring_match, Some((1, 2, 5, 0)));
        assert_eq!((league.total_goals, league.total_matches), (8, 2));
        assert_eq!(league.clean_sheets[&7], 2);
        assert!(!league.clean_sheets.contains_key(&8));
        assert_eq!(cup.clean_sheets[&7], 1);
        assert!(league.golden_glove().is_none());
    }

    fn make_player(id: u32, goals: u16, assists: u16) -> crate::Player {
        let mut p = PlayerBuilder::new()
            .id(id)
            .full_name(FullName::new("F".into(), format!("L{}", id)))
            .birth_date(d(1995, 1, 1))
            .country_id(1)
            .attributes(PersonAttributes::default())
            .skills(PlayerSkills::default())
            .positions(PlayerPositions {
                positions: vec![PlayerPosition {
                    position: PlayerPositionType::Striker,
                    level: 20,
                }],
            })
            .player_attributes(PlayerAttributes::default())
            .build()
            .unwrap();
        p.statistics.played = 25;
        p.statistics.goals = goals;
        p.statistics.assists = assists;
        p
    }

    fn make_team(
        id: u32,
        club_id: u32,
        league_id: u32,
        players: Vec<crate::Player>,
    ) -> crate::Team {
        TeamBuilder::new()
            .id(id)
            .league_id(Some(league_id))
            .club_id(club_id)
            .name(format!("Team{}", id))
            .slug(format!("team-{}", id))
            .team_type(TeamType::Main)
            .players(PlayerCollection::new(players))
            .staffs(StaffCollection::new(Vec::new()))
            .reputation(TeamReputation::new(100, 100, 200))
            .training_schedule(TrainingSchedule::new(
                NaiveTime::from_hms_opt(9, 0, 0).unwrap(),
                NaiveTime::from_hms_opt(15, 0, 0).unwrap(),
            ))
            .build()
            .unwrap()
    }

    fn make_club(id: u32, teams: Vec<crate::Team>) -> Club {
        Club::new(
            id,
            format!("Club{}", id),
            Location::new(1),
            ClubFinances::new(1_000_000, Vec::new()),
            ClubAcademy::new(3),
            ClubStatus::Professional,
            ClubColors::default(),
            TeamCollection::new(teams),
            crate::ClubFacilities::default(),
        )
    }

    /// Two divisions in the same country: a Tier-2 striker has more
    /// goals than the Tier-1 leader. Tier-1's `top_scorer` must NOT be
    /// the Tier-2 player — `update_player_rankings` is gated by
    /// `league_id`.
    #[test]
    fn top_scorer_does_not_cross_divisions_in_same_country() {
        const TIER1: u32 = 1;
        const TIER2: u32 = 2;
        // Tier-1 striker: 20 goals (the legitimate leader).
        let p_tier1 = make_player(101, 20, 4);
        // Tier-2 striker: 30 goals — would otherwise win the Tier-1 race.
        let p_tier2 = make_player(202, 30, 6);
        let club_a = make_club(10, vec![make_team(1000, 10, TIER1, vec![p_tier1])]);
        let club_b = make_club(20, vec![make_team(2000, 20, TIER2, vec![p_tier2])]);
        let clubs = vec![club_a, club_b];

        let mut stats = LeagueStatistics::new();
        stats.update_player_rankings(TIER1, &clubs);
        assert_eq!(stats.top_scorer.map(|(id, _)| id), Some(101));
        assert_eq!(stats.top_assists.map(|(id, _)| id), Some(101));

        let mut stats2 = LeagueStatistics::new();
        stats2.update_player_rankings(TIER2, &clubs);
        assert_eq!(stats2.top_scorer.map(|(id, _)| id), Some(202));
    }
}
