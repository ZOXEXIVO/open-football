//! Cross-module regression tests for the match engine. Single-module
//! unit tests live next to each module; these exercise interactions
//! between modules so future refactors don't drift combined behavior.

mod aerial_arrival_tests;
mod carrier_handover_tests;
#[cfg(all(feature = "match-logs", not(feature = "match-stub")))]
mod carry_batch_tests;
#[cfg(feature = "match-logs")]
mod carry_census_tests;
mod corner_setup_tests;
mod counter_press_tests;
mod cross_booking_tests;
mod dead_ball_kick_tests;
mod decision_resolver_tests;
mod defender_adjudication_tests;
mod defender_behavior_tests;
mod defender_census_tests;
mod defender_law_tests;
mod defender_read_tests;
mod delivery_census_tests;
mod door_contract_tests;
mod effort_appetite_tests;
mod engagement_contract_tests;
#[cfg(not(any(feature = "match-logs", feature = "match-stub")))]
mod engine_timing;
mod fatigue_calibration_tests;
mod fixture_environment_tests;
mod fixture_seed_tests;
mod forward_census_tests;
mod forward_read_tests;
mod friendly_recording_tests;
mod giveaway_ledger_tests;
mod goal_celebration_tests;
mod goal_clip_recording_tests;
mod goal_distance_tests;
mod goal_kick_tests;
mod injury_tests;
mod intelligence_tests;
mod interception_tests;
mod international_recording_tests;
mod keeper_body_tests;
mod keeper_census_tests;
mod keeper_law_tests;
mod keeper_motion_tests;
mod keeper_punt_tests;
mod keeper_read_tests;
mod keeper_release_tests;
mod keeper_save_contact_tests;
#[cfg(not(feature = "match-stub"))]
mod keeper_scenario_tests;
mod keeper_space_tests;
mod keeper_tip_over_tests;
mod kickoff_tests;
mod landing_prediction_tests;
mod live_anchor_tests;
mod loose_ball_chase_tests;
mod marker_read_tests;
mod match_clock_tests;
#[cfg(not(feature = "match-stub"))]
pub(super) mod match_integrity;
mod match_realism_tests;
mod midfielder_census_tests;
mod midfielder_law_tests;
mod midfielder_read_tests;
mod nerves_outcome_tests;
mod offside_restart_tests;
mod offside_trap_tests;
#[cfg(not(feature = "match-stub"))]
mod outfield_scenario_tests;
mod own_goal_tests;
mod pass_pressure_tests;
mod plan_change_tests;
mod position_store_tests;
mod recording_globals;
mod recovering_tests;
mod restart_law_tests;
mod restart_shape_tests;
mod run_out_tests;
mod short_handed_tests;
mod solid_engine_tests;
mod sprint_ramp_tests;
mod state_exit_tests;
mod state_reachability_tests;
mod status_wiring_tests;
#[cfg(feature = "match-stub")]
pub(super) mod stub_tests;
mod substitution_break_tests;
#[cfg(not(feature = "match-stub"))]
mod synthetic_match;
mod team_census_tests;
mod team_possession_tests;
mod team_stance_tests;
mod throw_in_tests;
mod trait_bias_tests;
mod wet_pitch_tests;
