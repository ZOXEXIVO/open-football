//! Wire DTOs for the worker protocol. Wraps `core::r#match::MatchSquad`
//! / `MatchPlayer` (which carry engine runtime state that is undefined
//! at squad-build time) in a flat, wire-friendly form. Everything
//! that already serde-derives in core is held inline — only the few
//! engine-runtime fields are stripped and re-initialised to defaults
//! on the worker side via the inverse `into_squad` / `into_player`
//! conversions.
//!
//! Result types (`MatchResultRaw`, `MatchResult`, `Score`, …) all
//! serde-derive directly in core, so they cross the wire without a
//! parallel DTO.

use core::club::player::mind::KickoffMind;
use core::club::player::traits::PlayerTrait;
use core::club::staff::coach::memory::MatchdayTrust;
use core::club::staff::{
    BenchAssessment, CoachMatchSnapshot, CoachMemoryStore, CoachProfile, CoachStrategy,
    PlayerMatchIntent,
};
use core::r#match::engine::officiating::restart_plan::RestartPlan;
use core::r#match::engine::player::PartnerHistory;
use core::r#match::{
    CoachCard, FixtureContext, Match, MatchPlayer, MatchSquad, OmittedPlayer, PlayerSide,
    SelectionReading,
};
use core::{
    FormationFamiliarity, PersonAttributes, PlayerAttributes, PlayerPositionType, PlayerSkills,
    RoleLevels, Tactics,
};
use serde::{Deserialize, Serialize};

/// Wire image of a `MatchSquad`. Captain / vice / penalty-taker /
/// free-kick-taker travel as the player ids the squad holds.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SquadWire {
    pub team_id: u32,
    pub team_name: String,
    pub tactics: Tactics,
    pub main_squad: Vec<PlayerWire>,
    pub substitutes: Vec<PlayerWire>,
    pub captain_id: Option<u32>,
    pub vice_captain_id: Option<u32>,
    pub penalty_taker_id: Option<u32>,
    pub free_kick_taker_id: Option<u32>,
    pub selection_omissions: Vec<OmittedPlayer>,
    #[serde(default)]
    pub selection: SelectionReading,
    /// The head coach's card, so a remote match is managed by the same
    /// coach as a local one.
    pub coach_card: Option<CoachCard>,
    #[serde(default)]
    pub coach_snapshot: Option<MatchdayCoachWire>,
    /// The side's familiarity with each formation, earned club-side from
    /// its record.
    pub familiarity: Option<FormationFamiliarity>,
}

/// A coach's views of the named players at kickoff.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MatchdayCoachWire {
    profile: CoachProfile,
    date: chrono::NaiveDate,
    strategy: CoachStrategy,
    players: Vec<(u32, Option<MatchdayTrust>, Option<PlayerMatchIntent>)>,
}

impl MatchdayCoachWire {
    fn from_squad(squad: &MatchSquad) -> Option<Self> {
        let coach = squad.coach_snapshot.as_ref()?;
        let players = squad
            .main_squad
            .iter()
            .chain(&squad.substitutes)
            .map(|p| {
                (
                    p.id,
                    coach.memory.get(p.id).map(MatchdayTrust::from_memory),
                    coach.player_intents.get(&p.id).copied(),
                )
            })
            .collect();
        Some(Self {
            profile: coach.profile.clone(),
            date: coach.date,
            strategy: coach.strategy,
            players,
        })
    }

    fn into_snapshot(self) -> CoachMatchSnapshot {
        let mut coach = CoachMatchSnapshot::new(
            CoachMemoryStore::new(),
            self.profile,
            self.strategy,
            self.date,
        );
        for (id, trust, intent) in self.players {
            if let Some(trust) = trust {
                coach.memory.seed(trust.for_player(id));
            }
            if let Some(intent) = intent {
                coach.player_intents.insert(id, intent);
            }
        }
        coach
    }
}

/// Wire image of a `MatchPlayer`. Only fields that the engine reads at
/// squad-build time travel over the wire — runtime state (memory,
/// waypoints, statistics, condition accumulator, in-state timers, …)
/// is reinitialised to defaults on the worker via `into_player` so the
/// match starts from a clean engine state.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlayerWire {
    #[serde(default)]
    pub bench_assessment: BenchAssessment,
    pub id: u32,
    pub team_id: u32,
    pub position: [f32; 3],
    pub start_position: [f32; 3],
    pub attributes: PersonAttributes,
    pub player_attributes: PlayerAttributes,
    pub skills: PlayerSkills,
    pub tactical_position: PlayerPositionType,
    pub side: Option<PlayerSide>,
    pub traits: Vec<PlayerTrait>,
    pub birth_date: chrono::NaiveDate,
    pub is_force_match_selection: bool,
    pub starting_condition: i16,
    pub starting_recovery_debt: f32,
    /// Pre-match settledness stamp (transfer settling × rustiness) —
    /// derived club-side, so it must travel with the player.
    pub settledness: f32,
    /// Pre-match form draw — the day-to-day performance multiplier.
    /// Derived club-side (it needs the matchday calendar and the
    /// persisted `Player`), so it crosses the wire as a plain value.
    pub matchday_form: f32,
    /// Kickoff state of mind — assurance, belief, morale — read club-side
    /// from the persisted `Player`, so it crosses the wire as a value.
    pub kickoff_mind: KickoffMind,
    /// His level in every role, his belief in the coach's plan and the
    /// team-mates he has started alongside, all read club-side.
    pub role_levels: RoleLevels,
    pub buy_in: f32,
    pub started_with: Option<Vec<u32>>,
    pub partners: Vec<PartnerHistory>,
    pub restarts: RestartPlan,
    pub use_extended_state_logging: bool,
}

/// Wire image of a `core::r#match::Match` (league fixture). Carries
/// the same identity + flags the call site supplied and a pair of
/// `SquadWire`s.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LeagueMatchWire {
    pub id: String,
    pub league_id: u32,
    pub league_slug: String,
    pub fixture: FixtureContext,
    pub home: SquadWire,
    pub away: SquadWire,
}

/// Wire image of a raw squad-vs-squad fixture (national / international).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SquadFixtureWire {
    pub idx: usize,
    pub fixture: FixtureContext,
    pub home: SquadWire,
    pub away: SquadWire,
}

// Conversions ─────────────────────────────────────────────────────────

impl PlayerWire {
    pub fn from_player(p: &MatchPlayer) -> Self {
        PlayerWire {
            bench_assessment: p.bench_assessment,
            id: p.id,
            team_id: p.team_id,
            position: [p.position.x, p.position.y, p.position.z],
            start_position: [p.start_position.x, p.start_position.y, p.start_position.z],
            attributes: p.attributes,
            player_attributes: p.player_attributes,
            skills: p.skills,
            tactical_position: p.tactical_position.current_position,
            side: p.side,
            traits: p.traits.clone(),
            birth_date: p.birth_date,
            is_force_match_selection: p.is_force_match_selection,
            starting_condition: p.starting_condition,
            starting_recovery_debt: p.starting_recovery_debt,
            settledness: p.settledness,
            matchday_form: p.matchday_form,
            kickoff_mind: p.kickoff_mind,
            role_levels: p.role_levels,
            buy_in: p.buy_in,
            started_with: p.started_with.clone(),
            partners: p.partners.clone(),
            restarts: p.restarts,
            use_extended_state_logging: p.use_extended_state_logging,
        }
    }

    pub fn into_player(self) -> MatchPlayer {
        let PlayerWire {
            bench_assessment,
            id,
            team_id,
            position,
            start_position,
            attributes,
            player_attributes,
            skills,
            tactical_position,
            side,
            traits,
            birth_date,
            is_force_match_selection,
            starting_condition,
            starting_recovery_debt,
            settledness,
            matchday_form,
            kickoff_mind,
            role_levels,
            buy_in,
            started_with,
            partners,
            restarts,
            use_extended_state_logging,
        } = self;
        let mut player = MatchPlayer::from_inputs(
            id,
            team_id,
            position,
            start_position,
            attributes,
            player_attributes,
            skills,
            tactical_position,
            side,
            traits,
            birth_date,
            is_force_match_selection,
            starting_condition,
            starting_recovery_debt,
            settledness,
            matchday_form,
            kickoff_mind,
            role_levels,
            buy_in,
            use_extended_state_logging,
        );
        player.bench_assessment = bench_assessment;
        player.started_with = started_with;
        player.partners = partners;
        player.restarts = restarts;
        player
    }
}

impl SquadWire {
    pub fn from_squad(s: &MatchSquad) -> Self {
        SquadWire {
            team_id: s.team_id,
            team_name: s.team_name.clone(),
            tactics: s.tactics.clone(),
            main_squad: s.main_squad.iter().map(PlayerWire::from_player).collect(),
            substitutes: s.substitutes.iter().map(PlayerWire::from_player).collect(),
            captain_id: s.captain_id,
            vice_captain_id: s.vice_captain_id,
            penalty_taker_id: s.penalty_taker_id,
            free_kick_taker_id: s.free_kick_taker_id,
            selection_omissions: s.selection_omissions.clone(),
            selection: s.selection,
            coach_card: s.coach_card,
            coach_snapshot: MatchdayCoachWire::from_squad(s),
            familiarity: s.familiarity,
        }
    }

    pub fn into_squad(self) -> MatchSquad {
        let SquadWire {
            team_id,
            team_name,
            tactics,
            main_squad,
            substitutes,
            captain_id,
            vice_captain_id,
            penalty_taker_id,
            free_kick_taker_id,
            selection_omissions,
            selection,
            coach_snapshot,
            coach_card,
            familiarity,
        } = self;

        let main: Vec<MatchPlayer> = main_squad
            .into_iter()
            .map(PlayerWire::into_player)
            .collect();
        let subs: Vec<MatchPlayer> = substitutes
            .into_iter()
            .map(PlayerWire::into_player)
            .collect();
        MatchSquad {
            team_id,
            team_name,
            tactics,
            captain_id,
            vice_captain_id,
            penalty_taker_id,
            free_kick_taker_id,
            main_squad: main,
            substitutes: subs,
            selection_omissions,
            overlooked: Vec::new(),
            selection,
            coach_snapshot: coach_snapshot.map(MatchdayCoachWire::into_snapshot),
            coach_card,
            familiarity,
        }
    }
}

impl LeagueMatchWire {
    /// Borrow-and-clone constructor. The caller keeps ownership of
    /// `m`, which is essential for the dispatcher's local-fallback
    /// path — if the worker errors mid-batch we replay the original
    /// `Match` on the local rayon pool rather than synthesising a
    /// placeholder.
    pub fn from_match(m: &Match) -> Self {
        LeagueMatchWire {
            id: m.id().to_string(),
            league_id: m.league_id(),
            league_slug: m.league_slug().to_string(),
            fixture: m.fixture,
            home: SquadWire::from_squad(&m.home_squad),
            away: SquadWire::from_squad(&m.away_squad),
        }
    }

    pub fn into_match(self) -> Match {
        let LeagueMatchWire {
            id,
            league_id,
            league_slug,
            fixture,
            home,
            away,
        } = self;
        Match::make(
            id,
            league_id,
            &league_slug,
            home.into_squad(),
            away.into_squad(),
            fixture,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::r#match::stores::MatchStore;
    use crate::shared::performance_fixture::PerformanceFixture;
    use crate::worker::transport::Frame;
    use core::club::staff::CoachMemory;
    use core::club::staff::perception::RoleReading;
    use core::r#match::engine::field::MatchField;
    use core::r#match::{FootballEngine, MatchEngineConfig, MatchResultRaw};
    use core::r#match::{RecordingArtifacts, RecordingScope, ResultMatchPositionData};
    use core::{MatchTacticType, PlayerPositionType, PlayerSkills};
    use flate2::read::GzDecoder;
    use std::fmt::Write as _;
    use std::io::Read;

    fn player(id: u32, team_id: u32, position: PlayerPositionType) -> MatchPlayer {
        let mut player = PerformanceFixture::player(id, "Player", position);
        // Keep the worker's test match identical regardless of the harness thread.
        let ability = if team_id == 1 { 105 } else { 145 };
        player.traits.clear();
        player.skills = PlayerSkills::flat_for_ability(ability);
        player.player_attributes.current_ability = ability;
        player.player_attributes.condition = 10_000;
        MatchPlayer::from_player(team_id, &player, position, false, None)
    }

    fn squad(team_id: u32, coach_card: Option<CoachCard>) -> MatchSquad {
        const BENCH: [PlayerPositionType; 5] = [
            PlayerPositionType::Goalkeeper,
            PlayerPositionType::DefenderCenterLeft,
            PlayerPositionType::MidfielderCenterLeft,
            PlayerPositionType::ForwardLeft,
            PlayerPositionType::ForwardRight,
        ];
        let tactics = Tactics::new(MatchTacticType::T442);
        let main_squad = tactics
            .positions()
            .iter()
            .enumerate()
            .map(|(i, &pos)| player(team_id * 100 + i as u32, team_id, pos))
            .collect();
        let substitutes = BENCH
            .iter()
            .enumerate()
            .map(|(i, &pos)| player(team_id * 100 + 20 + i as u32, team_id, pos))
            .collect();
        MatchSquad {
            team_id,
            team_name: format!("side {team_id}"),
            tactics,
            main_squad,
            substitutes,
            captain_id: None,
            vice_captain_id: None,
            penalty_taker_id: None,
            free_kick_taker_id: None,
            selection_omissions: Vec::new(),
            overlooked: Vec::new(),
            selection: Default::default(),
            coach_snapshot: None,
            coach_card,
            familiarity: None,
        }
    }

    #[test]
    fn keeper_recordings_bake_the_same_local_and_worker_chunks() {
        let field = MatchField::new(840, 545, squad(1, None), squad(2, None));
        for scope in [RecordingScope::Full, RecordingScope::Goals] {
            for capture in [false, true] {
                let mut data = ResultMatchPositionData::new().with_scope(scope);
                for t in (0..=1_200_010).step_by(1000).chain([1_200_010]) {
                    if t == 660_000 {
                        data.mark_goal(t);
                    }
                    data.add_ball_positions(t, field.ball.position);
                    if capture {
                        data.capture_keepers(&field, t);
                    }
                }
                data.finish(1_200_010);
                let original = data.split_into_chunks(300_000);
                let local = MatchStore::bake(&data);
                let wire: RecordingArtifacts =
                    Frame::decode(&Frame::encode(&local).unwrap()).unwrap();
                assert_eq!(local.chunks, wire.chunks);
                assert_eq!(local.metadata, wire.metadata);
                let meta: serde_json::Value = serde_json::from_slice(&wire.metadata).unwrap();
                assert_eq!(meta["total_duration_ms"], data.max_timestamp());
                assert_eq!(meta["chunk_count"], original.len());
                assert_eq!(
                    meta["segments"],
                    serde_json::to_value(data.recorded_segments()).unwrap()
                );
                let indices: Vec<_> = original
                    .iter()
                    .enumerate()
                    .filter(|(_, c)| !c.is_empty())
                    .map(|(i, _)| i)
                    .collect();
                assert_eq!(
                    indices,
                    wire.chunks.iter().map(|(i, _)| *i).collect::<Vec<_>>()
                );
                for (i, bytes) in wire.chunks {
                    let mut raw = Vec::new();
                    GzDecoder::new(bytes.as_slice())
                        .read_to_end(&mut raw)
                        .unwrap();
                    let payload: serde_json::Value = serde_json::from_slice(&raw).unwrap();
                    assert_eq!(payload.get("keeperMotion").is_some(), capture);
                    assert_eq!(raw, serde_json::to_vec(&original[i]).unwrap());
                }
            }
        }
        let empty = MatchStore::bake(&ResultMatchPositionData::empty());
        let back: RecordingArtifacts = Frame::decode(&Frame::encode(&empty).unwrap()).unwrap();
        assert_eq!(back.metadata, empty.metadata);
        assert!(back.chunks.is_empty());
    }

    fn across_the_wire(squad: &MatchSquad) -> MatchSquad {
        let bytes = Frame::encode(&SquadWire::from_squad(squad)).unwrap();
        Frame::decode::<SquadWire>(&bytes).unwrap().into_squad()
    }

    /// Score, every player's line in player order, the changes made and how
    /// each side was managed.
    fn outcome(raw: &MatchResultRaw) -> String {
        let mut out = format!("{:?}|{:?}|{:?}", raw.score, raw.coach_home, raw.coach_away);
        let mut stats: Vec<_> = raw.player_stats.iter().collect();
        stats.sort_by_key(|(id, _)| **id);
        for (id, line) in stats {
            let _ = write!(out, "|{id}:{line:?}");
        }
        for change in &raw.substitutions {
            let _ = write!(
                out,
                "|sub {} {}->{} at {}",
                change.team_id, change.player_out_id, change.player_in_id, change.match_time_ms
            );
        }
        out
    }

    #[test]
    fn a_squad_crosses_the_wire_with_its_coach_card() {
        let card = CoachCard::from_pin("risk=0.83/caution=0.12/press=0.71/block=0.66").unwrap();
        let back = across_the_wire(&squad(1, Some(card))).coach_card.unwrap();
        let bits = |c: &CoachCard| {
            let t = &c.temperament;
            let mut v = vec![
                t.risk_tolerance,
                t.caution,
                t.stubbornness,
                t.adaptability,
                t.volatility,
                t.read,
                t.man_management,
                t.motivating,
            ];
            v.extend(c.preference.dials());
            v.into_iter().map(f32::to_bits).collect::<Vec<_>>()
        };
        assert_eq!(bits(&back), bits(&card));
        assert_eq!(back.style, card.style);
        assert_eq!(across_the_wire(&squad(2, None)).coach_card, None);
    }

    #[test]
    fn a_squad_crosses_the_wire_with_its_familiarity_and_its_players_belief() {
        let mut home = squad(1, None);
        home.familiarity = Some(FormationFamiliarity::settled(MatchTacticType::T433));
        home.main_squad[3].buy_in = 0.83;
        home.main_squad[4].started_with = Some(vec![7, 9]);
        home.main_squad[4].restarts.attack = 3;
        RestartPlan::rank(&mut home.main_squad, &mut home.substitutes);
        let back = across_the_wire(&home);
        assert_eq!(back.familiarity, home.familiarity);
        for (sent, came) in home
            .main_squad
            .iter()
            .chain(&home.substitutes)
            .zip(back.main_squad.iter().chain(&back.substitutes))
        {
            assert_eq!(came.role_levels, sent.role_levels);
            assert_eq!(came.buy_in.to_bits(), sent.buy_in.to_bits());
            assert_eq!(came.started_with, sent.started_with);
            assert_eq!(came.restarts, sent.restarts);
        }
    }

    #[test]
    fn a_fixture_plays_the_same_locally_and_through_the_wire() {
        // A sharp, adaptable man in the home dugout, so the plan changes in
        // play as well as the talks.
        let mut card = CoachCard::from_pin("risktaker").unwrap();
        card.temperament.read = 1.0;
        card.temperament.adaptability = 1.0;
        card.temperament.stubbornness = 0.0;
        let (mut home, away) = (squad(1, Some(card)), squad(2, None));
        let id = home.substitutes[2].id;
        let mut coach = CoachMatchSnapshot::new(
            CoachMemoryStore::new(),
            CoachProfile::neutral(),
            CoachStrategy::DevelopYouth,
            chrono::NaiveDate::from_ymd_opt(2026, 8, 8).unwrap(),
        );
        coach.player_intents.insert(
            id,
            PlayerMatchIntent {
                development: true,
                room: 0.9,
                owed: 1.2,
                cameo_from: 65,
                minimum_lead: 1,
                succeeds: None,
                trial: None,
            },
        );
        let mut memory = CoachMemory::default();
        memory.player_id = id;
        memory.tactical_trust = 0.81;
        memory.training_trust = 0.9;
        coach.memory.seed(memory);
        home.coach_snapshot = Some(coach);
        home.substitutes[2].bench_assessment.duties[2] = Some(RoleReading {
            level: 139.0,
            confidence: 0.74,
        });
        let (remote_home, remote_away) = (across_the_wire(&home), across_the_wire(&away));
        let seen = remote_home.coach_snapshot.as_ref().unwrap();
        assert_eq!(seen.player_intents[&id].owed, 1.2);
        assert_eq!(seen.memory.get(id).unwrap().tactical_trust, 0.81);
        assert_eq!(
            remote_home.substitutes[2].bench_assessment,
            home.substitutes[2].bench_assessment
        );
        let config = MatchEngineConfig {
            today: seen.date,
            ..MatchEngineConfig::seeded(0x5EED_0005)
        };
        let retry = FootballEngine::<840, 545>::play_with_config(
            home.clone(),
            away.clone(),
            config.clone(),
        );
        let local = FootballEngine::<840, 545>::play_with_config(home, away, config.clone());
        let remote = FootballEngine::<840, 545>::play_with_config(remote_home, remote_away, config);
        assert!(
            local.coach_home.half_time_talk.is_some() && local.coach_away.half_time_talk.is_some(),
            "both coaches gave their talk"
        );
        if cfg!(feature = "match-stub") {
            // The stub records the interval talks and keeps the starting tactics.
            assert_eq!(local.starting_home_tactic, local.final_home_tactic);
            assert_eq!(local.starting_away_tactic, local.final_away_tactic);
            assert!(local.coach_home.changes.is_empty());
        } else {
            assert!(
                !local.coach_home.changes.is_empty(),
                "a plan change is in play"
            );
        }
        assert_eq!(outcome(&local), outcome(&remote));
        assert_eq!(outcome(&local), outcome(&retry));
    }
    #[test]
    fn seeded_return_leg_round_trip_keeps_the_decision_and_stints() {
        use crate::worker::protocol::{MatchEnvelope, MatchOutcome};
        use chrono::NaiveDate;
        use core::r#match::{CompetitionKind, MatchRules, MatchTie};
        let mut fixture = FixtureContext::new(
            "return",
            NaiveDate::from_ymd_opt(2026, 3, 17).unwrap(),
            CompetitionKind::Continental,
            true,
        )
        .with_tie(MatchTie::ReturnLeg {
            first_home: 2,
            first_away: 1,
            goals: (1, 0),
            extra_time: false,
        });
        fixture.execution_seed = Some(0x5EED_0003);
        fixture.rules = Some(MatchRules::classic());
        let game = Match::make(
            "return".into(),
            777,
            "cup",
            squad(1, None),
            squad(2, None),
            fixture,
        );
        let wire = MatchEnvelope::League(LeagueMatchWire::from_match(&game));
        let MatchEnvelope::League(remote) = Frame::decode(&Frame::encode(&wire).unwrap()).unwrap()
        else {
            panic!()
        };
        let local = game.clone().play().details.unwrap();
        let reply = MatchOutcome::League {
            result: remote.into_match().play(),
        };
        let MatchOutcome::League { result } =
            Frame::decode(&Frame::encode(&reply).unwrap()).unwrap()
        else {
            panic!()
        };
        for raw in [result.details.unwrap(), game.play().details.unwrap()] {
            assert_eq!(raw.fixture, Some(fixture));
            assert_eq!(outcome(&raw), outcome(&local));
            assert_eq!(raw.participation, local.participation);
            assert!(!raw.participation.stints.is_empty());
            assert_eq!(raw.penalty_shootout, local.penalty_shootout);
            assert_eq!(raw.aggregate(), local.aggregate());
            assert_eq!(raw.advancing_team(), local.advancing_team());
            assert!(raw.advancing_team().is_some());
        }
    }
}
