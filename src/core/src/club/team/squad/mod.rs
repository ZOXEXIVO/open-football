mod asset_protection;
mod contract_renewal;
mod match_squad;
mod move_guard;
mod satisfaction;

pub use asset_protection::{
    SquadAssetClass, SquadAssetContext, SquadAssetProtection, SquadEvidenceContext,
};
pub use contract_renewal::{ContractRenewalManager, WageStructureSnapshot};
pub use satisfaction::SquadSatisfaction;

pub(crate) use move_guard::MainSquadMoveGuard;

use crate::club::academy::ClubAcademy;
use crate::club::process::squad::SeniorKeeperRoles;
use crate::club::staff::perception::{CoachDecisionState, RecentMoveType};
use crate::{Player, PlayerStatusType, Team, TeamType};
use chrono::NaiveDate;

pub struct SquadManager;

pub const MIN_FIRST_TEAM_SQUAD: usize = 25;

impl SquadManager {
    /// Daily mandatory administrative moves. This sweep is deliberately
    /// narrow: it only acts on players the club would realistically pull out
    /// of the senior matchday group *right now* — a player who has agreed a
    /// move elsewhere, or a clearly surplus listed player who still has cover
    /// in his position. Being transfer-listed / unhappy on its own is a market
    /// or morale signal, **not** a reason to stop using a player in matches, so
    /// such players stay on the Main roster and remain match-selectable (the
    /// selection layer's want-away modifier shapes their minutes). All other
    /// squad decisions (recalls, swaps, performance demotions) go through the
    /// monthly AI-driven squad composition.
    pub fn manage_critical_moves(
        teams: &mut [Team],
        coach_state: &mut Option<CoachDecisionState>,
        main_idx: usize,
        reserve_idx: usize,
        date: NaiveDate,
    ) {
        let main = &teams[main_idx];
        let limit = main.players.len().saturating_sub(MIN_FIRST_TEAM_SQUAD);
        if limit == 0 {
            return;
        }
        let coach_name = main.staffs.head_coach_name();
        let candidates = Self::identify_administrative_demotions(main, date);
        let keepers = candidates
            .iter()
            .any(|&id| {
                main.players
                    .find(id)
                    .is_some_and(|p| p.positions.is_goalkeeper())
            })
            .then(|| SeniorKeeperRoles::for_squads(teams, main, date));
        let mut demotions = Vec::new();
        for id in candidates {
            if keepers.as_ref().is_some_and(|roles| roles.contains(id)) {
                continue;
            }
            let Some(destination) = teams[main_idx]
                .players
                .find(id)
                .and_then(|p| Self::demotion_destination(teams, reserve_idx, p, date))
            else {
                continue;
            };
            Self::execute_moves(teams, main_idx, destination, &[id], date);
            Self::record_player_decisions(
                teams,
                main_idx,
                destination,
                &[id],
                date,
                &coach_name,
                "dec_administrative_demotion",
            );
            demotions.push(id);
            if demotions.len() == limit {
                break;
            }
        }
        Self::record_moves(
            coach_state,
            &demotions,
            RecentMoveType::DemotedToReserves,
            date,
        );
        if let Some(state) = coach_state
            && !demotions.is_empty()
        {
            state.trigger_pressure =
                (state.trigger_pressure + 0.15 * demotions.len() as f32).clamp(0.0, 1.0);
        }
    }

    /// Keep a playing reserve as the normal destination. When it has no
    /// football, look for a senior reserve or the youngest playing age group
    /// with a place. A later move in this sweep sees the seat already taken.
    fn demotion_destination(
        teams: &[Team],
        reserve_idx: usize,
        player: &Player,
        date: NaiveDate,
    ) -> Option<usize> {
        let age = date.years_since(player.birth_date);
        let fits = |team: &Team| {
            team.team_type
                .development_age_cap()
                .is_none_or(|cap| age.is_some_and(|years| years <= u32::from(cap)))
                && (!player.positions.is_goalkeeper()
                    || team
                        .players
                        .iter()
                        .filter(|p| p.positions.is_goalkeeper())
                        .count()
                        < 2)
        };
        let plays = |team: &Team| {
            team.league_id.is_some()
                || team.fixture_window.next_after(date).is_some()
                || team
                    .fixture_window
                    .development
                    .upcoming
                    .iter()
                    .any(|f| f.date >= date)
        };
        let usual = &teams[reserve_idx];
        if fits(usual) && plays(usual) {
            return Some(reserve_idx);
        }
        teams
            .iter()
            .enumerate()
            .filter(|(_, t)| t.team_type != TeamType::Main && fits(t) && plays(t))
            .filter(|(_, t)| {
                !t.team_type.is_youth() || t.players.len() < ClubAcademy::SOFT_MAX_YOUTH_SIZE
            })
            .min_by_key(|(_, t)| t.team_type.development_age_cap().unwrap_or(0))
            .map(|(index, _)| index)
            .or_else(|| (!player.positions.is_goalkeeper() && fits(usual)).then_some(reserve_idx))
    }

    /// Administrative demotions for the daily sweep. The only proactive trigger
    /// is a *clearly-surplus, transfer-listed* player; even then the move must
    /// clear [`MainSquadMoveGuard`] (real positional cover). Being listed,
    /// transfer-requested, unhappy, or having agreed a move (`Trn`) is **not**
    /// an automatic demotion any more:
    ///   * useful want-away players stay in the senior group and remain
    ///     match-selectable (the selection layer's want-away modifier shapes
    ///     their minutes);
    ///   * an agreed-transfer player stays selectable too — the importance-aware
    ///     injury-protection penalty in selection rests him in routine games but
    ///     keeps him available for the matches that matter.
    fn identify_administrative_demotions(main_team: &Team, date: NaiveDate) -> Vec<u32> {
        let guard = MainSquadMoveGuard::new(main_team, date);
        main_team
            .players
            .players
            .iter()
            .filter(|player| {
                // Proactive daily trigger: only a clearly-surplus listed player.
                player.statuses.has(PlayerStatusType::Lst) && guard.is_surplus(player)
            })
            .filter(|player| {
                guard.allow_demote_from_main(player, "administrative surplus clear-out")
            })
            .map(|player| player.id)
            .collect()
    }
}

// ─── Shared helpers ─────────────────────────────────────────────────

impl SquadManager {
    pub(crate) fn execute_moves(
        teams: &mut [Team],
        from_idx: usize,
        to_idx: usize,
        player_ids: &[u32],
        date: NaiveDate,
    ) {
        if from_idx == to_idx {
            return;
        }

        // Capture the two squads' identities once: every moved player closes
        // their spell on `from` and opens one on `to` in career history. Both
        // teams keep their own `history_info` (empty league fields are filled
        // by the web layer at render time, matching `rebalance_squads`).
        let from_info = teams[from_idx].history_info();
        let to_info = teams[to_idx].history_info();
        let from_senior = teams[from_idx].team_type.is_own_team();
        let to_senior = teams[to_idx].team_type.is_own_team();

        for &player_id in player_ids {
            // Force-selected players are pinned to their current team — admin
            // demotion, AI rotation, transfer-listing-driven moves all skip
            // them. Single point of denial for every caller of this helper.
            let locked = teams[from_idx]
                .players
                .players
                .iter()
                .find(|p| p.id == player_id)
                .map(|p| p.is_force_match_selection)
                .unwrap_or(false);
            if locked {
                continue;
            }
            if let Some(mut player) = teams[from_idx].players.take_player(&player_id) {
                // Internal squad move: migrate any team-level transfer-list entry
                // (the asking price) to the destination team rather than dropping
                // it. The player's market status (Lst/Req/Unh) lives on the player
                // and travels with him automatically; market discovery scans every
                // team and keys on that status, so an internal Main ↔ Reserve / B
                // move never removes him from the market. Dropping the entry here
                // used to desync the asking price from the player's location.
                if let Some(item) = teams[from_idx].transfer_list.take(player_id) {
                    teams[to_idx].transfer_list.add(item);
                }
                // Close the previous spell and open one on the destination so
                // the player's stats accumulate against the team they actually
                // play for. Without this, a Main → Second demotion left the
                // active history entry pointing at Main, and the Second-team
                // league appearances showed under Main (no Second row at all).
                player.on_intra_club_move(&from_info, &to_info, from_senior, to_senior, date);
                teams[to_idx].players.add(player);
            }
        }
    }

    fn team_label(team: &Team) -> String {
        team.name.clone()
    }

    pub(crate) fn record_player_decisions(
        teams: &mut [Team],
        from_idx: usize,
        to_idx: usize,
        player_ids: &[u32],
        date: NaiveDate,
        decided_by: &str,
        reason: &str,
    ) {
        let from_label = Self::team_label(&teams[from_idx]);
        let to_label = Self::team_label(&teams[to_idx]);
        let movement = format!("{} → {}", from_label, to_label);
        for &pid in player_ids {
            if let Some(player) = teams[to_idx]
                .players
                .players
                .iter_mut()
                .find(|p| p.id == pid)
            {
                player.decision_history.add(
                    date,
                    movement.clone(),
                    reason.to_string(),
                    decided_by.to_string(),
                );
            }
        }
    }

    pub(crate) fn record_moves(
        coach_state: &mut Option<CoachDecisionState>,
        ids: &[u32],
        move_type: RecentMoveType,
        date: NaiveDate,
    ) {
        if let Some(state) = coach_state {
            for &id in ids {
                state.record_move(id, move_type, date);
            }
        }
    }
}

#[cfg(test)]
mod execute_moves_tests {
    use super::*;
    use crate::club::StaffStub;
    use crate::club::player::builder::PlayerBuilder;
    use crate::club::player::statistics::TestDisplay;
    use crate::club::staff::StaffClubContract;
    use crate::club::staff::StaffPosition;
    use crate::club::staff::StaffStatus;
    use crate::shared::fullname::FullName;
    use crate::{
        PersonAttributes, PlayerAttributes, PlayerCollection, PlayerPosition, PlayerPositionType,
        PlayerPositions, PlayerSkills, StaffCollection, TeamReputation, TeamType, TrainingSchedule,
    };
    use chrono::NaiveTime;

    fn d(y: i32, m: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, day).unwrap()
    }

    fn make_player(id: u32) -> crate::Player {
        PlayerBuilder::new()
            .id(id)
            .full_name(FullName::new("Test".to_string(), format!("Player{id}")))
            .birth_date(d(2002, 1, 1))
            .country_id(1)
            .attributes(PersonAttributes::default())
            .skills(PlayerSkills::default())
            .positions(PlayerPositions {
                positions: vec![PlayerPosition {
                    position: PlayerPositionType::MidfielderCenter,
                    level: 18,
                }],
            })
            .player_attributes(PlayerAttributes::default())
            .build()
            .unwrap()
    }

    fn make_team(
        id: u32,
        name: &str,
        slug: &str,
        tt: TeamType,
        players: Vec<crate::Player>,
    ) -> Team {
        Team::builder()
            .id(id)
            .league_id(Some(1))
            .club_id(100)
            .name(name.to_string())
            .slug(slug.to_string())
            .team_type(tt)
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

    #[test]
    fn main_to_second_demotion_opens_second_history_spell() {
        // Repro for the user report: a player demoted Main → Second via
        // the shared `execute_moves` helper (administrative demotion, AI
        // squad composition, …) must have the move reflected in career
        // history. Before the fix the move bypassed `on_intra_club_move`,
        // leaving the active history entry on Main, so the Second-team
        // appearances rendered under Main and no Second row ever appeared.
        let mut player = make_player(1);
        let main_info = crate::TeamInfo {
            name: "Spartak Moscow".to_string(),
            slug: "spartak-moscow".to_string(),
            reputation: 200,
            league_name: String::new(),
            league_slug: String::new(),
        };
        player
            .statistics_history
            .seed_initial_team(&main_info, d(2025, 8, 1), false);

        let mut teams = vec![
            make_team(
                10,
                "Spartak Moscow",
                "spartak-moscow",
                TeamType::Main,
                vec![player],
            ),
            make_team(
                11,
                "Spartak Moscow 2",
                "spartak-moscow-2",
                TeamType::Second,
                vec![],
            ),
        ];

        SquadManager::execute_moves(&mut teams, 0, 1, &[1], d(2025, 9, 15));

        // Player physically moved to the Second roster.
        assert!(teams[0].players.players.is_empty());
        assert_eq!(teams[1].players.players.len(), 1);

        let moved = &teams[1].players.players[0];
        let current = &moved.statistics_history.current;

        // Active spell is now the Second team. The Main spell had 0 games,
        // so it's a pass-through stop and is dropped entirely rather than
        // left as a phantom 0-game row.
        let active: Vec<&_> = current
            .iter()
            .filter(|e| e.departed_date.is_none())
            .collect();
        assert_eq!(active.len(), 1, "exactly one active spell expected");
        assert_eq!(
            active[0].team_slug, "spartak-moscow-2",
            "active history spell must follow the player to the Second team"
        );
        assert!(
            !current.iter().any(|e| e.team_slug == "spartak-moscow"),
            "the 0-game Main pass-through spell must be removed, got: {:?}",
            current.iter().map(|e| &e.team_slug).collect::<Vec<_>>()
        );

        // The rendered history must surface the Second team even before the
        // player logs a single Second-team game — the active spell is always
        // shown, 0-game skip only applies to *departed* rows.
        let view = moved
            .statistics_history
            .view_items(Some(&moved.statistics), d(2025, 10, 1));
        assert!(
            view.iter().any(|i| i.team_slug == "spartak-moscow-2"),
            "Second team must appear in the history view with 0 games for Main, got: {:?}",
            view.iter().map(|i| &i.team_slug).collect::<Vec<_>>()
        );
    }

    #[test]
    fn second_team_row_survives_zero_game_main_spell_with_prior_history() {
        // Realistic case: an established player (prior frozen seasons) who
        // hasn't featured for Main this season is demoted to the Second
        // team and then plays there. The empty Main spell is correctly
        // hidden (departed, 0 games, not the career-first record), but the
        // Second row must show the games the player actually logs there.
        use crate::PlayerStatistics;
        use crate::club::player::statistics::PlayerStatisticsHistoryItem;
        use crate::league::Season;

        let mut player = make_player(1);
        // Pre-load a prior season so this is NOT the player's first record.
        let prior = PlayerStatistics {
            played: 30,
            ..Default::default()
        };
        player.statistics_history =
            crate::PlayerStatisticsHistory::from_items(vec![PlayerStatisticsHistoryItem {
                season: Season::new(2024),
                team_name: "Spartak Moscow".to_string(),
                team_slug: "spartak-moscow".to_string(),
                team_reputation: 200,
                league_name: String::new(),
                league_slug: String::new(),
                is_loan: false,
                transfer_fee: None,
                statistics: prior,
                seq_id: 0,
            }]);
        let main_info = crate::TeamInfo {
            name: "Spartak Moscow".to_string(),
            slug: "spartak-moscow".to_string(),
            reputation: 200,
            league_name: String::new(),
            league_slug: String::new(),
        };
        player
            .statistics_history
            .seed_initial_team(&main_info, d(2025, 8, 1), false);

        let mut teams = vec![
            make_team(
                10,
                "Spartak Moscow",
                "spartak-moscow",
                TeamType::Main,
                vec![player],
            ),
            make_team(
                11,
                "Spartak Moscow 2",
                "spartak-moscow-2",
                TeamType::Second,
                vec![],
            ),
        ];

        // 0 games for Main, then demoted to the Second team.
        SquadManager::execute_moves(&mut teams, 0, 1, &[1], d(2025, 9, 15));

        // Player logs 7 league games for the Second team.
        teams[1].players.players[0].statistics.played = 7;

        let moved = &teams[1].players.players[0];
        let view = moved
            .statistics_history
            .view_items(Some(&moved.statistics), d(2025, 10, 1));

        let second_row = view
            .iter()
            .find(|i| i.season.start_year == 2025 && i.team_slug == "spartak-moscow-2")
            .expect("Second team row must appear for the current season");
        assert_eq!(second_row.statistics.played, 7);

        // The empty Main spell this season is hidden (departed, 0 games,
        // not the career-first record).
        assert!(
            !view
                .iter()
                .any(|i| i.season.start_year == 2025 && i.team_slug == "spartak-moscow"),
            "the 0-game Main spell must not show a row this season"
        );
    }

    // ── Administrative-demotion decision + transfer-list migration ──

    use crate::shared::{Currency, CurrencyValue};
    use crate::{PlayerClubContract, PlayerSquadStatus, TransferItem};

    /// A contracted, single-position player with an explicit squad status —
    /// the inputs the demotion guard reads. Match-fit (high condition) and a
    /// mid current ability so a teammate built the same way counts as credible,
    /// usable cover for [`MainSquadMoveGuard`].
    fn make_contracted(
        id: u32,
        position: PlayerPositionType,
        status: PlayerSquadStatus,
    ) -> crate::Player {
        let mut p = make_player(id);
        p.positions = PlayerPositions {
            positions: vec![PlayerPosition {
                position,
                level: 16,
            }],
        };
        p.player_attributes.current_ability = 130;
        p.player_attributes.condition = 9000;
        p.player_attributes.fitness = 9000;
        let mut contract = PlayerClubContract::new(50_000, d(2030, 6, 30));
        contract.squad_status = status;
        p.contract = Some(contract);
        TestDisplay::at_level(&mut p, d(2025, 6, 1), 130);
        p
    }

    fn list_for_transfer(p: &mut crate::Player, date: NaiveDate) {
        p.statuses.add(date, PlayerStatusType::Lst);
        if let Some(c) = p.contract.as_mut() {
            c.is_transfer_listed = true;
        }
    }

    #[test]
    fn listed_first_team_regular_is_not_administratively_demoted() {
        // A transfer-listed first-team regular stays a Main-team asset —
        // listing is a market action, not a "stop playing him" instruction.
        let date = d(2026, 6, 15);
        let mut regular = make_contracted(
            1,
            PlayerPositionType::MidfielderCenter,
            PlayerSquadStatus::FirstTeamRegular,
        );
        list_for_transfer(&mut regular, date);
        let cover = make_contracted(
            2,
            PlayerPositionType::MidfielderCenter,
            PlayerSquadStatus::FirstTeamRegular,
        );
        let team = make_team(10, "Main", "main", TeamType::Main, vec![regular, cover]);

        let demotions = SquadManager::identify_administrative_demotions(&team, date);
        assert!(
            !demotions.contains(&1),
            "a listed FirstTeamRegular must not be administratively demoted"
        );
    }

    #[test]
    fn listed_key_player_is_not_administratively_demoted() {
        let date = d(2026, 6, 15);
        let mut key = make_contracted(1, PlayerPositionType::Striker, PlayerSquadStatus::KeyPlayer);
        list_for_transfer(&mut key, date);
        let cover = make_contracted(
            2,
            PlayerPositionType::Striker,
            PlayerSquadStatus::FirstTeamRegular,
        );
        let team = make_team(10, "Main", "main", TeamType::Main, vec![key, cover]);

        let demotions = SquadManager::identify_administrative_demotions(&team, date);
        assert!(
            !demotions.contains(&1),
            "a listed KeyPlayer must stay in the Main squad"
        );
    }

    #[test]
    fn listed_surplus_player_is_demoted_when_cover_exists() {
        // A listed NotNeeded player can still drop to the reserves when there
        // is realistic cover in his position.
        let date = d(2026, 6, 15);
        let mut surplus = make_contracted(
            1,
            PlayerPositionType::MidfielderCenter,
            PlayerSquadStatus::NotNeeded,
        );
        list_for_transfer(&mut surplus, date);
        let cover = make_contracted(
            2,
            PlayerPositionType::MidfielderCenter,
            PlayerSquadStatus::FirstTeamRegular,
        );
        let team = make_team(10, "Main", "main", TeamType::Main, vec![surplus, cover]);

        let demotions = SquadManager::identify_administrative_demotions(&team, date);
        assert!(
            demotions.contains(&1),
            "a listed, surplus, well-covered player should be demoted"
        );
    }

    #[test]
    fn listed_surplus_player_kept_when_last_in_his_unit() {
        // No replacement in the position group → keep him even if surplus, so a
        // listing never strips the senior squad of its last specialist.
        let date = d(2026, 6, 15);
        let mut surplus = make_contracted(
            1,
            PlayerPositionType::Goalkeeper,
            PlayerSquadStatus::NotNeeded,
        );
        list_for_transfer(&mut surplus, date);
        let mid = make_contracted(
            2,
            PlayerPositionType::MidfielderCenter,
            PlayerSquadStatus::FirstTeamRegular,
        );
        let team = make_team(10, "Main", "main", TeamType::Main, vec![surplus, mid]);

        let demotions = SquadManager::identify_administrative_demotions(&team, date);
        assert!(
            !demotions.contains(&1),
            "the only keeper must not be demoted just for being listed"
        );
    }

    #[test]
    fn agreed_transfer_player_is_not_auto_demoted() {
        // An agreed move (Trn) no longer triggers an automatic administrative
        // demotion: the player stays in the Main squad and is handled by the
        // selection layer's importance-aware injury-protection (rested in
        // routine games, selectable when the match matters).
        let date = d(2026, 6, 15);
        let mut leaving = make_contracted(
            1,
            PlayerPositionType::MidfielderCenter,
            PlayerSquadStatus::FirstTeamRegular,
        );
        leaving.statuses.add(date, PlayerStatusType::Trn);
        let cover = make_contracted(
            2,
            PlayerPositionType::MidfielderCenter,
            PlayerSquadStatus::FirstTeamRegular,
        );
        let team = make_team(10, "Main", "main", TeamType::Main, vec![leaving, cover]);

        let demotions = SquadManager::identify_administrative_demotions(&team, date);
        assert!(
            !demotions.contains(&1),
            "an agreed-transfer player must not be auto-demoted by the daily sweep"
        );
    }

    #[test]
    fn guard_allows_surplus_demote_only_with_usable_cover() {
        // Cover must be a real, usable replacement. An injured-only "cover"
        // teammate does not count, so a surplus player with no usable peer stays.
        let date = d(2026, 6, 15);
        let surplus = make_contracted(
            1,
            PlayerPositionType::MidfielderCenter,
            PlayerSquadStatus::NotNeeded,
        );
        let mut injured_cover = make_contracted(
            2,
            PlayerPositionType::MidfielderCenter,
            PlayerSquadStatus::FirstTeamRegular,
        );
        injured_cover.player_attributes.is_injured = true;
        let team = make_team(
            10,
            "Main",
            "main",
            TeamType::Main,
            vec![surplus, injured_cover],
        );

        let guard = MainSquadMoveGuard::new(&team, date);
        assert!(
            !guard.allow_demote_from_main(&team.players.players[0], "surplus"),
            "an injured teammate is not usable cover — surplus player should stay"
        );
    }

    #[test]
    fn manage_critical_moves_keeps_listed_regular_demotes_surplus() {
        // End-to-end through the daily entry point with a squad above the
        // minimum so demotions are allowed.
        let date = d(2026, 6, 15);
        let mut players = Vec::new();
        let mut regular = make_contracted(
            1,
            PlayerPositionType::MidfielderCenter,
            PlayerSquadStatus::FirstTeamRegular,
        );
        list_for_transfer(&mut regular, date);
        players.push(regular);
        let mut surplus = make_contracted(
            2,
            PlayerPositionType::MidfielderCenter,
            PlayerSquadStatus::NotNeeded,
        );
        list_for_transfer(&mut surplus, date);
        players.push(surplus);
        // Fillers (same group → surplus has cover) to clear MIN_FIRST_TEAM_SQUAD.
        for id in 3..=27u32 {
            players.push(make_contracted(
                id,
                PlayerPositionType::MidfielderCenter,
                PlayerSquadStatus::FirstTeamSquadRotation,
            ));
        }
        let mut teams = vec![
            make_team(10, "Main", "main", TeamType::Main, players),
            make_team(11, "Reserves", "reserves", TeamType::Second, vec![]),
        ];

        let mut coach_state = None;
        SquadManager::manage_critical_moves(&mut teams, &mut coach_state, 0, 1, date);

        assert!(
            teams[0].players.contains(1),
            "listed regular must remain on the Main roster"
        );
        assert!(
            !teams[0].players.contains(2),
            "listed surplus player must be demoted off Main"
        );
        assert!(
            teams[1].players.contains(2),
            "listed surplus player must land in the reserves"
        );
    }

    /// A club whose only non-main squad is a U20..U23 side: the destination
    /// gate must read `development_age_cap` (U20 → 20), not `max_age`
    /// (which bounds only U18/U19 and returned None here) — a listed
    /// 36-year-old was "administratively demoted" into the U20 squad. He
    /// stays on the Main roster while the market works; an age-eligible
    /// listed surplus youngster is still demoted normally.
    #[test]
    fn veteran_is_never_administratively_demoted_into_a_youth_squad() {
        let date = d(2026, 6, 15);
        let mut players = Vec::new();
        let mut veteran = make_contracted(
            1,
            PlayerPositionType::MidfielderCenter,
            PlayerSquadStatus::NotNeeded,
        );
        veteran.birth_date = d(1990, 3, 1); // 36 years old
        list_for_transfer(&mut veteran, date);
        players.push(veteran);
        let mut young_surplus = make_contracted(
            2,
            PlayerPositionType::MidfielderCenter,
            PlayerSquadStatus::NotNeeded,
        );
        young_surplus.birth_date = d(2007, 1, 1); // 19 years old
        list_for_transfer(&mut young_surplus, date);
        players.push(young_surplus);
        // Fillers (same group → both have cover) to clear MIN_FIRST_TEAM_SQUAD.
        for id in 3..=28u32 {
            players.push(make_contracted(
                id,
                PlayerPositionType::MidfielderCenter,
                PlayerSquadStatus::FirstTeamSquadRotation,
            ));
        }
        let mut teams = vec![
            make_team(10, "Main", "main", TeamType::Main, players),
            make_team(11, "U20", "u20", TeamType::U20, vec![]),
        ];

        let mut coach_state = None;
        SquadManager::manage_critical_moves(&mut teams, &mut coach_state, 0, 1, date);

        assert!(
            teams[0].players.contains(1),
            "a listed veteran must never be parked in a youth squad — he stays on Main"
        );
        assert!(
            teams[1].players.contains(2),
            "an age-eligible listed surplus youngster is still demoted normally"
        );
    }

    fn listed_youth_squads(u18_size: u32) -> crate::TeamCollection {
        use PlayerPositionType::{DefenderCenter, Striker};
        let day = d(2026, 8, 12);
        let mut main = Vec::new();
        for (id, position, birthday) in [
            (1, DefenderCenter, d(2008, 11, 21)),
            (2, Striker, d(2007, 8, 13)),
            (3, Striker, d(2007, 8, 12)),
            (4, DefenderCenter, d(2009, 1, 15)),
        ] {
            let mut player = make_contracted(id, position, PlayerSquadStatus::NotNeeded);
            player.birth_date = birthday;
            player.is_force_match_selection = id == 4;
            list_for_transfer(&mut player, day);
            main.push(player);
        }
        for id in 100..128 {
            let position = if id % 2 == 0 { DefenderCenter } else { Striker };
            main.push(make_contracted(
                id,
                position,
                PlayerSquadStatus::FirstTeamSquadRotation,
            ));
        }
        let mut senior = make_team(10, "Main", "main", TeamType::Main, main);
        let mut manager = StaffStub::build();
        manager.id = 55421;
        manager.full_name = FullName::new("Islom".into(), "Masharipov".into());
        manager.contract = Some(StaffClubContract::new(
            50_000,
            d(2030, 6, 30),
            StaffPosition::Manager,
            StaffStatus::Active,
        ));
        senior.staffs = StaffCollection::new(vec![manager]);
        let mut u20 = make_team(11, "U20", "u20", TeamType::U20, Vec::new());
        u20.league_id = None;
        let youth = (200..200 + u18_size).map(make_player).collect();
        crate::TeamCollection::new(vec![
            senior,
            u20,
            make_team(12, "U18", "u18", TeamType::U18, youth),
        ])
    }

    #[test]
    fn listed_youngsters_can_join_a_playing_squad_with_room() {
        let date = d(2026, 8, 12);
        let mut club = listed_youth_squads(26);
        let coach = club.teams[0].staffs.head_coach_name();
        club.manage_critical_squad_moves(date);

        for id in [1, 2] {
            let player = club.teams[2]
                .players
                .find(id)
                .expect("a place in the active U18s");
            let decision = player.decision_history.items.last().unwrap();
            assert_eq!(decision.date, date);
            assert_eq!(decision.decision, "dec_administrative_demotion");
            assert_eq!(decision.movement, "Main → U18");
            assert_eq!(decision.decided_by, coach);
            assert!(player.statuses.has(PlayerStatusType::Lst));
        }
        assert!(club.teams[1].players.contains(3), "turned 19 on matchday");
        assert!(
            club.teams[0].players.contains(4),
            "pinned to the first team"
        );
    }

    #[test]
    fn surplus_moves_respect_the_last_youth_place_and_a_playing_senior_reserve() {
        let date = d(2026, 8, 12);
        let mut youth = listed_youth_squads(29);
        youth.manage_critical_squad_moves(date);
        assert_eq!(youth.teams[2].players.len(), 30);
        assert_eq!(
            [1, 2]
                .iter()
                .filter(|id| youth.teams[2].players.contains(**id))
                .count(),
            1
        );
        assert_eq!(youth.teams[1].players.len(), 2);

        let mut reserves = listed_youth_squads(26);
        reserves.teams.push(make_team(
            13,
            "Second",
            "second",
            TeamType::Second,
            Vec::new(),
        ));
        reserves.manage_critical_squad_moves(date);
        assert!(
            [1, 2, 3]
                .into_iter()
                .all(|id| reserves.teams[3].players.contains(id))
        );
        assert_eq!(reserves.teams[2].players.len(), 26);
    }

    #[test]
    fn internal_move_migrates_transfer_list_entry() {
        // Internal squad moves must not destroy market visibility. The player's
        // Lst status travels with him; the asking-price entry is migrated to the
        // destination team rather than dropped.
        let date = d(2026, 6, 15);
        let mut listed = make_contracted(
            1,
            PlayerPositionType::MidfielderCenter,
            PlayerSquadStatus::NotNeeded,
        );
        list_for_transfer(&mut listed, date);
        let mut teams = vec![
            make_team(10, "Main", "main", TeamType::Main, vec![listed]),
            make_team(11, "Reserves", "reserves", TeamType::Second, vec![]),
        ];
        teams[0].transfer_list.add(TransferItem::new(
            1,
            CurrencyValue::new(1_000_000.0, Currency::Usd),
        ));

        SquadManager::execute_moves(&mut teams, 0, 1, &[1], date);

        let moved = &teams[1].players.players[0];
        assert!(
            moved.statuses.has(PlayerStatusType::Lst),
            "Lst status must travel with the player"
        );
        assert!(
            !teams[0].transfer_list.contains(1),
            "stale asking-price entry must not remain on the source team"
        );
        assert!(
            teams[1].transfer_list.contains(1),
            "asking-price entry must follow the player to the destination team"
        );
    }

    #[test]
    fn cover_ignores_injured_banned_intl_and_far_weaker_players() {
        // A listed first-team regular whose only same-position peers are
        // injured / banned / on international duty / far weaker has no usable,
        // credible cover, so the guard keeps him on Main.
        let date = d(2026, 6, 15);
        let mut star = make_contracted(
            1,
            PlayerPositionType::Striker,
            PlayerSquadStatus::FirstTeamRegular,
        );
        star.player_attributes.current_ability = 150;
        list_for_transfer(&mut star, date);

        let mut injured = make_contracted(
            2,
            PlayerPositionType::Striker,
            PlayerSquadStatus::FirstTeamRegular,
        );
        injured.player_attributes.is_injured = true;
        let mut banned = make_contracted(
            3,
            PlayerPositionType::Striker,
            PlayerSquadStatus::FirstTeamRegular,
        );
        banned.player_attributes.is_banned = true;
        let mut on_duty = make_contracted(
            4,
            PlayerPositionType::Striker,
            PlayerSquadStatus::FirstTeamRegular,
        );
        on_duty.statuses.add(date, PlayerStatusType::Int);
        let mut weak = make_contracted(
            5,
            PlayerPositionType::Striker,
            PlayerSquadStatus::MainBackupPlayer,
        );
        weak.player_attributes.current_ability = 100; // > 25 CA below the star

        let team = make_team(
            10,
            "Main",
            "main",
            TeamType::Main,
            vec![star, injured, banned, on_duty, weak],
        );
        let guard = MainSquadMoveGuard::new(&team, date);
        assert!(
            !guard.allow_demote_from_main(&team.players.players[0], "llm wants him gone"),
            "no usable, credible same-position cover → listed regular must stay"
        );
    }

    #[test]
    fn listed_keeper_protected_unless_two_backups_remain() {
        let date = d(2026, 6, 15);

        // One backup → demoting the listed keeper leaves a single keeper: blocked.
        let mut keeper = make_contracted(
            1,
            PlayerPositionType::Goalkeeper,
            PlayerSquadStatus::FirstTeamRegular,
        );
        list_for_transfer(&mut keeper, date);
        let backup = make_contracted(
            2,
            PlayerPositionType::Goalkeeper,
            PlayerSquadStatus::MainBackupPlayer,
        );
        let team_one = make_team(10, "Main", "main", TeamType::Main, vec![keeper, backup]);
        let guard_one = MainSquadMoveGuard::new(&team_one, date);
        assert!(
            !guard_one.allow_demote_from_main(&team_one.players.players[0], "sell keeper"),
            "a listed keeper must not be demoted when it leaves only one usable keeper"
        );

        // Two backups → enough cover, demotion permitted.
        let mut keeper2 = make_contracted(
            1,
            PlayerPositionType::Goalkeeper,
            PlayerSquadStatus::FirstTeamRegular,
        );
        list_for_transfer(&mut keeper2, date);
        let b1 = make_contracted(
            2,
            PlayerPositionType::Goalkeeper,
            PlayerSquadStatus::MainBackupPlayer,
        );
        let b2 = make_contracted(
            3,
            PlayerPositionType::Goalkeeper,
            PlayerSquadStatus::MainBackupPlayer,
        );
        let team_two = make_team(11, "Main", "main", TeamType::Main, vec![keeper2, b1, b2]);
        let guard_two = MainSquadMoveGuard::new(&team_two, date);
        assert!(
            guard_two.allow_demote_from_main(&team_two.players.players[0], "sell keeper"),
            "a listed keeper with two usable backups can be demoted"
        );
    }
}
