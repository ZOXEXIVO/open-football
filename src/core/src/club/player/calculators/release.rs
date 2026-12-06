use crate::club::staff::perception::AbilityEstimator;
use crate::club::team::squad::SquadAssetClass;
use crate::{ContractType, PathwayStage, Person, Player, PlayerSquadStatus, TeamType};
use chrono::NaiveDate;

/// Why a player's contract ended and they entered the free-agent pool.
///
/// Recorded at the moment a club-driven exit path clears the contract, so
/// the daily free-agent sweep can stamp a faithful transfer-history
/// reason instead of collapsing every cleared-contract exit into a single
/// generic "released by mutual agreement". `PlayerStatusType::Frt` stays
/// the lightweight status marker; this enum is the source of truth for the
/// *displayed* release reason. The sweep falls back to [`Self::ContractExpired`]
/// (no marker) or [`Self::MutualTermination`] (legacy `Frt` without an
/// explicit reason) when no reason was recorded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FreeAgentReleaseReason {
    /// Natural contract expiry — nobody tore anything up, the deal simply
    /// ran out. No exit path sets this explicitly; the sweep infers it
    /// from the absence of an early-release marker.
    ContractExpired,
    /// A negotiated, cheap mutual termination of a genuinely surplus
    /// senior — the head-coach squad-cleanup path. "Released by mutual
    /// agreement".
    MutualTermination,
    /// An automatic positional / oversize trim walked a true-surplus
    /// player for free (squad oversized, clearly below team level, cheap
    /// to settle). Distinct from a negotiated mutual termination.
    SurplusFreeRelease,
    /// Released after contract-renewal talks collapsed and no buyer
    /// emerged at an acceptable settlement.
    FailedRenewalRelease,
    /// A youth-academy player aged out of the pathway without earning a
    /// senior deal.
    AcademyAgedOut,
    /// An under-16 free transfer release (no professional terms offered).
    Under16Release,
}

impl FreeAgentReleaseReason {
    /// Translatable `dec_reason_*` i18n key for this exit. Every variant
    /// maps to an existing or newly-added key so the player page shows a
    /// specific narrative rather than one generic "mutual agreement" line.
    pub fn history_reason(self) -> &'static str {
        match self {
            FreeAgentReleaseReason::ContractExpired => "dec_reason_contract_expired",
            FreeAgentReleaseReason::MutualTermination => "dec_reason_released_free",
            FreeAgentReleaseReason::SurplusFreeRelease => "dec_reason_released_surplus",
            FreeAgentReleaseReason::FailedRenewalRelease => "dec_reason_released_failed_renewal",
            FreeAgentReleaseReason::AcademyAgedOut => "dec_reason_released_academy",
            FreeAgentReleaseReason::Under16Release => "dec_reason_under16_release",
        }
    }
}

/// Club-side inputs for the automatic-release gate. Callers assemble it
/// once per decision from whatever context they have: the unresolved-salary
/// fallback reads real league reputation through `LeagueProcessAccess`,
/// while the season-start surplus trim (club scope, no league lookup)
/// substitutes the main team's world reputation when pricing the player.
pub struct ReleaseEligibilityContext {
    pub date: NaiveDate,
    /// Assessed playing level of this player in the club’s records.
    pub observed_level: Option<u8>,
    /// Mean assessed playing level of the club’s main squad
    /// the player is measured against.
    pub squad_avg_ability: u8,
    /// The player's market value as the caller's pricing model sees it
    /// (`Player::value` with the caller's reputation inputs).
    pub market_value: f64,
    /// Total annual wages across all of the club's teams. Scales both the
    /// compensation tolerance and the "worth selling instead" threshold so
    /// big clubs don't tear up sellable assets and tiny clubs can still
    /// move on from players nobody would buy.
    pub annual_wage_bill: u32,
    /// Central squad-asset classification, supplied by the caller from
    /// [`crate::club::team::squad::SquadAssetProtection`]. Free transfer is
    /// the most conservative action a club can take, so only a genuinely
    /// surplus player may be auto-released; a key / first-team / recognised
    /// / merely-unevaluated player is kept or transfer-listed instead — even
    /// when his bare CA-vs-average maths looks releasable. This is what
    /// stops a `NotYetSet`, still-useful senior being walked for free.
    pub asset_class: SquadAssetClass,
    /// True while the club's season is too young for its team selections
    /// to say anything about who it wants — every player looks unused in
    /// August. Gates the ageing-unused-filler exception below so it can
    /// only fire once a readable sample exists. Callers pass
    /// [`crate::club::team::squad::SquadEvidenceContext::is_early_season`].
    pub early_season: bool,
    /// Which squad holds the player's registration. A `KeyPlayer` /
    /// `FirstTeamRegular` label blocks release outright — but that label
    /// only promises first-team football when the first team awarded it.
    /// B and Second sides mint their own labels for dressing-room life,
    /// and reading those as a first-team promise made every prime-age
    /// player parked in a B squad permanently un-releasable. Defaults to
    /// `Main` via [`Default`] so callers already scoped to the first team
    /// keep their existing reading.
    pub squad_tier: TeamType,
}

impl Default for ReleaseEligibilityContext {
    fn default() -> Self {
        ReleaseEligibilityContext {
            date: NaiveDate::default(),
            observed_level: None,
            squad_avg_ability: 0,
            market_value: 0.0,
            annual_wage_bill: 0,
            asset_class: SquadAssetClass::UnknownNeedsEvaluation,
            early_season: false,
            squad_tier: TeamType::Main,
        }
    }
}

/// Why an automatic mutual release was denied. Transfer-list-or-skip is
/// the caller's decision; the variant tells it (and the debug log) which
/// gate fired.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AutomaticReleaseBlock {
    /// Loanees belong to the parent club — recalled, never released here.
    OnLoan,
    /// Manager pinned the player into the match-day squad.
    ForceSelected,
    /// The club is still inside the evaluation window it committed to
    /// when it signed him — it does not get to tear up a deal it has
    /// only just made.
    ProtectedSigning,
    /// No contract to terminate — that player is on the plain-expiry path,
    /// which must keep recording `dec_reason_contract_expired`.
    NoContract,
    /// KeyPlayer / FirstTeamRegular: the squad plan says the club needs him.
    ProtectedRole,
    /// He is starting most of the matches he could. Whatever the plan calls
    /// him, a club does not tear up the deal of a man it still picks.
    StillPicked,
    /// The central squad-asset policy classifies him as something other
    /// than genuine surplus (core, first-team-useful, rotation depth, a
    /// development prospect, or simply not-yet-evaluated). Free transfer is
    /// off the table — keep or transfer-list instead.
    ProtectedAsset,
    /// Not clearly below team level — a competitive player is kept,
    /// listed, or sold; never torn up.
    NearTeamLevel,
    /// The market would pay real money — list him instead of walking him.
    ValuableAsset,
    /// Severance exceeds what the club tolerates for a roster-clearing
    /// mutual termination.
    ExpensiveTermination,
}

/// Central gate for every *club-driven* early release that ends in the
/// free-agent sweep stamping `dec_reason_released_free`. Upstream systems
/// (positional surplus trim, unresolved-salary fallback) must pass this
/// before clearing a contract and adding `Frt`; anything blocked goes to
/// the transfer list or stays put. Plain contract expiry never consults
/// this gate — an expired deal costs nothing and isn't a club decision.
pub struct AutomaticReleaseEligibility;

impl AutomaticReleaseEligibility {
    /// A player this far below the main-squad average has no squad role
    /// at this club.
    const QUALITY_GAP: i16 = 25;
    /// Veterans get a softer quality gate: old and clearly declining is
    /// enough, they're not assets to resell.
    const VETERAN_AGE: u8 = 35;
    const VETERAN_QUALITY_GAP: i16 = 15;
    /// Floor on both money gates so semi-pro clubs with near-zero wage
    /// bills can still complete a routine release.
    const TERMINATION_ALLOWANCE_FLOOR: u32 = 5_000;
    /// No club, however rich, auto-pays a seven-figure settlement just to
    /// clear a roster slot — that decision belongs to a sale or a human.
    const FULL_TIME_TERMINATION_CEILING: u32 = 1_000_000;
    const MARKET_VALUE_FLOOR: f64 = 100_000.0;
    /// Above this, the player is a sellable asset at any club size.
    const MARKET_VALUE_CEILING: f64 = 2_000_000.0;
    /// Age from which an unused squad player has stopped being an asset to
    /// protect and become a contract to settle. Below it the player still
    /// has a career ahead of him and belongs on the loan/sale pathways.
    const UNUSED_FILLER_AGE: u8 = 29;
    /// Official appearances at or below which a fit player, in a season
    /// that has produced a readable sample, is not being used at all.
    const UNUSED_APPEARANCE_BAR: u16 = 3;
    /// Days after joining within which the club's own since-join match
    /// counters are the authoritative read of a player's opportunity
    /// (see [`Player::playing_time_opportunity`]). Inside this window a
    /// zero appearance count is checked against them; outside it the
    /// counters go cold and the lifetime season totals are the honest
    /// measure again.
    const ARRIVAL_WINDOW_DAYS: i64 = 60;

    /// `None` means every hard gate passed and the caller may clear the
    /// contract + stamp `Frt`; `Some(block)` names the first gate that
    /// failed (checked cheapest-first).
    pub fn assess(
        player: &Player,
        ctx: &ReleaseEligibilityContext,
    ) -> Option<AutomaticReleaseBlock> {
        if player.is_on_loan() {
            return Some(AutomaticReleaseBlock::OnLoan);
        }
        if player.is_force_match_selection {
            return Some(AutomaticReleaseBlock::ForceSelected);
        }
        // A club honours the evaluation window it opened when it signed
        // him. Every other automatic disposal path checks this before it
        // acts (the season-start positional trim, the weekly rebalance,
        // the idle-days audit, the country listing sweep) — but a free
        // release is the one-way door of the set, so the invariant has to
        // hold *here*, centrally, rather than at each call site. Without
        // it the head-coach cleanup pass could walk a player the club had
        // bought days earlier.
        if player.signing_protection_active(ctx.date) {
            return Some(AutomaticReleaseBlock::ProtectedSigning);
        }
        if player.held_for_campaign(ctx.date) {
            return Some(AutomaticReleaseBlock::ProtectedRole);
        }
        let contract = match player.contract.as_ref() {
            Some(c) => c,
            None => return Some(AutomaticReleaseBlock::NoContract),
        };
        if matches!(
            contract
                .squad_status
                .as_first_team_designation(ctx.squad_tier),
            PlayerSquadStatus::KeyPlayer | PlayerSquadStatus::FirstTeamRegular
        ) {
            return Some(AutomaticReleaseBlock::ProtectedRole);
        }
        if player.is_picked(ctx.date) {
            return Some(AutomaticReleaseBlock::StillPicked);
        }

        // Central asset protection: anything the squad policy doesn't
        // classify as genuine surplus is too valuable to walk for free.
        // This catches the cases bare CA-vs-average maths misses — a
        // `NotYetSet` player whose role hasn't been assigned yet, a
        // recognised name whose ability has dipped, a useful rotation
        // option — and routes them to keep / transfer-list instead.
        //
        // A club that has put him on `MoveOn` has already said the
        // pathway ran out, which is the same statement the classifier
        // makes — and a returnee whose spell answered the question is
        // exactly the man the brief's last row releases.
        if ctx.asset_class.is_free_transfer_protected()
            && player.pathway_stage() != PathwayStage::MoveOn
            && !Self::unused_ageing_squad_filler(player, ctx)
        {
            return Some(AutomaticReleaseBlock::ProtectedAsset);
        }

        let Some(level) = ctx.observed_level.or_else(|| {
            AbilityEstimator::on(player, ctx.date)
                .for_shirt()
                .map(|r| r.level.round() as u8)
        }) else {
            return Some(AutomaticReleaseBlock::ProtectedAsset);
        };
        let ability = i16::from(level);
        let avg = ctx.squad_avg_ability as i16;
        let age = player.age(ctx.date);
        let clearly_below = ability <= avg - Self::QUALITY_GAP;
        let old_and_declining =
            age >= Self::VETERAN_AGE && ability <= avg - Self::VETERAN_QUALITY_GAP;
        if !clearly_below && !old_and_declining {
            return Some(AutomaticReleaseBlock::NearTeamLevel);
        }

        if ctx.market_value > Self::market_value_cap(ctx.annual_wage_bill) {
            return Some(AutomaticReleaseBlock::ValuableAsset);
        }

        let cost = contract.termination_cost(ctx.date);
        if cost > Self::termination_cost_cap(ctx.annual_wage_bill, &contract.contract_type) {
            return Some(AutomaticReleaseBlock::ExpensiveTermination);
        }

        None
    }

    /// Convenience wrapper: did every hard gate pass?
    pub fn can_auto_release_on_free(player: &Player, ctx: &ReleaseEligibilityContext) -> bool {
        Self::assess(player, ctx).is_none()
    }

    /// The one profile the blanket asset protection should not cover: an
    /// ageing squad player the coach has simply stopped picking.
    ///
    /// Reserving free release for genuine surplus is right, but "genuine
    /// surplus" was decided purely by the classifier, and `RotationUseful`
    /// / `UnknownNeedsEvaluation` are sticky classes a 30-year-old who
    /// never plays can sit in for the rest of his contract. Combined with
    /// the listing sweeps (which protect the same players) and the renewal
    /// gate (which keeps offering them new deals), that produced squad
    /// members no path could ever move on. Real clubs settle those
    /// contracts.
    ///
    /// Deliberately narrow — it only widens WHO is considered, never by
    /// how much: the numeric gates that follow (clearly below team level,
    /// not a valuable asset, affordable severance) all still have to pass,
    /// so a useful or sellable player is still never walked for free.
    fn unused_ageing_squad_filler(player: &Player, ctx: &ReleaseEligibilityContext) -> bool {
        // Never the classes that represent a future or a first-team role.
        if matches!(
            ctx.asset_class,
            SquadAssetClass::CorePlayer
                | SquadAssetClass::FirstTeamUseful
                | SquadAssetClass::ProspectDevelopment
        ) {
            return false;
        }
        if ctx.early_season {
            return false;
        }
        if player.age(ctx.date) < Self::UNUSED_FILLER_AGE {
            return false;
        }
        // Unavailable is not unwanted.
        if player.player_attributes.is_injured
            || player.player_attributes.is_banned
            || player.player_attributes.is_in_recovery()
        {
            return false;
        }
        // "Unused" has to mean the coach passed him over, not that he has
        // only just walked in. `player.statistics` is drained on every
        // transfer, so a signing from last week reads as zero appearances
        // exactly like a player frozen out since August. Inside the
        // arrival window the since-join counters are authoritative, so
        // ask them how many matches he could actually have featured in;
        // a settled player's read is unchanged.
        let opportunity = player.playing_time_opportunity(ctx.date);
        if opportunity.days_since_join <= Self::ARRIVAL_WINDOW_DAYS
            && opportunity.eligible_official_matches_since_join <= Self::UNUSED_APPEARANCE_BAR
        {
            return false;
        }
        let appearances = player.statistics.played
            + player.statistics.played_subs
            + player.cup_statistics.played
            + player.cup_statistics.played_subs;
        appearances <= Self::UNUSED_APPEARANCE_BAR
    }

    /// A player the market would pay half a month of the club's total
    /// wage bill for is worth listing, not walking. Floor keeps the gate
    /// meaningful at tiny clubs; ceiling keeps rich clubs from writing
    /// off genuinely sellable players.
    fn market_value_cap(annual_wage_bill: u32) -> f64 {
        (annual_wage_bill as f64 / 24.0).clamp(Self::MARKET_VALUE_FLOOR, Self::MARKET_VALUE_CEILING)
    }

    /// Severance tolerance by contract type. Zero-cost deals (Amateur /
    /// NonContract, and anything expired — `termination_cost` already
    /// returns 0 for those) always pass. Youth / PartTime tear-ups are
    /// tolerated up to half a month of the club's wage bill — the same
    /// comfort threshold the manager-talks mutual-termination path uses.
    /// FullTime deals get a 4× stricter cap plus an absolute ceiling: a
    /// professional contract with real money left on it is a negotiation,
    /// not an automatic write-off.
    fn termination_cost_cap(annual_wage_bill: u32, contract_type: &ContractType) -> u32 {
        match contract_type {
            ContractType::Amateur | ContractType::NonContract | ContractType::Loan => 0,
            ContractType::Youth | ContractType::PartTime => {
                (annual_wage_bill / 24).max(Self::TERMINATION_ALLOWANCE_FLOOR)
            }
            ContractType::FullTime => (annual_wage_bill / 96).clamp(
                Self::TERMINATION_ALLOWANCE_FLOOR,
                Self::FULL_TIME_TERMINATION_CEILING,
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::PlayerFieldPositionGroup;
    use crate::club::board::mandate::{MandateAuthor, MandatePurpose, SigningMandate};
    use crate::club::player::model::builder::PlayerBuilder;
    use crate::club::player::statistics::TestDisplay;
    use crate::shared::fullname::FullName;
    use crate::{
        PersonAttributes, PlayerAttributes, PlayerClubContract, PlayerPlan, PlayerPosition,
        PlayerPositionType, PlayerPositions, PlayerSkills,
    };
    use chrono::{Datelike, Duration, NaiveDate};

    /// Fixtures for the eligibility gates. All scenarios share one squad
    /// context: avg ability 100 and a 1.2M annual wage bill, which puts
    /// the FullTime termination cap at 12.5K, the Youth/PartTime cap at
    /// 50K, and the market-value cap at the 100K floor.
    struct Fixture;

    impl Fixture {
        fn date() -> NaiveDate {
            NaiveDate::from_ymd_opt(2026, 6, 12).unwrap()
        }

        fn ctx(market_value: f64) -> ReleaseEligibilityContext {
            // Default to TrueSurplus so these gate-level tests exercise the
            // downstream quality / value / severance gates on a genuinely
            // releasable fringe player. The asset-protection block is
            // covered by its own test below.
            Self::ctx_with_class(market_value, SquadAssetClass::TrueSurplus)
        }

        fn ctx_with_class(
            market_value: f64,
            asset_class: SquadAssetClass,
        ) -> ReleaseEligibilityContext {
            ReleaseEligibilityContext {
                date: Self::date(),
                observed_level: None,
                squad_avg_ability: 100,
                market_value,
                annual_wage_bill: 1_200_000,
                asset_class,
                // Existing fixtures predate the ageing-unused exception;
                // an unreadable sample keeps them on the original gate.
                early_season: true,
                squad_tier: TeamType::Main,
            }
        }

        fn contract(
            salary: u32,
            contract_type: ContractType,
            months_remaining: u32,
        ) -> PlayerClubContract {
            let expiration = Self::date() + Duration::days(months_remaining as i64 * 30);
            let mut c = PlayerClubContract::new(salary, expiration);
            c.contract_type = contract_type;
            c.squad_status = PlayerSquadStatus::MainBackupPlayer;
            c
        }

        fn player(ability: u8, age: u8, contract: Option<PlayerClubContract>) -> Player {
            let birth_year = Self::date().year() - age as i32;
            let attrs = PlayerAttributes {
                current_ability: ability,
                potential_ability: ability,
                ..Default::default()
            };
            let mut player = PlayerBuilder::new()
                .id(1)
                .full_name(FullName::new("Test".to_string(), "Player".to_string()))
                .birth_date(NaiveDate::from_ymd_opt(birth_year, 1, 1).unwrap())
                .country_id(1)
                .attributes(PersonAttributes::default())
                .skills(PlayerSkills::default())
                .positions(PlayerPositions {
                    positions: vec![PlayerPosition {
                        position: PlayerPositionType::MidfielderCenter,
                        level: 20,
                    }],
                })
                .player_attributes(attrs)
                .contract(contract)
                .build()
                .unwrap();
            TestDisplay::at_level(&mut player, Self::date(), ability);
            player
        }
    }

    #[test]
    fn cheap_fringe_player_is_eligible() {
        // CA 60 vs avg 100, low salary, 3 months left → severance ~1.9K.
        let player = Fixture::player(
            60,
            28,
            Some(Fixture::contract(15_000, ContractType::FullTime, 3)),
        );
        assert_eq!(
            AutomaticReleaseEligibility::assess(&player, &Fixture::ctx(20_000.0)),
            None
        );
        assert!(AutomaticReleaseEligibility::can_auto_release_on_free(
            &player,
            &Fixture::ctx(20_000.0)
        ));
    }

    #[test]
    fn old_declining_veteran_passes_softer_quality_gate() {
        // CA 85 vs avg 100 is only -15 — not enough for a 28-year-old,
        // enough for a 36-year-old.
        let young = Fixture::player(
            85,
            28,
            Some(Fixture::contract(15_000, ContractType::FullTime, 3)),
        );
        assert_eq!(
            AutomaticReleaseEligibility::assess(&young, &Fixture::ctx(20_000.0)),
            Some(AutomaticReleaseBlock::NearTeamLevel)
        );
        let veteran = Fixture::player(
            85,
            36,
            Some(Fixture::contract(15_000, ContractType::FullTime, 3)),
        );
        assert_eq!(
            AutomaticReleaseEligibility::assess(&veteran, &Fixture::ctx(20_000.0)),
            None
        );
    }

    #[test]
    fn loaned_player_is_blocked() {
        let mut player = Fixture::player(
            60,
            28,
            Some(Fixture::contract(15_000, ContractType::FullTime, 3)),
        );
        let mut loan = PlayerClubContract::new(15_000, Fixture::date());
        loan.loan_from_club_id = Some(999);
        player.contract_loan = Some(loan);
        assert_eq!(
            AutomaticReleaseEligibility::assess(&player, &Fixture::ctx(20_000.0)),
            Some(AutomaticReleaseBlock::OnLoan)
        );
    }

    #[test]
    fn force_selected_player_is_blocked() {
        let mut player = Fixture::player(
            60,
            28,
            Some(Fixture::contract(15_000, ContractType::FullTime, 3)),
        );
        player.is_force_match_selection = true;
        assert_eq!(
            AutomaticReleaseEligibility::assess(&player, &Fixture::ctx(20_000.0)),
            Some(AutomaticReleaseBlock::ForceSelected)
        );
    }

    #[test]
    fn contractless_player_is_blocked() {
        // No contract → plain-expiry path, never an automatic mutual release.
        let player = Fixture::player(60, 28, None);
        assert_eq!(
            AutomaticReleaseEligibility::assess(&player, &Fixture::ctx(20_000.0)),
            Some(AutomaticReleaseBlock::NoContract)
        );
    }

    #[test]
    fn non_surplus_asset_class_blocks_free_release() {
        // A cheap, clearly-below-average fringe player would pass every
        // numeric gate — but if the central squad policy classifies him as
        // anything other than genuine surplus (here: a still-unevaluated
        // `NotYetSet` senior), free transfer is off the table. This is the
        // Zobnin guard at the gate level.
        let player = Fixture::player(
            60,
            28,
            Some(Fixture::contract(15_000, ContractType::FullTime, 3)),
        );
        let ctx = Fixture::ctx_with_class(20_000.0, SquadAssetClass::UnknownNeedsEvaluation);
        assert_eq!(
            AutomaticReleaseEligibility::assess(&player, &ctx),
            Some(AutomaticReleaseBlock::ProtectedAsset)
        );
        // The very same player, classified as genuine surplus, is releasable.
        assert_eq!(
            AutomaticReleaseEligibility::assess(&player, &Fixture::ctx(20_000.0)),
            None
        );
    }

    #[test]
    fn ageing_unused_filler_escapes_the_asset_protection_block() {
        // 30 years old, cheap, clearly below team level, and — once the
        // season has produced a readable sample — never picked. The blanket
        // asset-protection block used to hold him forever in the sticky
        // `RotationUseful` / `UnknownNeedsEvaluation` classes while the
        // listing sweeps protected him and the renewal gate kept offering
        // him new deals. He is now releasable, but only on the evidence:
        // the same player in an early season is still blocked.
        let player = Fixture::player(
            60,
            30,
            Some(Fixture::contract(15_000, ContractType::FullTime, 3)),
        );

        let early = Fixture::ctx_with_class(20_000.0, SquadAssetClass::RotationUseful);
        assert_eq!(
            AutomaticReleaseEligibility::assess(&player, &early),
            Some(AutomaticReleaseBlock::ProtectedAsset),
            "an unreadable sample must not free anyone"
        );

        let mut readable = Fixture::ctx_with_class(20_000.0, SquadAssetClass::RotationUseful);
        readable.early_season = false;
        assert_eq!(
            AutomaticReleaseEligibility::assess(&player, &readable),
            None
        );

        // Too young for the exception — he still has a career to pursue on
        // the loan / sale pathways.
        let young = Fixture::player(
            60,
            26,
            Some(Fixture::contract(15_000, ContractType::FullTime, 3)),
        );
        assert_eq!(
            AutomaticReleaseEligibility::assess(&young, &readable),
            Some(AutomaticReleaseBlock::ProtectedAsset)
        );

        // A first-team-useful player is never touched by it, at any age.
        let mut useful = Fixture::ctx_with_class(20_000.0, SquadAssetClass::FirstTeamUseful);
        useful.early_season = false;
        assert_eq!(
            AutomaticReleaseEligibility::assess(&player, &useful),
            Some(AutomaticReleaseBlock::ProtectedAsset)
        );
    }

    /// The buy-then-walk case: a club that has just signed a player does
    /// not get to tear the deal up because his brand-new appearance
    /// counter reads zero. Every other automatic disposal path checks the
    /// signing plan before acting; the free-release gate is the one-way
    /// door, so it has to check it centrally.
    #[test]
    fn a_signing_inside_his_evaluation_window_is_never_walked_for_free() {
        let mut player = Fixture::player(
            60,
            36,
            Some(Fixture::contract(15_000, ContractType::FullTime, 3)),
        );
        // Bought six days ago for a small fee — an "experienced signing"
        // plan: 10 games or six months before the club may judge him.
        let signed = Fixture::date() - Duration::days(6);
        player.plan = Some(PlayerPlan::from_mandate(
            SigningMandate::new(
                MandatePurpose::Cover,
                PlayerFieldPositionGroup::Midfielder,
                36,
                signed,
                MandateAuthor::Manager,
            )
            .with_money(120_000.0, 0.0),
            signed,
        ));

        let mut ctx = Fixture::ctx(20_000.0);
        ctx.early_season = false;
        assert_eq!(
            AutomaticReleaseEligibility::assess(&player, &ctx),
            Some(AutomaticReleaseBlock::ProtectedSigning),
            "a club must honour the window it opened when it signed him"
        );

        // Once that window has run its course the ordinary gates decide
        // again — the protection is a commitment, not an amnesty.
        let long_ago = Fixture::date() - Duration::days(400);
        player.plan = Some(PlayerPlan::from_mandate(
            SigningMandate::new(
                MandatePurpose::Cover,
                PlayerFieldPositionGroup::Midfielder,
                36,
                long_ago,
                MandateAuthor::Manager,
            )
            .with_money(120_000.0, 0.0),
            long_ago,
        ));
        assert_eq!(AutomaticReleaseEligibility::assess(&player, &ctx), None);
    }

    /// "Unused" has to mean the coach passed him over. A transfer drains
    /// `player.statistics`, so a new arrival reads zero appearances
    /// exactly like a player frozen out all season — the exception must
    /// tell those two apart on the club's own match count.
    #[test]
    fn a_fresh_arrival_is_not_an_unused_ageing_filler() {
        let mut player = Fixture::player(
            60,
            30,
            Some(Fixture::contract(15_000, ContractType::FullTime, 3)),
        );
        player.last_transfer_date = Some(Fixture::date() - Duration::days(6));

        let mut ctx = Fixture::ctx_with_class(20_000.0, SquadAssetClass::RotationUseful);
        ctx.early_season = false;
        assert_eq!(
            AutomaticReleaseEligibility::assess(&player, &ctx),
            Some(AutomaticReleaseBlock::ProtectedAsset),
            "zero appearances after six days is not evidence of anything"
        );

        // The club has since played matches he could have featured in and
        // still hasn't picked him — now the zero means something.
        player.happiness.eligible_official_matches_since_join = 12;
        assert_eq!(AutomaticReleaseEligibility::assess(&player, &ctx), None);
    }

    #[test]
    fn protected_squad_role_is_blocked() {
        let mut contract = Fixture::contract(15_000, ContractType::FullTime, 3);
        contract.squad_status = PlayerSquadStatus::KeyPlayer;
        let player = Fixture::player(60, 28, Some(contract));
        assert_eq!(
            AutomaticReleaseEligibility::assess(&player, &Fixture::ctx(20_000.0)),
            Some(AutomaticReleaseBlock::ProtectedRole)
        );
    }

    #[test]
    fn valuable_player_is_blocked() {
        // Quality gates pass but the market would pay above the cap
        // (1.2M bill → 100K floor cap).
        let player = Fixture::player(
            60,
            28,
            Some(Fixture::contract(15_000, ContractType::FullTime, 3)),
        );
        assert_eq!(
            AutomaticReleaseEligibility::assess(&player, &Fixture::ctx(400_000.0)),
            Some(AutomaticReleaseBlock::ValuableAsset)
        );
    }

    #[test]
    fn expensive_full_time_termination_is_blocked() {
        // 600K salary, 18 months left → severance 18 × 50K × 0.5 = 450K,
        // far above the 12.5K FullTime cap at a 1.2M wage bill.
        let player = Fixture::player(
            60,
            28,
            Some(Fixture::contract(600_000, ContractType::FullTime, 18)),
        );
        assert_eq!(
            AutomaticReleaseEligibility::assess(&player, &Fixture::ctx(20_000.0)),
            Some(AutomaticReleaseBlock::ExpensiveTermination)
        );
    }

    #[test]
    fn zero_cost_contract_types_pass_the_cost_gate() {
        // Same salary/length that blocks a FullTime deal sails through on
        // Amateur / NonContract terms — termination_cost is 0 there.
        for contract_type in [ContractType::Amateur, ContractType::NonContract] {
            let player =
                Fixture::player(60, 28, Some(Fixture::contract(600_000, contract_type, 18)));
            assert_eq!(
                AutomaticReleaseEligibility::assess(&player, &Fixture::ctx(20_000.0)),
                None
            );
        }
    }

    #[test]
    fn youth_contract_tolerates_small_settlement_only() {
        // Youth settlement factor is 0.25: 60K salary, 12 months left →
        // 12 × 5K × 0.25 = 15K, under the 50K Youth cap (1.2M / 24).
        let cheap = Fixture::player(
            60,
            17,
            Some(Fixture::contract(60_000, ContractType::Youth, 12)),
        );
        assert_eq!(
            AutomaticReleaseEligibility::assess(&cheap, &Fixture::ctx(20_000.0)),
            None
        );
        // 600K salary youth deal → 150K settlement → blocked.
        let pricey = Fixture::player(
            60,
            17,
            Some(Fixture::contract(600_000, ContractType::Youth, 12)),
        );
        assert_eq!(
            AutomaticReleaseEligibility::assess(&pricey, &Fixture::ctx(20_000.0)),
            Some(AutomaticReleaseBlock::ExpensiveTermination)
        );
    }

    /// The free-agent release-reason model is the source of truth for the
    /// *displayed* exit narrative: every variant must map to a distinct,
    /// existing `dec_reason_*` i18n key so the transfers page no longer
    /// collapses every cleared-contract exit into "mutual agreement".
    #[test]
    fn free_agent_release_reason_maps_to_history_keys() {
        assert_eq!(
            FreeAgentReleaseReason::ContractExpired.history_reason(),
            "dec_reason_contract_expired"
        );
        assert_eq!(
            FreeAgentReleaseReason::MutualTermination.history_reason(),
            "dec_reason_released_free"
        );
        assert_eq!(
            FreeAgentReleaseReason::SurplusFreeRelease.history_reason(),
            "dec_reason_released_surplus"
        );
        assert_eq!(
            FreeAgentReleaseReason::FailedRenewalRelease.history_reason(),
            "dec_reason_released_failed_renewal"
        );
        assert_eq!(
            FreeAgentReleaseReason::AcademyAgedOut.history_reason(),
            "dec_reason_released_academy"
        );
        assert_eq!(
            FreeAgentReleaseReason::Under16Release.history_reason(),
            "dec_reason_under16_release"
        );

        // Every variant must yield a distinct key — no two exits share a
        // narrative, which is the whole point of the model.
        let keys = [
            FreeAgentReleaseReason::ContractExpired.history_reason(),
            FreeAgentReleaseReason::MutualTermination.history_reason(),
            FreeAgentReleaseReason::SurplusFreeRelease.history_reason(),
            FreeAgentReleaseReason::FailedRenewalRelease.history_reason(),
            FreeAgentReleaseReason::AcademyAgedOut.history_reason(),
            FreeAgentReleaseReason::Under16Release.history_reason(),
        ];
        let mut unique = keys.to_vec();
        unique.sort_unstable();
        unique.dedup();
        assert_eq!(unique.len(), keys.len(), "release reasons must be distinct");
    }
}
