use crate::club::board::BoardSelectionAdvice;
use crate::club::player::calculators::PlayerValueCalculator;
use crate::club::player::events::discipline::CompetitionFamily;
use crate::club::staff::perception::{CoachProfile, DevelopmentFormEvidence, SeniorRole};
use crate::club::{ClubPhilosophy, PlayerPositionType, Staff};
use crate::competitions::CompetitionId;
use crate::continent::competitions::ContinentalSquad;
use crate::country::rules::registration::DomesticSheet;
use crate::{MatchTacticType, Player, Team, TrainingFocus};
use chrono::NaiveDate;
use rustc_hash::FxHashSet;
use std::sync::Arc;

use super::helpers::PlayerAvailability;
use super::{SelectionCompetition, SelectionContext};

/// Football-shape view of the upcoming fixture, built once per selection
/// pass and read by the slot / XI / bench scorers. Keeps the per-player
/// scoring code free of fixture-context plumbing — each component reads a
/// single bounded number off the model rather than re-deriving opponent
/// threat or competition rules at every call site.
#[derive(Debug, Clone)]
pub struct MatchSelectionGameModel {
    pub match_type: MatchTypeSignal,
    pub tactical_objective: TacticalObjective,
    pub opponent_profile: OpponentSelectionProfile,
    pub environmental_profile: EnvironmentSelectionProfile,
    pub squad_state: SquadStateProfile,
    pub coach_tendencies: CoachSelectionTendencies,
    pub board_advice: BoardSelectionAdvice,
}

/// Coarse fixture classification — the manager's mental category for what
/// kind of match this actually is. Drives importance interpretation in
/// places where a 0..1 scalar is too thin (final vs derby vs cup final
/// against a minnow). Built from `SelectionContext` + competition.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MatchTypeSignal {
    LeagueRoutine,
    TitleRace,
    RelegationSixPointer,
    Derby,
    CupEarlyRound,
    CupKnockout,
    CupFinal,
    ContinentalGroup,
    ContinentalKnockout,
    Friendly,
    PostInternationalBreak,
}

/// What the coach is actually trying to do this match. The XI-balance
/// scorer reads this directly — security-heavy bands for ProtectLead,
/// creation-heavy for ChaseGame, etc.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TacticalObjective {
    WinNowBalanced,
    ProtectLead,
    UnderdogAway,
    ChaseGame,
    FavoriteHome,
    DevelopmentFixture,
}

/// Per-opponent threat snapshot. Every field clamped to a documented band
/// before the model lands here — readers can take values at face value.
#[derive(Debug, Clone)]
pub struct OpponentSelectionProfile {
    pub expected_tactic: Option<MatchTacticType>,
    /// Own / opponent strength, clamped 0.25..4.0. 1.0 = even.
    pub strength_ratio: f32,
    /// 0..1 threat axes. Larger = bigger concern for the selecting side.
    pub pace_threat: f32,
    pub aerial_threat: f32,
    pub pressing_intensity: f32,
    pub low_block_likelihood: f32,
    pub set_piece_threat: f32,
    pub wide_threat_left: f32,
    pub wide_threat_right: f32,
    pub central_overload: f32,
}

impl OpponentSelectionProfile {
    pub fn neutral() -> Self {
        OpponentSelectionProfile {
            expected_tactic: None,
            strength_ratio: 1.0,
            pace_threat: 0.4,
            aerial_threat: 0.4,
            pressing_intensity: 0.4,
            low_block_likelihood: 0.3,
            set_piece_threat: 0.4,
            wide_threat_left: 0.4,
            wide_threat_right: 0.4,
            central_overload: 0.3,
        }
    }

    pub(super) fn is_wide_attacker(pos: PlayerPositionType, left: bool) -> bool {
        if left {
            matches!(
                pos,
                PlayerPositionType::MidfielderLeft
                    | PlayerPositionType::AttackingMidfielderLeft
                    | PlayerPositionType::ForwardLeft
                    | PlayerPositionType::WingbackLeft
            )
        } else {
            matches!(
                pos,
                PlayerPositionType::MidfielderRight
                    | PlayerPositionType::AttackingMidfielderRight
                    | PlayerPositionType::ForwardRight
                    | PlayerPositionType::WingbackRight
            )
        }
    }

    pub(super) fn tactic_pressing_prior(tactic: Option<MatchTacticType>) -> f32 {
        match tactic {
            Some(
                MatchTacticType::T433
                | MatchTacticType::T343
                | MatchTacticType::T4231
                | MatchTacticType::T4222,
            ) => 0.62,
            Some(
                MatchTacticType::T442
                | MatchTacticType::T442Diamond
                | MatchTacticType::T442DiamondWide
                | MatchTacticType::T442Narrow
                | MatchTacticType::T4312
                | MatchTacticType::T352,
            ) => 0.50,
            Some(
                MatchTacticType::T451
                | MatchTacticType::T4141
                | MatchTacticType::T4411
                | MatchTacticType::T1333,
            ) => 0.40,
            None => 0.45,
        }
    }

    pub(super) fn tactic_defensiveness_prior(tactic: Option<MatchTacticType>) -> f32 {
        match tactic {
            Some(
                MatchTacticType::T451
                | MatchTacticType::T4141
                | MatchTacticType::T1333
                | MatchTacticType::T4411,
            ) => 0.65,
            Some(
                MatchTacticType::T442
                | MatchTacticType::T442Narrow
                | MatchTacticType::T442Diamond
                | MatchTacticType::T442DiamondWide
                | MatchTacticType::T352
                | MatchTacticType::T4312,
            ) => 0.45,
            Some(
                MatchTacticType::T433
                | MatchTacticType::T343
                | MatchTacticType::T4231
                | MatchTacticType::T4222,
            ) => 0.30,
            None => 0.45,
        }
    }

    pub(super) fn tactic_central_prior(tactic: Option<MatchTacticType>) -> f32 {
        match tactic {
            Some(
                MatchTacticType::T442Diamond
                | MatchTacticType::T442Narrow
                | MatchTacticType::T4312
                | MatchTacticType::T4141
                | MatchTacticType::T451
                | MatchTacticType::T1333,
            ) => 0.62,
            Some(
                MatchTacticType::T4231
                | MatchTacticType::T352
                | MatchTacticType::T4411
                | MatchTacticType::T442,
            ) => 0.50,
            Some(
                MatchTacticType::T433
                | MatchTacticType::T343
                | MatchTacticType::T4222
                | MatchTacticType::T442DiamondWide,
            ) => 0.38,
            None => 0.45,
        }
    }
}

/// Pitch / weather / travel context. Conservative defaults until the
/// fixture pipeline carries the real values.
#[derive(Debug, Clone, Copy)]
pub struct EnvironmentSelectionProfile {
    pub is_home: bool,
    pub artificial_surface: bool,
    /// 0..1 wet/heavy pitch signal.
    pub adverse_weather: f32,
    /// 0..1 travel-fatigue signal. 0 = home, 1 = long-haul continental.
    pub travel_fatigue: f32,
}

impl EnvironmentSelectionProfile {
    pub fn neutral_home() -> Self {
        EnvironmentSelectionProfile {
            is_home: true,
            artificial_surface: false,
            adverse_weather: 0.0,
            travel_fatigue: 0.0,
        }
    }
}

/// The facts of a fixture that decide who may be named for it. Each is
/// asked of the player, who owns the record it is read against.
#[derive(Debug, Clone, Default)]
pub struct FixtureEligibility {
    pub competition: Option<CompetitionId>,
    pub domestic: Option<DomesticSheet>,
    pub continental: Option<ContinentalSquad>,
    /// The club on the other side.
    pub opponent_club_id: Option<u32>,
    /// The cup the fixture belongs to, when it is one.
    pub cup_slug: Option<String>,
    pub cup_edition: Option<u16>,
    pub club_id: Option<u32>,
    /// The competitions a suspension served here was earned in.
    pub family: CompetitionFamily,
    /// The selecting team, as a player's season record names it.
    pub team_slug: String,
    /// The selecting team, as the club's assignments name it.
    pub team_id: u32,
    /// A competitive first-team fixture reserves the club's pins for that side.
    pub first_team_claim: Option<u32>,
    /// Players already named in an earlier batch on this date, including the bench.
    pub named_earlier: Option<Arc<FxHashSet<u32>>>,
}

impl FixtureEligibility {
    pub(crate) fn assignment(&self, player: &Player, date: NaiveDate) -> Option<u32> {
        self.first_team_claim
            .filter(|_| player.is_force_match_selection)
            .or_else(|| player.assigned_side_on(date))
    }

    pub(crate) fn suspended(&self, player: &Player) -> bool {
        if player.banned_for(self.family) {
            return true;
        }
        let edition = match self.family {
            CompetitionFamily::Domestic => self.domestic.as_ref().map(|list| list.edition),
            CompetitionFamily::Continental => self.continental.as_ref().map(|list| list.identity()),
        };
        let Some(competition) = self.competition.or_else(|| edition.map(|e| e.competition)) else {
            return false;
        };
        let authority = edition.map(|e| e.association).or_else(|| {
            (self.family == CompetitionFamily::Domestic)
                .then(|| player.playing_record.current().map(|s| s.association))
                .flatten()
        });
        player.disciplinary_record.sanctions.iter().any(|ban| {
            ban.applies(
                competition,
                authority.unwrap_or(ban.issued.edition.association),
            )
        })
    }

    pub(crate) fn registered(&self, player: &Player, date: NaiveDate) -> bool {
        if self.club_id.is_some_and(|id| {
            player
                .pending_pre_contract()
                .is_some_and(|a| a.to_club_id == id)
                || player
                    .future_purchase
                    .is_some_and(|c| c.buyer == id && player.contract_loan.is_none())
                || player.playing_record.current().is_some_and(|s| {
                    s.club != id || s.registration != player.registration || date < s.from
                })
        }) {
            return false;
        }
        match self.family {
            CompetitionFamily::Continental => {
                self.continental.as_ref().is_none_or(|s| s.admits(player))
            }
            CompetitionFamily::Domestic => self
                .domestic
                .as_ref()
                .is_none_or(|s| self.club_id.is_some_and(|id| s.admits(player, id, date))),
        }
    }
}

/// Snapshot of the selecting side's own state — depth and the medical
/// infrastructure that conditions fitness-call boldness.
#[derive(Debug, Clone, Copy)]
pub struct SquadStateProfile {
    /// 0..1 depth: 0 = paper-thin, 1 = full senior squad available.
    pub depth: f32,
    /// 0..1 medical staff quality (drives recurrence-risk tolerance).
    pub medical_quality: f32,
}

impl SquadStateProfile {
    pub fn from_signals(available_len: usize, staff: &Staff) -> Self {
        let depth = ((available_len as f32 - 18.0) / 12.0).clamp(0.0, 1.0);
        let med = &staff.staff_attributes.medical;
        let medical_quality =
            ((med.physiotherapy as f32 + med.sports_science as f32) / 40.0).clamp(0.0, 1.0);
        SquadStateProfile {
            depth,
            medical_quality,
        }
    }
}

/// Coach selection personality, derived from staff attributes + profile.
/// Used by the per-component scalers (rotation discipline, big-match
/// conservatism, …) so a methodical manager and a swashbuckler don't
/// pick the same XI off the same scoring base.
#[derive(Debug, Clone, Copy)]
pub struct CoachSelectionTendencies {
    pub rotation_discipline: f32,
    pub star_favoritism: f32,
    pub academy_trust: f32,
    pub tactical_flexibility: f32,
    pub big_match_conservatism: f32,
    pub medical_caution: f32,
    pub form_reactivity: f32,
    pub relationship_bias: f32,
}

/// What the manager is willing to spend on a first-team trial. The same
/// judgement informs the shortlist and the final assignment.
pub(crate) struct SeniorTrial {
    willingness: f32,
    board: BoardSelectionAdvice,
    receptiveness: f32,
    development: f32,
}

impl SeniorTrial {
    pub fn for_fixture(profile: &CoachProfile, ctx: &SelectionContext) -> Self {
        let trust = ctx.game_model.as_ref().map_or_else(
            || {
                CoachSelectionTendencies::from_profile(profile, ctx.philosophy.as_ref())
                    .academy_trust
            },
            |model| model.coach_tendencies.academy_trust,
        );
        let risk = 0.65 * profile.risk_tolerance + 0.35 * (1.0 - profile.conservatism);
        Self {
            willingness: trust * risk,
            board: ctx
                .game_model
                .as_ref()
                .map(|m| m.board_advice)
                .unwrap_or_default(),
            receptiveness: 0.30 * (1.0 - profile.stubbornness),
            development: ctx
                .philosophy
                .unwrap_or(ClubPhilosophy::Balanced)
                .development_lean(),
        }
    }

    pub fn priority(&self, player: &Player, team: &Team, date: NaiveDate) -> f32 {
        let form = DevelopmentFormEvidence::senior_trial(player, team.club_id, date);
        if form <= 0.0 {
            return 0.0;
        }
        // There is more to learn and more for other clubs to see before
        // a player establishes a senior record. Use only visible appearances.
        let seen = player.appearances_for_side(team.id, player.position(), date);
        let exposure = PlayerValueCalculator::football_leverage(seen as f32);
        let purpose = if player.is_on_the_market() {
            1.0
        } else {
            self.development
        };
        let benefit = 0.65 + exposure * (0.15 + 0.20 * purpose);
        let advice = if self
            .board
            .recommends(player.id, SeniorRole::developmental(player, date))
        {
            self.receptiveness
        } else {
            0.0
        };
        form * (self.willingness * (benefit + advice)).min(1.0)
    }
}

impl CoachSelectionTendencies {
    pub fn from_profile(profile: &CoachProfile, philosophy: Option<&ClubPhilosophy>) -> Self {
        let academy_trust = (profile.youth_preference * 0.6
            + profile.potential_accuracy * 0.4
            + match philosophy {
                Some(ClubPhilosophy::DevelopAndSell) => 0.3,
                Some(ClubPhilosophy::SignToCompete) => -0.2,
                _ => 0.0,
            })
        .clamp(0.0, 1.0);

        CoachSelectionTendencies {
            rotation_discipline: 1.0 - profile.rotation_tendency(),
            star_favoritism: (1.0 - profile.judging_accuracy * 0.6).clamp(0.0, 1.0),
            academy_trust,
            tactical_flexibility: (1.0 - profile.tactical_blindness * 0.7).clamp(0.0, 1.0),
            big_match_conservatism: profile.conservatism.clamp(0.0, 1.0),
            medical_caution: (profile.conservatism * 0.5 + (1.0 - profile.risk_tolerance) * 0.5)
                .clamp(0.0, 1.0),
            form_reactivity: profile.recency_bias.clamp(0.0, 1.0),
            relationship_bias: (profile.attitude_weight * 0.4 + profile.man_management * 0.6)
                .clamp(0.0, 1.0),
        }
    }

    pub fn neutral() -> Self {
        CoachSelectionTendencies {
            rotation_discipline: 0.5,
            star_favoritism: 0.5,
            academy_trust: 0.5,
            tactical_flexibility: 0.5,
            big_match_conservatism: 0.5,
            medical_caution: 0.5,
            form_reactivity: 0.5,
            relationship_bias: 0.5,
        }
    }
}

impl MatchSelectionGameModel {
    /// Build the game model from a selection context and the resolved squad.
    /// Falls back to neutral / open / home defaults wherever the context
    /// doesn't carry the richer signal yet — callers that want richer per-
    /// fixture data fill in the relevant block on the resulting model after
    /// construction.
    pub fn build(ctx: &SelectionContext, staff: &Staff, available_len: usize) -> Self {
        let profile = CoachProfile::from_staff(staff);
        MatchSelectionGameModel {
            match_type: MatchTypeClassifier::classify(ctx),
            tactical_objective: TacticalObjectiveResolver::resolve(ctx),
            opponent_profile: OpponentSelectionProfile::neutral(),
            environmental_profile: EnvironmentSelectionProfile::neutral_home(),
            squad_state: SquadStateProfile::from_signals(available_len, staff),
            board_advice: BoardSelectionAdvice::default(),
            coach_tendencies: CoachSelectionTendencies::from_profile(
                &profile,
                ctx.philosophy.as_ref(),
            ),
        }
    }

    /// Build the fixture-aware model for a real matchday: the opponent
    /// block reads the opposing roster and the environment carries the
    /// venue. [`MatchSelectionGameModel::build`] remains the neutral
    /// fallback for callers without a resolved opponent `Team`.
    pub fn build_for_fixture(
        ctx: &SelectionContext,
        own_team: &Team,
        opponent_team: &Team,
        is_home: bool,
        is_derby: bool,
    ) -> Self {
        let staff = own_team.staffs.head_coach();
        let available_len = own_team
            .players
            .players()
            .iter()
            .filter(|p| {
                PlayerAvailability::fit(p) && (ctx.is_friendly || !ctx.eligibility.suspended(p))
            })
            .count();

        let mut model = MatchSelectionGameModel::build(ctx, staff, available_len);
        if is_derby
            && matches!(
                model.match_type,
                MatchTypeSignal::LeagueRoutine | MatchTypeSignal::TitleRace
            )
        {
            // A derby overrides the routine league read; cup and
            // continental stage classifications keep priority — the
            // bracket position matters more for rotation than the
            // rivalry does.
            model.match_type = MatchTypeSignal::Derby;
        }
        model.opponent_profile = OpponentSelectionProfile::on(
            opponent_team,
            own_team.reputation.market_value_score(),
            ctx.date,
        );
        model.environmental_profile.is_home = is_home;
        model
    }

    /// True when the coach's mental category for this fixture is a
    /// derby. Single accessor so every strategy / context consumer
    /// reads the same signal.
    pub fn is_derby(&self) -> bool {
        self.match_type == MatchTypeSignal::Derby
    }
}

impl Default for MatchSelectionGameModel {
    fn default() -> Self {
        MatchSelectionGameModel {
            match_type: MatchTypeSignal::LeagueRoutine,
            tactical_objective: TacticalObjective::WinNowBalanced,
            opponent_profile: OpponentSelectionProfile::neutral(),
            environmental_profile: EnvironmentSelectionProfile::neutral_home(),
            squad_state: SquadStateProfile {
                depth: 0.5,
                medical_quality: 0.5,
            },
            board_advice: BoardSelectionAdvice::default(),
            coach_tendencies: CoachSelectionTendencies::neutral(),
        }
    }
}

/// Stateless namespace deriving the [`MatchTypeSignal`] from a
/// [`SelectionContext`]. Pure mapping, kept on its own type so tests can
/// drive the classification without building a full game model.
pub struct MatchTypeClassifier;

impl MatchTypeClassifier {
    pub fn classify(ctx: &SelectionContext) -> MatchTypeSignal {
        if ctx.is_friendly {
            return MatchTypeSignal::Friendly;
        }
        match ctx.competition {
            SelectionCompetition::ContinentalCup => {
                if ctx.match_importance >= 0.82 {
                    MatchTypeSignal::ContinentalKnockout
                } else {
                    MatchTypeSignal::ContinentalGroup
                }
            }
            SelectionCompetition::DomesticCup {
                round,
                total_rounds,
                ..
            } => {
                if total_rounds <= 1 || round >= total_rounds {
                    MatchTypeSignal::CupFinal
                } else if round + 1 == total_rounds || round + 2 == total_rounds {
                    MatchTypeSignal::CupKnockout
                } else {
                    MatchTypeSignal::CupEarlyRound
                }
            }
            SelectionCompetition::Friendly => MatchTypeSignal::Friendly,
            SelectionCompetition::League => {
                if ctx.match_importance >= 0.9 {
                    MatchTypeSignal::TitleRace
                } else {
                    MatchTypeSignal::LeagueRoutine
                }
            }
        }
    }
}

/// Stateless namespace deriving a default [`TacticalObjective`] from the
/// fixture context. The selection caller can override this on the
/// resulting `MatchSelectionGameModel` when richer signals (current
/// score in a two-legged tie, league standing, …) are available.
pub struct TacticalObjectiveResolver;

impl TacticalObjectiveResolver {
    pub fn resolve(ctx: &SelectionContext) -> TacticalObjective {
        if ctx.is_friendly {
            return TacticalObjective::DevelopmentFixture;
        }
        if let SelectionCompetition::DomesticCup {
            own_reputation,
            opponent_reputation,
            ..
        } = ctx.competition
        {
            let ratio = own_reputation.max(1) as f32 / opponent_reputation.max(1) as f32;
            return if ratio >= 1.4 {
                TacticalObjective::FavoriteHome
            } else if ratio <= 0.7 {
                TacticalObjective::UnderdogAway
            } else {
                TacticalObjective::WinNowBalanced
            };
        }
        if ctx.match_importance >= 0.75 {
            TacticalObjective::WinNowBalanced
        } else if ctx.match_importance <= 0.35 {
            TacticalObjective::DevelopmentFixture
        } else {
            TacticalObjective::WinNowBalanced
        }
    }
}

/// Per-player eligibility decision for a fixture. The selector reads this
/// before scoring — hard blocks drop the player from the available pool
/// entirely; a withheld player is named only when the side could not
/// otherwise field eleven; soft limits become a penalty term in the slot
/// score so a returning player can still be chosen in an emergency.
#[derive(Debug, Clone, Copy)]
pub enum EligibilityDecision {
    Eligible,
    SoftLimited {
        reason: EligibilityReason,
        penalty: f32,
    },
    Withheld {
        reason: EligibilityReason,
    },
    HardBlocked {
        reason: EligibilityReason,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EligibilityReason {
    Injured,
    SuspendedInCompetition,
    Unregistered,
    CupTied,
    LoanClause,
    LoanExpired,
    MoveAgreed,
    InternationalDuty,
    ReturningFromInjury,
    BelowPreferredCondition,
    ParentClubDiscouragement,
    YouthMinutesCap,
    DisciplinaryWarning,
    /// The club has put him with another of its sides for the day.
    WithAnotherSide,
}

/// Stateless evaluator producing an [`EligibilityDecision`] per player
/// from what the player himself answers about the fixture. Kept as a
/// struct namespace so tests can drive it without instantiating the full
/// selection pipeline.
pub struct EligibilityEvaluator;

impl EligibilityEvaluator {
    /// Sending a loanee to the reserves remains a club choice. An unavailable
    /// competition place, injury or suspension is outside his matchday chances.
    pub(crate) fn loan_opportunity(
        player: &Player,
        fixture: &FixtureEligibility,
        date: NaiveDate,
        friendly: bool,
    ) -> bool {
        matches!(
            Self::evaluate(player, fixture, date, friendly),
            EligibilityDecision::Eligible
                | EligibilityDecision::SoftLimited { .. }
                | EligibilityDecision::HardBlocked {
                    reason: EligibilityReason::WithAnotherSide
                }
        )
    }

    pub fn evaluate(
        player: &Player,
        fixture: &FixtureEligibility,
        date: NaiveDate,
        is_friendly: bool,
    ) -> EligibilityDecision {
        let blocked = |reason| EligibilityDecision::HardBlocked { reason };
        if player.player_attributes.is_injured {
            return blocked(EligibilityReason::Injured);
        }
        if player.statuses.is_on_international_duty() {
            return blocked(EligibilityReason::InternationalDuty);
        }
        if !is_friendly && fixture.suspended(player) {
            return blocked(EligibilityReason::SuspendedInCompetition);
        }
        if !is_friendly && !fixture.registered(player, date) {
            return blocked(EligibilityReason::Unregistered);
        }
        if fixture.club_id.is_some()
            && player
                .contract_loan
                .as_ref()
                .is_some_and(|loan| date > loan.expiration)
        {
            return blocked(EligibilityReason::LoanExpired);
        }
        if fixture
            .continental
            .as_ref()
            .is_none_or(|list| !list.waives_prior_appearance())
            && fixture.cup_slug.as_deref().is_some_and(|cup| {
                player.cup_tied_for(
                    cup,
                    fixture.cup_edition,
                    fixture.club_id,
                    &fixture.team_slug,
                    date,
                )
            })
        {
            return blocked(EligibilityReason::CupTied);
        }
        if fixture.family == CompetitionFamily::Domestic
            && fixture
                .opponent_club_id
                .is_some_and(|club| player.barred_against(club))
        {
            return blocked(EligibilityReason::LoanClause);
        }
        if fixture
            .named_earlier
            .as_ref()
            .is_some_and(|ids| ids.contains(&player.id))
            || fixture
                .assignment(player, date)
                .is_some_and(|side| side != fixture.team_id)
        {
            return blocked(EligibilityReason::WithAnotherSide);
        }
        if player.immediate_departure() {
            return EligibilityDecision::Withheld {
                reason: EligibilityReason::MoveAgreed,
            };
        }
        match Self::returning(player) {
            Some(penalty) => EligibilityDecision::SoftLimited {
                reason: EligibilityReason::ReturningFromInjury,
                penalty,
            },
            None => EligibilityDecision::Eligible,
        }
    }

    /// The caution a man coming back from injury carries into the score.
    /// A structured reintegration program halves it — the medical staff
    /// are managing his minutes deliberately.
    pub fn returning(player: &Player) -> Option<f32> {
        if !player.player_attributes.is_in_recovery() {
            return None;
        }
        let managed_return = player.individual_training.as_ref().is_some_and(|plan| {
            plan.focus_areas
                .iter()
                .any(|f| matches!(f, TrainingFocus::InjuryRecovery))
        });
        Some(if managed_return { 1.0 } else { 2.0 })
    }
}
