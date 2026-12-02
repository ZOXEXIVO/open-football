//! Composite skill helpers shared across the match engine.
//!
//! Each composite produces a normalized 0..1 value that blends several
//! attributes through `effective_skill` (so fatigue, late-game mental
//! penalty, and stamina mitigation are applied consistently). Callers
//! turn the composite into a probability or a multiplier; the composite
//! itself never reaches outside the [0.05, 1.0] band so a single
//! call site can plug into existing clamps without surprises.
//!
//! Polish note: composites intentionally do not double-apply
//! `match_readiness` — the engine's own physics layer already reads
//! readiness for movement and the per-event evaluators that need a
//! readiness sharpening curve can multiply by `readiness_factor`
//! returned alongside the composite.
//!
//! Categories follow the spec:
//!
//!   * `passing_execution`
//!   * `long_passing`
//!   * `receiving_first_touch`
//!   * `shooting_close` / `shooting_medium` / `long_shot`
//!   * `dribble_attack`
//!   * `defensive_duel`
//!   * `interception`
//!   * `pressing`
//!   * `aerial_outfield_defender` / `aerial_outfield_attacker`
//!   * `gk_shot_stopping` / `gk_aerial` / `gk_distribution`

use crate::PlayerFieldPositionGroup;
use crate::r#match::MatchPlayer;
use crate::r#match::engine::player::strategies::shared::players::ops::effective_skill::{
    ActionContext, EffectiveSkill, SkillBands, SkillCategory,
};

/// Category shorthands for the `SkillBands`-based reads below. Each
/// composite builds the per-(player, minute) bands ONCE and applies them
/// per attribute — `SkillBands::apply` is pinned bit-identical to the
/// per-read `effective_skill` path (see
/// `effective_skill_bit_identical_to_bands`), so this is purely a
/// recompute-elimination: the band `powf` and mitigation blend run once
/// per composite call instead of once per attribute read.
const TECH: SkillCategory = SkillCategory::Technical;
const MENT: SkillCategory = SkillCategory::Mental;
const EXPL: SkillCategory = SkillCategory::Explosive;

pub struct SkillComposite;

impl SkillComposite {
    /// Standard 0..1 normaliser for a 1..20 skill value.
    #[inline]
    pub fn n(skill: f32) -> f32 {
        (skill / 20.0).clamp(0.0, 1.0)
    }

    /// Floor / ceiling applied to every composite output.
    const COMPOSITE_FLOOR: f32 = 0.05;
    const COMPOSITE_CEIL: f32 = 1.0;

    #[inline]
    fn clamp_composite(v: f32) -> f32 {
        v.clamp(Self::COMPOSITE_FLOOR, Self::COMPOSITE_CEIL)
    }

    /// Convenience: read a skill from the player and apply the fatigue model.
    /// `accessor` returns the 1..20 raw value.
    #[inline]
    pub fn eff<F>(player: &MatchPlayer, ctx: ActionContext, accessor: F) -> f32
    where
        F: FnOnce(&MatchPlayer) -> f32,
    {
        EffectiveSkill::apply(player, accessor(player), ctx)
    }

    /// Derive minute from a `MatchContext`-style total time in milliseconds.
    #[inline]
    pub fn minute_from_ms(total_ms: u64) -> u32 {
        (total_ms / 60_000) as u32
    }

    /// Derive minute from a 10ms-tick counter (the engine's physics tick is
    /// 10ms long, so 6000 ticks == 1 minute). Used by ball-side code that
    /// only sees the cached tick — every other call should prefer
    /// [`minute_from_ms`] against `MatchContext::total_match_time`. Both
    /// helpers MUST stay in lockstep so composites in adjacent code paths
    /// see the same minute.
    #[inline]
    pub fn minute_from_ticks(tick: u64) -> u32 {
        (tick / 6000) as u32
    }

    /// `match_readiness`-driven sharpening factor in [0.85, 1.0].
    /// Multiply an execution composite by this when you want a readiness
    /// curve on top — e.g. fresh-out-of-injury players executing at 92%.
    #[inline]
    pub fn readiness_factor(player: &MatchPlayer) -> f32 {
        let r = (player.skills.physical.match_readiness / 20.0).clamp(0.0, 1.0);
        0.85 + r * 0.15
    }

    // ---------------------------------------------------------------------------
    // Passing
    // ---------------------------------------------------------------------------

    /// Passing execution composite.
    /// `passing*0.38 + technique*0.20 + vision*0.16 + decisions*0.10
    ///  + composure*0.08 + concentration*0.08`
    pub fn passing_execution(player: &MatchPlayer, minute: u32) -> f32 {
        let b = SkillBands::for_player(player, minute);
        let s = &player.skills;
        let v = (Self::n(b.apply(s.technical.passing, TECH)) * 0.38
            + Self::n(b.apply(s.technical.technique, TECH)) * 0.20
            + Self::n(b.apply(s.mental.vision, MENT)) * 0.16
            + Self::n(b.apply(s.mental.decisions, MENT)) * 0.10
            + Self::n(b.apply(s.mental.composure, MENT)) * 0.08
            + Self::n(b.apply(s.mental.concentration, MENT)) * 0.08)
            .clamp(0.0, 1.0);
        Self::clamp_composite(v)
    }

    /// Long pass / switch composite.
    /// `passing*0.30 + vision*0.24 + technique*0.20 + decisions*0.10
    ///  + flair*0.06 + balance*0.04 + composure*0.06`
    pub fn long_passing(player: &MatchPlayer, minute: u32) -> f32 {
        let b = SkillBands::for_player(player, minute);
        let s = &player.skills;
        let v = (Self::n(b.apply(s.technical.passing, TECH)) * 0.30
            + Self::n(b.apply(s.mental.vision, MENT)) * 0.24
            + Self::n(b.apply(s.technical.technique, TECH)) * 0.20
            + Self::n(b.apply(s.mental.decisions, MENT)) * 0.10
            + Self::n(b.apply(s.mental.flair, MENT)) * 0.06
            + Self::n(b.apply(s.physical.balance, TECH)) * 0.04
            + Self::n(b.apply(s.mental.composure, MENT)) * 0.06)
            .clamp(0.0, 1.0);
        Self::clamp_composite(v)
    }

    /// Receiving / first-touch composite.
    /// `first_touch*0.28 + technique*0.18 + composure*0.14 + anticipation*0.12
    ///  + balance*0.10 + agility*0.08 + decisions*0.06 + concentration*0.04`
    pub fn receiving_first_touch(player: &MatchPlayer, minute: u32) -> f32 {
        let b = SkillBands::for_player(player, minute);
        let s = &player.skills;
        let v = (Self::n(b.apply(s.technical.first_touch, TECH)) * 0.28
            + Self::n(b.apply(s.technical.technique, TECH)) * 0.18
            + Self::n(b.apply(s.mental.composure, MENT)) * 0.14
            + Self::n(b.apply(s.mental.anticipation, MENT)) * 0.12
            + Self::n(b.apply(s.physical.balance, TECH)) * 0.10
            + Self::n(b.apply(s.physical.agility, EXPL)) * 0.08
            + Self::n(b.apply(s.mental.decisions, MENT)) * 0.06
            + Self::n(b.apply(s.mental.concentration, MENT)) * 0.04)
            .clamp(0.0, 1.0);
        Self::clamp_composite(v)
    }

    // ---------------------------------------------------------------------------
    // Shooting
    // ---------------------------------------------------------------------------

    /// Apply the low-skill-punishing power curve used across the shooting
    /// composites. A 5/20 input (0.25) maps to ~0.10 instead of staying at
    /// 0.25, so a player with all-5 skills no longer behaves like half an
    /// elite shooter when the components are summed.
    #[inline]
    fn curve(skill01: f32, exp: f32) -> f32 {
        skill01.clamp(0.0, 1.0).powf(exp)
    }

    /// Close-range shooting composite (skill-curved).
    /// `finishing^1.65*0.42 + composure^1.45*0.22 + first_touch^1.45*0.13
    ///  + technique^1.45*0.10 + decisions^1.35*0.08 + balance^1.25*0.05`
    pub fn shooting_close(player: &MatchPlayer, minute: u32) -> f32 {
        let b = SkillBands::for_player(player, minute);
        let s = &player.skills;
        let v = (Self::curve(Self::n(b.apply(s.technical.finishing, TECH)), 1.65) * 0.42
            + Self::curve(Self::n(b.apply(s.mental.composure, MENT)), 1.45) * 0.22
            + Self::curve(Self::n(b.apply(s.technical.first_touch, TECH)), 1.45) * 0.13
            + Self::curve(Self::n(b.apply(s.technical.technique, TECH)), 1.45) * 0.10
            + Self::curve(Self::n(b.apply(s.mental.decisions, MENT)), 1.35) * 0.08
            + Self::curve(Self::n(b.apply(s.physical.balance, TECH)), 1.25) * 0.05)
            .clamp(0.0, 1.0);
        Self::clamp_composite(v)
    }

    /// How hard this player's strike is to keep out, as the *opposing side*
    /// of [`gk_shot_stopping`].
    ///
    /// `finishing*0.30 + technique*0.18 + composure*0.16 + long_shots*0.10
    ///  + first_touch*0.10 + decisions*0.08 + balance*0.08`
    ///
    /// Deliberately **linear** — no `Self::curve()` — unlike `shooting_close` /
    /// `shooting_medium`. Those are curved because they answer "how likely
    /// is this to go in", where a concave response to skill is right. This
    /// one is subtracted from `gk_shot_stopping` to decide a duel, so the
    /// two have to live on the same scale: curving one side and not the
    /// other hands every keeper a constant advantage that grows with the
    /// division's absolute quality, which is the bias the contest exists to
    /// remove. Weights mirror `gk_shot_stopping`'s shape (one dominant
    /// technical skill at 0.30, a technical second, then mentals) so the
    /// population means track each other as squads scale with level.
    pub fn shot_threat(player: &MatchPlayer, minute: u32) -> f32 {
        let b = SkillBands::for_player(player, minute);
        let s = &player.skills;
        let v = (Self::n(b.apply(s.technical.finishing, TECH)) * 0.30
            + Self::n(b.apply(s.technical.technique, TECH)) * 0.18
            + Self::n(b.apply(s.mental.composure, MENT)) * 0.16
            + Self::n(b.apply(s.technical.long_shots, TECH)) * 0.10
            + Self::n(b.apply(s.technical.first_touch, TECH)) * 0.10
            + Self::n(b.apply(s.mental.decisions, MENT)) * 0.08
            + Self::n(b.apply(s.physical.balance, TECH)) * 0.08)
            .clamp(0.0, 1.0);
        Self::clamp_composite(v)
    }

    /// Medium-range shooting composite (skill-curved).
    /// `finishing^1.65*0.30 + technique^1.55*0.22 + long_shots^1.65*0.18
    ///  + composure^1.45*0.14 + decisions^1.35*0.10 + balance^1.25*0.06`
    pub fn shooting_medium(player: &MatchPlayer, minute: u32) -> f32 {
        let b = SkillBands::for_player(player, minute);
        let s = &player.skills;
        let v = (Self::curve(Self::n(b.apply(s.technical.finishing, TECH)), 1.65) * 0.30
            + Self::curve(Self::n(b.apply(s.technical.technique, TECH)), 1.55) * 0.22
            + Self::curve(Self::n(b.apply(s.technical.long_shots, TECH)), 1.65) * 0.18
            + Self::curve(Self::n(b.apply(s.mental.composure, MENT)), 1.45) * 0.14
            + Self::curve(Self::n(b.apply(s.mental.decisions, MENT)), 1.35) * 0.10
            + Self::curve(Self::n(b.apply(s.physical.balance, TECH)), 1.25) * 0.06)
            .clamp(0.0, 1.0);
        Self::clamp_composite(v)
    }

    /// Long-shot composite (skill-curved).
    /// `long_shots^1.75*0.38 + technique^1.60*0.24 + composure^1.45*0.13
    ///  + decisions^1.40*0.11 + strength^1.25*0.07 + balance^1.25*0.07`
    pub fn long_shot(player: &MatchPlayer, minute: u32) -> f32 {
        let b = SkillBands::for_player(player, minute);
        let s = &player.skills;
        let v = (Self::curve(Self::n(b.apply(s.technical.long_shots, TECH)), 1.75) * 0.38
            + Self::curve(Self::n(b.apply(s.technical.technique, TECH)), 1.60) * 0.24
            + Self::curve(Self::n(b.apply(s.mental.composure, MENT)), 1.45) * 0.13
            + Self::curve(Self::n(b.apply(s.mental.decisions, MENT)), 1.40) * 0.11
            + Self::curve(Self::n(b.apply(s.physical.strength, EXPL)), 1.25) * 0.07
            + Self::curve(Self::n(b.apply(s.physical.balance, TECH)), 1.25) * 0.07)
            .clamp(0.0, 1.0);
        Self::clamp_composite(v)
    }

    // ---------------------------------------------------------------------------
    // Carrying / duels
    // ---------------------------------------------------------------------------

    /// Dribble attack composite (attacker side of a 1v1 duel).
    /// `dribbling*0.25 + technique*0.17 + flair*0.10 + agility*0.14
    ///  + acceleration*0.10 + balance*0.09 + composure*0.07
    ///  + decisions*0.05 + strength*0.03`
    pub fn dribble_attack(player: &MatchPlayer, minute: u32) -> f32 {
        let b = SkillBands::for_player(player, minute);
        let s = &player.skills;
        let v = (Self::n(b.apply(s.technical.dribbling, TECH)) * 0.25
            + Self::n(b.apply(s.technical.technique, TECH)) * 0.17
            + Self::n(b.apply(s.mental.flair, MENT)) * 0.10
            + Self::n(b.apply(s.physical.agility, EXPL)) * 0.14
            + Self::n(b.apply(s.physical.acceleration, EXPL)) * 0.10
            + Self::n(b.apply(s.physical.balance, TECH)) * 0.09
            + Self::n(b.apply(s.mental.composure, MENT)) * 0.07
            + Self::n(b.apply(s.mental.decisions, MENT)) * 0.05
            + Self::n(b.apply(s.physical.strength, EXPL)) * 0.03)
            .clamp(0.0, 1.0);
        Self::clamp_composite(v)
    }

    /// Defensive duel composite (defender side of a 1v1).
    /// `tackling*0.24 + positioning*0.17 + anticipation*0.15 + marking*0.13
    ///  + strength*0.10 + balance*0.07 + agility*0.06 + concentration*0.05
    ///  + bravery*0.03`
    pub fn defensive_duel(player: &MatchPlayer, minute: u32) -> f32 {
        let b = SkillBands::for_player(player, minute);
        let s = &player.skills;
        let v = (Self::n(b.apply(s.technical.tackling, TECH)) * 0.24
            + Self::n(b.apply(s.mental.positioning, MENT)) * 0.17
            + Self::n(b.apply(s.mental.anticipation, MENT)) * 0.15
            + Self::n(b.apply(s.technical.marking, TECH)) * 0.13
            + Self::n(b.apply(s.physical.strength, EXPL)) * 0.10
            + Self::n(b.apply(s.physical.balance, TECH)) * 0.07
            + Self::n(b.apply(s.physical.agility, EXPL)) * 0.06
            + Self::n(b.apply(s.mental.concentration, MENT)) * 0.05
            + Self::n(b.apply(s.mental.bravery, MENT)) * 0.03)
            .clamp(0.0, 1.0);
        Self::clamp_composite(v)
    }

    /// Interception composite.
    /// `anticipation*0.24 + positioning*0.20 + concentration*0.16 + acceleration*0.12
    ///  + pace*0.10 + marking*0.08 + decisions*0.06 + agility*0.04`
    pub fn interception(player: &MatchPlayer, minute: u32) -> f32 {
        let b = SkillBands::for_player(player, minute);
        let s = &player.skills;
        let v = (Self::n(b.apply(s.mental.anticipation, MENT)) * 0.24
            + Self::n(b.apply(s.mental.positioning, MENT)) * 0.20
            + Self::n(b.apply(s.mental.concentration, MENT)) * 0.16
            + Self::n(b.apply(s.physical.acceleration, EXPL)) * 0.12
            + Self::n(b.apply(s.physical.pace, EXPL)) * 0.10
            + Self::n(b.apply(s.technical.marking, TECH)) * 0.08
            + Self::n(b.apply(s.mental.decisions, MENT)) * 0.06
            + Self::n(b.apply(s.physical.agility, EXPL)) * 0.04)
            .clamp(0.0, 1.0);
        Self::clamp_composite(v)
    }

    /// Pressing composite.
    /// `work_rate*0.24 + stamina*0.18 + aggression*0.14 + acceleration*0.12
    ///  + pace*0.10 + decisions*0.08 + teamwork*0.08 + concentration*0.06`
    pub fn pressing(player: &MatchPlayer, minute: u32) -> f32 {
        let b = SkillBands::for_player(player, minute);
        // `stamina` is the fatigue mitigator itself, so reading it through
        // the explosive band still bumps it via the band when condition is
        // low — that's the desired direction (a tired player presses less).
        let s = &player.skills;
        let v = (Self::n(b.apply(s.mental.work_rate, MENT)) * 0.24
            + Self::n(b.apply(s.physical.stamina, EXPL)) * 0.18
            + Self::n(b.apply(s.mental.aggression, MENT)) * 0.14
            + Self::n(b.apply(s.physical.acceleration, EXPL)) * 0.12
            + Self::n(b.apply(s.physical.pace, EXPL)) * 0.10
            + Self::n(b.apply(s.mental.decisions, MENT)) * 0.08
            + Self::n(b.apply(s.mental.teamwork, MENT)) * 0.08
            + Self::n(b.apply(s.mental.concentration, MENT)) * 0.06)
            .clamp(0.0, 1.0);
        Self::clamp_composite(v)
    }

    // ---------------------------------------------------------------------------
    // Selection / decision composites
    //
    // Execution composites (passing_execution, shooting_close, ...) score
    // HOW WELL a player would perform a chosen action. The selection
    // composites below score WHETHER the player should pick that action in
    // the first place — used by decision sites (shoot vs pass, force a
    // chance vs delay, etc.). Keeping the two cleanly separated means the
    // engine doesn't conflate "good shooter" with "good chooser of when to
    // shoot": a pure poacher (high finishing, mid decisions) and a
    // playmaking forward (mid finishing, high decisions) read distinctly.
    // ---------------------------------------------------------------------------

    /// Off-ball attacking-movement composite.
    /// `off_the_ball*0.35 + anticipation*0.20 + decisions*0.15 +
    /// acceleration*0.10 + pace*0.08 + teamwork*0.07 + bravery*0.05`
    /// (5% bravery makes the composite sum to 1.0 — runs in behind require
    /// some bravery, this isn't a free slot.)
    pub fn off_ball_attack(player: &MatchPlayer, minute: u32) -> f32 {
        let b = SkillBands::for_player(player, minute);
        let s = &player.skills;
        let v = (Self::n(b.apply(s.mental.off_the_ball, MENT)) * 0.35
            + Self::n(b.apply(s.mental.anticipation, MENT)) * 0.20
            + Self::n(b.apply(s.mental.decisions, MENT)) * 0.15
            + Self::n(b.apply(s.physical.acceleration, EXPL)) * 0.10
            + Self::n(b.apply(s.physical.pace, EXPL)) * 0.08
            + Self::n(b.apply(s.mental.teamwork, MENT)) * 0.07
            + Self::n(b.apply(s.mental.bravery, MENT)) * 0.05)
            .clamp(0.0, 1.0);
        Self::clamp_composite(v)
    }

    /// Shot-selection composite — should the player shoot or pass / hold?
    /// `composure*0.25 + decisions*0.25 + finishing*0.18 + long_shots*0.12
    ///  + vision*0.10 + teamwork*0.10`
    pub fn shot_selection(player: &MatchPlayer, minute: u32) -> f32 {
        let b = SkillBands::for_player(player, minute);
        let s = &player.skills;
        let v = (Self::n(b.apply(s.mental.composure, MENT)) * 0.25
            + Self::n(b.apply(s.mental.decisions, MENT)) * 0.25
            + Self::n(b.apply(s.technical.finishing, TECH)) * 0.18
            + Self::n(b.apply(s.technical.long_shots, TECH)) * 0.12
            + Self::n(b.apply(s.mental.vision, MENT)) * 0.10
            + Self::n(b.apply(s.mental.teamwork, MENT)) * 0.10)
            .clamp(0.0, 1.0);
        Self::clamp_composite(v)
    }

    /// Pass-selection composite — picking the right ball, not executing it.
    /// `decisions*0.25 + vision*0.25 + passing*0.18 + composure*0.12
    ///  + teamwork*0.12 + flair*0.08`
    pub fn pass_selection(player: &MatchPlayer, minute: u32) -> f32 {
        let b = SkillBands::for_player(player, minute);
        let s = &player.skills;
        let v = (Self::n(b.apply(s.mental.decisions, MENT)) * 0.25
            + Self::n(b.apply(s.mental.vision, MENT)) * 0.25
            + Self::n(b.apply(s.technical.passing, TECH)) * 0.18
            + Self::n(b.apply(s.mental.composure, MENT)) * 0.12
            + Self::n(b.apply(s.mental.teamwork, MENT)) * 0.12
            + Self::n(b.apply(s.mental.flair, MENT)) * 0.08)
            .clamp(0.0, 1.0);
        Self::clamp_composite(v)
    }

    /// Defensive positioning composite — reading the play without the ball.
    /// `positioning*0.30 + anticipation*0.22 + concentration*0.18
    ///  + decisions*0.12 + teamwork*0.10 + acceleration*0.08`
    pub fn defensive_positioning(player: &MatchPlayer, minute: u32) -> f32 {
        let b = SkillBands::for_player(player, minute);
        let s = &player.skills;
        let v = (Self::n(b.apply(s.mental.positioning, MENT)) * 0.30
            + Self::n(b.apply(s.mental.anticipation, MENT)) * 0.22
            + Self::n(b.apply(s.mental.concentration, MENT)) * 0.18
            + Self::n(b.apply(s.mental.decisions, MENT)) * 0.12
            + Self::n(b.apply(s.mental.teamwork, MENT)) * 0.10
            + Self::n(b.apply(s.physical.acceleration, EXPL)) * 0.08)
            .clamp(0.0, 1.0);
        Self::clamp_composite(v)
    }

    // ---------------------------------------------------------------------------
    // Aerial outfield
    // ---------------------------------------------------------------------------

    /// Aerial composite for a defender (positioning slot is `positioning`).
    pub fn aerial_outfield_defender(player: &MatchPlayer, minute: u32) -> f32 {
        Self::aerial_outfield_inner(player, minute, true)
    }

    /// Aerial composite for an attacker (positioning slot is `off_the_ball`).
    pub fn aerial_outfield_attacker(player: &MatchPlayer, minute: u32) -> f32 {
        Self::aerial_outfield_inner(player, minute, false)
    }

    fn aerial_outfield_inner(player: &MatchPlayer, minute: u32, defender: bool) -> f32 {
        let b = SkillBands::for_player(player, minute);
        let s = &player.skills;
        let positioning_or_otb = if defender {
            Self::n(b.apply(s.mental.positioning, MENT))
        } else {
            Self::n(b.apply(s.mental.off_the_ball, MENT))
        };
        let v = (Self::n(b.apply(s.technical.heading, TECH)) * 0.28
            + Self::n(b.apply(s.physical.jumping, EXPL)) * 0.24
            + Self::n(b.apply(s.physical.strength, EXPL)) * 0.16
            + Self::n(b.apply(s.mental.bravery, MENT)) * 0.12
            + positioning_or_otb * 0.10
            + Self::n(b.apply(s.mental.anticipation, MENT)) * 0.06
            + Self::n(b.apply(s.physical.balance, TECH)) * 0.04)
            .clamp(0.0, 1.0);
        Self::clamp_composite(v)
    }

    /// **Striking a ball at goal with the head.**
    ///
    /// Not the duel that wins it — that is [`aerial_outfield_attacker`],
    /// which is about leaving the ground first and holding the man off — and
    /// not a foot shot, which the `shooting_*` composites cover. A header is
    /// aimed by the neck and settled by the timing of the contact, so
    /// `heading` is the headline attribute; `finishing` supplies the instinct
    /// for which part of the goal to pick; `jumping` and `strength` decide
    /// whether he gets OVER the ball (down, into a corner) or under it (into
    /// the away end).
    ///
    /// Deliberately a different mix from the duel composite. The two are the
    /// two halves of the same moment and the engine has to be able to tell a
    /// centre-half who wins everything in the air and heads it straight at
    /// the keeper apart from a striker who loses more duels and buries the
    /// ones he wins.
    pub fn header_finish(player: &MatchPlayer, minute: u32) -> f32 {
        let b = SkillBands::for_player(player, minute);
        let s = &player.skills;
        let v = (Self::n(b.apply(s.technical.heading, TECH)) * 0.40
            + Self::n(b.apply(s.technical.finishing, TECH)) * 0.20
            + Self::n(b.apply(s.physical.jumping, EXPL)) * 0.12
            + Self::n(b.apply(s.mental.composure, MENT)) * 0.10
            + Self::n(b.apply(s.technical.technique, TECH)) * 0.08
            + Self::n(b.apply(s.physical.strength, EXPL)) * 0.06
            + Self::n(b.apply(s.mental.bravery, MENT)) * 0.04)
            .clamp(0.0, 1.0);
        Self::clamp_composite(v)
    }

    // ---------------------------------------------------------------------------
    // Goalkeeping
    // ---------------------------------------------------------------------------

    /// GK shot stopping composite.
    /// `reflexes*0.30 + handling*0.18 + agility*0.16 + positioning*0.10
    ///  + concentration*0.10 + anticipation*0.08 + one_on_ones*0.08`
    pub fn gk_shot_stopping(player: &MatchPlayer, minute: u32) -> f32 {
        let b = SkillBands::for_player(player, minute);
        let s = &player.skills;
        // GK skills are technical-feel (reflexes/handling/one_on_ones) so we
        // route them through the technical category which has the smallest
        // fatigue penalty.
        let v = (Self::n(b.apply(s.goalkeeping.reflexes, TECH)) * 0.30
            + Self::n(b.apply(s.goalkeeping.handling, TECH)) * 0.18
            + Self::n(b.apply(s.physical.agility, EXPL)) * 0.16
            + Self::n(b.apply(s.mental.positioning, MENT)) * 0.10
            + Self::n(b.apply(s.mental.concentration, MENT)) * 0.10
            + Self::n(b.apply(s.mental.anticipation, MENT)) * 0.08
            + Self::n(b.apply(s.goalkeeping.one_on_ones, TECH)) * 0.08)
            .clamp(0.0, 1.0);
        Self::clamp_composite(v)
    }

    /// GK aerial composite.
    /// `aerial_reach*0.28 + command_of_area*0.20 + handling*0.14 + jumping*0.12
    ///  + strength*0.10 + bravery*0.08 + communication*0.08`
    pub fn gk_aerial(player: &MatchPlayer, minute: u32) -> f32 {
        let b = SkillBands::for_player(player, minute);
        let s = &player.skills;
        let v = (Self::n(b.apply(s.goalkeeping.aerial_reach, TECH)) * 0.28
            + Self::n(b.apply(s.goalkeeping.command_of_area, MENT)) * 0.20
            + Self::n(b.apply(s.goalkeeping.handling, TECH)) * 0.14
            + Self::n(b.apply(s.physical.jumping, EXPL)) * 0.12
            + Self::n(b.apply(s.physical.strength, EXPL)) * 0.10
            + Self::n(b.apply(s.mental.bravery, MENT)) * 0.08
            + Self::n(b.apply(s.goalkeeping.communication, MENT)) * 0.08)
            .clamp(0.0, 1.0);
        Self::clamp_composite(v)
    }

    /// GK communication / organisation composite — shouting, marshalling
    /// the defensive line, calling for crosses. Used by tactical-organisation
    /// damping and by GK area-control logic.
    /// `communication*0.45 + command_of_area*0.25 + leadership*0.15
    ///  + concentration*0.10 + positioning*0.05`
    pub fn gk_communication(player: &MatchPlayer, minute: u32) -> f32 {
        let b = SkillBands::for_player(player, minute);
        let s = &player.skills;
        let v = (Self::n(b.apply(s.goalkeeping.communication, MENT)) * 0.45
            + Self::n(b.apply(s.goalkeeping.command_of_area, MENT)) * 0.25
            + Self::n(b.apply(s.mental.leadership, MENT)) * 0.15
            + Self::n(b.apply(s.mental.concentration, MENT)) * 0.10
            + Self::n(b.apply(s.mental.positioning, MENT)) * 0.05)
            .clamp(0.0, 1.0);
        Self::clamp_composite(v)
    }

    /// GK cross-claim composite — collecting / punching crosses, dealing
    /// with high balls into the box. Subtly different from `gk_aerial`:
    /// claim_cross weights handling/positioning over raw aerial reach so
    /// a small but well-positioned keeper still earns claim credit.
    /// `aerial_reach*0.28 + command_of_area*0.22 + handling*0.18
    ///  + positioning*0.12 + anticipation*0.10 + jumping*0.10`
    pub fn gk_claim_cross(player: &MatchPlayer, minute: u32) -> f32 {
        let b = SkillBands::for_player(player, minute);
        let s = &player.skills;
        let v = (Self::n(b.apply(s.goalkeeping.aerial_reach, TECH)) * 0.28
            + Self::n(b.apply(s.goalkeeping.command_of_area, MENT)) * 0.22
            + Self::n(b.apply(s.goalkeeping.handling, TECH)) * 0.18
            + Self::n(b.apply(s.mental.positioning, MENT)) * 0.12
            + Self::n(b.apply(s.mental.anticipation, MENT)) * 0.10
            + Self::n(b.apply(s.physical.jumping, EXPL)) * 0.10)
            .clamp(0.0, 1.0);
        Self::clamp_composite(v)
    }

    /// GK distribution composite.
    /// `goalkeeping.passing*0.24 + kicking*0.22 + throwing*0.18 + vision*0.12
    ///  + decisions*0.10 + composure*0.08 + technique/first_touch*0.06`
    pub fn gk_distribution(player: &MatchPlayer, minute: u32) -> f32 {
        let b = SkillBands::for_player(player, minute);
        let s = &player.skills;
        // `technique/first_touch` slot — average the two technical reads
        // since the spec leaves it explicitly as either-or.
        let touch_avg = 0.5
            * (Self::n(b.apply(s.technical.technique, TECH))
                + Self::n(b.apply(s.goalkeeping.first_touch, TECH)));
        let v = (Self::n(b.apply(s.goalkeeping.passing, TECH)) * 0.24
            + Self::n(b.apply(s.goalkeeping.kicking, TECH)) * 0.22
            + Self::n(b.apply(s.goalkeeping.throwing, TECH)) * 0.18
            + Self::n(b.apply(s.mental.vision, MENT)) * 0.12
            + Self::n(b.apply(s.mental.decisions, MENT)) * 0.10
            + Self::n(b.apply(s.mental.composure, MENT)) * 0.08
            + touch_avg * 0.06)
            .clamp(0.0, 1.0);
        Self::clamp_composite(v)
    }

    // ---------------------------------------------------------------------------
    // Generic mobility / decision / loose-ball composites
    // ---------------------------------------------------------------------------

    /// General mobility composite — how fast and balanced a player moves
    /// without the ball. Used by pressing chase speed, recovery runs,
    /// and movement-cost multipliers.
    /// `pace*0.25 + acceleration*0.25 + agility*0.20 + balance*0.12
    ///  + stamina*0.10 + natural_fitness*0.08`
    pub fn mobility(player: &MatchPlayer, minute: u32) -> f32 {
        let b = SkillBands::for_player(player, minute);
        let s = &player.skills;
        let v = (Self::n(b.apply(s.physical.pace, EXPL)) * 0.25
            + Self::n(b.apply(s.physical.acceleration, EXPL)) * 0.25
            + Self::n(b.apply(s.physical.agility, EXPL)) * 0.20
            + Self::n(b.apply(s.physical.balance, TECH)) * 0.12
            + Self::n(b.apply(s.physical.stamina, EXPL)) * 0.10
            + Self::n(b.apply(s.physical.natural_fitness, EXPL)) * 0.08)
            .clamp(0.0, 1.0);
        Self::clamp_composite(v)
    }

    /// Generic decision-quality composite — used as the read-the-game
    /// signal in spots where no single execution composite fits.
    /// `decisions*0.32 + composure*0.18 + concentration*0.18
    ///  + anticipation*0.14 + teamwork*0.10 + vision*0.08`
    ///
    /// Read off the player's memo while it is current — the shape tether
    /// asks this of nearly every player on every tick.
    pub fn decision_quality(player: &MatchPlayer, minute: u32) -> f32 {
        if let Some(v) = player.current_decision_quality(minute) {
            debug_assert_eq!(
                v.to_bits(),
                Self::decision_quality_with(player, &SkillBands::priced(player, minute)).to_bits(),
                "decision-quality memo mismatch: player={}",
                player.id
            );
            return v;
        }
        Self::decision_quality_with(player, &SkillBands::for_player(player, minute))
    }

    /// [`decision_quality`] on bands already in hand.
    pub fn decision_quality_with(player: &MatchPlayer, b: &SkillBands) -> f32 {
        let s = &player.skills;
        let v = (Self::n(b.apply(s.mental.decisions, MENT)) * 0.32
            + Self::n(b.apply(s.mental.composure, MENT)) * 0.18
            + Self::n(b.apply(s.mental.concentration, MENT)) * 0.18
            + Self::n(b.apply(s.mental.anticipation, MENT)) * 0.14
            + Self::n(b.apply(s.mental.teamwork, MENT)) * 0.10
            + Self::n(b.apply(s.mental.vision, MENT)) * 0.08)
            .clamp(0.0, 1.0);
        Self::clamp_composite(v)
    }

    /// Carrying-with-ball speed composite — feeds the dribble-run movement
    /// speed multiplier. Slightly different from `dribble_attack` (which
    /// resolves the duel itself); this one models how fast the carry is.
    /// `dribbling*0.22 + technique*0.16 + pace*0.20 + acceleration*0.18
    ///  + agility*0.14 + balance*0.10`
    pub fn movement_speed_with_ball(player: &MatchPlayer, minute: u32) -> f32 {
        let b = SkillBands::for_player(player, minute);
        let s = &player.skills;
        let v = (Self::n(b.apply(s.technical.dribbling, TECH)) * 0.22
            + Self::n(b.apply(s.technical.technique, TECH)) * 0.16
            + Self::n(b.apply(s.physical.pace, EXPL)) * 0.20
            + Self::n(b.apply(s.physical.acceleration, EXPL)) * 0.18
            + Self::n(b.apply(s.physical.agility, EXPL)) * 0.14
            + Self::n(b.apply(s.physical.balance, TECH)) * 0.10)
            .clamp(0.0, 1.0);
        Self::clamp_composite(v)
    }

    /// Loose-ball claim composite — who wins a 50/50 race for an unowned
    /// ball. Distinct from `defensive_duel` (which is challenging an
    /// opponent in possession). Heavily explosive with anticipation +
    /// bravery + strength weighting for the actual contact moment.
    /// `acceleration*0.24 + pace*0.18 + anticipation*0.18 + bravery*0.12
    ///  + strength*0.10 + balance*0.08 + concentration*0.06 + decisions*0.04`
    pub fn loose_ball_claim(player: &MatchPlayer, minute: u32) -> f32 {
        let b = SkillBands::for_player(player, minute);
        let s = &player.skills;
        let v = (Self::n(b.apply(s.physical.acceleration, EXPL)) * 0.24
            + Self::n(b.apply(s.physical.pace, EXPL)) * 0.18
            + Self::n(b.apply(s.mental.anticipation, MENT)) * 0.18
            + Self::n(b.apply(s.mental.bravery, MENT)) * 0.12
            + Self::n(b.apply(s.physical.strength, EXPL)) * 0.10
            + Self::n(b.apply(s.physical.balance, TECH)) * 0.08
            + Self::n(b.apply(s.mental.concentration, MENT)) * 0.06
            + Self::n(b.apply(s.mental.decisions, MENT)) * 0.04)
            .clamp(0.0, 1.0);
        Self::clamp_composite(v)
    }

    /// Tackle-timing composite — picks WHEN to slide / step in. Heavier
    /// on decisions + positioning than `defensive_duel` which weights the
    /// tackle itself. Used for ball-ownership challenger ranking.
    /// `tackling*0.30 + decisions*0.18 + positioning*0.14 + aggression*0.12
    ///  + composure*0.10 + strength*0.08 + agility*0.05 + bravery*0.03`
    pub fn tackle_timing(player: &MatchPlayer, minute: u32) -> f32 {
        let b = SkillBands::for_player(player, minute);
        let s = &player.skills;
        let v = (Self::n(b.apply(s.technical.tackling, TECH)) * 0.30
            + Self::n(b.apply(s.mental.decisions, MENT)) * 0.18
            + Self::n(b.apply(s.mental.positioning, MENT)) * 0.14
            + Self::n(b.apply(s.mental.aggression, MENT)) * 0.12
            + Self::n(b.apply(s.mental.composure, MENT)) * 0.10
            + Self::n(b.apply(s.physical.strength, EXPL)) * 0.08
            + Self::n(b.apply(s.physical.agility, EXPL)) * 0.05
            + Self::n(b.apply(s.mental.bravery, MENT)) * 0.03)
            .clamp(0.0, 1.0);
        Self::clamp_composite(v)
    }

    /// GK rush-out composite — sweeper-keeper decision to leave the line.
    /// Reads `rushing_out` as the primary skill plus the explosive burst
    /// to actually arrive in time, gated by decisions / anticipation.
    /// `rushing_out*0.26 + acceleration*0.18 + pace*0.12 + decisions*0.16
    ///  + anticipation*0.12 + bravery*0.08 + one_on_ones*0.08`
    pub fn gk_rush_out(player: &MatchPlayer, minute: u32) -> f32 {
        let b = SkillBands::for_player(player, minute);
        let s = &player.skills;
        let v = (Self::n(b.apply(s.goalkeeping.rushing_out, TECH)) * 0.26
            + Self::n(b.apply(s.physical.acceleration, EXPL)) * 0.18
            + Self::n(b.apply(s.physical.pace, EXPL)) * 0.12
            + Self::n(b.apply(s.mental.decisions, MENT)) * 0.16
            + Self::n(b.apply(s.mental.anticipation, MENT)) * 0.12
            + Self::n(b.apply(s.mental.bravery, MENT)) * 0.08
            + Self::n(b.apply(s.goalkeeping.one_on_ones, TECH)) * 0.08)
            .clamp(0.0, 1.0);
        Self::clamp_composite(v)
    }

    // ---------------------------------------------------------------------------
    // Dead-ball composites
    //
    // Set pieces are the one part of a match where a *single* attribute is
    // allowed to dominate: a corner specialist is a corner specialist even
    // when the rest of his sheet is ordinary. These four composites are the
    // only consumers of `corners`, `free_kicks`, `penalty_taking` and
    // `long_throws`, which is why each of those sits at the head of its
    // blend rather than being diluted into a general technical read.
    // ---------------------------------------------------------------------------

    /// Corner / whipped-delivery composite — how well the taker puts the ball
    /// on a head. This is the *quality of the delivery*, not who takes it.
    /// `corners*0.32 + crossing*0.26 + technique*0.18 + vision*0.12
    ///  + composure*0.07 + concentration*0.05`
    pub fn set_piece_delivery(player: &MatchPlayer, minute: u32) -> f32 {
        let b = SkillBands::for_player(player, minute);
        let s = &player.skills;
        let v = (Self::n(b.apply(s.technical.corners, TECH)) * 0.32
            + Self::n(b.apply(s.technical.crossing, TECH)) * 0.26
            + Self::n(b.apply(s.technical.technique, TECH)) * 0.18
            + Self::n(b.apply(s.mental.vision, MENT)) * 0.12
            + Self::n(b.apply(s.mental.composure, MENT)) * 0.07
            + Self::n(b.apply(s.mental.concentration, MENT)) * 0.05)
            .clamp(0.0, 1.0);
        Self::clamp_composite(v)
    }

    /// Direct free-kick strike composite — bending one over the wall.
    /// Curved like the shooting composites: a 6/20 free-kick taker should
    /// not score at half an elite specialist's rate, he should barely
    /// threaten at all.
    /// `free_kicks^1.70*0.38 + technique^1.55*0.22 + composure^1.40*0.14
    ///  + long_shots^1.55*0.10 + vision^1.30*0.08 + balance^1.25*0.08`
    pub fn dead_ball_strike(player: &MatchPlayer, minute: u32) -> f32 {
        let b = SkillBands::for_player(player, minute);
        let s = &player.skills;
        let v = (Self::curve(Self::n(b.apply(s.technical.free_kicks, TECH)), 1.70) * 0.38
            + Self::curve(Self::n(b.apply(s.technical.technique, TECH)), 1.55) * 0.22
            + Self::curve(Self::n(b.apply(s.mental.composure, MENT)), 1.40) * 0.14
            + Self::curve(Self::n(b.apply(s.technical.long_shots, TECH)), 1.55) * 0.10
            + Self::curve(Self::n(b.apply(s.mental.vision, MENT)), 1.30) * 0.08
            + Self::curve(Self::n(b.apply(s.physical.balance, TECH)), 1.25) * 0.08)
            .clamp(0.0, 1.0);
        Self::clamp_composite(v)
    }

    /// Penalty execution composite. Deliberately **linear** and heavy on
    /// composure: a penalty is a technically trivial kick that is lost in
    /// the head, not in the feet. Sits opposite `gk_shot_stopping` in the
    /// spot-kick contest, so it must share that composite's linear scale.
    /// `penalty_taking*0.36 + composure*0.24 + technique*0.15
    ///  + finishing*0.13 + concentration*0.07 + balance*0.05`
    pub fn penalty_execution(player: &MatchPlayer, minute: u32) -> f32 {
        let b = SkillBands::for_player(player, minute);
        let s = &player.skills;
        let v = (Self::n(b.apply(s.technical.penalty_taking, TECH)) * 0.36
            + Self::n(b.apply(s.mental.composure, MENT)) * 0.24
            + Self::n(b.apply(s.technical.technique, TECH)) * 0.15
            + Self::n(b.apply(s.technical.finishing, TECH)) * 0.13
            + Self::n(b.apply(s.mental.concentration, MENT)) * 0.07
            + Self::n(b.apply(s.physical.balance, TECH)) * 0.05)
            .clamp(0.0, 1.0);
        Self::clamp_composite(v)
    }

    /// Long-throw composite — the flat missile into the box. `long_throws`
    /// carries most of the weight because it is a trained, specialist
    /// action; strength alone does not buy it.
    /// `long_throws*0.44 + strength*0.24 + technique*0.16 + balance*0.10
    ///  + concentration*0.06`
    pub fn long_throw_delivery(player: &MatchPlayer, minute: u32) -> f32 {
        let b = SkillBands::for_player(player, minute);
        let s = &player.skills;
        let v = (Self::n(b.apply(s.technical.long_throws, TECH)) * 0.44
            + Self::n(b.apply(s.physical.strength, EXPL)) * 0.24
            + Self::n(b.apply(s.technical.technique, TECH)) * 0.16
            + Self::n(b.apply(s.physical.balance, TECH)) * 0.10
            + Self::n(b.apply(s.mental.concentration, MENT)) * 0.06)
            .clamp(0.0, 1.0);
        Self::clamp_composite(v)
    }

    // ---------------------------------------------------------------------------
    // Character composites
    // ---------------------------------------------------------------------------

    /// Resilience composite — does this player keep running when the match
    /// has stopped being fun. `determination` heads the blend; before this
    /// the attribute only ever reached the fatigue model's secondary mental
    /// penalty, so a 20-determination player and a 4-determination player
    /// were indistinguishable at 0-2 down in the 80th minute.
    /// `determination*0.34 + work_rate*0.20 + bravery*0.14
    ///  + concentration*0.12 + stamina*0.12 + teamwork*0.08`
    pub fn resilience(player: &MatchPlayer, minute: u32) -> f32 {
        let b = SkillBands::for_player(player, minute);
        let s = &player.skills;
        let v = (Self::n(b.apply(s.mental.determination, MENT)) * 0.34
            + Self::n(b.apply(s.mental.work_rate, MENT)) * 0.20
            + Self::n(b.apply(s.mental.bravery, MENT)) * 0.14
            + Self::n(b.apply(s.mental.concentration, MENT)) * 0.12
            + Self::n(b.apply(s.physical.stamina, EXPL)) * 0.12
            + Self::n(b.apply(s.mental.teamwork, MENT)) * 0.08)
            .clamp(0.0, 1.0);
        Self::clamp_composite(v)
    }

    /// On-field leadership composite — the captain dragging a wobbling side
    /// back into shape. Read at TEAM level (best leader on the pitch), not
    /// per-player, by the callers that consume it.
    /// `leadership*0.38 + composure*0.20 + determination*0.16
    ///  + teamwork*0.14 + concentration*0.12`
    pub fn on_field_leadership(player: &MatchPlayer, minute: u32) -> f32 {
        let b = SkillBands::for_player(player, minute);
        let s = &player.skills;
        // **A GOALKEEPER ORGANISES WITH HIS VOICE.**
        //
        // `TeamSkillAggregates` takes the MAXIMUM of this composite over the
        // eleven on the pitch, and the comment at that site says "keeper
        // included — a shouting keeper marshals a back four as well as any
        // captain, and `on_field_leadership` reads the same attribute for
        // both". It did not. Every term here was a MENTAL attribute, and
        // `goalkeeping.communication` — the one that describes a goalkeeper
        // talking to his defenders, and the one a keeper is bought for as an
        // organiser — never entered. A keeper's voice could not reach
        // `ShapeDiscipline::organisation` at all, so the back four in front of
        // a loud, commanding keeper held its shape exactly as well as the one
        // in front of a silent teenager.
        //
        // Two blends rather than one plus an extra term, because every
        // composite in this file has weights summing to 1.0 and
        // `SkillComposite::pin` depends on it — shifting all skills by δ must
        // shift the composite by δ, whichever branch a player takes.
        let v = if player.tactical_position.current_position.position_group()
            == PlayerFieldPositionGroup::Goalkeeper
        {
            (Self::n(b.apply(s.goalkeeping.communication, MENT)) * 0.30
                + Self::n(b.apply(s.mental.leadership, MENT)) * 0.26
                + Self::n(b.apply(s.goalkeeping.command_of_area, MENT)) * 0.14
                + Self::n(b.apply(s.mental.composure, MENT)) * 0.14
                + Self::n(b.apply(s.mental.concentration, MENT)) * 0.10
                + Self::n(b.apply(s.mental.determination, MENT)) * 0.06)
                .clamp(0.0, 1.0)
        } else {
            (Self::n(b.apply(s.mental.leadership, MENT)) * 0.38
                + Self::n(b.apply(s.mental.composure, MENT)) * 0.20
                + Self::n(b.apply(s.mental.determination, MENT)) * 0.16
                + Self::n(b.apply(s.mental.teamwork, MENT)) * 0.14
                + Self::n(b.apply(s.mental.concentration, MENT)) * 0.12)
                .clamp(0.0, 1.0)
        };
        Self::clamp_composite(v)
    }

    #[allow(dead_code)]
    fn _category_check() -> SkillCategory {
        SkillCategory::Technical
    }
}

// ---------------------------------------------------------------------------
// Re-exports for convenience
// ---------------------------------------------------------------------------

pub use crate::r#match::engine::player::strategies::shared::players::ops::effective_skill::{
    ActionContext as EffActionContext, SkillCategory as EffSkillCategory,
};

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::SkillComposite as sc;
    use super::*;
    use crate::PlayerSkills;
    use crate::club::player::builder::PlayerBuilder;
    use crate::shared::fullname::FullName;
    use crate::{
        PersonAttributes, PlayerAttributes, PlayerPosition, PlayerPositionType, PlayerPositions,
    };
    use chrono::NaiveDate;

    type Composite = fn(&MatchPlayer, u32) -> f32;
    type Raise = fn(&mut MatchPlayer);

    fn build_player(fill: f32, condition: i16) -> MatchPlayer {
        let attrs = PlayerAttributes {
            condition,
            jadedness: 0,
            ..Default::default()
        };
        let mut skills = PlayerSkills::default();
        skills.technical.passing = fill;
        skills.technical.technique = fill;
        skills.technical.first_touch = fill;
        skills.technical.finishing = fill;
        skills.technical.long_shots = fill;
        skills.technical.dribbling = fill;
        skills.technical.tackling = fill;
        skills.technical.marking = fill;
        skills.technical.heading = fill;
        skills.technical.crossing = fill;
        skills.technical.corners = fill;
        skills.technical.free_kicks = fill;
        skills.technical.long_throws = fill;
        skills.technical.penalty_taking = fill;
        skills.mental.vision = fill;
        skills.mental.decisions = fill;
        skills.mental.composure = fill;
        skills.mental.concentration = fill;
        skills.mental.anticipation = fill;
        skills.mental.flair = fill;
        skills.mental.positioning = fill;
        skills.mental.off_the_ball = fill;
        skills.mental.work_rate = fill;
        skills.mental.aggression = fill;
        skills.mental.bravery = fill;
        skills.mental.teamwork = fill;
        skills.mental.determination = fill;
        skills.mental.leadership = fill;
        skills.physical.balance = fill;
        skills.physical.agility = fill;
        skills.physical.acceleration = fill;
        skills.physical.pace = fill;
        skills.physical.strength = fill;
        skills.physical.jumping = fill;
        skills.physical.stamina = fill;
        skills.physical.natural_fitness = fill;
        skills.physical.match_readiness = fill;
        skills.goalkeeping.reflexes = fill;
        skills.goalkeeping.handling = fill;
        skills.goalkeeping.one_on_ones = fill;
        skills.goalkeeping.aerial_reach = fill;
        skills.goalkeeping.command_of_area = fill;
        skills.goalkeeping.communication = fill;
        skills.goalkeeping.kicking = fill;
        skills.goalkeeping.throwing = fill;
        skills.goalkeeping.passing = fill;
        skills.goalkeeping.first_touch = fill;
        skills.goalkeeping.rushing_out = fill;
        skills.goalkeeping.punching = fill;
        let player = PlayerBuilder::new()
            .id(1)
            .full_name(FullName::new("T".to_string(), "P".to_string()))
            .birth_date(NaiveDate::from_ymd_opt(2000, 1, 1).unwrap())
            .country_id(1)
            .attributes(PersonAttributes::default())
            .skills(skills)
            .positions(PlayerPositions {
                positions: vec![PlayerPosition {
                    position: PlayerPositionType::MidfielderCenter,
                    level: 18,
                }],
            })
            .player_attributes(attrs)
            .build()
            .unwrap();
        MatchPlayer::from_player(
            1,
            &player,
            PlayerPositionType::MidfielderCenter,
            false,
            None,
        )
    }

    /// Same player, fielded in goal, with `communication` set apart from
    /// the rest — `sc::on_field_leadership` branches on the position group, so
    /// a midfielder-built test player cannot exercise the keeper branch.
    fn build_keeper(fill: f32, communication: f32) -> MatchPlayer {
        let mut p = build_player(fill, 9000);
        p.skills.goalkeeping.communication = communication;
        p.tactical_position.current_position = PlayerPositionType::Goalkeeper;
        p
    }
    #[test]
    fn n_clamps() {
        assert_eq!(sc::n(-3.0), 0.0);
        assert_eq!(sc::n(0.0), 0.0);
        assert!((sc::n(10.0) - 0.5).abs() < 1e-6);
        assert!((sc::n(20.0) - 1.0).abs() < 1e-6);
        assert_eq!(sc::n(40.0), 1.0);
    }

    #[test]
    fn passing_execution_monotonic_in_skill() {
        let poor = build_player(6.0, 9000);
        let avg = build_player(11.0, 9000);
        let elite = build_player(18.0, 9000);
        let p = sc::passing_execution(&poor, 30);
        let a = sc::passing_execution(&avg, 30);
        let e = sc::passing_execution(&elite, 30);
        assert!(p < a, "poor {p} >= avg {a}");
        assert!(a < e, "avg {a} >= elite {e}");
    }

    #[test]
    fn shooting_close_monotonic_and_bounded() {
        let poor = build_player(6.0, 9000);
        let elite = build_player(19.0, 9000);
        let p = sc::shooting_close(&poor, 30);
        let e = sc::shooting_close(&elite, 30);
        assert!(p >= sc::COMPOSITE_FLOOR);
        assert!(e <= sc::COMPOSITE_CEIL);
        assert!(p < e);
    }

    #[test]
    fn long_shot_loads_long_shots_attribute_more_than_close() {
        // Build a player with 17 long_shots / 7 finishing vs 7 long_shots
        // / 17 finishing. The `sc::long_shot` composite must rank the first
        // higher; `sc::shooting_close` must rank the second higher.
        let mut a = build_player(7.0, 9000);
        let mut b = build_player(7.0, 9000);
        a.skills.technical.long_shots = 17.0;
        a.skills.technical.technique = 14.0;
        b.skills.technical.finishing = 17.0;
        b.skills.mental.composure = 14.0;
        let a_long = sc::long_shot(&a, 30);
        let b_long = sc::long_shot(&b, 30);
        let a_close = sc::shooting_close(&a, 30);
        let b_close = sc::shooting_close(&b, 30);
        assert!(
            a_long > b_long,
            "long_shots should dominate sc::long_shot composite"
        );
        assert!(
            b_close > a_close,
            "finishing should dominate sc::shooting_close"
        );
    }

    #[test]
    fn fatigue_drops_explosive_more_than_technical() {
        // Same skill sheet, two condition levels.
        let fresh = build_player(15.0, 9500);
        let tired = build_player(15.0, 2500);
        let press_fresh = sc::pressing(&fresh, 80);
        let press_tired = sc::pressing(&tired, 80);
        let pass_fresh = sc::passing_execution(&fresh, 80);
        let pass_tired = sc::passing_execution(&tired, 80);
        // Pressing is heavily explosive — should fall harder than passing.
        assert!(press_fresh > press_tired);
        assert!(pass_fresh > pass_tired);
        let press_drop = press_fresh - press_tired;
        let pass_drop = pass_fresh - pass_tired;
        assert!(
            press_drop > pass_drop,
            "press_drop={press_drop} should exceed pass_drop={pass_drop}"
        );
    }

    #[test]
    fn defensive_duel_loads_marking_and_positioning() {
        let mut clean = build_player(10.0, 9000);
        clean.skills.technical.marking = 18.0;
        clean.skills.mental.positioning = 18.0;
        clean.skills.mental.concentration = 16.0;
        let mut sloppy = build_player(10.0, 9000);
        sloppy.skills.technical.marking = 6.0;
        sloppy.skills.mental.positioning = 6.0;
        sloppy.skills.mental.concentration = 6.0;
        assert!(sc::defensive_duel(&clean, 30) > sc::defensive_duel(&sloppy, 30));
    }

    #[test]
    fn gk_shot_stopping_loads_reflexes_and_handling() {
        let mut elite_gk = build_player(10.0, 9000);
        elite_gk.skills.goalkeeping.reflexes = 19.0;
        elite_gk.skills.goalkeeping.handling = 18.0;
        elite_gk.skills.physical.agility = 17.0;
        let weak_gk = build_player(6.0, 9000);
        assert!(sc::gk_shot_stopping(&elite_gk, 30) > sc::gk_shot_stopping(&weak_gk, 30));
    }

    #[test]
    fn gk_aerial_loads_command_and_aerial_reach() {
        let mut elite = build_player(8.0, 9000);
        elite.skills.goalkeeping.aerial_reach = 18.0;
        elite.skills.goalkeeping.command_of_area = 17.0;
        elite.skills.goalkeeping.communication = 16.0;
        elite.skills.goalkeeping.handling = 16.0;
        let weak = build_player(8.0, 9000);
        assert!(sc::gk_aerial(&elite, 30) > sc::gk_aerial(&weak, 30) + 0.10);
    }

    #[test]
    fn gk_distribution_loads_passing_and_kicking() {
        let mut elite = build_player(8.0, 9000);
        elite.skills.goalkeeping.passing = 17.0;
        elite.skills.goalkeeping.kicking = 17.0;
        elite.skills.goalkeeping.throwing = 16.0;
        let weak = build_player(8.0, 9000);
        assert!(sc::gk_distribution(&elite, 30) > sc::gk_distribution(&weak, 30) + 0.05);
    }

    #[test]
    fn aerial_attacker_uses_off_the_ball_not_positioning() {
        let mut a = build_player(10.0, 9000);
        a.skills.mental.positioning = 18.0;
        a.skills.mental.off_the_ball = 4.0;
        let mut b = build_player(10.0, 9000);
        b.skills.mental.positioning = 4.0;
        b.skills.mental.off_the_ball = 18.0;
        // Attacker reads `off_the_ball`, so b should outperform a.
        assert!(sc::aerial_outfield_attacker(&b, 30) > sc::aerial_outfield_attacker(&a, 30));
        // Defender reads `positioning`, so a should outperform b.
        assert!(sc::aerial_outfield_defender(&a, 30) > sc::aerial_outfield_defender(&b, 30));
    }

    #[test]
    fn readiness_factor_in_band() {
        let mut p = build_player(15.0, 9000);
        p.skills.physical.match_readiness = 0.0;
        let low = sc::readiness_factor(&p);
        p.skills.physical.match_readiness = 20.0;
        let high = sc::readiness_factor(&p);
        assert!((low - 0.85).abs() < 1e-4);
        assert!((high - 1.00).abs() < 1e-4);
    }

    #[test]
    fn minute_from_ms_works() {
        assert_eq!(sc::minute_from_ms(0), 0);
        assert_eq!(sc::minute_from_ms(60_000), 1);
        assert_eq!(sc::minute_from_ms(2_700_000), 45);
    }

    #[test]
    fn minute_from_ticks_agrees_with_minute_from_ms() {
        // The two helpers must report the same minute for matched
        // inputs (1 tick == 10ms == 1/6000 of a minute). Without this
        // tie ball-side and engine-side composite calls would drift.
        for minute in [0u64, 1, 7, 22, 45, 67, 89, 90, 105].iter().copied() {
            let ms = minute * 60_000;
            let ticks = ms / 10;
            assert_eq!(sc::minute_from_ms(ms), sc::minute_from_ticks(ticks));
        }
    }

    // ── Selection / decision composites ────────────────────────────

    #[test]
    fn off_ball_attack_loads_off_the_ball() {
        let mut a = build_player(8.0, 9000);
        a.skills.mental.off_the_ball = 18.0;
        a.skills.mental.anticipation = 16.0;
        let b = build_player(8.0, 9000);
        let high = sc::off_ball_attack(&a, 30);
        let low = sc::off_ball_attack(&b, 30);
        assert!(high > low + 0.05);
        assert!(high <= 1.0 && low >= 0.05);
    }

    #[test]
    fn shot_selection_high_decisions_outranks_pure_finisher() {
        // Equal finishing, decisions/composure separates the two.
        let mut poacher = build_player(10.0, 9000);
        poacher.skills.technical.finishing = 17.0;
        poacher.skills.mental.decisions = 8.0;
        poacher.skills.mental.composure = 8.0;
        poacher.skills.mental.vision = 8.0;
        let mut chooser = build_player(10.0, 9000);
        chooser.skills.technical.finishing = 17.0;
        chooser.skills.mental.decisions = 17.0;
        chooser.skills.mental.composure = 16.0;
        chooser.skills.mental.vision = 14.0;
        assert!(sc::shot_selection(&chooser, 30) > sc::shot_selection(&poacher, 30));
    }

    #[test]
    fn pass_selection_loads_decisions_and_vision() {
        let mut weak = build_player(10.0, 9000);
        weak.skills.mental.decisions = 6.0;
        weak.skills.mental.vision = 6.0;
        let mut strong = build_player(10.0, 9000);
        strong.skills.mental.decisions = 18.0;
        strong.skills.mental.vision = 18.0;
        assert!(sc::pass_selection(&strong, 30) > sc::pass_selection(&weak, 30) + 0.10);
    }

    #[test]
    fn defensive_positioning_monotonic() {
        let poor = build_player(6.0, 9000);
        let avg = build_player(11.0, 9000);
        let elite = build_player(18.0, 9000);
        assert!(sc::defensive_positioning(&poor, 30) < sc::defensive_positioning(&avg, 30));
        assert!(sc::defensive_positioning(&avg, 30) < sc::defensive_positioning(&elite, 30));
    }

    /// **A goalkeeper's voice has to reach `top_leadership`.**
    ///
    /// `TeamSkillAggregates` takes the maximum of `sc::on_field_leadership`
    /// over the eleven and `ShapeDiscipline` reads it to decide how
    /// tightly the block is held, and the comment at that site has always
    /// said "keeper included — a shouting keeper marshals a back four as
    /// well as any captain". Until 2026-08-24 every term in the composite
    /// was a MENTAL attribute, so `goalkeeping.communication` — the one
    /// that describes precisely that — changed nothing at all.
    #[test]
    fn a_keepers_voice_reaches_his_leadership_and_an_outfielders_does_not() {
        let quiet = build_keeper(10.0, 4.0);
        let loud = build_keeper(10.0, 18.0);
        assert!(
            sc::on_field_leadership(&loud, 30) > sc::on_field_leadership(&quiet, 30) + 0.10,
            "a commanding keeper must out-organise a silent one: {} vs {}",
            sc::on_field_leadership(&loud, 30),
            sc::on_field_leadership(&quiet, 30)
        );
        // …and it is a KEEPER'S attribute. An outfielder's leadership must
        // not move with a goalkeeping attribute he never uses, or the
        // composite would be reading the wrong card for ten of the eleven.
        let mut outfield_quiet = build_player(10.0, 9000);
        outfield_quiet.skills.goalkeeping.communication = 4.0;
        let mut outfield_loud = build_player(10.0, 9000);
        outfield_loud.skills.goalkeeping.communication = 18.0;
        assert!(
            (sc::on_field_leadership(&outfield_loud, 30)
                - sc::on_field_leadership(&outfield_quiet, 30))
            .abs()
                < 1.0e-6,
            "an outfielder's organisation must not read a goalkeeping attribute"
        );
    }
    #[test]
    fn gk_communication_loads_communication_and_command() {
        let mut elite = build_player(8.0, 9000);
        elite.skills.goalkeeping.communication = 18.0;
        elite.skills.goalkeeping.command_of_area = 17.0;
        elite.skills.mental.leadership = 15.0;
        let weak = build_player(8.0, 9000);
        assert!(sc::gk_communication(&elite, 30) > sc::gk_communication(&weak, 30) + 0.10);
    }

    #[test]
    fn gk_claim_cross_loads_aerial_reach_and_command() {
        let mut elite = build_player(8.0, 9000);
        elite.skills.goalkeeping.aerial_reach = 18.0;
        elite.skills.goalkeeping.command_of_area = 17.0;
        elite.skills.goalkeeping.handling = 15.0;
        elite.skills.mental.positioning = 14.0;
        let weak = build_player(8.0, 9000);
        assert!(sc::gk_claim_cross(&elite, 30) > sc::gk_claim_cross(&weak, 30) + 0.05);
    }

    // ── Weight-sum guard ───────────────────────────────────────────
    //
    // Every composite blends weighted normalised attribute reads. If
    // any new composite's weights drift away from 1.0, the output
    // band silently shifts (a 1.05-summing composite caps out below
    // the sc::COMPOSITE_CEIL on max-skill players, a 0.95-summing one
    // never reaches it). Pin a saturated player to within rounding
    // of `sc::COMPOSITE_CEIL` so missed-by-0.01 bugs surface immediately.
    #[test]
    fn new_composite_weights_sum_to_one() {
        let max = build_player(20.0, 9000);
        let m = 30u32;
        let composites: Vec<(&str, f32)> = vec![
            ("mobility", sc::mobility(&max, m)),
            ("decision_quality", sc::decision_quality(&max, m)),
            (
                "movement_speed_with_ball",
                sc::movement_speed_with_ball(&max, m),
            ),
            ("loose_ball_claim", sc::loose_ball_claim(&max, m)),
            ("tackle_timing", sc::tackle_timing(&max, m)),
            ("gk_rush_out", sc::gk_rush_out(&max, m)),
            ("set_piece_delivery", sc::set_piece_delivery(&max, m)),
            ("dead_ball_strike", sc::dead_ball_strike(&max, m)),
            ("penalty_execution", sc::penalty_execution(&max, m)),
            ("long_throw_delivery", sc::long_throw_delivery(&max, m)),
            ("resilience", sc::resilience(&max, m)),
            ("on_field_leadership", sc::on_field_leadership(&max, m)),
        ];
        for (name, value) in composites {
            assert!(
                (value - sc::COMPOSITE_CEIL).abs() < 1e-3,
                "{name} max-skill output {value} should equal 1.0 \
                 — weights likely don't sum to 1.0"
            );
        }
    }

    // ── New composites + cross-composite ranking ───────────────────

    #[test]
    fn mobility_loads_pace_and_acceleration() {
        let mut a = build_player(8.0, 9000);
        a.skills.physical.pace = 18.0;
        a.skills.physical.acceleration = 18.0;
        a.skills.physical.agility = 16.0;
        let weak = build_player(8.0, 9000);
        assert!(sc::mobility(&a, 30) > sc::mobility(&weak, 30) + 0.10);
    }

    #[test]
    fn loose_ball_claim_ranks_acceleration_and_anticipation() {
        let mut fast = build_player(8.0, 9000);
        fast.skills.physical.acceleration = 18.0;
        fast.skills.physical.pace = 17.0;
        fast.skills.mental.anticipation = 17.0;
        let slow = build_player(8.0, 9000);
        assert!(sc::loose_ball_claim(&fast, 30) > sc::loose_ball_claim(&slow, 30) + 0.10);
    }

    #[test]
    fn tackle_timing_loads_tackling_and_decisions() {
        let mut elite = build_player(8.0, 9000);
        elite.skills.technical.tackling = 18.0;
        elite.skills.mental.decisions = 17.0;
        elite.skills.mental.positioning = 16.0;
        let weak = build_player(8.0, 9000);
        assert!(sc::tackle_timing(&elite, 30) > sc::tackle_timing(&weak, 30) + 0.10);
    }

    #[test]
    fn movement_speed_with_ball_loads_dribbling_and_pace() {
        let mut elite = build_player(8.0, 9000);
        elite.skills.technical.dribbling = 18.0;
        elite.skills.technical.technique = 16.0;
        elite.skills.physical.pace = 17.0;
        elite.skills.physical.acceleration = 17.0;
        let weak = build_player(8.0, 9000);
        assert!(
            sc::movement_speed_with_ball(&elite, 30)
                > sc::movement_speed_with_ball(&weak, 30) + 0.10
        );
    }

    #[test]
    fn decision_quality_loads_decisions_composure_concentration() {
        let mut elite = build_player(8.0, 9000);
        elite.skills.mental.decisions = 18.0;
        elite.skills.mental.composure = 17.0;
        elite.skills.mental.concentration = 16.0;
        let weak = build_player(8.0, 9000);
        assert!(sc::decision_quality(&elite, 30) > sc::decision_quality(&weak, 30) + 0.10);
    }

    #[test]
    fn gk_rush_out_loads_rushing_out_and_speed() {
        let mut elite = build_player(8.0, 9000);
        elite.skills.goalkeeping.rushing_out = 18.0;
        elite.skills.physical.acceleration = 17.0;
        elite.skills.mental.decisions = 16.0;
        elite.skills.mental.anticipation = 15.0;
        let weak = build_player(8.0, 9000);
        assert!(sc::gk_rush_out(&elite, 30) > sc::gk_rush_out(&weak, 30) + 0.10);
    }

    #[test]
    fn explosive_drops_more_than_technical_under_fatigue() {
        // Same skill sheet, low condition. The sc::mobility composite is
        // entirely explosive-banded and should drop more than
        // sc::passing_execution (predominantly technical/mental) in the
        // same player.
        let fresh = build_player(15.0, 9500);
        let tired = build_player(15.0, 2500);
        let mob_drop = sc::mobility(&fresh, 80) - sc::mobility(&tired, 80);
        let pass_drop = sc::passing_execution(&fresh, 80) - sc::passing_execution(&tired, 80);
        assert!(mob_drop > 0.0);
        assert!(pass_drop > 0.0);
        assert!(
            mob_drop > pass_drop,
            "mobility drop {mob_drop} should exceed passing drop {pass_drop}"
        );
    }

    #[test]
    fn elite_stamina_preserves_late_game_skill() {
        let mut elite_fit = build_player(15.0, 3500);
        elite_fit.skills.physical.stamina = 19.0;
        elite_fit.skills.physical.natural_fitness = 18.0;
        let mut poor_fit = build_player(15.0, 3500);
        poor_fit.skills.physical.stamina = 8.0;
        poor_fit.skills.physical.natural_fitness = 8.0;
        // Same base skill, same condition — the elite-fit player
        // should retain more of their passing execution at minute 85.
        let elite = sc::passing_execution(&elite_fit, 85);
        let poor = sc::passing_execution(&poor_fit, 85);
        assert!(elite > poor);
    }

    #[test]
    fn elite_dribbler_outranks_poor_dribbler_under_same_conditions() {
        let mut elite = build_player(8.0, 9000);
        elite.skills.technical.dribbling = 19.0;
        elite.skills.technical.technique = 18.0;
        elite.skills.physical.agility = 17.0;
        elite.skills.physical.acceleration = 17.0;
        let poor = build_player(8.0, 9000);
        assert!(sc::dribble_attack(&elite, 30) > sc::dribble_attack(&poor, 30) + 0.15);
    }

    #[test]
    fn elite_defender_outranks_poor_defender_in_duel_and_claim() {
        let mut elite = build_player(8.0, 9000);
        elite.skills.technical.tackling = 18.0;
        elite.skills.technical.marking = 17.0;
        elite.skills.mental.positioning = 17.0;
        elite.skills.mental.anticipation = 16.0;
        elite.skills.physical.strength = 16.0;
        elite.skills.physical.acceleration = 16.0;
        let poor = build_player(8.0, 9000);
        assert!(sc::defensive_duel(&elite, 30) > sc::defensive_duel(&poor, 30) + 0.15);
        assert!(sc::interception(&elite, 30) > sc::interception(&poor, 30) + 0.10);
        assert!(sc::tackle_timing(&elite, 30) > sc::tackle_timing(&poor, 30) + 0.10);
    }

    #[test]
    fn new_composites_monotonic_across_skill_band() {
        // Sweep poor/avg/elite for every new composite — confirms each
        // is strictly increasing in skill (no spurious mid-sc::curve dips
        // from a botched weight).
        let poor = build_player(6.0, 9000);
        let avg = build_player(11.0, 9000);
        let elite = build_player(18.0, 9000);
        let m = 30u32;
        let pairs: &[(&str, Composite)] = &[
            ("mobility", sc::mobility),
            ("decision_quality", sc::decision_quality),
            ("movement_speed_with_ball", sc::movement_speed_with_ball),
            ("loose_ball_claim", sc::loose_ball_claim),
            ("tackle_timing", sc::tackle_timing),
            ("gk_rush_out", sc::gk_rush_out),
            ("set_piece_delivery", sc::set_piece_delivery),
            ("dead_ball_strike", |p: &MatchPlayer, m: u32| {
                sc::dead_ball_strike(p, m)
            }),
            ("penalty_execution", sc::penalty_execution),
            ("long_throw_delivery", sc::long_throw_delivery),
            ("resilience", sc::resilience),
            ("on_field_leadership", sc::on_field_leadership),
        ];
        for (name, f) in pairs {
            let p = f(&poor, m);
            let a = f(&avg, m);
            let e = f(&elite, m);
            assert!(p < a, "{name}: poor {p} >= avg {a}");
            assert!(a < e, "{name}: avg {a} >= elite {e}");
        }
    }

    /// Each dead-ball composite exists so ONE specialist attribute can
    /// carry it. Pin that: a player who is ordinary everywhere except
    /// the headline attribute must beat an identical player who is
    /// ordinary everywhere *including* it. Without this the specialist
    /// attributes silently dilute back into a general technical read,
    /// which is exactly the state these composites were written to fix.
    #[test]
    fn dead_ball_composites_are_carried_by_their_specialist_attribute() {
        let m = 30u32;
        let cases: &[(&str, Raise, Composite)] = &[
            (
                "corners",
                |p: &mut MatchPlayer| p.skills.technical.corners = 19.0,
                sc::set_piece_delivery,
            ),
            (
                "free_kicks",
                |p: &mut MatchPlayer| p.skills.technical.free_kicks = 19.0,
                |p: &MatchPlayer, m: u32| sc::dead_ball_strike(p, m),
            ),
            (
                "penalty_taking",
                |p: &mut MatchPlayer| p.skills.technical.penalty_taking = 19.0,
                sc::penalty_execution,
            ),
            (
                "long_throws",
                |p: &mut MatchPlayer| p.skills.technical.long_throws = 19.0,
                sc::long_throw_delivery,
            ),
            (
                "determination",
                |p: &mut MatchPlayer| p.skills.mental.determination = 19.0,
                sc::resilience,
            ),
            (
                "leadership",
                |p: &mut MatchPlayer| p.skills.mental.leadership = 19.0,
                sc::on_field_leadership,
            ),
        ];
        for (name, raise, f) in cases {
            let ordinary = build_player(10.0, 9000);
            let mut specialist = build_player(10.0, 9000);
            raise(&mut specialist);
            let base = f(&ordinary, m);
            let spec = f(&specialist, m);
            // 9 points of a single attribute at ≥0.32 weight is worth
            // ≥0.14 of composite; assert a conservative 0.10 so the
            // curved composites (which compress the top) still pass.
            assert!(
                spec > base + 0.10,
                "{name}: specialist {spec} barely beats ordinary {base} \
                 — the headline attribute is no longer load-bearing"
            );
        }
    }

    /// A gifted all-rounder with a *blank* specialist attribute must not
    /// out-deliver a dedicated set-piece taker. This is the other half of
    /// the pin above: without it, weighting corners at 0.32 still lets a
    /// 18-everything winger beat a 19-corners specialist, and the engine
    /// goes back to handing corners to whoever is generally best.
    #[test]
    fn specialist_beats_all_rounder_without_the_specialism() {
        let m = 30u32;
        let mut all_rounder = build_player(16.0, 9000);
        all_rounder.skills.technical.corners = 4.0;
        all_rounder.skills.technical.free_kicks = 4.0;
        all_rounder.skills.technical.penalty_taking = 4.0;
        all_rounder.skills.technical.long_throws = 4.0;

        let mut specialist = build_player(10.0, 9000);
        specialist.skills.technical.corners = 19.0;
        specialist.skills.technical.free_kicks = 19.0;
        specialist.skills.technical.penalty_taking = 19.0;
        specialist.skills.technical.long_throws = 19.0;

        assert!(sc::set_piece_delivery(&specialist, m) > sc::set_piece_delivery(&all_rounder, m));
        assert!(sc::dead_ball_strike(&specialist, m) > sc::dead_ball_strike(&all_rounder, m));
        assert!(sc::long_throw_delivery(&specialist, m) > sc::long_throw_delivery(&all_rounder, m));
        // Penalties are the exception the weights encode on purpose:
        // composure is 0.24 of the blend, so a calm 16-everywhere player
        // is genuinely a defensible penalty taker even without the
        // trained attribute. Only require he doesn't *dominate* the
        // specialist.
        let all_pen = sc::penalty_execution(&all_rounder, m);
        let spec_pen = sc::penalty_execution(&specialist, m);
        assert!(
            (spec_pen - all_pen).abs() < 0.12,
            "penalty gap {spec_pen} vs {all_pen} too wide in either direction"
        );
    }

    #[test]
    fn tackle_timing_favours_smart_over_pure_aggression() {
        // A "smart" defender (decisions + positioning + composure) must
        // outscore a "pure brawler" (aggression + strength only) on
        // sc::tackle_timing — the spec's whole point is that snapping into
        // tackles late is worse than reading the play.
        let mut smart = build_player(8.0, 9000);
        smart.skills.technical.tackling = 14.0;
        smart.skills.mental.decisions = 18.0;
        smart.skills.mental.positioning = 17.0;
        smart.skills.mental.composure = 16.0;
        let mut brawler = build_player(8.0, 9000);
        brawler.skills.technical.tackling = 14.0;
        brawler.skills.mental.aggression = 20.0;
        brawler.skills.physical.strength = 19.0;
        brawler.skills.mental.bravery = 18.0;
        // Same tackling skill, but the smart defender's reading slot
        // (decisions 0.18 + positioning 0.14 + composure 0.10 = 0.42 of
        // weight) outweighs the brawler's slot (aggression 0.12 +
        // strength 0.08 + bravery 0.03 = 0.23). The composite must
        // reflect that.
        assert!(
            sc::tackle_timing(&smart, 30) > sc::tackle_timing(&brawler, 30),
            "smart {} should beat brawler {} on sc::tackle_timing",
            sc::tackle_timing(&smart, 30),
            sc::tackle_timing(&brawler, 30),
        );
    }

    #[test]
    fn loose_ball_claim_favours_fast_anticipator_over_strong_slow() {
        // A fast/anticipating player (low strength) should beat a
        // strong/slow player on loose-ball races. Acceleration 0.24 +
        // pace 0.18 + anticipation 0.18 = 0.60 of weight outweighs
        // strength 0.10 + bravery 0.12 = 0.22.
        let mut sprinter = build_player(8.0, 9000);
        sprinter.skills.physical.acceleration = 19.0;
        sprinter.skills.physical.pace = 18.0;
        sprinter.skills.mental.anticipation = 17.0;
        let mut bruiser = build_player(8.0, 9000);
        bruiser.skills.physical.strength = 19.0;
        bruiser.skills.mental.bravery = 17.0;
        assert!(
            sc::loose_ball_claim(&sprinter, 30) > sc::loose_ball_claim(&bruiser, 30),
            "sprinter {} should beat bruiser {} on loose-ball claim",
            sc::loose_ball_claim(&sprinter, 30),
            sc::loose_ball_claim(&bruiser, 30),
        );
    }

    #[test]
    fn movement_speed_with_ball_does_not_create_extreme_speeds() {
        // The spec maps the composite to `0.78 + composite * 0.42` and
        // then expects that band to land near 0.80..1.20. Verify the
        // composite itself stays inside [0.05, 1.0] so the downstream
        // multiplier never goes outside the calibrated band.
        let m = 30u32;
        // Saturated max-skill player
        let max = build_player(20.0, 9000);
        let v_max = sc::movement_speed_with_ball(&max, m);
        assert!(v_max <= 1.0, "max v = {v_max}");
        // Worst player at low condition still bounded above the floor
        let mut worst = build_player(1.0, 1500);
        worst.skills.physical.stamina = 1.0;
        worst.skills.physical.natural_fitness = 1.0;
        let v_min = sc::movement_speed_with_ball(&worst, m);
        assert!(v_min >= sc::COMPOSITE_FLOOR, "min v = {v_min}");
        // Translate to the carry-multiplier band the engine actually uses.
        let mult_max = (0.78 + v_max * 0.42).clamp(0.75, 1.00);
        let mult_min = (0.78 + v_min * 0.42).clamp(0.75, 1.00);
        // Final multiplier never exceeds 1.0 (no carrier *gains* speed)
        // and never falls below 0.75 (the carry-cost ceiling).
        assert!(mult_max <= 1.0 + 1e-6);
        assert!(mult_min >= 0.75 - 1e-6);
    }

    #[test]
    fn tired_elite_can_still_outperform_fresh_poor_when_gap_is_large() {
        // Skill gap 18 vs 6 should beat a 15% fatigue penalty.
        let mut tired_elite = build_player(18.0, 3500); // ~35% condition
        tired_elite.skills.physical.stamina = 12.0;
        tired_elite.skills.physical.natural_fitness = 12.0;
        let fresh_poor = build_player(6.0, 9500);
        assert!(sc::passing_execution(&tired_elite, 80) > sc::passing_execution(&fresh_poor, 80));
        assert!(sc::dribble_attack(&tired_elite, 80) > sc::dribble_attack(&fresh_poor, 80));
    }

    // ── Bounded-output sanity for every composite ──────────────────

    #[test]
    fn all_composites_stay_bounded_for_min_and_max_skills() {
        let zero = build_player(1.0, 9000);
        let max = build_player(20.0, 9000);
        let m = 30u32;
        let cases: Vec<(&str, f32, f32)> = vec![
            (
                "passing_execution",
                sc::passing_execution(&zero, m),
                sc::passing_execution(&max, m),
            ),
            (
                "long_passing",
                sc::long_passing(&zero, m),
                sc::long_passing(&max, m),
            ),
            (
                "receiving_first_touch",
                sc::receiving_first_touch(&zero, m),
                sc::receiving_first_touch(&max, m),
            ),
            (
                "shooting_close",
                sc::shooting_close(&zero, m),
                sc::shooting_close(&max, m),
            ),
            (
                "shooting_medium",
                sc::shooting_medium(&zero, m),
                sc::shooting_medium(&max, m),
            ),
            ("long_shot", sc::long_shot(&zero, m), sc::long_shot(&max, m)),
            (
                "dribble_attack",
                sc::dribble_attack(&zero, m),
                sc::dribble_attack(&max, m),
            ),
            (
                "defensive_duel",
                sc::defensive_duel(&zero, m),
                sc::defensive_duel(&max, m),
            ),
            (
                "interception",
                sc::interception(&zero, m),
                sc::interception(&max, m),
            ),
            ("pressing", sc::pressing(&zero, m), sc::pressing(&max, m)),
            (
                "aerial_outfield_defender",
                sc::aerial_outfield_defender(&zero, m),
                sc::aerial_outfield_defender(&max, m),
            ),
            (
                "aerial_outfield_attacker",
                sc::aerial_outfield_attacker(&zero, m),
                sc::aerial_outfield_attacker(&max, m),
            ),
            (
                "off_ball_attack",
                sc::off_ball_attack(&zero, m),
                sc::off_ball_attack(&max, m),
            ),
            (
                "shot_selection",
                sc::shot_selection(&zero, m),
                sc::shot_selection(&max, m),
            ),
            (
                "pass_selection",
                sc::pass_selection(&zero, m),
                sc::pass_selection(&max, m),
            ),
            (
                "defensive_positioning",
                sc::defensive_positioning(&zero, m),
                sc::defensive_positioning(&max, m),
            ),
            (
                "gk_shot_stopping",
                sc::gk_shot_stopping(&zero, m),
                sc::gk_shot_stopping(&max, m),
            ),
            ("gk_aerial", sc::gk_aerial(&zero, m), sc::gk_aerial(&max, m)),
            (
                "gk_communication",
                sc::gk_communication(&zero, m),
                sc::gk_communication(&max, m),
            ),
            (
                "gk_claim_cross",
                sc::gk_claim_cross(&zero, m),
                sc::gk_claim_cross(&max, m),
            ),
            (
                "gk_distribution",
                sc::gk_distribution(&zero, m),
                sc::gk_distribution(&max, m),
            ),
            ("mobility", sc::mobility(&zero, m), sc::mobility(&max, m)),
            (
                "decision_quality",
                sc::decision_quality(&zero, m),
                sc::decision_quality(&max, m),
            ),
            (
                "movement_speed_with_ball",
                sc::movement_speed_with_ball(&zero, m),
                sc::movement_speed_with_ball(&max, m),
            ),
            (
                "loose_ball_claim",
                sc::loose_ball_claim(&zero, m),
                sc::loose_ball_claim(&max, m),
            ),
            (
                "tackle_timing",
                sc::tackle_timing(&zero, m),
                sc::tackle_timing(&max, m),
            ),
            (
                "gk_rush_out",
                sc::gk_rush_out(&zero, m),
                sc::gk_rush_out(&max, m),
            ),
        ];
        for (name, lo, hi) in cases {
            assert!(
                (sc::COMPOSITE_FLOOR..=sc::COMPOSITE_CEIL).contains(&lo),
                "{name} lo={lo} out of bounds"
            );
            assert!(
                (sc::COMPOSITE_FLOOR..=sc::COMPOSITE_CEIL).contains(&hi),
                "{name} hi={hi} out of bounds"
            );
            assert!(hi > lo, "{name} hi={hi} <= lo={lo}");
        }
    }
}
