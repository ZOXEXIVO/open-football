use crate::league::{League, LeagueLadder, LeagueTableRow};
use chrono::NaiveDate;
use rustc_hash::FxHashMap;

/// Evidence at an actual cut in a table. Positive margin means ahead of
/// the nearest rival across the cut, including any effective deductions.
#[derive(Clone, Copy, Debug, Default)]
pub struct RaceGap {
    pub places: u8,
    pub ahead: bool,
    pub margin: i16,
    pub games_in_hand: i16,
    pub points_left: i16,
    pub rival_points_left: i16,
}

impl RaceGap {
    fn at(rows: &[LeagueTableRow], rank: usize, places: usize, total: u8) -> Option<Self> {
        if places == 0 || places >= rows.len() {
            return None;
        }
        let ahead = rank < places;
        let team = &rows[rank];
        let rival = &rows[if ahead { places } else { places - 1 }];
        Some(Self {
            places: places as u8,
            ahead,
            margin: i16::from(team.effective_points()) - i16::from(rival.effective_points()),
            games_in_hand: i16::from(rival.played) - i16::from(team.played),
            points_left: 3 * i16::from(total.saturating_sub(team.played)),
            rival_points_left: 3 * i16::from(total.saturating_sub(rival.played)),
        })
    }

    pub fn out_of_reach(self) -> bool {
        !self.ahead && -self.margin > self.points_left
    }

    pub fn pressure(self) -> f32 {
        if self.out_of_reach() {
            1.0
        } else {
            // A game in hand is an opportunity, never three booked points.
            let adjusted = self.margin as f32 + 1.3 * self.games_in_hand as f32;
            (0.5 - adjusted / 12.0).clamp(0.0, 1.0)
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct BoardRaces {
    pub deadline: Option<NaiveDate>,
    pub total: u8,
    pub title: Option<RaceGap>,
    pub qualification: Option<RaceGap>,
    pub safety: Option<RaceGap>,
    pub survival_distance: Option<i16>,
    pub qualification_distance: Option<i16>,
    pub continental: bool,
}

impl BoardRaces {
    pub(crate) fn for_league(
        league: &League,
        leagues: &[League],
        date: NaiveDate,
    ) -> FxHashMap<u32, Self> {
        let ladder = LeagueLadder::new(leagues);
        let calendar = league.settings.season_calendar();
        let year = calendar.season_of(date).opening_year;
        let (_, close) = calendar.playing_window(year as u16);
        let rows = &league.table.rows;
        let split = league.settings.split_season;
        let promotions = ladder.promotions(league);
        let promotion_cut = promotions.automatic
            + if promotions.contested > 0 {
                usize::from(league.playoff_entrants).max(promotions.contested)
            } else {
                0
            };
        let group_cut = league
            .settings
            .league_group
            .as_ref()
            .and_then(|g| g.playoff.as_ref())
            .map_or(0, |p| usize::from(p.qualifiers_per_group));
        let continental_cut = league
            .continental_lines
            .iter()
            .map(|l| l.places_above)
            .max()
            .unwrap_or(0);
        let qualification = group_cut.max(promotion_cut).max(continental_cut);
        let relegations = ladder.relegations(league);
        let mut season = if split {
            ladder
                .split_zones(league)
                .into_iter()
                .flat_map(League::annual_table_rows)
                .collect::<Vec<_>>()
        } else {
            Vec::new()
        };
        if split && season.is_empty() {
            season = league.annual_table_rows();
        }
        if !season.is_empty() {
            season.sort_by(|a, b| league.table.tie_break.compare(a, b));
        }
        let annual = if season.is_empty() { rows } else { &season };
        let drops = if split {
            ladder.relegated_from_annual(league)
        } else {
            relegations.automatic + relegations.contested
        };
        let safe = annual.len().saturating_sub(drops);
        let mut counts = FxHashMap::<u32, u8>::default();
        for game in league.schedule.tours.iter().flat_map(|tour| &tour.items) {
            for id in [game.home_team_id, game.away_team_id] {
                *counts.entry(id).or_default() += 1;
            }
        }
        let mut result = FxHashMap::default();
        for (rank, team) in rows.iter().enumerate() {
            let full = counts
                .get(&team.team_id)
                .copied()
                .unwrap_or_else(|| (rows.len().saturating_sub(1) * 2) as u8);
            let total = if split { full.div_ceil(2) } else { full };
            let annual_rank = annual
                .iter()
                .position(|t| t.team_id == team.team_id)
                .unwrap_or(rank);
            let safety = RaceGap::at(annual, annual_rank, safe, full);
            let route = RaceGap::at(rows, rank, qualification, total);
            result.insert(
                team.team_id,
                Self {
                    deadline: Some(close),
                    total,
                    title: (group_cut == 0)
                        .then(|| RaceGap::at(rows, rank, 1, total))
                        .flatten(),
                    qualification: route,
                    safety,
                    survival_distance: safety.map(|_| safe as i16 - annual_rank as i16),
                    qualification_distance: route.map(|_| rank as i16 + 1 - qualification as i16),
                    continental: continental_cut > 0 && qualification == continental_cut,
                },
            );
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::club::board::{BoardContext, ClubBoard, LongTermGoal};
    use crate::league::{
        DayMonthPeriod, LeagueGroup, LeaguePlayoffConfig, LeagueSettings, LeagueTable,
        PlayoffFormat,
    };

    fn division(tier: u8, size: u32) -> League {
        let settings = LeagueSettings {
            season_starting_half: DayMonthPeriod::new(1, 8, 30, 12),
            season_ending_half: DayMonthPeriod::new(1, 1, 31, 5),
            tier,
            promotion_spots: if tier == 2 { 3 } else { 0 },
            relegation_spots: if tier == 1 { 3 } else { 0 },
            league_group: None,
            split_season: false,
        };
        let mut league = League::new(
            tier as u32,
            "Test".into(),
            "test".into(),
            1,
            5000,
            settings,
            false,
        );
        league.table = LeagueTable::new(&(1..=size).collect::<Vec<_>>());
        league
    }

    #[test]
    fn closed_bottom_club_has_an_actual_playoff_target_and_no_survival_pressure() {
        let date = NaiveDate::from_ymd_opt(2026, 12, 1).unwrap();
        let mut league = division(1, 15);
        league.settings.relegation_spots = 0;
        league.settings.league_group = Some(LeagueGroup {
            name: "East".into(),
            competition: "Cup".into(),
            total_groups: 2,
            level: 0,
            playoff: Some(LeaguePlayoffConfig {
                qualifiers_per_group: 9,
                format: PlayoffFormat::MlsCup,
                name: None,
                stage_names: Vec::new(),
            }),
        });
        let leagues = [league];
        let race = BoardRaces::for_league(&leagues[0], &leagues, date)[&15];
        assert_eq!(race.qualification_distance, Some(6));
        assert!(race.safety.is_none() && race.title.is_none());
        let mut board = ClubBoard::new();
        board.vision.long_term_goal = Some(LongTermGoal::Survive);
        let mut ctx = BoardContext::new();
        ctx.races = race;
        ctx.matches_played = 12;
        ctx.league_position = 15;
        ctx.league_size = 15;
        assert!(board.season_outcome_promise(&ctx).is_none());
        board.refresh_pressure(&ctx);
        assert_eq!(board.pressure.supporter_pressure, 0);
    }

    #[test]
    fn real_boundary_and_games_in_hand_survive_changes_of_league_size() {
        let date = NaiveDate::from_ymd_opt(2027, 4, 30).unwrap();
        for size in [8, 10, 12, 14, 16, 18, 20, 22, 24] {
            let mut leagues = [division(1, size), division(2, size)];
            leagues[1].contested_promotions = 1;
            leagues[1].playoff_entrants = 4;
            let race = BoardRaces::for_league(&leagues[0], &leagues, date)[&size];
            assert_eq!(race.safety.unwrap().places, size as u8 - 3);
            let total = (size as u8 - 1) * 2;
            let rows = &mut leagues[1].table.rows;
            rows[5].points = 14;
            rows[5].played = total - 1;
            rows[6].points = 10;
            rows[6].played = total - 2;
            let gap = BoardRaces::for_league(&leagues[1], &leagues, date)[&7]
                .qualification
                .unwrap();
            assert_eq!((gap.places, gap.games_in_hand, gap.points_left), (6, 1, 6));
            assert!(!gap.out_of_reach());
            leagues[1].table.rows[6].played += 1;
            let late = BoardRaces::for_league(&leagues[1], &leagues, date)[&7]
                .qualification
                .unwrap();
            assert!(late.out_of_reach());
            assert!(late.pressure() > gap.pressure());
        }
    }
}
