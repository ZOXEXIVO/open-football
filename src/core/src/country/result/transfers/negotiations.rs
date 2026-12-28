use super::free::GlobalFreeAgentSummary;
use super::free::competition::FreeAgentQuote;
use super::free::pricing::BuyerRoleFit;
use super::free::{EmergencySignedTerms, GlobalFreeAgentSigning};
use super::types::{
    CountryRoster, DeferredTransfer, NegotiationData, PendingPlayerSignal, TransferActivitySummary,
};
use crate::club::WageReliefSale;
use crate::club::board::ownership::ClubBenefactor;
use crate::club::news::affairs::ClubAffair;
use crate::club::player::events::transfer_social::{
    TransferContinentalPath, TransferInterestSignal,
};
use crate::club::player::statistics::RecruitmentExperience;
use crate::club::staff::perception::AbilityEstimator;
use crate::club::team::squad::{SquadAssetClass, SquadAssetProtection, SquadEvidenceContext};
use crate::transfers::Appraisal;
use crate::transfers::MarketMap;
use crate::transfers::NegotiationStatus;
use crate::transfers::TransferListingType;
use crate::transfers::TransferRoutePolicy;
use crate::transfers::TransferWindowManager;
use crate::transfers::deal::auction::{AuctionState, DeadlineWindow};
use crate::transfers::deal::future::PurchaseState;
use crate::transfers::deal::negotiation::{
    NegotiationPhase, NegotiationRejectionReason, TransferNegotiation,
};
use crate::transfers::deal::offer::{
    ArrivalTerm, PersonalTermsOffer, PromisedSquadStatus, TransferClause,
};
use crate::transfers::deal::pitch::{PitchResponse, RecruitmentPitch};
#[cfg(feature = "career-census")]
use crate::transfers::gate::Decision;
use crate::transfers::gate::appraisal::{
    AppraisalConfig, OfferKind, OfferView, PlayerDisposition, PlayerOfferAppraisal, PlayerStance,
    TermsRefusalCause,
};
use crate::transfers::gate::build::Suitor;
use crate::transfers::gate::fit::{SquadFitSnapshot, SquadRegistrationLimits};
use crate::transfers::gate::options::LoanProspect;
use crate::transfers::gate::stance::{
    AvailabilityView, OfferViewBuilder, PlayerStanceBuilder, StanceInputs,
};
use crate::transfers::gate::{
    MoveTerms, PursuitAction, TransferMoveAssessment, TransferMovePlausibility,
    TransferPlausibilityInputs,
};
use crate::transfers::loan::agreement::LoanTerms;
use crate::transfers::loan::guard::{LoanAssetGuard, LoanBorrowerProfile, LoanGuardVerdict};
use crate::transfers::loan::observation::{LoanCheck, LoanLook, LoanPhase, LoanReview};
use crate::transfers::loan::{LoanPipeline, LoanRefusal, LoanTerm};
use crate::transfers::pipeline::InterestStage;
#[cfg(test)]
use crate::transfers::pipeline::LoanOutReason;
use crate::transfers::pipeline::advice::report::AdviceReport;
use crate::transfers::pipeline::approach::ApproachPass;
use crate::transfers::pipeline::trace::TransferTrace;
#[cfg(feature = "career-census")]
use crate::transfers::pool::PoolEvent;
use crate::transfers::squad::arrival::ArrivalProjection;
use crate::transfers::squad::ledger::{FreshIncome, ReplacementScarcity};
use crate::transfers::squad::ledger::{LedgerContext, LedgerPressure};
use crate::transfers::squad::plan::{BriefTier, PlanningCadence};
use crate::transfers::value::PlayerValuationCalculator;
use crate::transfers::value::wage::{BuyerLevelWage, OwnerEnvelopeReservations, WagePower};
use crate::transfers::view::club::ClubView;
use crate::transfers::view::player::{PlayerSummaryBuilder, PlayerView};
use crate::utils::{FloatUtils, FormattingUtils};
use crate::{
    Club, Country, Player, PlayerSquadStatus, PlayerStatusType, PlayerValueCalculator,
    TransferInterestSource, TransferInterestStage,
};
use chrono::NaiveDate;

/// What a fee is worth to the club being asked to sell it, measured
/// against the one number that decides these deals in real life: the
/// seller's own annual income.
///
/// The asking price is the right yardstick between peers — a Serie A club
/// selling to another Serie A club is haggling over a valuation — and the
/// wrong one when a giant calls a mid-table club abroad. Read against
/// asking alone, a key man engages at 26% per approach and then goes on a
/// rejection cooldown however many times the seller's yearly revenue the
/// offer is worth. Real clubs at that level do not turn that down: the
/// decision leaves the coach's hands and becomes the chairman's.
///
/// So: a second axis. `windfall` is 0 for an ordinary fee and 1 for one
/// that changes the club's year, and it does exactly two things —
/// it forgives the *importance* damper on engagement, and it shaves the
/// premium the seller holds out for. It never touches the absolute
/// [`SellerFeeFloor`], the insult guard, or the rival penalty.
pub(crate) struct SellerWindfall {
    /// 0..1 — how transformative this fee is for the selling club.
    pub(crate) ratio: f32,
    /// 0..1 — how close the club is to its wage ceiling. A solvent club
    /// pressed against its wage budget has a reason of its own to bank a
    /// fee and free the shirt.
    pub(crate) wage_pressure: f32,
}

impl SellerWindfall {
    /// Fee ÷ annual income below which a bid is just money. Fifteen per
    /// cent of a year's revenue is a normal transfer for a selling club and
    /// changes nothing about how it behaves.
    const W0: f32 = 0.15;
    /// Span above `W0` over which the windfall saturates. At 60% of a
    /// year's income the sale is the club's whole financial story for the
    /// season.
    const W1: f32 = 0.45;
    /// Wage-bill-to-budget ratio at which a club is at its ceiling.
    const WAGE_CEILING: f32 = 0.95;
    /// Most the reservation premium eases on a full windfall.
    const RESERVATION_EASE: f64 = 0.25;
    /// Most it eases on wage-cap pressure alone.
    const WAGE_PRESSURE_EASE: f64 = 0.10;

    /// Score a fee against a seller's finances. `annual_income` is the
    /// annualised trailing figure (memory `club_finance_fm_rebuild` — never
    /// the raw trailing sum, which understates a young world by 12/N).
    pub(crate) fn of(fee: f64, annual_income: i64, wage_bill: i64, wage_budget: i64) -> Self {
        let ratio = if annual_income <= 0 {
            0.0
        } else {
            (((fee / annual_income as f64) as f32 - SellerWindfall::W0) / SellerWindfall::W1)
                .clamp(0.0, 1.0)
        };
        // How far past the wage ceiling the club is running, saturating at
        // 10% over. Below the ceiling this is zero: a club with room has no
        // wage reason to sell anybody.
        let wage_pressure = if wage_budget <= 0 {
            0.0
        } else {
            let load = wage_bill as f32 / wage_budget as f32;
            ((load - SellerWindfall::WAGE_CEILING) / 0.10).clamp(0.0, 1.0)
        };
        SellerWindfall {
            ratio,
            wage_pressure,
        }
    }

    /// Neutral windfall — used where the seller's finances are genuinely
    /// unavailable, so the model behaves exactly as it did before.
    pub(crate) fn none() -> Self {
        SellerWindfall {
            ratio: 0.0,
            wage_pressure: 0.0,
        }
    }

    /// How far the seller's reservation premium eases. Never lowers the
    /// absolute [`SellerFeeFloor`] — the floor guards the outcome, this
    /// only moves the premium the seller holds out for above asking.
    pub(crate) fn reservation_ease(&self) -> f64 {
        self.ratio as f64 * SellerWindfall::RESERVATION_EASE
            + self.wage_pressure as f64 * SellerWindfall::WAGE_PRESSURE_EASE
    }
}

/// Everything one resolution tick produced beyond in-place market
/// mutations. `deferred` is the classic club-to-club execution queue;
/// the free-agent fields exist because pool players live in
/// `SimulatorData.free_agents` and their negotiations can't complete
/// (or update market state) inside the country borrow.
pub(crate) struct NegotiationOutcomes {
    pub(crate) deferred: Vec<DeferredTransfer>,
    /// Pool free agents whose negotiation cleared medical today —
    /// executed in Phase C via `execute_global_free_agent_signing`,
    /// which also writes the "Free Agent" history row (only when the
    /// player is still unclaimed, so no phantom entries).
    pub(crate) free_agent_signings: Vec<GlobalFreeAgentSigning>,
    /// Pool free agents who turned down personal terms today — bumps
    /// their `FreeAgentMarketState` rejected counter in Phase C.
    pub(crate) free_agent_rejected_ids: Vec<u32>,
    /// Saga beats for players who live in ANOTHER country — this pass
    /// runs inside the buying country's borrow, so the event is carried
    /// up and delivered in the serial Phase-C drain. Without it a
    /// cross-border move is silent to the player at every stage.
    pub(crate) player_signals: Vec<PendingPlayerSignal>,
}

/// Maps the negotiated `PersonalTermsOffer` back into the
/// `EmergencySignedTerms` shape `execute_global_free_agent_signing`
/// installs. Round-trips cleanly with
/// `EmergencySignedTerms::to_personal_terms`: the role only feeds the
/// squad-status promise, so a missing promise maps to `Backup` and
/// regenerates the same (absent) promise on install.
pub(super) struct PoolSigningTerms;

impl PoolSigningTerms {
    pub(super) fn from_personal(
        personal_terms: Option<&PersonalTermsOffer>,
        offered_annual_wage: Option<u32>,
    ) -> Option<EmergencySignedTerms> {
        let terms = personal_terms?;
        let annual_wage = terms.annual_wage.or(offered_annual_wage)?;
        let role = match terms.squad_status_promise {
            Some(PromisedSquadStatus::KeyPlayer) => BuyerRoleFit::KeyPlayer,
            Some(PromisedSquadStatus::FirstTeamRegular) => BuyerRoleFit::Starter,
            Some(PromisedSquadStatus::FirstTeamSquadRotation) => BuyerRoleFit::Rotation,
            Some(PromisedSquadStatus::HotProspectForTheFuture)
                if terms.agreed_youth_team().is_some() =>
            {
                BuyerRoleFit::YouthProspect
            }
            _ => BuyerRoleFit::Backup,
        };
        Some(EmergencySignedTerms {
            pitch: terms.pitch,
            pitch_eligible: terms.pitch_eligible,
            annual_wage,
            contract_years: terms.contract_years.unwrap_or(1),
            role,
        })
    }
}

/// What the selling club will take, and how the fee on the table compares.
/// Read once so the acceptance roll and the counter-offer below it agree.
struct SellerPosition {
    /// Fee ÷ asking price.
    ratio: f64,
    /// The multiple of asking he would actually sign at.
    reservation: f64,
    /// He never ACCEPTS below this, whatever the roll says.
    below_floor: bool,
    importance: f32,
    /// What the fee does to the seller's year — the windfall model's read.
    windfall: SellerWindfall,
    /// The absolute floor itself, for the counter-offer.
    floor: Option<SellerFloorVerdict>,
    /// Deadline pressure on the seller, 0..1.
    urgency: f64,
    /// Peeked, not reserved — the counter-offer reads it.
    buyer_transfer_budget: Option<f64>,
}

/// A negotiation from the first approach to the medical.
pub struct NegotiationPass;

mod seller;

impl NegotiationPass {
    pub(crate) fn resolve_pending_negotiations(
        country: &mut Country,
        date: NaiveDate,
        market_map: &MarketMap,
        global_pool: &[GlobalFreeAgentSummary],
        summary: &mut TransferActivitySummary,
    ) -> NegotiationOutcomes {
        let mut outcomes = NegotiationOutcomes {
            deferred: Vec::new(),
            free_agent_signings: Vec::new(),
            free_agent_rejected_ids: Vec::new(),
            player_signals: Vec::new(),
        };
        let country_id = country.id;
        let ready_to_resolve: Vec<u32> = SellerBidOrdering::order(country, date);

        for neg_id in ready_to_resolve {
            if country.transfer_market.negotiations[&neg_id].seller_decided_on == Some(date) {
                continue;
            }
            if RecruitmentPitch::reopen_after_manager_change(country, neg_id, date) {
                continue;
            }
            FreeAgentQuote::consider_domestic(country, neg_id, date, market_map);
            if !FreeAgentQuote::consider_rival(country, neg_id, global_pool, date) {
                if let Some(neg_data) = Self::negotiation_data(country, neg_id) {
                    Self::reject_personal_terms(
                        country,
                        neg_id,
                        &neg_data,
                        &mut outcomes,
                        None,
                        None,
                    );
                }
                continue;
            }
            RecruitmentPitch::before_personal_terms(country, neg_id, date);
            TransferNegotiation::revisit_loan(country, neg_id, date);
            let version = country.transfer_market.negotiations[&neg_id]
                .counter_offers
                .len();
            let Some(neg_data) = Self::negotiation_data(country, neg_id) else {
                continue;
            };
            match neg_data.phase {
                NegotiationPhase::InitialApproach { .. } => {
                    Self::resolve_initial_approach(country, neg_id, &neg_data, date, &mut outcomes);
                }
                NegotiationPhase::ClubNegotiation { round, .. } => {
                    Self::resolve_club_negotiation(
                        country,
                        neg_id,
                        &neg_data,
                        round,
                        date,
                        &mut outcomes,
                    );
                }
                NegotiationPhase::PersonalTerms { round, .. } => {
                    if Self::halt_loan_round(
                        country,
                        &neg_data,
                        neg_id,
                        date,
                        date,
                        LoanPhase::Personal,
                    ) {
                        Self::close_loan_round(country, neg_id, date, version);
                        continue;
                    }
                    Self::resolve_personal_terms(
                        country,
                        neg_id,
                        &neg_data,
                        round,
                        date,
                        market_map,
                        &mut outcomes,
                    );
                    #[cfg(feature = "career-census")]
                    Decision::resolved(
                        country,
                        neg_id,
                        date,
                        Some(round),
                        neg_data.offered_annual_wage,
                    );
                }
                NegotiationPhase::MedicalAndFinalization { .. } => {
                    Self::resolve_medical(
                        country,
                        country_id,
                        neg_id,
                        &neg_data,
                        date,
                        summary,
                        &mut outcomes,
                    );
                }
            }
            if neg_data.is_loan {
                Self::close_loan_round(country, neg_id, date, version);
            }
        }

        outcomes
    }

    fn close_loan_round(country: &mut Country, id: u32, day: NaiveDate, version: usize) {
        if country
            .transfer_market
            .negotiations
            .get(&id)
            .is_some_and(|n| n.counter_offers.len() != version)
        {
            LoanReview::offer(country, id, day);
        }
        LoanRefusal::remember(country, id, day);
    }

    fn negotiation_data(country: &Country, neg_id: u32) -> Option<NegotiationData> {
        let mut deal = Self::negotiation_terms(country, neg_id)?;
        deal.player_is_available = CountryRoster::find(country, deal.player_id).is_some_and(|p| {
            AvailabilityView::read(p, deal.is_loan, deal.listing_origin).available_soft
        });
        Some(deal)
    }

    // The global fee pass reads availability at the seller, including loans
    // registered abroad. It has no need to search the buyer's squads first.
    fn negotiation_terms(country: &Country, neg_id: u32) -> Option<NegotiationData> {
        let negotiation = country.transfer_market.negotiations.get(&neg_id)?;
        // Another medical in this pass may already have closed a rival's bid.
        if !negotiation.status.is_active() {
            return None;
        }
        let listing_ref = country
            .transfer_market
            .listings
            .get(negotiation.listing_id as usize)
            .filter(|listing| listing.player_id == negotiation.player_id);
        let asking_price =
            negotiation.negotiated_asking(listing_ref.map(|l| l.asking_price.amount));
        let has_market_listing = listing_ref
            .map(|listing| listing.status.is_open())
            .unwrap_or(false);
        let listing_origin = listing_ref.map(|listing| listing.origin);
        let sell_on_percentage = negotiation.current_offer.clauses.iter().find_map(|clause| {
            if let TransferClause::SellOnClause(pct) = clause {
                Some(*pct)
            } else {
                None
            }
        });

        Some(NegotiationData {
            after_loan: negotiation.after_loan.as_deref().map(|p| p.earliest),
            player_id: negotiation.player_id,
            selling_club_id: negotiation.selling_club_id,
            buying_club_id: negotiation.buying_club_id,
            offer_amount: negotiation.current_offer.base_fee.amount,
            is_loan: negotiation.is_loan,
            is_unsolicited: negotiation.is_unsolicited,
            phase: negotiation.phase.clone(),
            selling_rep: negotiation.selling_club_reputation,
            buying_rep: negotiation.buying_club_reputation,
            player_age: negotiation.player_age,
            player_ambition: negotiation.player_ambition,
            asking_price,
            has_market_listing,
            player_is_available: false,
            listing_origin,
            selling_country_id: negotiation.selling_country_id,
            selling_continent_id: negotiation.selling_continent_id,
            selling_country_code: negotiation.selling_country_code.clone(),
            player_sold_from: negotiation.player_sold_from,
            player_name: negotiation.player_name.clone(),
            selling_club_name: negotiation.selling_club_name.clone(),
            offered_annual_wage: negotiation.offered_salary,
            staged_reservation_wage: negotiation.staged_reservation_wage,
            buying_league_reputation: negotiation.buying_league_reputation,
            selling_league_reputation: negotiation.selling_league_reputation,
            player_stage_inclination: negotiation.player_stage_inclination,
            sell_on_percentage,
            loan_future_fee: negotiation.current_offer.agreed_future_fee(),
            personal_terms: negotiation
                .current_offer
                .agreed_personal_terms(negotiation.is_loan),
            foreign_seller_importance: negotiation.foreign_seller_importance,
            foreign_seller_cover: negotiation.foreign_seller_cover,
            foreign_seller_floor: negotiation.foreign_seller_floor,
            foreign_seller_finances: negotiation.foreign_seller_finances,
            staged_stance: negotiation.staged_stance,
            staged_sporting_drop: negotiation.staged_sporting_drop,
            staged_loan_verdict: negotiation.staged_loan_verdict,
            mandate: negotiation.mandate,
        })
    }

    /// to react to a stage transition. Composes the rep gaps, league
    /// rep gaps, rivalry, home-country, and former-club facts so the
    /// emit-side method can pick a kind / reaction without re-reading
    /// world state.
    fn build_interest_signal(
        country: &Country,
        neg_data: &NegotiationData,
        stage: TransferInterestStage,
        source: TransferInterestSource,
        repeated_attention: bool,
    ) -> Option<TransferInterestSignal> {
        let player = CountryRoster::find(country, neg_data.player_id)?;
        let selling_club = country
            .clubs
            .iter()
            .find(|c| c.id == neg_data.selling_club_id)?;
        let seller_league_rep = country
            .club_league(selling_club.id)
            .map(|league| league.reputation)
            .unwrap_or(0);
        let interested_league_id = country.club_league_id(neg_data.buying_club_id);
        let buying_country_id = country.id;
        let seller_country_id = neg_data.selling_country_id.unwrap_or(country.id);
        let is_home_country = player.country_id == buying_country_id;
        let is_seller_in_home_country = player.country_id == seller_country_id;
        let is_former_club = player
            .sold_from
            .as_ref()
            .map(|(cid, _)| *cid == neg_data.buying_club_id)
            .unwrap_or(false);
        let is_rival = selling_club.is_rival(neg_data.buying_club_id);
        let buyer_has_continental_path = BuyerContinentalPathHint {
            league_reputation: neg_data.buying_league_reputation,
        }
        .is_on_path();
        let buyer_competition_path = BuyerContinentalPathHint {
            league_reputation: neg_data.buying_league_reputation,
        }
        .competition_path(country.continent_id);
        let mut sig = TransferInterestSignal {
            interested_club_id: neg_data.buying_club_id,
            interested_league_id,
            buyer_rep: neg_data.buying_rep,
            seller_rep: neg_data.selling_rep,
            buyer_league_rep: neg_data.buying_league_reputation,
            seller_league_rep,
            stage,
            source,
            repeated_attention,
            is_rival,
            is_home_country,
            is_seller_in_home_country,
            is_former_club,
            buyer_country_id: country.id,
            buyer_continent_id: country.continent_id,
            buyer_has_continental_path,
            buyer_competition_path,
        };
        // Light helper: keep the variable mutable in case future calls
        // want to amend it before passing to the player.
        let _ = &mut sig;
        Some(sig)
    }

    /// Deliver one saga beat to the player, wherever he lives. A
    /// domestic player gets the full structured signal immediately; a
    /// foreign player's beat rides up on `outcomes.player_signals` and
    /// is delivered in the serial Phase-C drain (the player-dependent
    /// facts are resolved there). Pool free agents (selling_club_id 0)
    /// are skipped — their market state has its own machinery.
    fn notify_player_stage(
        country: &mut Country,
        outcomes: &mut NegotiationOutcomes,
        neg_data: &NegotiationData,
        stage: TransferInterestStage,
        source: TransferInterestSource,
        repeated_attention: bool,
    ) {
        // Future terms are recorded in the buying market. Immediate bid
        // signals would incorrectly pull the player from the loan lineup.
        if neg_data.after_loan.is_some() {
            return;
        }
        match neg_data.selling_country_id {
            None => {
                if neg_data.selling_club_id == 0 {
                    return;
                }
                let signal = Self::build_interest_signal(
                    country,
                    neg_data,
                    stage,
                    source,
                    repeated_attention,
                );
                if let Some(sig) = signal
                    && let Some(player) = CountryRoster::find_mut(country, neg_data.player_id)
                {
                    player.on_transfer_interest_signal(&sig);
                }
            }
            Some(selling_country_id) => {
                let interested_league_id = country.club_league_id(neg_data.buying_club_id);
                let hint = BuyerContinentalPathHint {
                    league_reputation: neg_data.buying_league_reputation,
                };
                outcomes.player_signals.push(PendingPlayerSignal {
                    player_id: neg_data.player_id,
                    selling_country_id,
                    selling_club_id: neg_data.selling_club_id,
                    stage,
                    source,
                    repeated_attention,
                    interested_club_id: neg_data.buying_club_id,
                    interested_league_id,
                    buyer_rep: neg_data.buying_rep,
                    seller_rep: neg_data.selling_rep,
                    buyer_league_rep: neg_data.buying_league_reputation,
                    buyer_country_id: country.id,
                    buyer_continent_id: country.continent_id,
                    buyer_has_continental_path: hint.is_on_path(),
                    buyer_competition_path: hint.competition_path(country.continent_id),
                });
            }
        }
    }

    /// Stamp the saga status the stage implies: `Bid` when the clubs
    /// agree a fee, `Trn` (replacing `Bid`) when the player agrees
    /// personal terms. Domestic players only — a foreign player's
    /// statuses cannot be reliably cleared from this country's borrow
    /// when the deal later dies, and a leaked `Trn` would quietly bench
    /// him forever (match selection rests near-sold players).
    fn set_saga_status(
        country: &mut Country,
        neg_data: &NegotiationData,
        status: PlayerStatusType,
        date: NaiveDate,
    ) {
        if neg_data.after_loan.is_some() {
            return;
        }
        if neg_data.selling_country_id.is_some() || neg_data.selling_club_id == 0 {
            return;
        }
        if let Some(player) = CountryRoster::find_mut(country, neg_data.player_id) {
            if status == PlayerStatusType::Trn {
                player.statuses.remove(PlayerStatusType::Bid);
            }
            player.statuses.add(date, status);
        }
    }

    /// Clear the saga statuses when a negotiation dies — unless another
    /// live negotiation for the same player is still past the fee-agreed
    /// line (two buyers can court one player; the survivor's saga keeps
    /// the badge). Pass `neg_id: 0` when the dying negotiation is
    /// already out of the market map (the expiry sweep).
    fn clear_saga_statuses(country: &mut Country, neg_id: u32, player_id: u32) {
        if country
            .transfer_market
            .negotiations
            .get(&neg_id)
            .is_some_and(|n| n.after_loan.is_some())
        {
            return;
        }
        let another_live = country.transfer_market.negotiations.values().any(|n| {
            n.id != neg_id
                && n.after_loan.is_none()
                && n.player_id == player_id
                && n.status.is_active()
                && matches!(
                    n.phase,
                    NegotiationPhase::PersonalTerms { .. }
                        | NegotiationPhase::MedicalAndFinalization { .. }
                )
        });
        if another_live {
            return;
        }
        if let Some(player) = CountryRoster::find_mut(country, player_id) {
            player.statuses.remove(PlayerStatusType::Bid);
            if player.pending_pre_contract().is_none() {
                player.statuses.remove(PlayerStatusType::Trn);
            }
        }
    }

    /// True when the selling club has the buying club flagged as a rival.
    /// Rivalry is an acceptance-chance friction (stronger at seller's end),
    /// not a hard block — a big enough bid or a player who forces the move
    /// still gets a deal through.
    /// How much of the BUYING club's spending its owner, rather than its
    /// revenue, is paying for — 0..1. The buyer is always in this country
    /// (the negotiation is resolved by its own pass), so this is readable
    /// on domestic and cross-border deals alike.
    fn buyer_benefactor(country: &Country, buying_club_id: u32) -> f32 {
        country
            .clubs
            .iter()
            .find(|c| c.id == buying_club_id)
            .map(|c| c.board.ownership.benefactor)
            .unwrap_or(0.0)
    }

    fn seller_views_buyer_as_rival(
        country: &Country,
        selling_club_id: u32,
        buying_club_id: u32,
    ) -> bool {
        country
            .clubs
            .iter()
            .find(|c| c.id == selling_club_id)
            .map(|c| c.is_rival(buying_club_id))
            .unwrap_or(false)
    }

    /// League-reputation gain that makes a buyer a genuine step up, and so
    /// someone the player's agent has already been talking to. Mirrors
    /// [`crate::transfers::gate::TransferPlausibilityInputs::AGENT_MIN_STAGE_GAIN`]
    /// — the discovery side and the approach side must agree about what
    /// counts as a bigger stage.
    const AGENT_MIN_STAGE_GAIN: u16 = 1200;
    /// Engagement points a fully-committed player's own willingness adds to
    /// a step-up buyer's approach. Sized against the base unsolicited
    /// chance (35): at full pull it is the difference between a cold call
    /// and a conversation the seller was half expecting.
    const AGENT_LIFT: f32 = 20.0;

    /// Most the seller's reservation premium eases when its own books say
    /// sell — the fire-sale counterpart of `SellerWindfall::RESERVATION_EASE`.
    const FIRE_SALE_RESERVATION_EASE: f64 = 0.25;

    /// How badly the selling club needs a fee, 0..1 — the wage-relief
    /// severity ladder read off its debt standing and cash distress. Only a
    /// domestic seller's books are visible here; a foreign seller's staged
    /// snapshot carries no standing, so it reads 0 and behaves as before.
    fn seller_fire_sale_pressure(country: &Country, neg_data: &NegotiationData) -> f32 {
        if neg_data.selling_country_id.is_some() || neg_data.selling_club_id == 0 {
            return 0.0;
        }
        country
            .clubs
            .iter()
            .find(|c| c.id == neg_data.selling_club_id)
            .map(|c| {
                WageReliefSale::fire_sale_pressure(
                    c.finance.debt.standing,
                    c.finance.distress_level,
                )
            })
            .unwrap_or(0.0)
    }

    /// The selling club's finances for the windfall model — read live for a
    /// domestic seller, off the staged snapshot for a foreign one (his club
    /// sits in another country's borrow while this negotiation resolves).
    fn seller_windfall(
        country: &Country,
        neg_data: &NegotiationData,
        date: NaiveDate,
    ) -> SellerWindfall {
        if let Some((income, wages, wage_budget)) = neg_data.foreign_seller_finances {
            return SellerWindfall::of(neg_data.offer_amount, income, wages, wage_budget);
        }
        let Some(club) = country
            .clubs
            .iter()
            .find(|c| c.id == neg_data.selling_club_id)
        else {
            return SellerWindfall::none();
        };
        SellerWindfall::of(
            neg_data.offer_amount,
            club.finance.estimated_annual_income(date),
            club.teams
                .iter()
                .map(|t| t.get_annual_salary() as i64)
                .sum(),
            club.board
                .season_targets
                .as_ref()
                .map(|t| t.wage_budget.max(0) as i64)
                .unwrap_or(0),
        )
    }

    /// Live rival bids on one player, and the highest of them.
    ///
    /// Read from the negotiation table rather than tracked separately: the
    /// bids that are already in flight ARE the auction. The negotiation
    /// being resolved is excluded, so a buyer never bids against itself.
    fn auction_state(country: &Country, neg_id: u32, player_id: u32) -> AuctionState {
        let bid = country.transfer_market.negotiations.get(&neg_id);
        let mut rivals = 0u32;
        let mut leading_bid = 0.0_f64;
        for n in country.transfer_market.negotiations.values() {
            if n.player_id != player_id
                || n.id == neg_id
                || bid.is_some_and(|b| {
                    b.selling_club_id != n.selling_club_id
                        || b.is_loan != n.is_loan
                        || b.after_loan.as_deref().map(|p| p.id.spell)
                            != n.after_loan.as_deref().map(|p| p.id.spell)
                })
            {
                continue;
            }
            if !n.status.is_active() {
                continue;
            }
            rivals += 1;
            leading_bid = leading_bid.max(n.current_offer.base_fee.amount);
        }
        AuctionState {
            rivals,
            leading_bid,
        }
    }

    /// Seller engagement for a man his club has advertised and a
    /// destination it can carry.
    const ENGAGED_BASE: f32 = 90.0;
    /// … for one nobody asked about …
    const COLD_BASE: f32 = 35.0;
    /// … and for one the club has not advertised but was asked about.
    const WARM_BASE: f32 = 55.0;
    /// How much a parent that actively wants him out adds on top.
    const ENGAGED_WILLINGNESS: f32 = 15.0;

    /// How likely the seller is to engage at all, before the
    /// plausibility adjustments.
    ///
    /// A loan listing says the club will lend him out; it says nothing
    /// about lending him to a club whose whole year is worth less than
    /// he is. So the advertised base applies only when the pair is
    /// within reach, the destination's own refusal is priced on top,
    /// and the parent's appetite for lending him is priced beside it.
    /// No verdict — a permanent move, or a seller this country cannot
    /// read — leaves the roll where it always was.
    fn engagement_chance(
        available: bool,
        unsolicited: bool,
        is_loan: bool,
        verdict: Option<&LoanGuardVerdict>,
    ) -> f32 {
        let within_reach = verdict.map(|v| v.within_reach()).unwrap_or(true);
        let base = if available && within_reach {
            Self::ENGAGED_BASE
        } else if unsolicited {
            Self::COLD_BASE
        } else {
            Self::WARM_BASE
        };
        let refusal = verdict.map(|v| v.refusal_delta).unwrap_or(0.0);
        let appetite = if is_loan {
            Self::ENGAGED_WILLINGNESS * verdict.map(|v| v.willingness).unwrap_or(0.0)
        } else {
            0.0
        };
        base + refusal + appetite
    }

    /// Price this loan's destination from the seller's side — the same
    /// [`LoanAssetGuard`] reading every loan scan takes, re-read here
    /// because the approach can also arrive from a path that never ran
    /// one (a broadcast response, a resumed cascade).
    ///
    /// `None` for permanent moves and whenever either side cannot be read
    /// in this country's borrow — a cross-border seller, above all.
    fn loan_guard_verdict(
        country: &Country,
        neg_data: &NegotiationData,
        date: NaiveDate,
    ) -> Option<LoanGuardVerdict> {
        if !neg_data.is_loan {
            return None;
        }
        // A parent abroad answers in the same voice, from the verdict
        // stamped when the approach was made: the alternative is the base
        // engagement rate, which is the club saying nothing at all about
        // a boy it owns.
        if neg_data.selling_country_id.is_some() {
            return neg_data.staged_loan_verdict;
        }
        let selling_club = country
            .clubs
            .iter()
            .find(|c| c.id == neg_data.selling_club_id)?;
        let player = CountryRoster::find(country, neg_data.player_id)?;
        let guard = LoanPipeline::loan_guard_for(country, selling_club, player, date)?;
        let borrower = country
            .clubs
            .iter()
            .find(|c| c.id == neg_data.buying_club_id)?;
        let borrower_league_rep = LoanPipeline::club_league_reputation(country, borrower);
        let profile = LoanBorrowerProfile::of(borrower, date, borrower_league_rep)?
            .with_best_in_group(PlayerView::best_observable_in_group(
                borrower,
                player.position().position_group(),
                date,
            ));
        let terms = LoanTerms::of(selling_club, player, date, &country.code);
        let wage = neg_data
            .personal_terms
            .as_ref()
            .and_then(|t| t.borrower_wage);
        Some(guard.assess_offer(
            &profile,
            terms.willingness.score,
            terms.parent_subsidy,
            wage,
        ))
    }

    fn resolve_initial_approach(
        country: &mut Country,
        neg_id: u32,
        neg_data: &NegotiationData,
        date: NaiveDate,
        outcomes: &mut NegotiationOutcomes,
    ) {
        if country
            .transfer_market
            .negotiations
            .get(&neg_id)
            .is_some_and(TransferNegotiation::must_accept_fee)
        {
            Self::open_talks(country, neg_id, neg_data, date, outcomes);
            return;
        }
        if Self::protects_fresh_signing(country, neg_id, neg_data, date) {
            return;
        }
        if Self::will_not_lend(country, neg_id, neg_data, date) {
            return;
        }

        // Pull the shared plausibility verdict here — drives the seller
        // acceptance delta and the minimum-fee floor used below. Foreign
        // negotiations skip the verdict (we don't have the player in
        // this country's clubs to inspect).
        let plausibility = Self::plausibility_for(country, neg_data, date);
        // Only the seller-acceptance delta is read up front now. The
        // importance-driven *premium* (the old `minimum_fee_multiplier`
        // wall) is no longer a reason to refuse to talk — it is negotiated
        // in the club-negotiation phase via the seller reservation. See the
        // note where `chance` is finalized below.
        let (seller_delta, importance_penalty) = match &plausibility {
            Some(reading) if reading.reaches(PursuitAction::Negotiate.needs()) => (
                reading.adjustment.seller_acceptance_delta,
                reading.adjustment.importance_penalty,
            ),
            _ => (0.0_f32, 0.0_f32),
        };

        let ratio = if neg_data.asking_price > 0.0 {
            neg_data.offer_amount / neg_data.asking_price
        } else {
            1.0
        };

        let loan_verdict = Self::loan_guard_verdict(country, neg_data, date);
        let mut chance: f32 = Self::engagement_chance(
            neg_data.player_is_available,
            neg_data.is_unsolicited,
            neg_data.is_loan,
            loan_verdict.as_ref(),
        );

        // Reservation-price guardrails: randomness adds texture, but it
        // should not let insulting bids or unaffordable rival taps through.
        if !neg_data.is_loan && ratio < 0.45 {
            if let Some(negotiation) = country.transfer_market.negotiations.get_mut(&neg_id) {
                negotiation.reject_with_reason(NegotiationRejectionReason::AskingPriceTooHigh);
            }
            Self::reopen_listing_for_player(country, neg_data.player_id);
            ApproachPass::on_negotiation_resolved(
                country,
                neg_data.buying_club_id,
                neg_data.player_id,
                false,
            );
            return;
        }

        // NOTE: the absolute SellerFeeFloor is deliberately NOT enforced
        // here any more. A below-floor OPENING bid is what the
        // club-negotiation escalation rounds exist to fix — killing the
        // whole approach on the first number meant a buyer who opened at
        // 60% of value but could afford 85% never reached round two. The
        // floor still owns the outcome: `resolve_club_negotiation` refuses
        // to ACCEPT any bid below it, steers the buyer's escalation target
        // up to it, and terminally rejects on the final round if the bid
        // still falls short — so no deal can ever CLOSE below the floor
        // (the Litvinov 340K protection is intact, one phase later).

        // Important players are harder to prise away, but the seller no
        // longer refuses to TALK up front over an opening bid below a
        // replacement-value premium. That premium is settled in the
        // club-negotiation phase (seller reservation + buyer escalation),
        // and the absolute lower bound is already enforced above by the
        // `ratio < 0.45` insult guard and `SellerFeeFloor`. The importance
        // friction now lives entirely in `seller_delta`, which lowers the
        // engagement chance — so a happy key man still rarely moves, while
        // a genuinely bigger, determined suitor (or a player who has
        // outgrown his club and reads as available) can open talks and pay
        // the premium. This is what unblocked permanent moves for
        // established players: the old wall demanded an offer above the
        // buyer's own maximum, so no bid could ever clear it.
        chance += seller_delta;

        // …but "he is our key man" is the COACH's answer. Whether the club
        // says no is the chairman's, and his answer turns on what the money
        // does to the club's year. A bid worth a large slice of the
        // seller's annual income gives back the importance damper in
        // proportion to how transformative it is — which is exactly the
        // decision that was missing when a mid-table foreign club refused
        // a giant at asking price and then went on a rejection cooldown.
        // Nothing else is forgiven: the rival penalty, the insult guard and
        // the absolute fee floor are untouched.
        //
        // The chairman has a second reason to overrule the coach: the
        // books. A club in emergency measures gives the damper back in
        // full whatever the fee is worth to its year — the wage-relief
        // pass has already put the man on the market for exactly that
        // reason, and a seller that lists its key man and then refuses to
        // talk about him is what kept an insolvent giant's stars unsold.
        let windfall = Self::seller_windfall(country, neg_data, date);
        let fire_sale = Self::seller_fire_sale_pressure(country, neg_data);
        chance += importance_penalty * windfall.ratio.max(fire_sale);

        // The agent channel. A player drawn to a bigger stage is quietly
        // circulated, and a club that can offer him one finds the seller
        // readier to talk — this is what turns a cold 26% call into a real
        // conversation. Step-up buyers only: a lateral or downward move
        // gets nothing, so the reverse flow is untouched.
        let stage_gain = neg_data
            .buying_league_reputation
            .saturating_sub(neg_data.selling_league_reputation);
        let agent_led = stage_gain >= Self::AGENT_MIN_STAGE_GAIN
            && neg_data.player_stage_inclination
                >= TransferPlausibilityInputs::AGENT_INCLINATION_BAR;
        if stage_gain >= Self::AGENT_MIN_STAGE_GAIN {
            chance += neg_data.player_stage_inclination.clamp(0.0, 1.0) * Self::AGENT_LIFT;
        }
        if agent_led {
            country.transfer_market.story.agent_led_approaches += 1;
        }

        Self::trace_approach(
            country,
            neg_data,
            date,
            ratio,
            seller_delta,
            importance_penalty,
            &windfall,
            stage_gain,
        );

        chance = Self::bid_and_rivalry_chance(country, neg_id, neg_data, ratio, chance);

        chance = chance.clamp(2.0, 95.0);
        let roll = FloatUtils::random(0.0, 100.0);

        if roll < chance
            || (loan_verdict.is_none_or(|v| v.within_reach())
                && Self::funded_placement(country, neg_id, neg_data))
        {
            Self::open_talks(country, neg_id, neg_data, date, outcomes);
        } else {
            Self::refuse_talks(country, neg_id, neg_data, outcomes);
        }
    }

    fn resolve_club_negotiation(
        country: &mut Country,
        neg_id: u32,
        neg_data: &NegotiationData,
        round: u8,
        date: NaiveDate,
        outcomes: &mut NegotiationOutcomes,
    ) {
        // Release clauses bypass the normal acceptance calculation entirely:
        // if a matching clause is triggered, the selling club has no choice
        // and the negotiation jumps straight to personal terms. Buy-back
        // clauses and division-tier variants are not modelled yet (they
        // need richer context than NegotiationData carries today).
        if !neg_data.is_loan
            && (neg_data
                .foreign_seller_cover
                .is_some_and(|c| c.release_clause)
                || (neg_data.selling_country_id.is_none()
                    && Self::clause_triggers_sale(country, neg_data)))
        {
            if let Some(negotiation) = country.transfer_market.negotiations.get_mut(&neg_id) {
                negotiation.advance_to_personal_terms(date);
            }
            // The clause fixes the fee — the clubs have effectively
            // agreed and talks with the player are next. Same beat as a
            // negotiated fee agreement below.
            Self::notify_player_stage(
                country,
                outcomes,
                neg_data,
                TransferInterestStage::NegotiationsOpened,
                TransferInterestSource::ClubBriefing,
                false,
            );
            Self::set_saga_status(country, neg_data, PlayerStatusType::Bid, date);
            return;
        }

        let SellerPosition {
            ratio,
            reservation: mut seller_reservation,
            below_floor,
            importance,
            windfall,
            floor,
            urgency,
            buyer_transfer_budget,
        } = Self::seller_position(country, neg_data, round, date);
        let deadline_window = PlanningCadence::deadline_window(country, date);
        let (adjusted_reservation, seller_holds_him) = Self::seller_hold_adjustment(
            country,
            neg_data,
            seller_reservation,
            importance,
            ratio,
            deadline_window,
            date,
        );
        seller_reservation = adjusted_reservation;
        if seller_holds_him {
            Self::seller_declines_for_the_window(country, neg_data, neg_id, outcomes);
            return;
        }

        seller_reservation = seller_reservation.clamp(0.55, 1.55);

        if TransferTrace::is(neg_data.player_id) {
            TransferTrace::line(
                neg_data.player_id,
                "fee",
                format!(
                    "round={round} buyer={} fee={:.0} asking={:.0} ratio={:.2} \
                     importance={:.2} reservation={:.2} windfall={:.2} ease={:.3} \
                     below_floor={below_floor}",
                    neg_data.buying_club_id,
                    neg_data.offer_amount,
                    neg_data.asking_price,
                    ratio,
                    importance,
                    seller_reservation,
                    windfall.ratio,
                    windfall.reservation_ease(),
                ),
            );
        }

        let (chance, auction, deadline) =
            Self::seller_acceptance(country, neg_data, neg_id, date, ratio, seller_reservation);
        let roll = FloatUtils::random(0.0, 100.0);

        // A below-floor bid can never be accepted, whatever the roll — the
        // floor guards the outcome while the rounds guard the process.
        if !below_floor && roll < chance {
            Self::seller_accepts(
                country, neg_data, neg_id, date, &auction, &deadline, outcomes,
            );
        } else if round < 3 {
            Self::buyer_counters(
                country,
                neg_data,
                neg_id,
                date,
                seller_reservation,
                floor.as_ref(),
                &auction,
                &deadline,
                urgency,
                buyer_transfer_budget,
                outcomes,
            );
        } else {
            Self::seller_rejects(country, neg_data, neg_id, floor.as_ref(), outcomes);
        }
    }

    fn funded_placement(country: &Country, id: u32, data: &NegotiationData) -> bool {
        data.is_loan
            && country
                .transfer_market
                .negotiations
                .get(&id)
                .is_some_and(TransferNegotiation::funded_placement)
            && !Self::seller_views_buyer_as_rival(
                country,
                data.selling_club_id,
                data.buying_club_id,
            )
    }

    fn seller_acceptance(
        country: &Country,
        neg_data: &NegotiationData,
        neg_id: u32,
        date: NaiveDate,
        ratio: f64,
        seller_reservation: f64,
    ) -> (f32, AuctionState, DeadlineWindow) {
        let mut chance: f32 = if ratio >= seller_reservation + 0.20 {
            92.0
        } else if ratio >= seller_reservation + 0.08 {
            78.0
        } else if ratio >= seller_reservation {
            62.0
        } else if ratio >= seller_reservation - 0.10 {
            34.0
        } else {
            8.0
        };
        let auction = Self::auction_state(country, neg_id, neg_data.player_id);
        let deadline = PlanningCadence::deadline_window(country, date);
        // There is no outstanding price to negotiate on an uncontested,
        // fully funded placement. The review still checks the work, funding,
        // roster and parent permission before the player considers it.
        if !auction.is_contested() && Self::funded_placement(country, neg_id, neg_data) {
            return (100.0, auction, deadline);
        }
        if auction.is_contested() {
            if auction.leads_with(neg_data.offer_amount) {
                chance += AuctionState::LEADER_BONUS * (1.0 + deadline.pressure());
            } else {
                chance *= AuctionState::TRAILING_SHARE;
            }
        }
        (chance.clamp(5.0, 95.0), auction, deadline)
    }

    #[allow(clippy::too_many_arguments)]
    fn seller_hold_adjustment(
        country: &Country,
        neg_data: &NegotiationData,
        mut seller_reservation: f64,
        importance: f32,
        ratio: f64,
        deadline_window: DeadlineWindow,
        date: NaiveDate,
    ) -> (f64, bool) {
        if neg_data.is_loan {
            return (seller_reservation, false);
        }
        let seller = country
            .clubs
            .iter()
            .find(|club| club.id == neg_data.selling_club_id);
        let cover = neg_data.foreign_seller_cover.or_else(|| {
            seller.map(|club| {
                club.seller_cover(
                    neg_data.player_id,
                    neg_data.offer_amount,
                    deadline_window.days_left,
                    date,
                    &[],
                    false,
                )
            })
        });
        let mut holds = false;
        if let Some(cover) = cover {
            let seller_deadline = DeadlineWindow {
                days_left: cover.days_left,
                ..deadline_window
            };
            seller_reservation +=
                ReplacementScarcity::lift(cover.readiness, importance, seller_deadline.pressure());
            holds = cover.declines(ratio, cover.forced);
        }
        seller_reservation += Self::fresh_income_lift(country, neg_data);
        (seller_reservation, holds)
    }

    fn weigh_alternatives(
        country: &mut Country,
        neg_id: u32,
        neg_data: &NegotiationData,
        offer: &OfferView,
        date: NaiveDate,
        appraisal: &mut Appraisal,
    ) {
        if let Some(choice) = country
            .transfer_market
            .negotiations
            .get(&neg_id)
            .and_then(|talk| talk.free_choice.as_deref())
        {
            choice.appraise(appraisal, offer.offered_wage as u32, date);
        }
        if let Some(purchase) = country
            .transfer_market
            .negotiations
            .get_mut(&neg_id)
            .and_then(|n| n.after_loan.as_deref_mut())
        {
            let share = neg_data
                .personal_terms
                .as_ref()
                .and_then(|t| t.playing_time.as_ref())
                .map_or(0.0, |r| r.share);
            purchase.appraise(appraisal, share);
        }
    }

    /// The player's side of the deal — [`PlayerOfferAppraisal`], once.
    ///
    /// One utility, one seeded disposition per negotiation, and a
    /// reservation wage that falls out of the same arithmetic. Wage
    /// rounds move the utility rather than re-rolling the die, so an
    /// offer raised to his demand IS accepted rather than dying on luck.
    ///
    /// A refusal is a consequence rather than a gate in front of the
    /// money: an important starter with no push has an `S + P − A` no
    /// wage a club can hold will pay for, and the reasons why reach the
    /// feed as [`TermsRefusalCause`] labels.
    fn resolve_personal_terms(
        country: &mut Country,
        neg_id: u32,
        neg_data: &NegotiationData,
        round: u8,
        date: NaiveDate,
        market_map: &MarketMap,
        outcomes: &mut NegotiationOutcomes,
    ) {
        if !AdviceReport::still_agreed(country, neg_id, date) {
            return Self::withdraw_arrival(country, neg_id, neg_data);
        }
        let cfg = AppraisalConfig::default();
        let is_foreign = neg_data.selling_country_id.is_some();

        let (stance, sporting_drop) =
            Self::frozen_stance(country, neg_id, neg_data, date, is_foreign);
        if !Self::agree_loan_back(country, neg_id, &stance, date) {
            return Self::reject_personal_terms(
                country,
                neg_id,
                neg_data,
                outcomes,
                Some(TermsRefusalCause::Role),
                None,
            );
        }
        // The buyer's opening figure, stamped on the negotiation now if
        // nothing staged one — see [`Self::ensure_opening_salary`].
        let offered_annual_wage = Self::ensure_opening_salary(country, neg_id, neg_data, date);
        let offer = Self::offer_view_for(
            country,
            neg_data,
            offered_annual_wage,
            &stance,
            sporting_drop,
            date,
            market_map,
        );

        if let Some(loan) = offer.loan
            && loan.expired(offer.available_from.unwrap_or(date))
        {
            return Self::expire_loan(country, neg_id, neg_data, date);
        }
        if !Self::cleared_for_terms(country, neg_id, date) {
            return Self::withdraw_arrival(country, neg_id, neg_data);
        }
        // ε — his private disposition on THIS negotiation, drawn once and
        // re-derived identically on every round.
        let disposition = PlayerDisposition::for_negotiation(
            country.id,
            neg_id,
            neg_data.player_id,
            neg_data.buying_club_id,
            cfg.disposition_sigma,
        );
        if let Some(cause) = Self::loan_refusal(neg_data, &stance, &offer, disposition, &cfg) {
            return Self::reject_personal_terms(
                country,
                neg_id,
                neg_data,
                outcomes,
                Some(cause),
                None,
            );
        }
        let (mut appraisal, reply) =
            PlayerOfferAppraisal::consider_pitch(&stance, &offer, disposition, &cfg);
        Self::weigh_alternatives(country, neg_id, neg_data, &offer, date, &mut appraisal);
        if offer.pitch.is_some()
            && let Some(talk) = country.transfer_market.negotiations.get_mut(&neg_id)
        {
            match reply {
                PitchResponse::OrdinaryTerms => RecruitmentPitch::remove_pledge(talk, date),
                PitchResponse::Declined if RecruitmentPitch::clarify(talk, date) => return,
                _ => {}
            }
        }

        Self::trace_terms(neg_data, round, &stance, &offer, &appraisal);

        if Self::agree_personal_terms(country, neg_id, neg_data, date, &appraisal, outcomes) {
            return;
        }

        // ── The buyer answers the demand, if it can hold it ─────
        //
        // Not a second roll: the disposition is already drawn, so raising
        // the offer to the reservation is a *deterministic* yes. What
        // decides the deal now is whether this buyer's wage power reaches
        // his number — level wage stretched, room under the board's
        // mandate, or a slice of an owner's yearly subsidy (L4).
        // Could this buyer have paid his number at all? The answer is the
        // refusal's cause when it is no — a man who would sign for more
        // than the club can hold refused on the WAGE, however the axes
        // read (L3 step 3).
        let power = Self::wage_power_for(country, neg_id, neg_data, &offer);
        // …on a PERMANENT deal. A loan negotiates no wage at all: the
        // borrower picks up the parent's, `offered_wage = anchor` so
        // `M ≡ 0`, and `wage_power_for` returns `ceiling = level_wage =
        // the anchor`. The reservation is `anchor·exp(−(U+ε)/(0.5 w_m))`,
        // so ANY loan with `U + ε < 0` sits above that ceiling and every
        // loan refusal in the world was labelled `WageDemand` — 97 % of
        // the census's causes, on deals where nobody discussed money.
        let wage_unreachable = !neg_data.is_loan
            && power
                .as_ref()
                .map(|p| !p.can_reach(appraisal.reservation_wage as f64))
                .unwrap_or(false);
        if Self::raise_to_reservation(country, neg_id, round, date, &offer, &appraisal, power) {
            return;
        }

        if let Some(talk) = country.transfer_market.negotiations.get_mut(&neg_id) {
            RecruitmentPitch::reply(talk, PitchResponse::Declined, date);
        }
        Self::reject_personal_terms(
            country,
            neg_id,
            neg_data,
            outcomes,
            Some(appraisal.refusal_cause(wage_unreachable)),
            Some(appraisal.reservation_wage),
        );
    }

    fn agree_loan_back(
        country: &mut Country,
        id: u32,
        stance: &PlayerStance,
        date: NaiveDate,
    ) -> bool {
        if let Some(terms) = country
            .transfer_market
            .negotiations
            .get_mut(&id)
            .and_then(|n| n.current_offer.personal_terms.as_mut())
            && let Some(back) = &terms.loan_back
        {
            if !back.accepts(stance, terms, date) {
                return false;
            }
            if let Some(back) = &mut terms.loan_back {
                back.agreed_on = Some(date);
            }
        }
        true
    }

    /// Loss of the buyer's brief or medical approval is a club withdrawal,
    /// even if the request disappeared before the player could reply.
    fn withdraw_arrival(country: &mut Country, id: u32, data: &NegotiationData) {
        if let Some(talk) = country.transfer_market.negotiations.get_mut(&id) {
            talk.reject_with_reason(NegotiationRejectionReason::SquadNoLongerNeedsHim);
        }
        if data.selling_country_id.is_none() && data.selling_club_id != 0 {
            Self::reopen_listing_for_player(country, data.player_id);
            Self::clear_saga_statuses(country, id, data.player_id);
        }
        Self::resolved_without_deal(country, data);
    }

    /// The spell itself has ended before the player could reply.
    fn expire_loan(country: &mut Country, id: u32, data: &NegotiationData, date: NaiveDate) {
        if let Some(talk) = country.transfer_market.negotiations.get_mut(&id) {
            talk.status = NegotiationStatus::Expired;
        }
        LoanLook::settlement(
            date,
            country.id,
            id,
            data.player_id,
            data.selling_club_id,
            data.buying_club_id,
            LoanCheck::ExpiredTerm,
        );
        if data.selling_country_id.is_none() {
            Self::reopen_listing_for_player(country, data.player_id);
            Self::clear_saga_statuses(country, id, data.player_id);
        }
        Self::resolved_without_deal(country, data);
    }

    /// A binding purchase commits the player now. Check its own wage
    /// and duration against a permanent appraisal with no temporary terms.
    fn loan_refusal(
        data: &NegotiationData,
        stance: &PlayerStance,
        offer: &OfferView,
        disposition: f32,
        cfg: &AppraisalConfig,
    ) -> Option<TermsRefusalCause> {
        if !data.is_loan {
            return None;
        }
        if let (Some(loan), Some(start)) = (offer.loan, offer.available_from)
            && (loan.fixtures == Some(0) || !loan.authorised(start))
        {
            return Some(TermsRefusalCause::Role);
        }
        if !data.loan_future_fee.is_some_and(|(_, required)| required) {
            return None;
        }
        let terms = data.personal_terms.as_ref();
        let Some(wage) = terms.and_then(|t| t.annual_wage).filter(|w| *w > 0) else {
            return Some(TermsRefusalCause::WageDemand);
        };
        let Some(end) = terms.and_then(|t| t.loan_end) else {
            return Some(TermsRefusalCause::Role);
        };
        if offer.contract_years.unwrap_or(0) == 0 {
            return Some(TermsRefusalCause::WageDemand);
        }
        let permanent = OfferView {
            kind: OfferKind::Permanent,
            offered_wage: f64::from(wage),
            available_from: Some(end),
            projected_role: None,
            projected_shares: None,
            promised_status: None,
            pitch: None,
            loan: None,
            ..*offer
        };
        let purchase = PlayerOfferAppraisal::appraise(stance, &permanent, disposition, cfg);
        (!purchase.accepts()).then(|| purchase.refusal_cause(false))
    }

    /// The player said no. One exit, so the saga beat, the listing reopen
    /// and the diagnostics can never disagree about which of them ran.
    fn reject_personal_terms(
        country: &mut Country,
        neg_id: u32,
        neg_data: &NegotiationData,
        outcomes: &mut NegotiationOutcomes,
        cause: Option<TermsRefusalCause>,
        reservation_wage: Option<u32>,
    ) {
        if let Some(negotiation) = country.transfer_market.negotiations.get_mut(&neg_id) {
            negotiation.reject_with_reason(NegotiationRejectionReason::PlayerRejectedPersonalTerms);
            negotiation.terms_refusal_cause = cause;
            negotiation.terms_reservation_wage = reservation_wage;
        }
        Self::reopen_listing_for_player(country, neg_data.player_id);
        Self::clear_saga_statuses(country, neg_id, neg_data.player_id);
        // He said no. His own answer, not his club's — the ladder
        // already had a rung for the selling club refusing to sell, and
        // reading both as the same "the move died" beat lost the one
        // fact a reader most wants: whose decision it was.
        Self::notify_player_stage(
            country,
            outcomes,
            neg_data,
            TransferInterestStage::TermsRejected,
            TransferInterestSource::ClubBriefing,
            false,
        );
        // A pool free agent (selling_club_id == 0) who declined the terms gets
        // it counted against his market state — the "player actually rejected
        // a negotiated offer" moment, not the candidate scan.
        if neg_data.selling_country_id.is_none() && neg_data.selling_club_id == 0 {
            #[cfg(feature = "career-census")]
            PoolEvent::Refused(neg_data.player_id, neg_data.buying_club_id).record();
            outcomes.free_agent_rejected_ids.push(neg_data.player_id);
        }
        ApproachPass::on_negotiation_resolved(
            country,
            neg_data.buying_club_id,
            neg_data.player_id,
            false,
        );
    }

    /// The player's side of a DOMESTIC negotiation, rebuilt live, with the
    /// sporting distance of the move alongside it.
    ///
    /// Both come out of one staged-plausibility build: the importance and
    /// the drop are the same read of the same two clubs, and computing them
    /// separately would walk the seller's squad twice per round.
    ///
    /// `None` when the deal is cross-border, when either club has gone, or
    /// when the player cannot be found in this country — the pool free
    /// agent among them, who is staged instead.
    fn stance_for(
        country: &Country,
        neg_data: &NegotiationData,
        date: NaiveDate,
    ) -> Option<(PlayerStance, f32)> {
        if neg_data.selling_country_id.is_some() {
            return None;
        }
        let seller = country
            .clubs
            .iter()
            .find(|c| c.id == neg_data.selling_club_id)?;
        let player = CountryRoster::find(country, neg_data.player_id)?;
        // The ONE importance formula, from the staged plausibility model —
        // the domestic and foreign paths must not disagree about what a
        // player is to his club (Part VIII, "two importance formulas").
        let reading = Self::plausibility_for(country, neg_data, date)?.diagnostics;
        let availability =
            AvailabilityView::read(player, neg_data.is_loan, neg_data.listing_origin);
        let stance = PlayerStanceBuilder::build(&StanceInputs {
            player,
            seller_country: country,
            seller_club: seller,
            buyer_club_id: neg_data.buying_club_id,
            rep_diff: neg_data.buying_rep - neg_data.selling_rep,
            importance: reading.importance,
            listed_by_club: availability.listed_by_club,
            available: availability.available_soft,
            months_to_tournament: country.months_to_tournament_for(player.nationality_continent_id),
            date,
        });
        Some((stance, reading.sporting_drop))
    }

    /// What is on the table, this round.
    ///
    /// `staged_drop` is the sporting distance read alongside the stance
    /// and frozen with it, so both halves of the appraisal describe the
    /// same moment for every round of the phase.
    fn offer_view_for(
        country: &Country,
        neg_data: &NegotiationData,
        offered_annual_wage: Option<u32>,
        stance: &PlayerStance,
        staged_drop: Option<f32>,
        date: NaiveDate,
        market_map: &MarketMap,
    ) -> OfferView {
        let kind = if neg_data.is_loan {
            OfferKind::Loan
        } else {
            OfferKind::Permanent
        };
        // The wage he would actually draw.
        //
        // A LOAN pays nothing new: the borrower picks up a share of the
        // deal he already has, so the offer sits exactly on his anchor and
        // the money axis is silent (Part VIII, "the loan that pays"). A
        // permanent move draws the figure the buyer has tabled.
        let staged_wage = offered_annual_wage.map(|w| w as f64).filter(|w| *w > 0.0);
        let offered_wage = if neg_data.is_loan {
            PlayerOfferAppraisal::anchor(stance)
        } else {
            staged_wage
                .or(neg_data.staged_reservation_wage.map(|w| w as f64))
                .unwrap_or(stance.current_wage)
        };

        let sporting_drop = staged_drop.unwrap_or(
            // No plausibility inputs to hand (a pool free agent, or a club
            // that has gone): fall back to the club-reputation gap alone,
            // on the same 0.55 weight the full read gives it, rather than
            // pretending the move is lateral.
            0.55 * (neg_data.selling_rep - neg_data.buying_rep),
        );

        let mut offer = OfferViewBuilder::build(
            kind,
            country,
            neg_data.buying_club_id,
            stance,
            offered_wage,
            neg_data
                .personal_terms
                .as_ref()
                .and_then(|t| t.squad_status_promise),
            sporting_drop,
            neg_data.buying_rep,
            market_map,
        );

        OfferViewBuilder::apply_terms(
            &mut offer,
            country,
            neg_data.player_id,
            neg_data.personal_terms.as_ref(),
            stance,
            market_map,
        );
        // End-of-window pressure: players prefer a signed deal over an
        // expired negotiation that drops them back into limbo.
        offer.available_from = Some(neg_data.after_loan.unwrap_or(date));
        if neg_data.is_loan
            && let Some(terms) = &neg_data.personal_terms
        {
            let binding = neg_data
                .loan_future_fee
                .is_some_and(|(_, required)| required);
            offer.loan = Some(LoanProspect::read(
                country,
                neg_data.buying_club_id,
                date,
                terms,
                binding,
            ));
        }
        offer.deadline_urgency = Self::deadline_urgency_for(country, date);
        // The escape route he negotiated for himself. He almost always
        // welcomes the move the clause was written for.
        offer.release_clause_triggered =
            neg_data.selling_country_id.is_none() && Self::clause_triggers_sale(country, neg_data);
        // Being asked back by the club that sold him. Context matters:
        // sold cheaply against the current offer reads as having been
        // undervalued; a much bigger club now, or a man old enough to be
        // pragmatic, takes the sting out.
        if let Some((sold_club_id, sold_fee)) = &neg_data.player_sold_from
            && *sold_club_id == neg_data.buying_club_id
        {
            let mut sting: f32 = 1.0;
            if *sold_fee > 0.0 && neg_data.offer_amount > sold_fee * 3.0 {
                sting += 0.4;
            }
            let rep_diff = neg_data.buying_rep - neg_data.selling_rep;
            if rep_diff > 0.3 {
                sting -= 0.6;
            } else if rep_diff > 0.15 {
                sting -= 0.3;
            }
            sting -= 0.4 * stance.career_spent;
            offer.returning_to_seller = sting.clamp(0.2, 1.4);
        }
        offer
    }

    /// What the BUYING club can hold for this shirt. The buyer is always in
    /// this country — the negotiation is resolved by its own pass — so this
    /// works identically on domestic and cross-border deals.
    /// The buyer's opening wage, stamped on the negotiation as BOTH the
    /// offer and the anchor when nothing staged one.
    ///
    /// A negotiation created without a salary used to reach the first
    /// appraisal with the PLAYER's own number in the offer slot — the view
    /// falls back through `staged_reservation_wage` to `current_wage` — so
    /// the buyer's "level" and the player's demand were the same figure,
    /// `can_reach` was trivially true, and the buyer raised to 1.02× of
    /// whatever it happened to be. The level is what the buyer's own
    /// reputation says the promised shirt is worth, and it is stamped
    /// before the round rather than latched after one.
    fn ensure_opening_salary(
        country: &mut Country,
        neg_id: u32,
        neg_data: &NegotiationData,
        date: NaiveDate,
    ) -> Option<u32> {
        if let Some(wage) = neg_data.offered_annual_wage.filter(|w| *w > 0) {
            return Some(wage);
        }
        if neg_data.is_loan {
            // A loan tables no new wage at all — the borrower picks up a
            // share of the deal he already has, and `wage_power_for`
            // reads that directly. Stamping one here would write a salary
            // into the personal-terms package and install it on the loan
            // contract.
            return None;
        }
        let wage = (Self::buyer_level_wage(country, neg_data, date)? as f64).max(1.0) as u32;
        if let Some(negotiation) = country.transfer_market.negotiations.get_mut(&neg_id) {
            negotiation.open_salary_at(wage);
        }
        Some(wage)
    }

    /// [`BuyerLevelWage`] for the shirt the buyer is promising. `None`
    /// when the player is not reachable from this country — a cross-border
    /// deal, which always stages its wage at creation anyway.
    fn buyer_level_wage(
        country: &Country,
        neg_data: &NegotiationData,
        date: NaiveDate,
    ) -> Option<u32> {
        let player = CountryRoster::find(country, neg_data.player_id)?;
        let promised = neg_data
            .personal_terms
            .as_ref()
            .and_then(|t| t.squad_status_promise);
        Some(BuyerLevelWage::evaluate(
            player,
            neg_data.player_age,
            neg_data.buying_rep,
            neg_data.buying_league_reputation,
            promised,
            AbilityEstimator::level_on(player, date),
        ))
    }

    fn wage_power_for(
        country: &Country,
        neg_id: u32,
        neg_data: &NegotiationData,
        offer: &OfferView,
    ) -> Option<WagePower> {
        let buyer = country
            .clubs
            .iter()
            .find(|c| c.id == neg_data.buying_club_id)?;
        // One lookup: the negotiation being resolved is the one whose id
        // was passed in, and scanning the map by (player, buyer) twice
        // found exactly the same row.
        let negotiation = country.transfer_market.negotiations.get(&neg_id);
        // The buyer's own LEVEL is where it opened, not where the last
        // round left it: its power is a stretch on that figure, and
        // re-anchoring on the raised offer would let the ceiling chase the
        // offer up its own ladder.
        let level_wage = negotiation
            .and_then(|n| n.opening_salary)
            .map(|w| w as f64)
            .unwrap_or(offer.offered_wage)
            .max(1.0);
        // A loan draws the parent's wage, not a fresh salary: an owner's
        // subsidy has no business raising one, so a borrower's power is
        // exactly what it already offered.
        if neg_data.is_loan {
            return Some(WagePower {
                level_wage,
                ceiling: level_wage,
                owner_subsidy: 0.0,
                wage_headroom: 0.0,
            });
        }
        // An unbriefed approach is COVER, not an upgrade. Defaulting to B
        // handed the second-largest envelope to every deal that had never
        // been through the planner.
        let tier = negotiation
            .and_then(|n| n.brief_tier)
            .unwrap_or(BriefTier::C);
        let reserved =
            OwnerEnvelopeReservations::open(country, neg_data.buying_club_id, tier, neg_id);
        let pending = ClubView::incoming_payroll(country, buyer.id, neg_data.player_id);
        Some(WagePower::with_commitments(
            buyer, level_wage, tier, reserved, pending,
        ))
    }

    fn check_future_medical(
        country: &mut Country,
        id: u32,
        deal: &NegotiationData,
        date: NaiveDate,
        outcomes: &mut NegotiationOutcomes,
    ) {
        let Some(n) = country.transfer_market.negotiations.get_mut(&id) else {
            return;
        };
        let Some(p) = n.after_loan.as_deref_mut() else {
            return;
        };
        if p.state != PurchaseState::Negotiating {
            return;
        }
        let open = TransferWindowManager::for_country(country.id, &country.code, date)
            .is_agreement_window_open(country.id, date);
        if !open || date > p.deadline {
            n.reject_with_reason(NegotiationRejectionReason::WindowClosed);
        } else if FloatUtils::random(0.0, 100.0) < if p.injured { 8.0 } else { 1.0 } {
            Self::medical_failed(country, deal, id, outcomes);
        } else {
            p.state = PurchaseState::Cleared;
        }
    }

    fn resolve_medical(
        country: &mut Country,
        country_id: u32,
        neg_id: u32,
        neg_data: &NegotiationData,
        date: NaiveDate,
        summary: &mut TransferActivitySummary,
        outcomes: &mut NegotiationOutcomes,
    ) {
        if neg_data.after_loan.is_some() {
            Self::check_future_medical(country, neg_id, neg_data, date, outcomes);
            return;
        }
        let is_foreign = neg_data.selling_country_id.is_some();
        // A staged free-agent negotiation for a player in the global
        // pool — there is no selling club (id 0) and the player isn't
        // on any roster in this country, so the at-club verification
        // and the club-to-club execution path don't apply.
        let is_pool_free_agent = !is_foreign && neg_data.selling_club_id == 0;

        // Cross-country route policy: the plausibility evaluator does not
        // run on cross-country negotiations (it operates inside one
        // country's clubs), so a Russia ↔ Ukraine bid that survived the
        // earlier scouting/shortlist filters can still arrive here. Refuse
        // it before the medical roll so a stale negotiation, restored save,
        if !Self::stage_medical(
            country,
            neg_data,
            neg_id,
            date,
            is_foreign,
            is_pool_free_agent,
            outcomes,
        ) {
            return;
        }
        let is_injured = if is_foreign {
            false
        } else {
            CountryRoster::find(country, neg_data.player_id)
                .map(|p| p.player_attributes.is_injured)
                .unwrap_or(false)
        };
        let fail_chance = if is_injured { 8.0 } else { 1.0 };
        let roll = FloatUtils::random(0.0, 100.0);

        if roll >= fail_chance {
            Self::medical_passed(
                country,
                country_id,
                neg_data,
                neg_id,
                date,
                summary,
                is_foreign,
                is_pool_free_agent,
                outcomes,
            );
        } else {
            Self::medical_failed(country, neg_data, neg_id, outcomes);
        }
    }

    pub(crate) fn calculate_player_importance(
        country: &Country,
        player_id: u32,
        club_id: u32,
    ) -> f32 {
        if let Some(club) = country.clubs.iter().find(|c| c.id == club_id) {
            if club.teams.teams.is_empty() {
                return 0.5;
            }
            let team = &club.teams.teams[0];
            let players = &team.players.players;
            if players.is_empty() {
                return 0.5;
            }

            let avg_ability: f32 = players
                .iter()
                .map(|p| p.player_attributes.current_ability as f32)
                .sum::<f32>()
                / players.len() as f32;

            if let Some(player) = players.iter().find(|p| p.id == player_id) {
                let ability = player.player_attributes.current_ability as f32;
                let ratio = (ability - avg_ability) / avg_ability.max(1.0);
                let status_bonus = match &player.contract {
                    Some(c) => match c.squad_status {
                        PlayerSquadStatus::KeyPlayer => 0.3,
                        PlayerSquadStatus::FirstTeamRegular => 0.15,
                        _ => 0.0,
                    },
                    None => 0.0,
                };
                (ratio * 0.5 + 0.5 + status_bonus).clamp(0.0, 1.0)
            } else {
                0.5
            }
        } else {
            0.5
        }
    }

    pub(crate) fn reopen_listing_for_player(country: &mut Country, player_id: u32) {
        country
            .transfer_market
            .reopen_listing_if_no_active_bids(player_id);
    }

    /// True when the offer amount meets a release clause on the player's
    /// current contract. Caller must only consult this for domestic
    /// transfers — we don't carry the foreign contract into NegotiationData.
    fn clause_triggers_sale(country: &Country, neg_data: &NegotiationData) -> bool {
        let player = match CountryRoster::find(country, neg_data.player_id) {
            Some(p) => p,
            None => return false,
        };
        let contract = match player.contract.as_ref() {
            Some(c) => c,
            None => return false,
        };
        // Buyer is foreign to the selling club when the negotiation was
        // cross-country to start with — that's captured by selling_country_id
        // being Some. Domestic negotiations resolve within this country.
        let buyer_is_foreign = neg_data.selling_country_id.is_some();
        contract
            .release_clause_triggered(neg_data.offer_amount, buyer_is_foreign)
            .is_some()
    }

    /// Age in days of the seller's own genuine permanent listing for this
    /// negotiation's player — `None` when the club never advertised him.
    /// Reads `Available` and `InNegotiation` rows alike: the clock is the
    /// listing, not the bid currently riding on it.
    fn seller_listing_age_days(
        country: &Country,
        neg_data: &NegotiationData,
        date: NaiveDate,
    ) -> Option<i64> {
        country
            .transfer_market
            .listings
            .open()
            .filter(|l| {
                l.player_id == neg_data.player_id
                    && l.club_id == neg_data.selling_club_id
                    && l.listing_type == TransferListingType::Transfer
                    && l.origin.is_genuine_sale()
            })
            .map(|l| (date - l.listed_date).num_days().max(0))
            .max()
    }

    /// The gate's reading of the current negotiation, from the live records.
    /// `None` for cross-country deals (we don't carry the selling-side
    /// context here) or when the buying / selling club / player can't be
    /// located in this country.
    fn plausibility_for(
        country: &Country,
        neg_data: &NegotiationData,
        date: NaiveDate,
    ) -> Option<TransferMoveAssessment> {
        if neg_data.after_loan.is_some() {
            return None;
        }
        if neg_data.selling_country_id.is_some() {
            return None;
        }
        let buyer = country
            .clubs
            .iter()
            .find(|c| c.id == neg_data.buying_club_id)?;
        let seller = country
            .clubs
            .iter()
            .find(|c| c.id == neg_data.selling_club_id)?;
        let player = CountryRoster::find(country, neg_data.player_id)?;
        let target = PlayerSummaryBuilder::one(country, seller, player, date)?;
        Some(TransferMovePlausibility::read(
            &Suitor::of(country, buyer, date),
            &target,
            MoveTerms::for_player(
                player,
                buyer,
                date,
                neg_data.is_loan,
                neg_data.is_unsolicited,
                neg_data.asking_price.max(neg_data.offer_amount),
            ),
            // One country: the move has no geography to price.
            &MarketMap::default(),
        ))
    }

    /// Country-aware variant of [`Self::deadline_urgency`]. Reads the
    /// country code to pick the right calendar so e.g. an MLS-style or
    /// southern-hemisphere window's deadline registers correctly.
    /// Callers in the country-result transfer flow have a `&Country` in
    /// scope and prefer this.
    pub(crate) fn deadline_urgency_for(country: &Country, date: NaiveDate) -> f32 {
        let mgr = TransferWindowManager::for_country(country.id, &country.code, date);
        Self::deadline_urgency_from_manager(&mgr, country.id, date)
    }

    /// How close are we to the transfer window slamming shut? 0 when at
    /// least two weeks remain; ramps linearly to 1.0 on deadline day.
    /// Used to push both sides toward a deal instead of letting stale
    /// negotiations age into the expiry rejection. Falls back to default
    /// European windows when only the id is known. The country-aware
    /// variant `deadline_urgency_for` is preferred when a `&Country`
    /// reference is in scope.
    #[allow(dead_code)]
    pub(crate) fn deadline_urgency(country_id: u32, date: NaiveDate) -> f32 {
        let mgr = TransferWindowManager::new();
        Self::deadline_urgency_from_manager(&mgr, country_id, date)
    }

    fn deadline_urgency_from_manager(
        mgr: &TransferWindowManager,
        country_id: u32,
        date: NaiveDate,
    ) -> f32 {
        let (_, end) = match mgr.current_window_dates(country_id, date) {
            Some(w) => w,
            None => return 0.0,
        };
        let days_left = (end - date).num_days();
        if days_left >= 14 {
            0.0
        } else if days_left <= 1 {
            1.0
        } else {
            1.0 - (days_left as f32 - 1.0) / 13.0
        }
    }

    /// Where the seller stands: his floor, his reservation multiple, and what
    /// the fee on the table is as a fraction of what he asked.
    fn seller_position(
        country: &Country,
        neg_data: &NegotiationData,
        round: u8,
        date: NaiveDate,
    ) -> SellerPosition {
        // Absolute seller fee floor. The seller never ACCEPTS a bid below it
        // — but a below-floor bid mid-rounds is not an instant walk-away
        // either: the escalation path below steers the buyer's target up to
        // the floor, and only the FINAL round terminally rejects a bid that
        // still falls short. A triggered release clause above already
        // short-circuited, so a forced sale is never blocked.
        let floor = SellerFeeFloor::for_permanent(country, neg_data, date);
        let below_floor = floor
            .as_ref()
            .map(|f| neg_data.offer_amount < f.min_fee)
            .unwrap_or(false);

        // Peeked (not reserved) buyer transfer budget, so an escalation the
        // buyer could never fund fails fast here instead of collapsing at
        // the medical after weeks of sim time and a held shortlist slot.
        let buyer_transfer_budget =
            ClubView::available_upfront(country, neg_data.buying_club_id, neg_data.player_id);

        let ratio = if neg_data.asking_price > 0.0 {
            neg_data.offer_amount / neg_data.asking_price
        } else {
            1.0
        };
        let ratio = neg_data
            .foreign_seller_cover
            .and_then(|c| c.fair_ratio)
            .unwrap_or(ratio);
        let mut seller_reservation = if neg_data.player_is_available {
            0.82
        } else {
            1.08
        };

        // For domestic transfers, check player importance. Important players
        // require a real premium; depth players and listed players can move
        // closer to asking.
        let importance = if neg_data.is_loan {
            // A rental releases wages and returns the registration. The parent
            // already weighed losing his services when agreeing to lend.
            0.0
        } else if neg_data.selling_country_id.is_none() {
            NegotiationPass::calculate_player_importance(
                country,
                neg_data.player_id,
                neg_data.selling_club_id,
            )
        } else {
            // Foreign: use the seller-side importance captured at creation
            // (the seller's roster lives abroad and can't be read here), so a
            // key foreign player commands the same premium a domestic one
            // would — not a flat mid-range constant that made foreign deals
            // systematically easier and cheaper to force through.
            neg_data.foreign_seller_importance.unwrap_or(0.55)
        };
        seller_reservation += (importance as f64) * 0.28;

        if let Some(selling_club) = country
            .clubs
            .iter()
            .find(|c| c.id == neg_data.selling_club_id)
            && selling_club.finance.balance.balance < 0
        {
            seller_reservation -= 0.12;
        }

        // A long-unsold genuine listing erodes the seller's stance on the
        // same clock as `SellerFeeFloor::erode_for_listing_age`: with every
        // unsold month the club wants the wage off the books more than it
        // wants a premium, so its acceptance band walks down toward the
        // (itself eroding) absolute fee floor instead of holding a price
        // the market has already refused for half a season.
        if !neg_data.is_loan
            && let Some(days_listed) =
                NegotiationPass::seller_listing_age_days(country, neg_data, date)
        {
            let t = (days_listed as f64 / SellerFeeFloor::FLOOR_EROSION_DAYS).clamp(0.0, 1.0);
            seller_reservation -= t * 0.20;
        }

        let urgency = NegotiationPass::deadline_urgency_for(country, date) as f64;
        if urgency > 0.0 && importance < 0.75 {
            seller_reservation -= urgency * 0.10;
        }

        let rep_diff = neg_data.buying_rep - neg_data.selling_rep;
        if rep_diff > 0.15 {
            // A clearly bigger suitor erodes the seller's leverage — the
            // wider the reputation gap, the less a small club can hold a
            // coveted player. This was previously cut off entirely for key
            // men (importance >= 0.85), which left a small club's star
            // unsellable to any giant; now the discount is softened at high
            // importance, not removed, so the standout-at-a-minnow → giant
            // move can actually clear the reservation.
            let gap = ((rep_diff - 0.15) * 0.20).min(0.11) as f64;
            let softener = if importance < 0.85 { 1.0 } else { 0.5 };
            seller_reservation -= (0.04 + gap) * softener;
        }

        if neg_data.selling_country_id.is_none()
            && NegotiationPass::seller_views_buyer_as_rival(
                country,
                neg_data.selling_club_id,
                neg_data.buying_club_id,
            )
        {
            seller_reservation += 0.18;
        }

        // A seller who stays at the table softens across rounds — real
        // negotiations converge from BOTH sides, not just the buyer bidding
        // up. Only the premium ABOVE asking concedes (never below 1.0, so the
        // absolute floor is still owned by `SellerFeeFloor`), and an already
        // available player (reservation <= 1.0) is untouched. Without this the
        // buyer's escalation could never meet a coveted player's static
        // premium and every such deal timed out in the sub-acceptance band.
        if round > 1 && seller_reservation > 1.0 {
            let concession = 0.05 * (round.saturating_sub(1) as f64);
            seller_reservation = (seller_reservation - concession).max(1.0);
        }

        // What the fee does to the seller's year. A club holds out for a
        // premium over asking because it does not need the money; one being
        // offered a large fraction of its annual revenue does. The second
        // term is the wage ceiling: a solvent club already at its wage
        // budget banks the fee AND frees the shirt, so it holds out less
        // for its highest earners. Neither eases the absolute
        // `SellerFeeFloor` — that still refuses the acceptance below, and
        // the clamp keeps the reservation in the same band it always had.
        let windfall = NegotiationPass::seller_windfall(country, neg_data, date);
        seller_reservation -= windfall.reservation_ease();
        // …and what the seller's own books say. A club that must shed
        // wages holds out for no premium at all; the absolute floor below
        // still stops a fire sale from becoming a giveaway.
        seller_reservation -= NegotiationPass::seller_fire_sale_pressure(country, neg_data) as f64
            * NegotiationPass::FIRE_SALE_RESERVATION_EASE;

        // Can the seller replace him with the money? A fee is only worth
        // taking if it buys a successor, and a club with nobody on its own
        // board to spend it on holds out — harder the later in the window it
        // gets, because a sale it cannot reinvest is a hole it carries all
        // season. This is also one of the two things that bound the drain:
        // without it, a buyer whose marginal dollar is worth a third of the
        // seller's could strip an exporting league bare.
        //
        // Foreign sellers live in another country's borrow and their board
        // cannot be read from here, so the term is simply absent for them —
        // it never invents a premium it cannot justify.
        //
        // Absent too for a player the club has ALREADY decided to move on:
        // listed, asking to leave, not needed, or quietly marketed on its own
        // ledger. Holding out for a successor is what a club does when it is
        // asked for a man it wants to keep; a decision to sell is a decision
        // that the hole is acceptable. The first census applied the term to

        SellerPosition {
            ratio,
            reservation: seller_reservation,
            below_floor,
            importance,
            windfall,
            floor,
            urgency,
            buyer_transfer_budget,
        }
    }

    /// He said yes. Stamp the agreement, move the negotiation on, and file
    /// the story beats that tell a live market from a procurement queue.
    fn seller_accepts(
        country: &mut Country,
        neg_data: &NegotiationData,
        neg_id: u32,
        date: NaiveDate,
        auction: &AuctionState,
        deadline: &DeadlineWindow,
        outcomes: &mut NegotiationOutcomes,
    ) {
        // Story counters: the beats that tell a live market from a
        // procurement queue. Diagnostics only — a layer whose counter
        // stays at zero has not landed, whatever the move totals say.
        if !neg_data.is_loan {
            let marketed = country
                .clubs
                .iter()
                .find(|c| c.id == neg_data.selling_club_id)
                .map(|c| c.transfer_plan.is_marketed(neg_data.player_id))
                .unwrap_or(false);
            let story = &mut country.transfer_market.story;
            if auction.is_contested() {
                story.contested_agreements += 1;
            }
            if deadline.is_deadline_week() {
                story.deadline_agreements += 1;
            }
            if marketed {
                story.sell_list_conversions += 1;
            }
        }
        let Some(talk) = country.transfer_market.negotiations.get(&neg_id) else {
            return;
        };
        let reply = talk.personal_reply(date);
        if Self::halt_loan_round(country, neg_data, neg_id, date, reply, LoanPhase::Club) {
            return;
        }
        if let Some(negotiation) = country.transfer_market.negotiations.get_mut(&neg_id) {
            negotiation.invite_player(date, reply);
        }
        // Fee agreed — the single biggest formerly-silent beat: the
        // clubs have shaken hands and personal terms open. The `Bid`
        // badge makes the accepted bid visible AND lets match
        // selection start protecting a near-sold asset.
        NegotiationPass::notify_player_stage(
            country,
            outcomes,
            neg_data,
            TransferInterestStage::NegotiationsOpened,
            TransferInterestSource::ClubBriefing,
            false,
        );
        NegotiationPass::set_saga_status(country, neg_data, PlayerStatusType::Bid, date);
    }

    /// He said no, but there are rounds left. The buyer closes 45% of the
    /// remaining gap per round at the start of the window, up to ~70% in the
    /// final panic days, and the previous offer is archived so the history
    /// says who bid what, when.
    fn buyer_counters(
        country: &mut Country,
        neg_data: &NegotiationData,
        neg_id: u32,
        date: NaiveDate,
        seller_reservation: f64,
        floor: Option<&SellerFloorVerdict>,
        auction: &AuctionState,
        deadline: &DeadlineWindow,
        urgency: f64,
        buyer_transfer_budget: Option<f64>,
        outcomes: &mut NegotiationOutcomes,
    ) {
        let Some((target, exception, doctrine_blocked)) = Self::counter_target(
            country,
            neg_data,
            neg_id,
            seller_reservation,
            floor,
            auction,
            deadline,
        ) else {
            return;
        };

        let mut buyer_walks = false;
        if let Some(negotiation) = country.transfer_market.negotiations.get_mut(&neg_id) {
            let escalation = 0.45 + urgency * 0.25;
            let current_amount = negotiation.current_offer.base_fee.amount;
            let mut target_amount = FormattingUtils::round_fee(
                current_amount + (target - current_amount).max(0.0) * escalation,
            );
            // A rounded raise can cross the borrower's valuation even when
            // the target fitted. Instalments split this guaranteed fee below.
            if let Some(purchase) = &negotiation.after_loan
                && purchase.id.spell.borrower == negotiation.buying_club_id
                && let Some(limit) = negotiation.buyer_ceiling_fee
            {
                target_amount = target_amount.min(limit);
            }
            let new_amount = Self::funded_counter(
                target_amount,
                buyer_transfer_budget,
                neg_data.is_loan || neg_data.selling_country_id.is_some(),
                &negotiation.current_offer.clauses,
            );
            let budget_blocked = new_amount < target_amount;
            if (budget_blocked || doctrine_blocked) && new_amount <= current_amount {
                buyer_walks = true;
            } else {
                let mut escalated = negotiation.current_offer.clone();
                escalated.base_fee.amount = new_amount.max(current_amount);
                escalated.offered_date = date;
                negotiation.counter_offer(escalated);
                negotiation.advance_club_negotiation_round(date);
            }
        }

        if let Some(fee) = exception
            && let Some(buyer) = country
                .clubs
                .iter_mut()
                .find(|club| club.id == neg_data.buying_club_id)
        {
            buyer.record_affair(
                ClubAffair::TransferExceptionApproved {
                    player_id: neg_data.player_id,
                    fee: fee as i64,
                },
                date,
            );
        }
        if buyer_walks {
            Self::finish_buyer_walk_away(country, neg_data, neg_id, outcomes);
        }
    }

    fn funded_counter(
        target: f64,
        available: Option<f64>,
        settles_upfront: bool,
        clauses: &[TransferClause],
    ) -> f64 {
        let Some(cash) = available else {
            return target;
        };
        let upfront = TransferClause::upfront_after_installments(target, settles_upfront, clauses);
        target - (upfront - cash).max(0.0)
    }

    fn counter_target(
        country: &mut Country,
        neg_data: &NegotiationData,
        neg_id: u32,
        seller_reservation: f64,
        floor: Option<&SellerFloorVerdict>,
        auction: &AuctionState,
        deadline: &DeadlineWindow,
    ) -> Option<(f64, Option<f64>, bool)> {
        let listing_matches_deal_type = country
            .transfer_market
            .negotiations
            .get(&neg_id)
            .and_then(|negotiation| {
                country
                    .transfer_market
                    .listings
                    .get(negotiation.listing_id as usize)
            })
            .map(|listing| {
                if neg_data.is_loan {
                    listing.listing_type == TransferListingType::Loan
                } else {
                    listing.listing_type != TransferListingType::Loan
                }
            })
            .unwrap_or(true);

        let negotiation = country.transfer_market.negotiations.get_mut(&neg_id)?;
        let reservation_mult = seller_reservation.clamp(1.0, 1.55);
        let mut target = if neg_data.asking_price > 0.0 && listing_matches_deal_type {
            neg_data.asking_price * reservation_mult
        } else {
            negotiation.current_offer.base_fee.amount * 1.15
        };
        if let Some(floor) = floor {
            target = target.max(floor.min_fee);
        }
        if auction.is_contested() {
            target = target.max(auction.floor());
        }
        let tier = negotiation.brief_tier.unwrap_or(BriefTier::B);
        let premium = deadline.premium_for(tier, true);
        if premium > 0.0 && neg_data.asking_price > 0.0 {
            target += neg_data.asking_price * premium;
        }

        let mut doctrine_blocked = false;
        let mut exception = None;
        if let Some(approved) = negotiation.approved_fee
            && target > approved
            && negotiation.rehearings == 0
        {
            negotiation.rehearings = 1;
            exception = Some(target.min(negotiation.buyer_ceiling_fee.unwrap_or(target)));
        }
        if let Some(ceiling) = negotiation.buyer_ceiling_fee
            && target > ceiling
        {
            target = ceiling;
            doctrine_blocked = true;
        }
        Some((target, exception, doctrine_blocked))
    }

    fn finish_buyer_walk_away(
        country: &mut Country,
        neg_data: &NegotiationData,
        neg_id: u32,
        outcomes: &mut NegotiationOutcomes,
    ) {
        if let Some(negotiation) = country.transfer_market.negotiations.get_mut(&neg_id) {
            negotiation.borrower_walked = neg_data.is_loan;
            negotiation.reject_with_reason(NegotiationRejectionReason::AskingPriceTooHigh);
        }
        NegotiationPass::reopen_listing_for_player(country, neg_data.player_id);
        NegotiationPass::notify_player_stage(
            country,
            outcomes,
            neg_data,
            TransferInterestStage::InterestCooled,
            TransferInterestSource::ClubBriefing,
            false,
        );
        ApproachPass::on_negotiation_resolved(
            country,
            neg_data.buying_club_id,
            neg_data.player_id,
            false,
        );
    }

    /// He said no. Record the rejection, remember the interest it proves,
    /// and let the buyer's shortlist move on.
    /// He is not for sale this window: the club has nobody to replace him
    /// and no time to find somebody. The player hears the club turned the
    /// approach down, which is what the club's desk reads when it
    /// prepares for the buyer's return.
    fn seller_declines_for_the_window(
        country: &mut Country,
        neg_data: &NegotiationData,
        neg_id: u32,
        outcomes: &mut NegotiationOutcomes,
    ) {
        if let Some(negotiation) = country.transfer_market.negotiations.get_mut(&neg_id) {
            negotiation.reject_with_reason(NegotiationRejectionReason::PlayerTooImportant);
        }
        NegotiationPass::notify_player_stage(
            country,
            outcomes,
            neg_data,
            TransferInterestStage::BidRejected,
            TransferInterestSource::RejectedBid,
            true,
        );
        ApproachPass::on_negotiation_resolved(
            country,
            neg_data.buying_club_id,
            neg_data.player_id,
            false,
        );
    }

    /// What the buyer has banked this window, against the price.
    fn fresh_income_lift(country: &Country, neg_data: &NegotiationData) -> f64 {
        let Some(buyer) = country
            .clubs
            .iter()
            .find(|c| c.id == neg_data.buying_club_id)
        else {
            return 0.0;
        };
        FreshIncome::lift(
            buyer.transfer_plan.fees_received_this_window,
            neg_data.asking_price,
            buyer.transfer_plan.vacancies.iter().any(|v| v.read),
        )
    }

    fn seller_rejects(
        country: &mut Country,
        neg_data: &NegotiationData,
        neg_id: u32,
        floor: Option<&SellerFloorVerdict>,
        outcomes: &mut NegotiationOutcomes,
    ) {
        // Final round: a bid still under the seller's absolute floor is
        // rejected with the floor's own reason (PlayerTooImportant for a
        // core man), everything else as a plain price failure.
        let reason = floor
            .as_ref()
            .filter(|f| neg_data.offer_amount < f.min_fee)
            .map(|f| f.reason.clone())
            .unwrap_or(NegotiationRejectionReason::AskingPriceTooHigh);
        if let Some(negotiation) = country.transfer_market.negotiations.get_mut(&neg_id) {
            negotiation.reject_with_reason(reason);
        }
        NegotiationPass::reopen_listing_for_player(country, neg_data.player_id);
        // Final-round rejection — the buying club really did pursue
        // and the selling club still said no. Routed through the
        // structured interest funnel so the headline can name the
        // interested club and surface the player's reaction
        // (frustrated / contract-leverage / loyal).
        NegotiationPass::notify_player_stage(
            country,
            outcomes,
            neg_data,
            TransferInterestStage::BidRejected,
            TransferInterestSource::RejectedBid,
            true,
        );
        ApproachPass::on_negotiation_resolved(
            country,
            neg_data.buying_club_id,
            neg_data.player_id,
            false,
        );
    }

    /// Everything the medical needs settled before the roll: the foreign
    /// arrival's paperwork, the pool free agent's provenance, and the
    /// saga beats a medical booking is owed. Returns whether the move may
    /// still go to the medical — a refused one must not be rolled, and
    /// must never be accepted.
    fn available_for_medical(
        country: &Country,
        neg_data: &NegotiationData,
        outcomes: &NegotiationOutcomes,
        is_foreign: bool,
        is_pool_free_agent: bool,
    ) -> bool {
        if is_foreign {
            !outcomes
                .deferred
                .iter()
                .any(|d| d.player_id == neg_data.player_id)
        } else if is_pool_free_agent {
            // Pool membership can't be verified from country scope —
            // first-come-first-served dedup happens at execution time
            // in `execute_global_free_agent_signing`. Only guard
            // against a second pool signing staged this same tick.
            !outcomes
                .free_agent_signings
                .iter()
                .any(|s| s.player_id == neg_data.player_id)
        } else {
            country
                .clubs
                .iter()
                .find(|c| c.id == neg_data.selling_club_id)
                .map(|c| c.teams.contains_player(neg_data.player_id))
                .unwrap_or(false)
        }
    }

    fn stage_medical(
        country: &mut Country,
        neg_data: &NegotiationData,
        neg_id: u32,
        date: NaiveDate,
        is_foreign: bool,
        is_pool_free_agent: bool,
        outcomes: &mut NegotiationOutcomes,
    ) -> bool {
        if Self::medical_route_blocked(country, neg_data, neg_id, date, is_foreign, outcomes) {
            return false;
        }

        // Verify the player is still at the selling club (domestic) or not
        // already claimed by another deferred transfer (foreign).
        if !Self::available_for_medical(country, neg_data, outcomes, is_foreign, is_pool_free_agent)
        {
            Self::reject_unavailable_player(
                country,
                neg_data,
                neg_id,
                is_foreign,
                is_pool_free_agent,
            );
            return false;
        }

        if Self::halt_loan_round(country, neg_data, neg_id, date, date, LoanPhase::Medical) {
            return false;
        }
        if Self::arrival_no_longer_wanted(country, neg_data, neg_id, date) {
            Self::withdraw_arrival(country, neg_id, neg_data);
            return false;
        }

        true
    }

    /// A country-pair route that closed between agreement and registration:
    /// reject the negotiation and record the move as a real collapse.
    fn medical_route_blocked(
        country: &mut Country,
        neg_data: &NegotiationData,
        neg_id: u32,
        date: NaiveDate,
        is_foreign: bool,
        outcomes: &mut NegotiationOutcomes,
    ) -> bool {
        if !is_foreign
            || !TransferRoutePolicy::is_blocked(&neg_data.selling_country_code, &country.code, date)
        {
            return false;
        }

        if let Some(negotiation) = country.transfer_market.negotiations.get_mut(&neg_id) {
            negotiation.reject_with_reason(NegotiationRejectionReason::CountryPairRouteBlocked);
        }
        // An agreed move refused at the registration desk — the player had
        // said yes; the collapse is a real story beat.
        NegotiationPass::notify_player_stage(
            country,
            outcomes,
            neg_data,
            TransferInterestStage::MoveCollapsed,
            TransferInterestSource::ClubBriefing,
            false,
        );
        Self::resolved_without_deal(country, neg_data);
        true
    }

    /// The seller no longer holds the player (domestic) or somebody else has
    /// already claimed him (foreign). Reject and, for a domestic non-pool
    /// move, put the listing back on the market.
    fn reject_unavailable_player(
        country: &mut Country,
        neg_data: &NegotiationData,
        neg_id: u32,
        is_foreign: bool,
        is_pool_free_agent: bool,
    ) {
        if let Some(negotiation) = country.transfer_market.negotiations.get_mut(&neg_id) {
            negotiation.reject_with_reason(NegotiationRejectionReason::SellerRefusedToNegotiate);
        }
        if !is_foreign && !is_pool_free_agent {
            NegotiationPass::reopen_listing_for_player(country, neg_data.player_id);
        }
        Self::resolved_without_deal(country, neg_data);
    }

    /// Tell the approach pipeline that the negotiation ended without a deal.
    fn resolved_without_deal(country: &mut Country, neg_data: &NegotiationData) {
        ApproachPass::on_negotiation_resolved(
            country,
            neg_data.buying_club_id,
            neg_data.player_id,
            false,
        );
    }

    /// Personal assent is followed by a one-day medical. Use the actual reply
    /// timer once the clubs agree, without drawing a second time for the audit.
    fn halt_loan_round(
        country: &mut Country,
        data: &NegotiationData,
        id: u32,
        date: NaiveDate,
        reply: NaiveDate,
        phase: LoanPhase,
    ) -> bool {
        if !data.is_loan {
            return false;
        }
        let Some(n) = country.transfer_market.negotiations.get(&id) else {
            return false;
        };
        let delivery = if phase == LoanPhase::Medical {
            date
        } else {
            reply.succ_opt().unwrap_or(NaiveDate::MAX)
        };
        let source = n.selling_country_id.is_none().then_some(&*country);
        let review = LoanReview::read(country, n, date, delivery, phase, source);
        review.record();
        if TransferNegotiation::reoffer_minutes(country, review) {
            return true;
        }
        let Some((check, _, _)) = review.veto() else {
            return false;
        };
        LoanLook::settlement(
            date,
            country.id,
            id,
            review.player,
            review.owner,
            review.buyer,
            check,
        );
        if let Some(n) = country.transfer_market.negotiations.get_mut(&id) {
            n.reject_with_reason(NegotiationRejectionReason::SquadNoLongerNeedsHim);
        }
        Self::reopen_listing_for_player(country, data.player_id);
        if data.selling_country_id.is_none() {
            Self::clear_saga_statuses(country, id, data.player_id);
        }
        Self::resolved_without_deal(country, data);
        true
    }

    /// Whether the staged arrival has become pointless in the days since the
    /// club agreed: the slot filled up, the promised role was withdrawn, the
    /// prospect projection closed, or the medical advice no longer holds.
    fn arrival_no_longer_wanted(
        country: &Country,
        neg_data: &NegotiationData,
        neg_id: u32,
        date: NaiveDate,
    ) -> bool {
        // A staged free-agent pursuit completes days after the club decided on
        // him. If it has filled the position since, the man would arrive
        // surplus — it walks away, as it would never have staged the offer
        // against today's squad.
        let arrival = country
            .transfer_market
            .negotiations
            .get(&neg_id)
            .and_then(|n| n.free_agent_arrival);
        let registration = SquadRegistrationLimits::new(country.id, &country.regulations);
        let now_surplus = arrival.is_some_and(|arrival| {
            country
                .clubs
                .iter()
                .find(|c| c.id == neg_data.buying_club_id)
                .is_some_and(|buyer| {
                    arrival.lands_surplus_in(&SquadFitSnapshot::build(
                        buyer,
                        arrival.group,
                        date,
                        registration,
                    ))
                })
        });
        let role_withdrawn = !neg_data.is_loan
            && neg_data.personal_terms.as_ref().is_some_and(|terms| {
                (terms.bridge.is_some() || terms.squad_status_promise.is_some())
                    && !ArrivalProjection::still_offered(
                        country,
                        neg_data.buying_club_id,
                        terms,
                        date,
                    )
            });
        let project_closed = country
            .transfer_market
            .negotiations
            .get(&neg_id)
            .is_some_and(|talk| {
                let offer = &talk.current_offer;
                talk.mandate
                    .filter(|m| m.prospect_appraisal.is_some())
                    .is_some_and(|m| {
                        offer
                            .personal_terms
                            .as_ref()
                            .and_then(|t| t.arrival_assessment)
                            .is_some_and(|candidate| {
                                !ArrivalProjection::supports_prospect(
                                    country, candidate, offer, &m, date,
                                )
                            })
                    })
            });

        now_surplus
            || role_withdrawn
            || project_closed
            || !AdviceReport::still_agreed(country, neg_id, date)
    }

    /// He passed it. Execute the move    /// beat the arrival is owed.
    fn medical_passed(
        country: &mut Country,
        country_id: u32,
        neg_data: &NegotiationData,
        neg_id: u32,
        date: NaiveDate,
        summary: &mut TransferActivitySummary,
        is_foreign: bool,
        is_pool_free_agent: bool,
        outcomes: &mut NegotiationOutcomes,
    ) {
        if let Some(negotiation) = country.transfer_market.negotiations.get_mut(&neg_id) {
            negotiation.accept();
        }

        // Registration must land inside the window. Negotiations
        // legally survive the close (deals agreed near the deadline
        // finish their paperwork), but a PERMANENT move whose medical
        // resolves after deadline day cannot be registered — it
        // collapses here exactly like a failed medical, instead of
        // registering weeks past the deadline. Loans and free
        // transfers (out-of-contract players) keep their
        // window-independent paths.
        if !is_pool_free_agent && !neg_data.is_loan && !country.transfer_market.transfer_window_open
        {
            let signs_free_agent = country
                .transfer_market
                .negotiations
                .get(&neg_id)
                .and_then(|n| country.transfer_market.listings.get(n.listing_id as usize))
                .map(|l| l.listing_type == TransferListingType::EndOfContract)
                .unwrap_or(false);
            if !signs_free_agent {
                if let Some(negotiation) = country.transfer_market.negotiations.get_mut(&neg_id) {
                    negotiation.reject_with_reason(NegotiationRejectionReason::WindowClosed);
                }
                NegotiationPass::reopen_listing_for_player(country, neg_data.player_id);
                // A fully-agreed deal died at the deadline — the
                // classic deadline-day heartbreak beat.
                NegotiationPass::notify_player_stage(
                    country,
                    outcomes,
                    neg_data,
                    TransferInterestStage::MoveCollapsed,
                    TransferInterestSource::ClubBriefing,
                    false,
                );
                NegotiationPass::clear_saga_statuses(country, neg_id, neg_data.player_id);
                ApproachPass::on_negotiation_resolved(
                    country,
                    neg_data.buying_club_id,
                    neg_data.player_id,
                    false,
                );
                return;
            }
        }

        if neg_data.is_loan {
            LoanLook::settlement(
                date,
                country_id,
                neg_id,
                neg_data.player_id,
                neg_data.selling_club_id,
                neg_data.buying_club_id,
                LoanCheck::Agreed,
            );
        }
        if (neg_data.is_loan && Self::resolved_loan_end(country, neg_data, neg_id, date).is_none())
            || !Self::reserve_registration(country, neg_id, date)
        {
            if neg_data.is_loan {
                LoanLook::settlement(
                    date,
                    country_id,
                    neg_id,
                    neg_data.player_id,
                    neg_data.selling_club_id,
                    neg_data.buying_club_id,
                    LoanCheck::ReservationFailed,
                );
            }
            if let Some(negotiation) = country.transfer_market.negotiations.get_mut(&neg_id) {
                negotiation.reject_with_reason(NegotiationRejectionReason::AskingPriceTooHigh);
            }
            NegotiationPass::reopen_listing_for_player(country, neg_data.player_id);
            // The buyer's money wasn't there at the finish line —
            // an agreed move collapsing on funds.
            NegotiationPass::notify_player_stage(
                country,
                outcomes,
                neg_data,
                TransferInterestStage::MoveCollapsed,
                TransferInterestSource::ClubBriefing,
                false,
            );
            NegotiationPass::clear_saga_statuses(country, neg_id, neg_data.player_id);
            ApproachPass::on_negotiation_resolved(
                country,
                neg_data.buying_club_id,
                neg_data.player_id,
                false,
            );
            return;
        }

        if Self::settle_pool_free_agent(
            country,
            country_id,
            neg_data,
            neg_id,
            is_pool_free_agent,
            outcomes,
        ) {
            return;
        }

        Self::announce_arrival(
            country, country_id, neg_data, neg_id, date, summary, is_foreign, outcomes,
        );
    }

    pub(super) fn reserve_registration(
        country: &mut Country,
        neg_id: u32,
        date: NaiveDate,
    ) -> bool {
        let Some(talk) = country.transfer_market.negotiations.get(&neg_id) else {
            return false;
        };
        if talk.status != NegotiationStatus::Accepted
            || talk.registration_fee.is_some()
            || country.transfer_market.negotiations.values().any(|other| {
                other.player_id == talk.player_id
                    && other.id != neg_id
                    && (other.registration_fee.is_some() || other.delivery_pending())
            })
            || country.transfer_market.registration_listing(talk).is_none()
        {
            return false;
        }
        let wage = if talk.is_loan {
            talk.current_offer
                .personal_terms
                .as_ref()
                .and_then(|terms| terms.borrower_wage)
        } else {
            talk.current_offer
                .resolved_annual_wage()
                .or(talk.offered_salary)
        };
        let term = ArrivalTerm::offer(&talk.current_offer, talk.is_loan, date);
        let upfront = TransferClause::upfront_after_installments(
            talk.current_offer.base_fee.amount,
            talk.is_loan || talk.selling_country_id.is_some(),
            &talk.current_offer.clauses,
        );
        let funded = if talk.is_loan {
            ClubView::can_fund_loan(
                country,
                talk.buying_club_id,
                talk.player_id,
                upfront,
                wage.unwrap_or(0),
                term,
            )
        } else {
            ClubView::can_reserve_offer_during(
                country,
                talk.buying_club_id,
                talk.player_id,
                talk.target_nationality,
                upfront,
                wage.unwrap_or(0),
                term,
                talk.current_offer.youth_team(),
            )
        };
        if !funded {
            return false;
        }
        let Some(buyer) = country
            .clubs
            .iter_mut()
            .find(|club| club.id == talk.buying_club_id)
        else {
            return false;
        };
        if upfront > 0.0 && !buyer.finance.reserve_transfer_budget(upfront) {
            return false;
        }
        buyer.transfer_plan.reserved += upfront;
        country
            .transfer_market
            .negotiations
            .get_mut(&neg_id)
            .expect("reserved negotiation")
            .registration_fee = Some(upfront);
        true
    }

    /// He failed it. The deal dies here, and the interest it proved is
    /// remembered so the buyer does not simply re-open it tomorrow.
    fn medical_failed(
        country: &mut Country,
        neg_data: &NegotiationData,
        neg_id: u32,
        outcomes: &mut NegotiationOutcomes,
    ) {
        if let Some(negotiation) = country.transfer_market.negotiations.get_mut(&neg_id) {
            negotiation.reject_with_reason(NegotiationRejectionReason::MedicalFailed);
        }
        NegotiationPass::reopen_listing_for_player(country, neg_data.player_id);
        // Late-stage collapse — both clubs and the player had agreed
        // and only the medical stood in the way. Routed through the
        // structured signal so the rendered event can name the
        // interested club and the player's reaction (excited /
        // frustrated / contract-leverage).
        NegotiationPass::notify_player_stage(
            country,
            outcomes,
            neg_data,
            TransferInterestStage::MoveCollapsed,
            TransferInterestSource::ConfirmedApproach,
            false,
        );
        NegotiationPass::clear_saga_statuses(country, neg_id, neg_data.player_id);
        ApproachPass::on_negotiation_resolved(
            country,
            neg_data.buying_club_id,
            neg_data.player_id,
            false,
        );
    }

    /// A pool free agent's completion runs in Phase C, so all that happens
    /// here is releasing the rival bids and the listings he leaves behind.
    /// Returns whether he was one — the ordinary move must not also run.
    fn settle_pool_free_agent(
        country: &mut Country,
        country_id: u32,
        neg_data: &NegotiationData,
        neg_id: u32,
        is_pool_free_agent: bool,
        outcomes: &mut NegotiationOutcomes,
    ) -> bool {
        // Pool free agent: completion runs in Phase C through
        // `execute_global_free_agent_signing`, which removes the
        // player from `data.free_agents` and writes the "Free
        // Agent" history row itself — writing one here as well
        // would duplicate it (or leave a phantom row when another
        // country claimed the player first).
        if is_pool_free_agent {
            let reason = country
                .transfer_market
                .negotiations
                .get(&neg_id)
                .map(|n| n.reason.clone())
                .unwrap_or_default();
            outcomes.free_agent_signings.push(GlobalFreeAgentSigning {
                agreed_terms: neg_data.personal_terms.clone(),
                negotiation_id: Some(neg_id),
                player_id: neg_data.player_id,
                player_name: neg_data.player_name.clone(),
                buying_country_id: country_id,
                buying_club_id: neg_data.buying_club_id,
                reason,
                terms: PoolSigningTerms::from_personal(
                    neg_data.personal_terms.as_ref(),
                    neg_data.offered_annual_wage,
                ),
            });
            country
                .transfer_market
                .complete_listings_for_player(neg_data.player_id);
            // Snapshot losing bidders BEFORE the cancel flips them to
            // Rejected — each must release its plan's negotiation
            // slot, or the loser sits frozen at its concurrency cap
            // for the rest of the window.
            let losing_bidders: Vec<u32> = country
                .transfer_market
                .negotiations
                .values()
                .filter(|n| {
                    n.player_id == neg_data.player_id && n.id != neg_id && n.status.is_active()
                })
                .map(|n| n.buying_club_id)
                .collect();
            country
                .transfer_market
                .cancel_negotiations_for_player(neg_data.player_id, neg_id);
            ApproachPass::on_negotiation_resolved(
                country,
                neg_data.buying_club_id,
                neg_data.player_id,
                true,
            );
            for loser in losing_bidders {
                ApproachPass::on_negotiation_resolved(country, loser, neg_data.player_id, false);
            }
            ApproachPass::close_player_interest(
                country,
                neg_data.player_id,
                (!neg_data.is_loan).then_some(neg_data.buying_club_id),
            );
            return true;
        }

        false
    }

    /// The accepted loan's end, resolved once against the buying club's
    /// calendar. `None` for a permanent deal and for a loan whose league
    /// cannot be resolved.
    fn resolved_loan_end(
        country: &Country,
        neg_data: &NegotiationData,
        neg_id: u32,
        date: NaiveDate,
    ) -> Option<NaiveDate> {
        if !neg_data.is_loan {
            return None;
        }
        let league = country.club_league(neg_data.buying_club_id);
        country
            .transfer_market
            .negotiations
            .get(&neg_id)
            .and_then(|negotiation| LoanTerm::from_offer(&negotiation.current_offer, league, date))
            .map(|term| term.end)
    }

    /// The beats an arrival is owed: the names that go on the record, the
    /// bidders who lost him, and the owner's cheque — all read while the
    /// negotiation row `complete_transfer` is about to retire still exists.
    fn announce_arrival(
        country: &mut Country,
        country_id: u32,
        neg_data: &NegotiationData,
        neg_id: u32,
        date: NaiveDate,
        summary: &mut TransferActivitySummary,
        is_foreign: bool,
        outcomes: &mut NegotiationOutcomes,
    ) {
        // Resolve names: domestic from country, foreign from cached names
        let player_name = if is_foreign {
            neg_data.player_name.clone()
        } else {
            CountryRoster::find(country, neg_data.player_id)
                .map(|p| p.full_name.to_string())
                .unwrap_or_default()
        };
        let from_team_name = if is_foreign {
            neg_data.selling_club_name.clone()
        } else {
            country
                .clubs
                .iter()
                .find(|c| c.id == neg_data.selling_club_id)
                .map(|c| c.name.clone())
                .unwrap_or_default()
        };
        let to_team_name = country
            .clubs
            .iter()
            .find(|c| c.id == neg_data.buying_club_id)
            .map(|c| c.name.clone())
            .unwrap_or_default();

        // The loan's term is resolved here, once, against the buying
        // club's calendar; the completed-transfer record and the deferred
        // execution both carry this end.
        let loan_end = Self::resolved_loan_end(country, neg_data, neg_id, date);
        if neg_data.is_loan && loan_end.is_none() {
            return;
        }

        // Snapshot losing bidders BEFORE `complete_transfer` flips
        // their negotiations to Rejected — each must release its
        // plan's negotiation slot (and advance its shortlist), or the
        // loser sits frozen at its concurrency cap for the rest of
        // the window.
        let losing_bidders: Vec<u32> = country
            .transfer_market
            .negotiations
            .values()
            .filter(|n| n.player_id == neg_data.player_id && n.id != neg_id && n.status.is_active())
            .map(|n| n.buying_club_id)
            .collect();

        if let Some(completed) = country.transfer_market.complete_transfer(
            neg_id,
            date,
            player_name,
            from_team_name,
            to_team_name,
            loan_end,
        ) {
            summary.completed_transfers += 1;
            summary.total_fees_exchanged += completed.fee.amount;

            // All execution is deferred to SimulatorData level
            let selling_country_id = neg_data.selling_country_id.unwrap_or(country_id);
            // Reconcile the staged annual wage with the structured
            // personal-terms package: the package's wage is the
            // authoritative one if present (negotiated explicitly),
            // otherwise we fall back to the loose `offered_salary`.
            let agreed_annual_wage = neg_data
                .personal_terms
                .as_ref()
                .and_then(|t| t.annual_wage)
                .or(neg_data.offered_annual_wage);
            let offer_clauses = country
                .transfer_market
                .negotiations
                .get(&neg_id)
                .map(|n| n.current_offer.clauses.clone())
                .unwrap_or_default();
            let mut personal_terms = neg_data.personal_terms.clone();
            if let Some(end) = loan_end {
                personal_terms
                    .get_or_insert_with(PersonalTermsOffer::default)
                    .loan_end = Some(end);
            }
            outcomes.deferred.push(DeferredTransfer {
                negotiation_id: Some(neg_id),
                player_id: neg_data.player_id,
                selling_country_id,
                selling_club_id: neg_data.selling_club_id,
                buying_country_id: country_id,
                buying_club_id: neg_data.buying_club_id,
                fee: neg_data.offer_amount,
                is_loan: neg_data.is_loan,
                agreed_annual_wage,
                buying_league_reputation: neg_data.buying_league_reputation,
                sell_on_percentage: neg_data.sell_on_percentage,
                loan_future_fee: neg_data.loan_future_fee,
                personal_terms,
                offer_clauses,
                mandate: neg_data.mandate,
            });

            ApproachPass::on_negotiation_resolved(
                country,
                neg_data.buying_club_id,
                neg_data.player_id,
                true,
            );
            for loser in losing_bidders {
                ApproachPass::on_negotiation_resolved(country, loser, neg_data.player_id, false);
            }
            ApproachPass::close_player_interest(
                country,
                neg_data.player_id,
                (!neg_data.is_loan).then_some(neg_data.buying_club_id),
            );
        }
    }

    /// Refuse an approach because the selling club treats the player as a
    /// core asset: record the reason, return him to the listing pool and
    /// let the buyer's shortlist move on.
    fn reject_as_player_too_important(
        country: &mut Country,
        neg_id: u32,
        neg_data: &NegotiationData,
    ) {
        if let Some(negotiation) = country.transfer_market.negotiations.get_mut(&neg_id) {
            negotiation.reject_with_reason(NegotiationRejectionReason::PlayerTooImportant);
        }
        NegotiationPass::reopen_listing_for_player(country, neg_data.player_id);
        ApproachPass::on_negotiation_resolved(
            country,
            neg_data.buying_club_id,
            neg_data.player_id,
            false,
        );
    }

    /// A club does not talk about lending a man it would not lend, whatever
    /// the money or the buyer: what a windfall or a bigger stage buys is a
    /// sale. A parent abroad answered at the scan that staged the approach.
    fn will_not_lend(
        country: &mut Country,
        neg_id: u32,
        neg_data: &NegotiationData,
        date: NaiveDate,
    ) -> bool {
        if !neg_data.is_loan || neg_data.selling_country_id.is_some() {
            return false;
        }
        let refused = country
            .clubs
            .iter()
            .find(|c| c.id == neg_data.selling_club_id)
            .zip(CountryRoster::find(country, neg_data.player_id))
            .is_some_and(|(club, player)| {
                !LoanAssetGuard::willingness_for(club, player, date).entertains()
            });
        if !refused {
            return false;
        }
        LoanLook::settlement(
            date,
            country.id,
            neg_id,
            neg_data.player_id,
            neg_data.selling_club_id,
            neg_data.buying_club_id,
            LoanCheck::ParentNeedsPlayer,
        );
        Self::reject_as_player_too_important(country, neg_id, neg_data);
        true
    }

    /// A club that bought this player with a plan will not sell him back out
    /// of the same window — unless it opened the development-loan pathway
    /// itself, in which case loan approaches (only) are welcome.
    fn protects_fresh_signing(
        country: &mut Country,
        neg_id: u32,
        neg_data: &NegotiationData,
        date: NaiveDate,
    ) -> bool {
        // Selling club refuses to negotiate for recently signed players —
        // they bought this player with a plan and won't sell immediately.
        // Check domestic players only (foreign players aren't in this country).
        if neg_data.selling_country_id.is_none() {
            let protected = if neg_data.is_loan {
                country.club(neg_data.selling_club_id).is_none_or(|parent| {
                    PlayerView::find_player_in_club(parent, neg_data.player_id)
                        .is_none_or(|p| LoanAssetGuard::committed(parent, p, date, &country.code))
                })
            } else {
                let window_mgr =
                    TransferWindowManager::for_country(country.id, &country.code, date);
                let current_window = window_mgr.current_window_dates(country.id, date);
                CountryRoster::find(country, neg_data.player_id)
                    .is_some_and(|p| p.is_transfer_protected(date, current_window))
            };
            if protected {
                if neg_data.is_loan {
                    LoanLook::settlement(
                        date,
                        country.id,
                        neg_id,
                        neg_data.player_id,
                        neg_data.selling_club_id,
                        neg_data.buying_club_id,
                        LoanCheck::ParentCommitment,
                    );
                }
                Self::reject_as_player_too_important(country, neg_id, neg_data);
                return true;
            }
        }

        false
    }

    /// Seller-side economics, the half of the funnel that leaves no trace
    /// anywhere else.
    fn trace_approach(
        country: &Country,
        neg_data: &NegotiationData,
        date: NaiveDate,
        ratio: f64,
        seller_delta: f32,
        importance_penalty: f32,
        windfall: &SellerWindfall,
        stage_gain: u16,
    ) {
        if TransferTrace::is(neg_data.player_id) {
            // Seller-side economics, the half of the funnel that leaves no
            // trace anywhere else: what the club thinks he is, what the fee
            // is worth to it, and how close it is to its wage ceiling.
            let seller_line = country
                .clubs
                .iter()
                .find(|c| c.id == neg_data.selling_club_id)
                .map(|club| {
                    let asset = CountryRoster::find(country, neg_data.player_id)
                        .map(|p| SquadAssetProtection::classify(p, club, date))
                        .map(|c| c.label())
                        .unwrap_or("unknown");
                    let income = club.finance.estimated_annual_income(date);
                    let wages: i64 = club
                        .teams
                        .iter()
                        .map(|t| t.get_annual_salary() as i64)
                        .sum();
                    format!(
                        "club={} asset={asset} income={income} wages={wages} \
                         fee/income={:.2}",
                        club.name,
                        if income > 0 {
                            neg_data.offer_amount / income as f64
                        } else {
                            0.0
                        },
                    )
                })
                .unwrap_or_else(|| {
                    let (income, wages, budget) =
                        neg_data.foreign_seller_finances.unwrap_or((0, 0, 0));
                    format!(
                        "club={} (foreign) income={income} wages={wages} wage_budget={budget} \
                         fee/income={:.2}",
                        neg_data.selling_club_name,
                        if income > 0 {
                            neg_data.offer_amount / income as f64
                        } else {
                            0.0
                        },
                    )
                });
            TransferTrace::line(neg_data.player_id, "seller", seller_line);
            TransferTrace::line(
                neg_data.player_id,
                "approach",
                format!(
                    "buyer={} seller={} fee={:.0} asking={:.0} ratio={:.2} \
                     seller_delta={:.1} importance_give_back={:.1} windfall={:.2} \
                     wage_pressure={:.2} pull={:.2} stage_gain={}",
                    neg_data.buying_club_id,
                    neg_data.selling_club_id,
                    neg_data.offer_amount,
                    neg_data.asking_price,
                    ratio,
                    seller_delta,
                    importance_penalty * windfall.ratio,
                    windfall.ratio,
                    windfall.wage_pressure,
                    neg_data.player_stage_inclination,
                    stage_gain,
                ),
            );
        }
    }

    /// What the number on the table and the identity of the buyer do to the
    /// seller's willingness to talk: the bid against the ask, the two clubs'
    /// standing, who else is bidding, and whether the buyer is a rival.
    fn bid_and_rivalry_chance(
        country: &Country,
        neg_id: u32,
        neg_data: &NegotiationData,
        ratio: f64,
        mut chance: f32,
    ) -> f32 {
        if ratio >= 1.15 {
            chance += 30.0;
        } else if ratio >= 1.0 {
            chance += 22.0;
        } else if ratio >= 0.85 {
            chance += 8.0;
        } else if ratio < 0.65 {
            chance -= 22.0;
        }

        let rep_diff = neg_data.buying_rep - neg_data.selling_rep;
        if rep_diff > 0.2 {
            chance += 15.0;
        } else if rep_diff < -0.2 {
            chance -= 10.0;
        }

        // Competition: when several buyers are bidding for the same player
        // the seller has leverage and is more inclined to engage. What
        // competition mostly moves, though, is the FEE, not whether the
        // seller picks up the phone — that half lives in
        // [`AuctionState::floor`], read by the fee resolver below. Here it
        // is only the engagement lift, saturating rather than compounding.
        let auction = NegotiationPass::auction_state(country, neg_id, neg_data.player_id);
        chance += auction.seller_leverage();

        // Rivalry friction: seller reluctant to strengthen a rival. Softened
        // when the buyer is clearly bigger (pragmatic payday) or when the
        // bid is far above asking (can't turn down that kind of money).
        if neg_data.selling_country_id.is_none()
            && NegotiationPass::seller_views_buyer_as_rival(
                country,
                neg_data.selling_club_id,
                neg_data.buying_club_id,
            )
        {
            let mut rival_penalty: f32 = 35.0;
            if rep_diff > 0.25 {
                rival_penalty -= 12.0;
            }
            // …and so is a buyer whose money its own revenue cannot
            // explain. "Clearly bigger" is not only reputation: a club
            // sells to money it would not sell to a rival for, which is
            // the whole reason a mid-table side lets a starter go to the
            // Gulf and not to the team above it (L5).
            //
            // Continuous in the ratio, not a step at the state-backed bar:
            // a 0.49 benefactor and a 0.51 one are the same club, and a
            // cliff there is exactly the kind of threshold the whole model
            // exists to avoid.
            let benefactor = NegotiationPass::buyer_benefactor(country, neg_data.buying_club_id);
            rival_penalty -= 12.0 * (benefactor / ClubBenefactor::STATE_BACKED_BAR).clamp(0.0, 1.0);
            if neg_data.asking_price > 0.0 && neg_data.offer_amount >= neg_data.asking_price * 1.5 {
                rival_penalty -= 15.0;
            }
            chance -= rival_penalty.max(5.0);
        }

        chance
    }

    /// The seller picked up the phone. Interest is now real, so the
    /// concrete-interest signal fires and the player owner picks his reaction.
    fn open_talks(
        country: &mut Country,
        neg_id: u32,
        neg_data: &NegotiationData,
        date: NaiveDate,
        outcomes: &mut NegotiationOutcomes,
    ) {
        if let Some(negotiation) = country.transfer_market.negotiations.get_mut(&neg_id) {
            negotiation.advance_to_club_negotiation(date);
        }
        let current = CountryRoster::find(country, neg_data.player_id)
            .map(|p| RecruitmentExperience::read(p, date));
        if let Some(buyer) = country
            .clubs
            .iter_mut()
            .find(|c| c.id == neg_data.buying_club_id)
        {
            let plan = &mut buyer.transfer_plan;
            let evidence = current
                .as_ref()
                .and_then(|reading| reading.sample().cloned())
                .or_else(|| {
                    plan.appearance_interest
                        .get(&neg_data.player_id)?
                        .last()
                        .map(|r| r.evidence.clone())
                });
            plan.record_appearance_interest(
                neg_data.player_id,
                date,
                InterestStage::Offer,
                evidence.as_ref(),
            );
        }
        // Interest is now real — fire the structured concrete-interest
        // signal so the player owner can pick the right reaction
        // (flattered / focused / unsettled / loyal) and attach the
        // interested club, sporting fit, evidence and follow-up.
        // Foreign players get the same beat via the Phase-C drain.
        NegotiationPass::notify_player_stage(
            country,
            outcomes,
            neg_data,
            TransferInterestStage::ConcreteInterest,
            TransferInterestSource::ConfirmedApproach,
            false,
        );
    }

    /// The seller would not even open talks. The target feels it, routed
    /// through the structured interest funnel so the headline carries who
    /// rejected what and the reaction lands with context.
    fn refuse_talks(
        country: &mut Country,
        neg_id: u32,
        neg_data: &NegotiationData,
        outcomes: &mut NegotiationOutcomes,
    ) {
        if let Some(negotiation) = country.transfer_market.negotiations.get_mut(&neg_id) {
            negotiation.reject_with_reason(NegotiationRejectionReason::SellerRefusedToNegotiate);
        }
        NegotiationPass::reopen_listing_for_player(country, neg_data.player_id);
        // The target feels the rejection if it was a real chance.
        // Routed through the structured interest funnel so the
        // headline carries who rejected what and the player's reaction
        // (frustration / leverage / loyalty) lands with context.
        NegotiationPass::notify_player_stage(
            country,
            outcomes,
            neg_data,
            TransferInterestStage::BidRejected,
            TransferInterestSource::RejectedBid,
            false,
        );
        ApproachPass::on_negotiation_resolved(
            country,
            neg_data.buying_club_id,
            neg_data.player_id,
            false,
        );
    }

    /// The stance is FROZEN for the life of the personal-terms phase, on both
    /// paths: built once, on the first round, and staged on the negotiation
    /// the way a cross-border deal's has always been.
    ///
    /// Rebuilding it live at every round was the "raise to the reservation ⇒
    /// deterministic yes" guarantee's one hole. A matchday between rounds
    /// moves `starter_ratio`, an `Unh` can clear (−0.35), resignation moves —
    /// and because the buyer raises to exactly `1.02 × reservation`, a drift
    /// of more than `w_m · ln(1.02)` ≈ 0.01 turned a paid-for yes into a
    /// terminal refusal. Foreign deals were already immune.
    fn frozen_stance(
        country: &mut Country,
        neg_id: u32,
        neg_data: &NegotiationData,
        date: NaiveDate,
        is_foreign: bool,
    ) -> (PlayerStance, Option<f32>) {
        // ── The two inputs ──────────────────────────────────────
        //
        // The stance is FROZEN for the life of the personal-terms phase,
        // on both paths: built once, on the first round, and staged on the
        // negotiation the way a cross-border deal's has always been.
        //
        // Rebuilding it live at every round was the "raise to the
        // reservation ⇒ deterministic yes" guarantee's one hole. A
        // matchday between rounds moves `starter_ratio`, an `Unh` can
        // clear (−0.35), resignation moves — and because the buyer raises
        // to exactly `1.02 × reservation`, a drift of more than
        // `w_m · ln(1.02)` ≈ 0.01 turned a paid-for yes into a terminal
        // refusal. Foreign deals were already immune.
        //
        // `deadline_urgency` stays live: it sits on the OFFER, it is the
        // buyer's clock rather than the player's situation, and it only
        // ever pushes up.
        //
        // The staged plausibility inputs are the expensive part and both
        // halves want them — importance for the stance, the sporting drop
        // for the offer — so they are built once, together.
        let mut stance = neg_data.staged_stance;
        let mut sporting_drop = neg_data.staged_sporting_drop;
        if stance.is_none()
            && !is_foreign
            && let Some((built, drop)) = NegotiationPass::stance_for(country, neg_data, date)
        {
            stance = Some(built);
            sporting_drop = Some(drop);
            if let Some(negotiation) = country.transfer_market.negotiations.get_mut(&neg_id) {
                negotiation.staged_stance = Some(built);
                negotiation.staged_sporting_drop = Some(drop);
            }
        }
        // A global-pool free agent has no club, no depth chart and no
        // country to be read from — and he is exactly the man for whom the
        // decision genuinely IS the money against a fair anchor plus the
        // shirt on offer. Everything else stays at its no-view default.
        let stance = stance.unwrap_or_else(|| {
            let offered = neg_data.offered_annual_wage.unwrap_or(0) as f64;
            let fair = neg_data
                .staged_reservation_wage
                .map(|w| w as f64)
                .filter(|w| *w > 0.0)
                .unwrap_or(offered);
            PlayerStance::from_terms(
                neg_data.player_age,
                neg_data.player_ambition,
                offered.max(fair),
                fair,
            )
        });

        (stance, sporting_drop)
    }

    /// What he was offered, what he anchors on, and what he made of it.
    fn trace_terms(
        neg_data: &NegotiationData,
        round: u8,
        stance: &PlayerStance,
        offer: &OfferView,
        appraisal: &Appraisal,
    ) {
        if TransferTrace::is(neg_data.player_id) {
            TransferTrace::line(
                neg_data.player_id,
                "terms",
                format!(
                    "round={round} buyer={} age={} ambition={:.2} offered={:.0} anchor={:.0} \
                     {} -> {}",
                    neg_data.buying_club_id,
                    neg_data.player_age,
                    neg_data.player_ambition,
                    offer.offered_wage,
                    PlayerOfferAppraisal::anchor(stance),
                    appraisal.explain(),
                    if appraisal.accepts() { "AGREED" } else { "no" },
                ),
            );
        }
    }

    /// He said yes. Only the medical stands between him and the move, so
    /// `Trn` replaces `Bid` and the saga files the beat the day it happened.
    /// Returns whether the terms were agreed.
    fn agree_personal_terms(
        country: &mut Country,
        neg_id: u32,
        neg_data: &NegotiationData,
        date: NaiveDate,
        appraisal: &Appraisal,
        outcomes: &mut NegotiationOutcomes,
    ) -> bool {
        if appraisal.accepts() {
            if let Some(negotiation) = country.transfer_market.negotiations.get_mut(&neg_id) {
                // One number, both slots. The wage he said yes to IS the
                // wage the contract installs — the package's figure and
                // the staged offer are written together by
                // `open_salary_at` / `raise_offered_salary`, and a path
                // that ever set only one of them would install a salary
                // nobody agreed.
                debug_assert!(
                    negotiation
                        .current_offer
                        .personal_terms
                        .as_ref()
                        .and_then(|t| t.annual_wage)
                        .map(|w| Some(w) == negotiation.offered_salary)
                        .unwrap_or(true),
                    "agreed wage diverged from the staged offer"
                );
                RecruitmentPitch::reply(negotiation, PitchResponse::Accepted, date);
                negotiation.advance_to_medical(date);
                negotiation.terms_refusal_cause = None;
                negotiation.terms_reservation_wage = Some(appraisal.reservation_wage);
            }
            // Personal terms agreed — the player has said yes and only
            // the medical stands between him and the move. `Trn`
            // replaces `Bid`: match selection now treats him as a
            // near-sold asset (protected in routine games).
            NegotiationPass::set_saga_status(country, neg_data, PlayerStatusType::Trn, date);
            // …and the saga says so. Every other rung of this ladder
            // files a beat; without this one the feed followed a move
            // from the first scout report to the fee agreement and then
            // went silent on the day it was actually agreed.
            NegotiationPass::notify_player_stage(
                country,
                outcomes,
                neg_data,
                TransferInterestStage::TermsAgreed,
                TransferInterestSource::ClubBriefing,
                false,
            );
            return true;
        }

        false
    }

    /// Not a second roll: the disposition is already drawn, so raising the
    /// offer to the reservation is a *deterministic* yes. Returns whether the
    /// buyer put a better number on the table and the round should stand.
    fn raise_to_reservation(
        country: &mut Country,
        neg_id: u32,
        round: u8,
        date: NaiveDate,
        offer: &OfferView,
        appraisal: &Appraisal,
        power: Option<WagePower>,
    ) -> bool {
        const MAX_WAGE_ROUNDS: u8 = 2;
        if round < MAX_WAGE_ROUNDS
            && let Some(power) = power
        {
            let reservation = appraisal.reservation_wage as f64;
            let target = (reservation * 1.02).min(power.ceiling);
            if power.can_reach(reservation) && target > offer.offered_wage {
                // Close 60 % of the gap, as before — except on the
                // last round, which closes it, so a deal the buyer
                // can genuinely afford is not lost to arithmetic.
                let close = if round + 1 >= MAX_WAGE_ROUNDS {
                    1.0
                } else {
                    0.6
                };
                let improved =
                    (offer.offered_wage + (target - offer.offered_wage) * close).round() as u32;
                if improved as f64 > offer.offered_wage {
                    if let Some(negotiation) = country.transfer_market.negotiations.get_mut(&neg_id)
                    {
                        negotiation.raise_offered_salary(improved);
                        negotiation.advance_personal_terms_round(date);
                        negotiation.terms_reservation_wage = Some(appraisal.reservation_wage);
                    }
                    return true;
                }
            }
        }

        false
    }
}

/// How strong a *typed* reason the seller has to part with a player below his
/// market value. Drives how far the [`SellerFeeFloor`] is lowered. Every
/// level is reached only from a concrete piece of state — never a guess.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SellerDistress {
    /// No typed reason to undersell — the full importance floor applies.
    None,
    /// A market-leverage signal (a genuine transfer listing, or unhappiness):
    /// the buyer knows the player is gettable, so the floor drops a little —
    /// but a valuable first-teamer still can't leave for a fraction of his
    /// worth. This is the "listed status reduces price only modestly" rule.
    Modest,
    /// A strong, typed reason the player should/can move below value: a formal
    /// transfer request, a `NotNeeded` surplus tag, a contract running down, a
    /// club in financial crisis, or a durable unresolved grievance. Only the
    /// low distressed residual floor remains.
    Strong,
}

/// Seller-side **absolute** fee floor for a permanent, same-country sale.
///
/// The negotiation resolvers judge an incoming bid on the offer ÷ asking
/// RATIO. That ratio is only as honest as the listing it reads: a synthetic
/// listing fabricated to back an unsolicited approach — or one heavily
/// decayed by the stale-listing logic — can advertise an asking price far
/// below the player's worth, letting an important player be prised away for a
/// fraction of his value (the Litvinov → Baltika 340K bug). This floor closes
/// that gap. It is anchored on the player's MARKET VALUE, recomputed from the
/// SELLING club's league/club context via [`PlayerValueCalculator`] (never
/// the listing), so a low asking price can no longer define a cheap sale.
///
/// The floor only bites for players the club would not cheaply part with
/// (core / first-team-useful / rotation), classified by the central
/// [`SquadAssetProtection`] policy. Genuine surplus and development players
/// carry no importance floor — their cheaper sales are governed by the ratio
/// and plausibility layers. A typed [`SellerDistress`] reason lowers the floor
/// (and, for an unrated player, removes it), so real fire-sales still clear —
/// but a valuable asset always keeps a low residual floor rather than being
/// handed over for pennies.
pub(crate) struct SellerFeeFloor;

/// The floor decision for one negotiation: the minimum acceptable base fee
/// plus the supporting context (exposed so the rule is unit-testable and the
/// rejection can be narrated). The context fields are read by the floor's
/// tests and kept for decision diagnostics.
#[allow(dead_code)]
#[derive(Debug, Clone)]
pub(crate) struct SellerFloorVerdict {
    /// Lowest permanent base fee the seller will accept.
    pub(crate) min_fee: f64,
    /// The player's recomputed market value (seller context, no listing
    /// discount) — the anchor the floor is a fraction of.
    pub(crate) market_value: f64,
    /// Fraction of `market_value` the floor sits at.
    pub(crate) fraction: f64,
    pub(crate) asset_class: SquadAssetClass,
    pub(crate) distress: SellerDistress,
    /// Reason to stamp on the rejection when a bid falls short.
    pub(crate) reason: NegotiationRejectionReason,
}

impl SellerFeeFloor {
    /// Healthy-club floors as a fraction of market value, by how protected the
    /// player is. A de-facto starter / `KeyPlayer` demands the most; rotation
    /// depth the least.
    const CORE_FLOOR: f64 = 0.80;
    const FIRST_TEAM_FLOOR: f64 = 0.70;
    const ROTATION_FLOOR: f64 = 0.40;
    /// Discount applied by a modest market-leverage signal (genuine listing /
    /// unhappiness). The buyer's knowledge that the player is available is
    /// worth a little, not a giveaway.
    const MODEST_DISCOUNT: f64 = 0.10;
    /// The low residual floor a valued player keeps even under a strong,
    /// typed distressed reason: a fire-sale is allowed, an insult is not.
    const DISTRESSED_RESIDUAL: f64 = 0.30;
    /// Contract months at or below which the seller has effectively lost
    /// his leverage: whatever he does not get now he gets nothing for.
    const STRONG_DISTRESS_MONTHS: i64 = 6;
    /// Contract months at or below which a club starts pricing to sell —
    /// the last full window in which a fee is still realistic.
    const MODEST_DISTRESS_MONTHS: i64 = 12;
    /// Durable-unhappiness thresholds — mirror the listing pass's
    /// `unhappiness_is_durable` so the two systems agree on what "settled,
    /// structural unhappiness" means (vs. a passing playing-time dip).
    const DURABLE_UNHAPPY_STREAK: u8 = 6;
    const DURABLE_AMBITION_FIT: f32 = -8.0;

    /// The floor for the current negotiation, or `None` when none applies
    /// (a loan, an unrated surplus/development player with nothing on the
    /// books, or an unrated player with no distressed reason). The caller
    /// rejects any permanent bid below `min_fee`.
    ///
    /// A cross-border seller lives in another country's borrow by the time
    /// this runs, so his own number travels with the negotiation — staged
    /// at creation exactly as `foreign_seller_importance` is. Leaving it
    /// `None` there is what let every foreign sale ignore what the club
    /// had paid.
    pub(crate) fn for_permanent(
        country: &Country,
        neg_data: &NegotiationData,
        date: NaiveDate,
    ) -> Option<SellerFloorVerdict> {
        if neg_data.is_loan {
            return None;
        }
        if neg_data.selling_country_id.is_some() {
            return neg_data
                .foreign_seller_floor
                .filter(|min_fee| *min_fee > 0.0)
                .map(|min_fee| SellerFloorVerdict {
                    min_fee,
                    market_value: min_fee,
                    fraction: 1.0,
                    asset_class: SquadAssetClass::UnknownNeedsEvaluation,
                    distress: SellerDistress::None,
                    reason: NegotiationRejectionReason::AskingPriceTooHigh,
                });
        }
        let seller = country
            .clubs
            .iter()
            .find(|c| c.id == neg_data.selling_club_id)?;
        let player = CountryRoster::find(country, neg_data.player_id)?;

        let asset_class = SquadAssetProtection::classify(player, seller, date);
        let distress = SellerFeeFloor::distress_for(player, seller, date);
        let base_fraction = SellerFeeFloor::floor_fraction(asset_class, distress)?;
        // A genuine listing the club can't shift erodes the floor over time —
        // a seller who's held a player on the market for months is genuinely
        // more willing to deal. Without this a rated, long-listed player's
        // floor stayed permanently above any (decayed) bid and no sale could
        // ever clear it.
        let fraction = SellerFeeFloor::erode_for_seller_position(
            base_fraction,
            country,
            player,
            seller,
            neg_data.player_id,
            date,
        );

        let (league_rep, club_rep) = PlayerValuationCalculator::seller_context(country, seller);
        let market_value = PlayerValueCalculator::calculate(
            player,
            date,
            country.settings.pricing.price_level,
            league_rep,
            club_rep,
        );

        let reason = match asset_class {
            SquadAssetClass::CorePlayer => NegotiationRejectionReason::PlayerTooImportant,
            _ => NegotiationRejectionReason::AskingPriceTooHigh,
        };

        // What the club still has him on its books for. A club does not
        // book a loss on a man it paid a large fee for months ago — it
        // loans him out, or it waits — and how much of that loss it WILL
        // book is its board's decision, not a decay constant.
        //
        // Player-side distress goes on easing the market fraction above
        // exactly as it always did, and never touches this: a transfer
        // request is the player's business, and his mood does not change
        // what the club paid.
        let book_floor = seller.board.book_floor(
            player.book_value(date),
            &LedgerPressure::of(&LedgerContext::of(seller)),
        );
        // A board that has reviewed a man the market would not take has
        // already said what it will accept; nothing below re-raises it.
        let reviewed = country
            .transfer_market
            .board_floor_for(neg_data.player_id, seller.id)
            .unwrap_or(f64::INFINITY);

        Some(SellerFloorVerdict {
            min_fee: (market_value * fraction).max(book_floor).min(reviewed),
            market_value,
            fraction,
            asset_class,
            distress,
            reason,
        })
    }

    /// Days a genuine permanent listing persists before the floor fully eases
    /// to its residual — roughly half a season of fruitless listing.
    const FLOOR_EROSION_DAYS: f64 = 180.0;

    /// A player a club has listed for permanent transfer but can't shift
    /// signals a seller increasingly willing to deal: the floor eases from its
    /// base fraction toward `DISTRESSED_RESIDUAL` across ~half a season of
    /// listing, and never below it (a valued asset is never handed over for
    /// pennies). Only a genuine `SellerListed` listing erodes — synthetic
    /// (unsolicited-approach), loan-out and end-of-contract origins, and
    /// unlisted players, hold firm, so a throwaway listing behind an
    /// unsolicited bid can't game the floor down.
    /// Share of the club's matches at or above which a player is being
    /// used enough that the club has no reason to discount him. Below it
    /// the willingness to deal rises continuously to full by zero minutes.
    const INVOLVEMENT_EROSION_CEILING: f64 = 0.5;

    /// How far the floor has eased, from the strongest of the seller's two
    /// reasons to deal: a listing the market has ignored, or a player the
    /// club has stopped picking.
    ///
    /// Listing age alone left the most common stuck profile untouched. A
    /// well-rated squad player who is never listed — because the surplus
    /// sweeps protect his class — kept his full importance premium
    /// permanently, so no realistic bid could ever clear his floor and the
    /// only exit he had was running his contract down. But a club that has
    /// a player it does not play is exactly a club that will take less for
    /// him, listed or not; that is how squad players actually move. Both
    /// terms ease toward the same residual, so a valued asset is still
    /// never handed over for pennies.
    fn erode_for_seller_position(
        fraction: f64,
        country: &Country,
        player: &Player,
        seller: &Club,
        player_id: u32,
        date: NaiveDate,
    ) -> f64 {
        if fraction <= SellerFeeFloor::DISTRESSED_RESIDUAL {
            return fraction;
        }
        let listing_t = SellerFeeFloor::listing_age_erosion(country, seller.id, player_id, date);
        let involvement_t = SellerFeeFloor::involvement_erosion(player, seller, date);
        let t = listing_t.max(involvement_t).clamp(0.0, 1.0);
        if t <= 0.0 {
            return fraction;
        }
        fraction - (fraction - SellerFeeFloor::DISTRESSED_RESIDUAL) * t
    }

    /// Only a genuine sale ages the floor down — synthetic
    /// (unsolicited-approach), loan-out and end-of-contract origins hold
    /// firm, so a throwaway listing behind an unsolicited bid can't game the
    /// floor.
    fn listing_age_erosion(country: &Country, owner: u32, player_id: u32, date: NaiveDate) -> f64 {
        let days_listed = country
            .transfer_market
            .public_listing(owner, player_id, TransferListingType::Transfer)
            .map(|l| (date - l.listed_date).num_days().max(0))
            .unwrap_or(0);
        if days_listed <= 0 {
            return 0.0;
        }
        (days_listed as f64 / SellerFeeFloor::FLOOR_EROSION_DAYS).clamp(0.0, 1.0)
    }

    /// Continuous in the share of the club's matches the player has
    /// featured in: none of them eases the floor fully, half of them not at
    /// all. Silent until the season has produced a readable sample, and
    /// silent for players who were unavailable rather than unwanted — a
    /// long-term injury is not a reason to discount someone.
    fn involvement_erosion(player: &Player, seller: &Club, date: NaiveDate) -> f64 {
        let evidence = SquadEvidenceContext::current_season_sample(date, seller);
        if evidence.is_early_season() {
            return 0.0;
        }
        if player.player_attributes.is_injured
            || player.player_attributes.is_banned
            || player.player_attributes.is_in_recovery()
        {
            return 0.0;
        }
        let club_matches = evidence.club_matches_proxy() as f64;
        if club_matches <= 0.0 {
            return 0.0;
        }
        let appearances = (player.statistics.played
            + player.statistics.played_subs
            + player.cup_statistics.played
            + player.cup_statistics.played_subs) as f64;
        let involvement = (appearances / club_matches).clamp(0.0, 1.0);
        ((SellerFeeFloor::INVOLVEMENT_EROSION_CEILING - involvement)
            / SellerFeeFloor::INVOLVEMENT_EROSION_CEILING)
            .clamp(0.0, 1.0)
    }

    /// Floor fraction for a (class, distress) pair. `None` = no floor at all
    /// (an unrated surplus/development/unknown player with no distressed
    /// reason: the ratio + plausibility layers govern his cheaper sale).
    fn floor_fraction(asset_class: SquadAssetClass, distress: SellerDistress) -> Option<f64> {
        // Importance premium the player commands by virtue of his standing.
        let importance = match asset_class {
            SquadAssetClass::CorePlayer => SellerFeeFloor::CORE_FLOOR,
            SquadAssetClass::FirstTeamUseful => SellerFeeFloor::FIRST_TEAM_FLOOR,
            SquadAssetClass::RotationUseful => SellerFeeFloor::ROTATION_FLOOR,
            SquadAssetClass::ProspectDevelopment
            | SquadAssetClass::TrueSurplus
            | SquadAssetClass::UnknownNeedsEvaluation => 0.0,
        };

        let after_distress = match distress {
            SellerDistress::None => importance,
            SellerDistress::Modest => (importance - SellerFeeFloor::MODEST_DISCOUNT).max(0.0),
            // A strong, typed reason waives the importance premium entirely.
            SellerDistress::Strong => 0.0,
        };

        // A player the club rates at all, or any player a strong distressed
        // reason applies to, keeps a low residual floor so a valuable asset is
        // never handed over for pennies (a club would release him for free via
        // a different path before that). A genuinely unrated player with no
        // distress has no floor.
        let rated = importance > 0.0;
        let floor = if rated || matches!(distress, SellerDistress::Strong) {
            after_distress.max(SellerFeeFloor::DISTRESSED_RESIDUAL)
        } else {
            after_distress
        };

        if floor > 0.0 { Some(floor) } else { None }
    }

    /// Strongest typed distressed reason in play, read entirely from concrete
    /// state (status flags, contract length, club finances, durable mood) —
    /// never decision-history strings.
    fn distress_for(player: &Player, seller: &Club, date: NaiveDate) -> SellerDistress {
        // ── Strong: the player should/can leave below value. ──
        if player.statuses.has(PlayerStatusType::Req) {
            return SellerDistress::Strong;
        }
        if let Some(contract) = player.contract.as_ref() {
            if matches!(contract.squad_status, PlayerSquadStatus::NotNeeded) {
                return SellerDistress::Strong;
            }
            let months_remaining = (contract.expiration - date).num_days() / 30;
            if months_remaining <= SellerFeeFloor::STRONG_DISTRESS_MONTHS {
                return SellerDistress::Strong;
            }
            // The year before that is where selling clubs actually start
            // moving: past the final summer window a club either renews or
            // watches him leave for nothing, and it prices him accordingly.
            // Jumping straight from full price at seven months to a waived
            // premium at six left no window in which an expiring contract
            // was cheap enough to move but still worth a fee — so those
            // players ran their deals down instead of being sold, which is
            // the single most avoidable way a squad loses value.
            if months_remaining <= SellerFeeFloor::MODEST_DISTRESS_MONTHS {
                return SellerDistress::Modest;
            }
        }
        if seller.finance.balance.balance < 0 {
            return SellerDistress::Strong;
        }
        if SellerFeeFloor::unhappiness_is_durable(player) {
            return SellerDistress::Strong;
        }

        // ── Modest: market-leverage signals (available, but not forced). ──
        if player.statuses.has(PlayerStatusType::Lst) || player.statuses.has(PlayerStatusType::Unh)
        {
            return SellerDistress::Modest;
        }

        SellerDistress::None
    }

    /// Long-term, structural unhappiness — a months-long unresolved mood or a
    /// settled ambition mismatch, not a passing playing-time dip. Same typed
    /// signals the listing pass reads.
    fn unhappiness_is_durable(player: &Player) -> bool {
        let happiness = &player.happiness;
        happiness.unhappy_streak >= SellerFeeFloor::DURABLE_UNHAPPY_STREAK
            || happiness.factors.ambition_fit <= SellerFeeFloor::DURABLE_AMBITION_FIT
    }
}

/// Builds the order in which the seller resolves multiple competing
/// bids. When two clubs both bid for the same player and both reach a
/// phase-ready point on the same tick, the seller doesn't accept
/// whichever bid hits Medical first — they compare and pick. Ordering
/// the ready-list best-first inside `resolve_pending_negotiations` gives
/// the leading bid the first opportunity to advance; the runner-up only
/// gets a chance if the leader fails its own roll. The losing bid is
/// then auto-cancelled by `complete_transfer` when the leader closes.
pub struct SellerBidOrdering;

impl SellerBidOrdering {
    /// Return ready-to-resolve negotiation ids sorted so that the
    /// seller's preferred bid resolves first within each (player_id)
    /// group. Across players the original order is preserved.
    pub fn order(country: &Country, date: NaiveDate) -> Vec<u32> {
        Self::filtered(country, date, |_| true)
    }

    fn filtered(
        country: &Country,
        date: NaiveDate,
        include: impl Fn(&TransferNegotiation) -> bool,
    ) -> Vec<u32> {
        let mut entries: Vec<(u32, u32, f64)> = country
            .transfer_market
            .negotiations
            .values()
            .filter(|n| n.is_phase_ready(date) && include(n))
            .map(|n| {
                let pressed = country
                    .clubs
                    .iter()
                    .find(|c| c.id == n.selling_club_id)
                    .map_or_else(
                        || {
                            n.foreign_seller_finances
                                .is_some_and(|(income, wages, budget)| {
                                    wages > income || budget > 0 && wages > budget
                                })
                        },
                        |c| c.finance.balance.balance < 0,
                    );
                let score = if pressed {
                    SellerBidValuation::for_seller(n, true)
                } else {
                    SellerBidValuation::score(n)
                };
                (n.id, n.player_id, score)
            })
            .collect();
        // Stable-sort by (player_id ASC, score DESC) — within a group,
        // best bid first; outside a group, order preserved.
        entries.sort_by(|a, b| {
            a.1.cmp(&b.1)
                .then_with(|| b.2.total_cmp(&a.2))
                .then_with(|| a.0.cmp(&b.0))
        });
        entries.into_iter().map(|(id, _, _)| id).collect()
    }
}

/// Score a single competing bid from the seller's perspective. Higher
/// = more attractive. The formula blends:
///   * **Guaranteed cash** — base fee, weighted at 60%.
///   * **Total potential** — base + clause expected value, at 30%.
///   * **Buyer credibility** — reputation premium (a richer buyer is
///     less likely to renege on installments), at 10%.
///
/// Loans get a small flat score because they only ever generate the
/// loan fee — they shouldn't outrank a clean permanent bid for the
/// same player.
pub struct SellerBidValuation;

impl SellerBidValuation {
    pub fn score(negotiation: &TransferNegotiation) -> f64 {
        Self::for_seller(negotiation, false)
    }

    fn for_seller(negotiation: &TransferNegotiation, cash_pressed: bool) -> f64 {
        let offer = &negotiation.current_offer;
        let base = offer.base_fee.amount.max(0.0);
        let total = offer.total_potential_value().max(0.0);
        let buyer_rep_factor =
            1.0 + (negotiation.buying_club_reputation as f64).clamp(0.0, 1.0) * 0.15;

        // Up-front discount: heavy installment plans get a small
        // haircut because the seller carries time-value risk.
        let has_installments = offer
            .clauses
            .iter()
            .any(|c| matches!(c, TransferClause::Installments(_, _)));
        let upfront_factor = if has_installments && negotiation.selling_country_id.is_none() {
            0.92
        } else {
            1.0
        };

        let upfront = TransferClause::upfront_after_installments(
            base,
            negotiation.is_loan || negotiation.selling_country_id.is_some(),
            &offer.clauses,
        );
        let future_receipts = negotiation
            .mandate
            .and_then(|m| m.prospect_appraisal)
            .map_or(0.0, |a| a.expected_receipts);
        let sell_on = offer
            .clauses
            .iter()
            .find_map(|c| match c {
                TransferClause::SellOnClause(share) => Some(f64::from(*share).clamp(0.0, 1.0)),
                _ => None,
            })
            .unwrap_or(0.0);
        // Where a buyer has a documented resale case, value the seller's share of its expected gross proceeds.
        let forecast = if future_receipts > 0.0 && sell_on < 1.0 {
            sell_on * (future_receipts / (1.0 - sell_on) - 0.30 * base)
        } else {
            0.0
        };
        let raw = if cash_pressed {
            0.75 * upfront + 0.10 * base + 0.05 * (total + forecast)
        } else {
            0.60 * base + 0.30 * (total + forecast)
        };
        let continued_football = offer
            .personal_terms
            .as_ref()
            .and_then(|t| t.loan_back.as_ref())
            .map_or(0.0, |back| back.sporting_value(base, offer.offered_date));
        let scored = (raw + continued_football * if cash_pressed { 0.35 } else { 1.0 })
            * upfront_factor
            * buyer_rep_factor;
        if negotiation.is_loan {
            // Loan offers can't outrank a permanent for the same
            // player — scale down so a healthy loan still ranks
            // above a derisory permanent bid but a credible
            // permanent bid wins comfortably.
            scored * 0.35
        } else {
            scored
        }
    }
}

/// Coarse "is this buying club on a credible continental qualification
/// path?" hint passed into `TransferInterestSignal`. Built from the
/// buying club's league reputation only — the negotiation pipeline
/// doesn't carry per-club continental cup state, so the hint stays
/// reputation-driven on purpose. Threshold tuning is intentionally
/// narrower than the desire-context heuristic on the player side
/// because we have less information here (no league position).
pub struct BuyerContinentalPathHint {
    pub league_reputation: u16,
}

impl BuyerContinentalPathHint {
    /// True when the buyer's league sits at a level where mid-table
    /// finishers still see continental cup minutes.
    pub fn is_on_path(&self) -> bool {
        self.league_reputation >= 6500
    }

    /// Map league reputation × continent to a coarse continental tier
    /// the buyer can offer the player. Returns `None` for non-European
    /// non-South-American leagues — those don't carry the "ambition
    /// satisfaction" semantics on the new opportunity kinds.
    pub fn competition_path(&self, continent_id: u32) -> Option<TransferContinentalPath> {
        const EUROPE: u32 = 1;
        const SOUTH_AMERICA: u32 = 3;
        match continent_id {
            EUROPE => Some(match self.league_reputation {
                r if r >= 8500 => TransferContinentalPath::EliteEurope,
                r if r >= 7000 => TransferContinentalPath::EuropaLeague,
                r if r >= 5500 => TransferContinentalPath::ConferenceLeague,
                _ => return None,
            }),
            SOUTH_AMERICA => Some(match self.league_reputation {
                r if r >= 6500 => TransferContinentalPath::Libertadores,
                r if r >= 4500 => TransferContinentalPath::Sudamericana,
                _ => return None,
            }),
            _ => None,
        }
    }
}

#[cfg(test)]
mod deadline_urgency_tests {
    use super::*;
    use chrono::NaiveDate;

    fn d(y: i32, m: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, day).unwrap()
    }

    #[test]
    fn no_urgency_when_window_is_closed() {
        // Default summer window is Jun 1 – Aug 31; March is outside.
        assert_eq!(NegotiationPass::deadline_urgency(1, d(2025, 3, 15)), 0.0);
    }

    #[test]
    fn no_urgency_early_in_window() {
        // Jun 5 is early summer window, plenty of time left.
        assert_eq!(NegotiationPass::deadline_urgency(1, d(2025, 6, 5)), 0.0);
    }

    #[test]
    fn urgency_ramps_up_in_final_two_weeks() {
        // Aug 31 = deadline; Aug 25 ≈ 6 days left.
        let six_days = NegotiationPass::deadline_urgency(1, d(2025, 8, 25));
        assert!(six_days > 0.4 && six_days < 0.8, "got {six_days}");
    }

    #[test]
    fn urgency_peaks_on_deadline_day() {
        let last = NegotiationPass::deadline_urgency(1, d(2025, 8, 31));
        assert!(last >= 0.95, "got {last}");
    }

    #[test]
    fn urgency_monotonic_across_window() {
        let a = NegotiationPass::deadline_urgency(1, d(2025, 8, 18));
        let b = NegotiationPass::deadline_urgency(1, d(2025, 8, 25));
        let c = NegotiationPass::deadline_urgency(1, d(2025, 8, 30));
        assert!(a < b);
        assert!(b < c);
    }
}

#[cfg(test)]
mod seller_bid_valuation_tests {
    use super::*;
    use crate::shared::{Currency, CurrencyValue};
    use crate::transfers::deal::negotiation::TransferNegotiation;
    use crate::transfers::deal::offer::{TransferClause, TransferOffer};
    use chrono::NaiveDate;

    #[test]
    fn borrower_caps_the_rounded_deadline_counter_then_walks_away() {
        use crate::transfers::tests::kit::{TestCountry, TestDate};
        use crate::utils::random::engine::RandomEngine;

        let _seed = RandomEngine::hold_seed_for_test(4);
        let day = TestDate::on(2027, 1, 4);
        let (mut data, player) =
            RandomEngine::with_country_stream(42, || TestCountry::rival_loan_bids(day));
        let country = data.country_mut(1).unwrap();
        let bid = country
            .transfer_market
            .negotiations
            .values_mut()
            .find(|n| n.buying_club_id == 2)
            .unwrap();
        let id = bid.id;
        bid.current_offer.base_fee.amount = 413_000.0;
        bid.current_offer.clauses = vec![TransferClause::Installments(money(100_000.0), 2)];
        bid.buyer_ceiling_fee = Some(419_000.0);
        let auction = AuctionState {
            rivals: 1,
            leading_bid: 500_000.0,
        };
        let deadline = DeadlineWindow::of(0, 31);
        let mut outcomes = NegotiationOutcomes {
            deferred: Vec::new(),
            free_agent_signings: Vec::new(),
            free_agent_rejected_ids: Vec::new(),
            player_signals: Vec::new(),
        };
        // A 70% step towards 419k rounds to 420k. Cash plus the 100k in
        // instalments could fund 419.5k, so only the role limit stops it at 419k.
        for first in [true, false] {
            let terms = NegotiationPass::negotiation_data(country, id).unwrap();
            NegotiationPass::buyer_counters(
                country,
                &terms,
                id,
                day,
                1.5,
                None,
                &auction,
                &deadline,
                1.0,
                Some(319_500.0),
                &mut outcomes,
            );
            let bid = &country.transfer_market.negotiations[&id];
            assert_eq!(bid.current_offer.base_fee.amount, 419_000.0);
            assert_eq!(bid.counter_offers.len(), 1);
            assert_eq!(bid.reserves_arrival(), first);
            if !first {
                assert_eq!(
                    bid.rejection_reason,
                    Some(NegotiationRejectionReason::AskingPriceTooHigh)
                );
            }
        }
        assert!(outcomes.deferred.is_empty());
        assert!(country.player(player).unwrap().future_purchase.is_none());
    }

    #[test]
    fn a_counter_leaves_other_bids_cash_available_and_only_defers_written_instalments() {
        let target = 1_000.0;
        let cash = Some(655.0);
        let deferred = [TransferClause::Installments(money(100.0), 1)];
        assert_eq!(
            NegotiationPass::funded_counter(target, cash, true, &deferred),
            655.0
        );
        assert_eq!(
            NegotiationPass::funded_counter(target, cash, false, &deferred),
            755.0
        );
        assert_eq!(
            NegotiationPass::funded_counter(target, None, true, &[]),
            target
        );
    }

    fn d(y: i32, m: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, day).unwrap()
    }

    fn money(amount: f64) -> CurrencyValue {
        CurrencyValue {
            amount,
            currency: Currency::Usd,
        }
    }

    fn negotiation(amount: f64, is_loan: bool, has_installments: bool) -> TransferNegotiation {
        let mut offer = TransferOffer::new(money(amount), 99, d(2026, 7, 1));
        if has_installments {
            offer = offer.with_clause(TransferClause::Installments(money(amount * 0.5), 3));
        }
        let mut n =
            TransferNegotiation::new(1, 10, 0, 1, 2, offer, d(2026, 7, 1), 0.5, 0.5, 24, 0.5);
        n.is_loan = is_loan;
        n
    }

    #[test]
    fn higher_base_fee_scores_higher() {
        let lo = negotiation(2_000_000.0, false, false);
        let hi = negotiation(5_000_000.0, false, false);
        assert!(SellerBidValuation::score(&hi) > SellerBidValuation::score(&lo));
    }

    #[test]
    fn installment_heavy_bid_loses_to_clean_upfront_at_same_headline() {
        // Same headline fee but one is paid in installments → seller
        // prefers the upfront one even though headline is identical.
        let upfront = negotiation(5_000_000.0, false, false);
        let in_install = negotiation(5_000_000.0, false, true);
        assert!(
            SellerBidValuation::score(&upfront) > SellerBidValuation::score(&in_install),
            "upfront should outrank installment-heavy at equal fee"
        );
    }

    #[test]
    fn foreign_instalments_rank_as_the_full_registration_payment() {
        let mut cash = negotiation(5_000_000.0, false, false);
        let mut staged = negotiation(5_000_000.0, false, true);
        cash.selling_country_id = Some(2);
        staged.selling_country_id = Some(2);
        assert_eq!(
            SellerBidValuation::score(&cash),
            SellerBidValuation::score(&staged)
        );
    }

    #[test]
    fn solvent_seller_can_choose_a_sell_on_and_a_cash_pressed_seller_takes_the_cash() {
        use crate::PlayerFieldPositionGroup;
        use crate::club::board::mandate::{
            MandateAuthor, MandatePurpose, ProspectAppraisal, SigningMandate,
        };
        let cash = negotiation(5_000_000.0, false, false);
        let mut future = negotiation(4_800_000.0, false, true);
        future
            .current_offer
            .clauses
            .push(TransferClause::SellOnClause(0.20));
        let date = cash.current_offer.offered_date;
        let mut mandate = SigningMandate::new(
            MandatePurpose::Prospect,
            PlayerFieldPositionGroup::Forward,
            18,
            date,
            MandateAuthor::Board,
        );
        mandate.prospect_appraisal = Some(ProspectAppraisal {
            youth_team: None,
            incumbent: None,
            home_share: 0.15,
            expected_cost: 5_000_000.0,
            expected_receipts: 22_000_000.0,
            confidence: 0.75,
            destinations: [None; 3],
            review_on: date,
        });
        future.mandate = Some(mandate);
        assert!(SellerBidValuation::score(&future) > SellerBidValuation::score(&cash));
        assert!(
            SellerBidValuation::for_seller(&cash, true)
                > SellerBidValuation::for_seller(&future, true)
        );
    }

    #[test]
    fn loan_bid_never_outranks_credible_permanent_for_same_player() {
        let loan = negotiation(5_000_000.0, true, false);
        let permanent = negotiation(4_000_000.0, false, false);
        // Smaller permanent fee still beats larger loan because loans
        // get the loan-flag haircut — sellers prefer the actual sale.
        assert!(
            SellerBidValuation::score(&permanent) > SellerBidValuation::score(&loan),
            "permanent bid should outrank a loan bid for the same player"
        );
    }
}

#[cfg(test)]
mod development_pathway_protection_tests {
    use super::*;
    use crate::PlayerFieldPositionGroup;
    use crate::academy::ClubAcademy;
    use crate::club::board::mandate::{MandateAuthor, MandatePurpose, SigningMandate};
    use crate::club::player::builder::PlayerBuilder;
    use crate::league::{DayMonthPeriod, League, LeagueCollection, LeagueSettings};
    use crate::shared::fullname::FullName;
    use crate::shared::{Currency, CurrencyValue, Location};
    use crate::transfers::deal::offer::TransferOffer;
    use crate::transfers::pipeline::{LoanDestinationPreference, LoanOutCandidate, LoanOutStatus};
    use crate::{
        Club, ClubColors, ClubFacilities, ClubFinances, ClubStatus, PersonAttributes, Player,
        PlayerAttributes, PlayerClubContract, PlayerCollection, PlayerPlan, PlayerPosition,
        PlayerPositionType, PlayerPositions, PlayerSkills, StaffCollection, Team, TeamCollection,
        TeamReputation, TeamType, TrainingSchedule,
    };
    use chrono::NaiveTime;

    /// Fixtures for the same-window / signing-plan protection bypass.
    /// Wrapped in a unit struct per the project's no-free-helpers rule.
    struct ProtectionFixtures;

    impl ProtectionFixtures {
        const SELLER_ID: u32 = 1;
        const BUYER_ID: u32 = 2;
        const PLAYER_ID: u32 = 100;
        const NEG_ID: u32 = 50;

        fn d(y: i32, m: u32, day: u32) -> NaiveDate {
            NaiveDate::from_ymd_opt(y, m, day).unwrap()
        }

        fn date() -> NaiveDate {
            Self::d(2026, 7, 10)
        }

        /// Fresh signing under an active Development plan — protected
        /// from outbound moves by `is_transfer_protected`.
        fn protected_prospect() -> Player {
            let attrs = PlayerAttributes {
                current_ability: 60,
                ..Default::default()
            };
            let mut player = PlayerBuilder::new()
                .id(Self::PLAYER_ID)
                .full_name(FullName::new("Dev".to_string(), "Prospect".to_string()))
                .birth_date(Self::d(2008, 1, 1))
                .country_id(1)
                .attributes(PersonAttributes::default())
                .skills(PlayerSkills::default())
                .positions(PlayerPositions {
                    positions: vec![PlayerPosition {
                        position: PlayerPositionType::Striker,
                        level: 16,
                    }],
                })
                .player_attributes(attrs)
                .build()
                .unwrap();
            let signed_on = Self::d(2026, 7, 1);
            player.plan = Some(PlayerPlan::from_mandate(
                SigningMandate::new(
                    MandatePurpose::Prospect,
                    PlayerFieldPositionGroup::Midfielder,
                    18,
                    signed_on,
                    MandateAuthor::Manager,
                )
                .with_money(2_000_000.0, 0.0),
                signed_on,
            ));
            player
        }

        fn club(id: u32, name: &str, players: Vec<Player>) -> Club {
            let team = Team::builder()
                .id(id * 10)
                .league_id(Some(10))
                .club_id(id)
                .name(name.to_string())
                .slug(format!("club-{id}"))
                .team_type(TeamType::Main)
                .players(PlayerCollection::new(players))
                .staffs(StaffCollection::new(Vec::new()))
                .reputation(TeamReputation::new(5000, 5000, 5000))
                .training_schedule(TrainingSchedule::new(
                    NaiveTime::from_hms_opt(9, 0, 0).unwrap(),
                    NaiveTime::from_hms_opt(15, 0, 0).unwrap(),
                ))
                .build()
                .unwrap();
            Club::new(
                id,
                name.to_string(),
                Location::new(1),
                ClubFinances::new(1_000_000, Vec::new()),
                ClubAcademy::new(3),
                ClubStatus::Professional,
                ClubColors::default(),
                TeamCollection::new(vec![team]),
                ClubFacilities::default(),
            )
        }

        /// Country with the protected prospect at the seller plus an open
        /// loan negotiation from the buyer. `dev_listed` controls whether
        /// the seller has staged the DevelopmentPathway candidate.
        fn world(dev_listed: bool) -> Country {
            let seller = {
                let mut club =
                    Self::club(Self::SELLER_ID, "Seller", vec![Self::protected_prospect()]);
                if dev_listed {
                    club.transfer_plan
                        .loan_out_candidates
                        .push(LoanOutCandidate {
                            placement: None,
                            player_id: Self::PLAYER_ID,
                            reason: LoanOutReason::DevelopmentPathway,
                            status: LoanOutStatus::Listed,
                            loan_fee: None,
                            preferred_destination: LoanDestinationPreference::Any,
                            from_pathway: false,
                            band_target: None,
                        });
                }
                club
            };
            let buyer = Self::club(Self::BUYER_ID, "Borrower", Vec::new());

            let league = League::new(
                10,
                "L".to_string(),
                "league".to_string(),
                1,
                5000,
                LeagueSettings {
                    season_starting_half: DayMonthPeriod::new(1, 8, 31, 12),
                    season_ending_half: DayMonthPeriod::new(1, 1, 31, 5),
                    tier: 1,
                    promotion_spots: 0,
                    relegation_spots: 0,
                    league_group: None,
                    split_season: false,
                },
                false,
            );
            let mut country = Country::builder()
                .id(1)
                .code("en".to_string())
                .slug("england".to_string())
                .name("england".to_string())
                .continent_id(1)
                .leagues(LeagueCollection::new(vec![league]))
                .clubs(vec![seller, buyer])
                .build()
                .unwrap();

            let offer = TransferOffer::new(
                CurrencyValue::new(50_000.0, Currency::Usd),
                Self::BUYER_ID,
                Self::date(),
            );
            let mut neg = TransferNegotiation::new(
                Self::NEG_ID,
                Self::PLAYER_ID,
                0,
                Self::SELLER_ID,
                Self::BUYER_ID,
                offer,
                Self::date(),
                500.0,
                500.0,
                18,
                10.0,
            );
            neg.is_loan = true;
            country
                .transfer_market
                .negotiations
                .insert(Self::NEG_ID, neg);

            country
        }

        fn neg_data(country: &Country) -> NegotiationData {
            let phase = country.transfer_market.negotiations[&Self::NEG_ID]
                .phase
                .clone();
            NegotiationData {
                after_loan: None,
                player_id: Self::PLAYER_ID,
                selling_club_id: Self::SELLER_ID,
                buying_club_id: Self::BUYER_ID,
                offer_amount: 50_000.0,
                is_loan: true,
                is_unsolicited: false,
                phase,
                selling_rep: 500.0,
                buying_rep: 500.0,
                player_age: 18,
                player_ambition: 10.0,
                asking_price: 60_000.0,
                has_market_listing: true,
                player_is_available: true,
                listing_origin: None,
                selling_country_id: None,
                selling_continent_id: None,
                selling_country_code: String::new(),
                player_sold_from: None,
                player_name: "Dev Prospect".to_string(),
                selling_club_name: "Seller".to_string(),
                offered_annual_wage: Some(50_000),
                staged_reservation_wage: None,
                staged_stance: None,
                staged_sporting_drop: None,
                staged_loan_verdict: None,
                buying_league_reputation: 5000,
                selling_league_reputation: 5_000,
                player_stage_inclination: 0.0,
                sell_on_percentage: None,
                loan_future_fee: None,
                personal_terms: None,
                foreign_seller_importance: None,
                foreign_seller_cover: None,
                foreign_seller_floor: None,
                mandate: None,
                foreign_seller_finances: None,
            }
        }
    }

    /// Without the owner-staged development candidate, the protected
    /// fresh signing refuses every approach — including loans.
    #[test]
    fn protected_signing_without_dev_listing_rejects_loan_approach() {
        let mut country = ProtectionFixtures::world(false);
        let neg_data = ProtectionFixtures::neg_data(&country);

        let mut outcomes = NegotiationOutcomes {
            deferred: Vec::new(),
            free_agent_signings: Vec::new(),
            free_agent_rejected_ids: Vec::new(),
            player_signals: Vec::new(),
        };
        NegotiationPass::resolve_initial_approach(
            &mut country,
            ProtectionFixtures::NEG_ID,
            &neg_data,
            ProtectionFixtures::date(),
            &mut outcomes,
        );

        let neg = &country.transfer_market.negotiations[&ProtectionFixtures::NEG_ID];
        assert_eq!(
            neg.rejection_reason,
            Some(NegotiationRejectionReason::PlayerTooImportant),
            "same-window/plan protection must reject loans for non-listed signings"
        );
    }

    /// Past the protection, and the man is his club's starter: the loan is
    /// refused however much the borrower offers.
    #[test]
    fn a_lender_does_not_talk_about_a_man_it_holds_back() {
        let mut country = ProtectionFixtures::world(true);
        if let Some(player) = country.clubs[0].teams.teams[0]
            .players
            .find_mut(ProtectionFixtures::PLAYER_ID)
        {
            player.plan = None;
            player.skills = PlayerSkills::flat_for_ability(170);
            player.contract = Some(PlayerClubContract::new(
                500_000,
                ProtectionFixtures::d(2030, 6, 30),
            ));
            player.happiness.starter_ratio = 0.95;
            player.happiness.appearances_tracked = 30;
        }
        let neg_data = ProtectionFixtures::neg_data(&country);

        let mut outcomes = NegotiationOutcomes {
            deferred: Vec::new(),
            free_agent_signings: Vec::new(),
            free_agent_rejected_ids: Vec::new(),
            player_signals: Vec::new(),
        };
        NegotiationPass::resolve_initial_approach(
            &mut country,
            ProtectionFixtures::NEG_ID,
            &neg_data,
            ProtectionFixtures::date(),
            &mut outcomes,
        );

        let neg = &country.transfer_market.negotiations[&ProtectionFixtures::NEG_ID];
        assert_eq!(
            neg.rejection_reason,
            Some(NegotiationRejectionReason::PlayerTooImportant)
        );
    }

    /// With the DevelopmentPathway candidate staged by the owner, the
    /// loan approach gets past the protection gate. The negotiation may
    /// still resolve either way downstream (acceptance chance rolls),
    /// but it must never die on PlayerTooImportant.
    #[test]
    fn dev_listed_signing_lets_loan_approach_past_protection() {
        let mut country = ProtectionFixtures::world(true);
        let neg_data = ProtectionFixtures::neg_data(&country);

        let mut outcomes = NegotiationOutcomes {
            deferred: Vec::new(),
            free_agent_signings: Vec::new(),
            free_agent_rejected_ids: Vec::new(),
            player_signals: Vec::new(),
        };
        NegotiationPass::resolve_initial_approach(
            &mut country,
            ProtectionFixtures::NEG_ID,
            &neg_data,
            ProtectionFixtures::date(),
            &mut outcomes,
        );

        let neg = &country.transfer_market.negotiations[&ProtectionFixtures::NEG_ID];
        assert_ne!(
            neg.rejection_reason,
            Some(NegotiationRejectionReason::PlayerTooImportant),
            "owner-listed development loan must bypass the protection gate"
        );
    }
}

/// Regression coverage for the underpriced-important-player sale (the
/// Litvinov → Baltika 340K bug). Exercises the [`SellerFeeFloor`] directly
/// for the typed scenarios and drives one full `resolve_initial_approach`
/// to confirm the wiring rejects a sub-floor bid.
#[cfg(test)]
mod seller_fee_floor_tests {
    use super::*;
    use crate::SimulatorData;
    use crate::academy::ClubAcademy;
    use crate::club::player::model::builder::PlayerBuilder;
    use crate::league::{DayMonthPeriod, League, LeagueCollection, LeagueSettings, Season};
    use crate::shared::fullname::FullName;
    use crate::shared::{Currency, CurrencyValue, Location};
    use crate::transfers::deal::negotiation::TransferNegotiation;
    use crate::transfers::deal::offer::TransferOffer;
    use crate::transfers::market::TransferListing;
    use crate::{
        Club, ClubColors, ClubFacilities, ClubFinances, ClubStatus, PersonAttributes, Player,
        PlayerAttributes, PlayerClubContract, PlayerCollection, PlayerPosition, PlayerPositionType,
        PlayerPositions, PlayerSkills, PlayerStatistics, PlayerStatisticsHistoryItem,
        StaffCollection, Team, TeamCollection, TeamReputation, TeamType, TrainingSchedule,
    };
    use chrono::{Datelike, NaiveTime};
    use std::mem::take;

    /// Fixtures for the fee-floor tests. Spartak-like seller (id 1, strong
    /// league/club reputation) and Baltika-like buyer (id 2, smaller).
    struct Ff;

    impl Ff {
        const SELLER_ID: u32 = 1;
        const BUYER_ID: u32 = 2;
        const NEG_ID: u32 = 77;
        const LEAGUE_ID: u32 = 1;

        fn d(y: i32, m: u32, day: u32) -> NaiveDate {
            NaiveDate::from_ymd_opt(y, m, day).unwrap()
        }
        fn date() -> NaiveDate {
            Self::d(2026, 7, 10)
        }
        fn far_contract() -> NaiveDate {
            Self::d(2030, 6, 30)
        }

        /// A central midfielder with explicit CA / age / reputation / squad
        /// status / contract expiry. Visible ability is set from `ca` via
        /// skills so the squad-asset classifier (which ranks by observable
        /// level, not the hidden CA) reads the intended pecking order.
        fn player(
            id: u32,
            ca: u8,
            age: u8,
            rep: i16,
            status: PlayerSquadStatus,
            expiration: NaiveDate,
        ) -> Player {
            let attrs = PlayerAttributes {
                current_ability: ca,
                potential_ability: ca,
                current_reputation: rep,
                home_reputation: rep,
                world_reputation: rep,
                ..Default::default()
            };
            let mut contract = PlayerClubContract::new(50_000, expiration);
            contract.squad_status = status;
            let birth_year = Self::date().year() - age as i32;
            PlayerBuilder::new()
                .id(id)
                .full_name(FullName::new("Test".to_string(), format!("P{id}")))
                .birth_date(NaiveDate::from_ymd_opt(birth_year, 1, 1).unwrap())
                .country_id(1)
                .attributes(PersonAttributes::default())
                .skills(PlayerSkills::flat_for_ability(ca))
                .positions(PlayerPositions {
                    positions: vec![PlayerPosition {
                        position: PlayerPositionType::MidfielderCenter,
                        level: 18,
                    }],
                })
                .player_attributes(attrs)
                .contract(Some(contract))
                .build()
                .unwrap()
        }

        fn team(club_id: u32, players: Vec<Player>) -> Team {
            Team::builder()
                .id(club_id * 10)
                .league_id(Some(Self::LEAGUE_ID))
                .club_id(club_id)
                .name(format!("club-{club_id}"))
                .slug(format!("club-{club_id}"))
                .team_type(TeamType::Main)
                .players(PlayerCollection::new(players))
                .staffs(StaffCollection::new(Vec::new()))
                .reputation(TeamReputation::new(6000, 6000, 6000))
                .training_schedule(TrainingSchedule::new(
                    NaiveTime::from_hms_opt(9, 0, 0).unwrap(),
                    NaiveTime::from_hms_opt(15, 0, 0).unwrap(),
                ))
                .build()
                .unwrap()
        }

        fn club(id: u32, name: &str, balance: i64, players: Vec<Player>) -> Club {
            Club::new(
                id,
                name.to_string(),
                Location::new(1),
                ClubFinances::new(balance, Vec::new()),
                ClubAcademy::new(3),
                ClubStatus::Professional,
                ClubColors::default(),
                TeamCollection::new(vec![Self::team(id, players)]),
                ClubFacilities::default(),
            )
        }

        /// A country with the seller squad and an (empty) buyer club.
        fn country(seller_players: Vec<Player>) -> Country {
            Self::country_with_balance(seller_players, 10_000_000)
        }

        fn country_with_balance(seller_players: Vec<Player>, seller_balance: i64) -> Country {
            let seller = Self::club(Self::SELLER_ID, "Spartak", seller_balance, seller_players);
            let buyer = Self::club(Self::BUYER_ID, "Baltika", 1_000_000, Vec::new());
            let league = League::new(
                Self::LEAGUE_ID,
                "RPL".to_string(),
                "rpl".to_string(),
                1,
                6000,
                LeagueSettings {
                    season_starting_half: DayMonthPeriod::new(1, 8, 31, 12),
                    season_ending_half: DayMonthPeriod::new(1, 1, 31, 5),
                    tier: 1,
                    promotion_spots: 0,
                    relegation_spots: 0,
                    league_group: None,
                    split_season: false,
                },
                false,
            );
            Country::builder()
                .id(1)
                .code("ru".to_string())
                .slug("russia".to_string())
                .name("Russia".to_string())
                .continent_id(1)
                .leagues(LeagueCollection::new(vec![league]))
                .clubs(vec![seller, buyer])
                .build()
                .unwrap()
        }

        /// Throwaway negotiation phase (InitialApproach) — the floor helper
        /// never reads it, but `NegotiationData` requires one.
        fn initial_phase() -> NegotiationPhase {
            let offer = TransferOffer::new(CurrencyValue::new(1.0, Currency::Usd), 2, Self::date());
            TransferNegotiation::new(1, 1, 0, 1, 2, offer, Self::date(), 0.5, 0.5, 26, 0.5)
                .phase
                .clone()
        }

        /// A permanent, domestic, unsolicited `NegotiationData` for the
        /// target with the given offer and (possibly laundered) asking price.
        fn neg_data(player_id: u32, offer: f64, asking: f64) -> NegotiationData {
            NegotiationData {
                after_loan: None,
                player_id,
                selling_club_id: Self::SELLER_ID,
                buying_club_id: Self::BUYER_ID,
                offer_amount: offer,
                is_loan: false,
                is_unsolicited: true,
                phase: Self::initial_phase(),
                selling_rep: 0.75,
                buying_rep: 0.40,
                player_age: 26,
                player_ambition: 0.5,
                asking_price: asking,
                has_market_listing: true,
                player_is_available: false,
                listing_origin: None,
                selling_country_id: None,
                selling_continent_id: None,
                selling_country_code: String::new(),
                player_sold_from: None,
                player_name: "Target".to_string(),
                selling_club_name: "Spartak".to_string(),
                offered_annual_wage: Some(50_000),
                staged_reservation_wage: None,
                staged_stance: None,
                staged_sporting_drop: None,
                staged_loan_verdict: None,
                buying_league_reputation: 6000,
                selling_league_reputation: 5_000,
                player_stage_inclination: 0.0,
                sell_on_percentage: None,
                loan_future_fee: None,
                personal_terms: None,
                foreign_seller_importance: None,
                foreign_seller_cover: None,
                foreign_seller_floor: None,
                mandate: None,
                foreign_seller_finances: None,
            }
        }

        fn history_row(year: u16, games: u16) -> PlayerStatisticsHistoryItem {
            let stats = PlayerStatistics {
                played: games,
                ..Default::default()
            };
            PlayerStatisticsHistoryItem {
                season: Season::new(year),
                team_name: "T".to_string(),
                team_slug: "t".to_string(),
                team_reputation: 0,
                league_name: "L".to_string(),
                league_slug: "l".to_string(),
                is_loan: false,
                transfer_fee: None,
                statistics: stats,
                seq_id: year as u32,
            }
        }
    }

    /// Regression #1: a Spartak-like seller's core midfielder (value in the
    /// millions) carries a strong fee floor; a Baltika-like 340K bid is far
    /// below it. The floor is anchored on the SELLER's market value, not the
    /// listing's asking price.
    #[test]
    fn core_player_floor_blocks_lowball_bid() {
        let target = Ff::player(
            100,
            150,
            26,
            5000,
            PlayerSquadStatus::KeyPlayer,
            Ff::far_contract(),
        );
        let country = Ff::country(vec![target]);
        let nd = Ff::neg_data(100, 340_000.0, 408_000.0);

        let v = SellerFeeFloor::for_permanent(&country, &nd, Ff::date())
            .expect("a core player must carry a fee floor");
        assert_eq!(v.asset_class, SquadAssetClass::CorePlayer);
        assert_eq!(v.distress, SellerDistress::None);
        assert_eq!(v.fraction, SellerFeeFloor::CORE_FLOOR);
        assert!(
            v.market_value > 1_000_000.0,
            "a CA-150 player must be valued in the millions, got {}",
            v.market_value
        );
        assert_eq!(v.min_fee, v.market_value * SellerFeeFloor::CORE_FLOOR);
        assert!(
            340_000.0 < v.min_fee,
            "a 340K bid ({}) must sit far below the core floor ({})",
            340_000.0,
            v.min_fee
        );
        assert_eq!(v.reason, NegotiationRejectionReason::PlayerTooImportant);
    }

    impl Ff {
        fn opening_seller(date: NaiveDate) -> Country {
            use crate::club::player::statistics::TestDisplay;
            use crate::{MatchTacticType, Tactics};
            let tactics = Tactics::new(MatchTacticType::T442);
            let squad = tactics
                .positions()
                .iter()
                .enumerate()
                .map(|(i, &shirt)| {
                    let mut p = Ff::player(
                        100 + i as u32,
                        140,
                        27,
                        5000,
                        PlayerSquadStatus::FirstTeamRegular,
                        Ff::far_contract(),
                    );
                    p.positions.positions[0].position = shirt;
                    p.player_attributes.condition = 10000;
                    TestDisplay::at_level(&mut p, date, 140);
                    p
                })
                .collect();
            let mut country = Ff::country(squad);
            let seller = &mut country.clubs[0];
            let main = seller.teams.main_mut().unwrap();
            main.tactics = Some(tactics);
            main.revise_coach_squad_plan(date, None);
            country
        }
    }

    impl Ff {
        fn foreign_round(
            date: NaiveDate,
            offer: f64,
            committed: bool,
            clause: bool,
        ) -> SimulatorData {
            use crate::club::player::statistics::TestDisplay;
            use crate::continent::Continent;
            use crate::transfers::market::{TransferListingOrigin, TransferListingType};
            use crate::{ContractClause, ContractClauseType, GlobalCompetitions};
            let mut seller = Self::opening_seller(date);
            seller.code = "en".into();
            let buyer_club = seller.clubs.pop().unwrap();
            let club = &mut seller.clubs[0];
            let main = club.teams.main_mut().unwrap();
            let shirt = main.players.find(109).unwrap().position();
            if clause {
                main.players
                    .find_mut(109)
                    .unwrap()
                    .contract
                    .as_mut()
                    .unwrap()
                    .clauses
                    .push(ContractClause::new(
                        15_000_000,
                        ContractClauseType::MinimumFeeReleaseToForeignClubs,
                    ));
            }
            let mut heir = Self::player(
                199,
                170,
                24,
                5000,
                PlayerSquadStatus::FirstTeamRegular,
                Self::far_contract(),
            );
            heir.positions.positions[0].position = shirt;
            TestDisplay::at_level(&mut heir, date, 170);
            main.players.add(heir);
            let staged = club.seller_cover(109, offer, Some(12), date, &[], true);
            assert!(staged.viable_route);
            let mut buyer = Self::country(Vec::new());
            buyer.id = 2;
            buyer.clubs = vec![buyer_club];
            buyer.leagues.leagues.clear();
            buyer
                .transfer_market
                .add_listing(TransferListing::new_with_origin(
                    109,
                    1,
                    1,
                    CurrencyValue::new(20_000_000.0, Currency::Usd),
                    date,
                    TransferListingType::Transfer,
                    TransferListingOrigin::SyntheticUnsolicited,
                ));
            Self::insert_negotiation(&mut buyer, offer);
            let n = buyer
                .transfer_market
                .negotiations
                .get_mut(&Self::NEG_ID)
                .unwrap();
            n.player_id = 109;
            n.phase = NegotiationPhase::ClubNegotiation {
                started: date,
                round: 3,
            };
            n.phase_expiry = date;
            n.selling_country_id = Some(1);
            n.foreign_seller_cover = Some(staged);
            if committed {
                let mut other = n.clone();
                other.id = 78;
                other.player_id = 199;
                other.advance_to_personal_terms(date);
                seller.transfer_market.negotiations.insert(other.id, other);
            }
            SimulatorData::new(
                date.and_hms_opt(12, 0, 0).unwrap(),
                vec![Continent::new(
                    1,
                    "Europe".into(),
                    vec![seller, buyer],
                    Vec::new(),
                )],
                GlobalCompetitions::new(Vec::new()),
            )
        }
    }

    #[test]
    fn foreign_fee_commitment_refreshes_the_seller_window_and_another_agreement() {
        use crate::transfers::deal::negotiation::SellerAgreement;
        use crate::utils::random::engine::RandomEngine;
        let _seed = RandomEngine::hold_seed_for_test(17);
        let date = Ff::d(2026, 8, 30);
        for (committed, clause, fee, reason) in [
            (true, false, 28_000_000.0, None),
            (false, false, 28_000_000.0, Some(SellerAgreement::Covered)),
            (
                true,
                true,
                20_000_000.0,
                Some(SellerAgreement::ReleaseClause),
            ),
            (
                true,
                false,
                60_000_000.0,
                Some(SellerAgreement::ExceptionalFee),
            ),
        ] {
            let mut world = Ff::foreign_round(date, fee, committed, clause);
            assert_eq!(
                PlanningCadence::deadline_window(world.country(2).unwrap(), date).days_left,
                Some(8)
            );
            NegotiationPass::decide_seller_fees(&mut world, date);
            let n = &world.country(2).unwrap().transfer_market.negotiations[&Ff::NEG_ID];
            let cover = n.foreign_seller_cover.unwrap();
            assert_eq!(cover.days_left, Some(1));
            assert_eq!(cover.viable_route, !committed);
            assert_eq!(
                n.seller_agreement, reason,
                "fee={fee} phase={:?} rejection={:?}",
                n.phase, n.rejection_reason
            );
            if reason.is_none() {
                assert_eq!(
                    n.rejection_reason,
                    Some(NegotiationRejectionReason::PlayerTooImportant)
                );
            }
        }
    }

    #[test]
    fn only_a_current_mandate_for_this_player_or_his_own_request_overrides_the_hold() {
        use crate::club::board::sale::ForcedSaleTarget;
        use crate::transfers::deal::negotiation::SellerAgreement;
        use crate::utils::random::engine::RandomEngine;
        let _seed = RandomEngine::hold_seed_for_test(17);
        let date = Ff::d(2026, 8, 30);
        let fee = 28_000_000.0;
        for (target, ask, requested, expected) in [
            (199, fee, false, None),
            (109, fee + 1.0, false, None),
            (109, fee, false, Some(SellerAgreement::BoardMandate)),
            (199, fee, true, Some(SellerAgreement::RequestedMove)),
        ] {
            let mut world = Ff::foreign_round(date, fee, true, false);
            let club = world.club_mut(1).unwrap();
            club.board.open_sale_mandate(
                ForcedSaleTarget {
                    player_id: target,
                    asking_price: ask,
                },
                0.0,
                date,
            );
            if requested {
                club.teams
                    .main_mut()
                    .unwrap()
                    .players
                    .find_mut(109)
                    .unwrap()
                    .statuses
                    .add(date, PlayerStatusType::Req);
            }
            NegotiationPass::decide_seller_fees(&mut world, date);
            let talk = &world.country(2).unwrap().transfer_market.negotiations[&Ff::NEG_ID];
            assert_eq!(talk.seller_agreement, expected);
        }
    }

    #[test]
    fn failed_terms_and_medicals_release_the_same_seller_commitment() {
        use crate::utils::random::engine::RandomEngine;
        let _seed = RandomEngine::hold_seed_for_test(17);
        let date = Ff::d(2026, 8, 30);
        for reason in [
            NegotiationRejectionReason::MedicalFailed,
            NegotiationRejectionReason::PlayerRejectedPersonalTerms,
        ] {
            let mut world = Ff::foreign_round(date, 28_000_000.0, true, false);
            let balance = world.club(1).unwrap().finance.balance.balance;
            let other = world
                .country_mut(1)
                .unwrap()
                .transfer_market
                .negotiations
                .get_mut(&78)
                .unwrap();
            if reason == NegotiationRejectionReason::MedicalFailed {
                other.phase = NegotiationPhase::MedicalAndFinalization { started: date };
            }
            let deal = NegotiationPass::negotiation_data(world.country(1).unwrap(), 78).unwrap();
            let country = world.country_mut(1).unwrap();
            if reason == NegotiationRejectionReason::MedicalFailed {
                let mut outcomes = NegotiationOutcomes {
                    deferred: Vec::new(),
                    free_agent_signings: Vec::new(),
                    free_agent_rejected_ids: Vec::new(),
                    player_signals: Vec::new(),
                };
                NegotiationPass::medical_failed(country, &deal, 78, &mut outcomes);
            } else {
                country
                    .transfer_market
                    .negotiations
                    .get_mut(&78)
                    .unwrap()
                    .reject_with_reason(reason);
            }
            NegotiationPass::decide_seller_fees(&mut world, date);
            let talk = &world.country(2).unwrap().transfer_market.negotiations[&Ff::NEG_ID];
            assert!(talk.seller_agreement.is_some());
            assert!(world.club(1).unwrap().transfer_plan.vacancies.is_empty());
            assert_eq!(world.club(1).unwrap().finance.balance.balance, balance);
        }
    }

    #[test]
    fn a_listed_captain_is_repriced_on_net_cash_and_actual_cover() {
        use crate::club::player::model::player::SellOnObligation;
        use crate::utils::random::engine::RandomEngine;
        let _seed = RandomEngine::hold_seed_for_test(17);
        let date = Ff::d(2026, 8, 30);
        let fee = 28_000_000.0;
        let base = Ff::foreign_round(date, fee, false, false);
        for foreign in [true, false] {
            for injured in [true, false] {
                let mut world = base.clone();
                let buyer = if foreign { 2 } else { 1 };
                if !foreign {
                    let origin = world.country_mut(2).unwrap();
                    let club = origin.clubs.pop().unwrap();
                    let market = take(&mut origin.transfer_market);
                    let domestic = world.country_mut(1).unwrap();
                    domestic.clubs.push(club);
                    domestic.transfer_market = market;
                    world =
                        SimulatorData::new(world.date, world.continents, world.global_competitions);
                }
                let team = world.country_mut(1).unwrap().clubs[0]
                    .teams
                    .main_mut()
                    .unwrap();
                team.captain_id = Some(109);
                team.players
                    .find_mut(199)
                    .unwrap()
                    .player_attributes
                    .is_injured = injured;
                let captain = team.players.find_mut(109).unwrap();
                captain.contract.as_mut().unwrap().is_transfer_listed = true;
                captain.statuses.add(date, PlayerStatusType::Lst);
                captain.sell_on_obligations.push(SellOnObligation {
                    beneficiary_club_id: Ff::BUYER_ID,
                    percentage: 0.125,
                });
                let country = world.country_mut(buyer).unwrap();
                let talk = country
                    .transfer_market
                    .negotiations
                    .get_mut(&Ff::NEG_ID)
                    .unwrap();
                talk.selling_country_id = foreign.then_some(1);
                talk.current_offer
                    .clauses
                    .push(TransferClause::Installments(
                        CurrencyValue::new(8_000_000.0, Currency::Usd),
                        2,
                    ));
                NegotiationPass::decide_seller_fees(&mut world, date);
                let talk = &world.country(buyer).unwrap().transfer_market.negotiations[&Ff::NEG_ID];
                let cover = talk.foreign_seller_cover.unwrap();
                assert!(cover.first_choice && cover.marketed);
                assert_eq!(cover.viable_route, !injured);
                assert_eq!(
                    cover.net_cash,
                    if foreign { 24_500_000.0 } else { 16_500_000.0 }
                );
                if injured {
                    assert_eq!(
                        talk.rejection_reason,
                        Some(NegotiationRejectionReason::PlayerTooImportant)
                    );
                    assert!(talk.seller_agreement.is_none());
                }
            }
        }
    }

    #[cfg(feature = "match-stub")]
    mod seasons {
        use super::*;
        include!("negotiations/season.rs");
    }

    #[test]
    fn opening_window_seller_replay() {
        use crate::club::tick::{DepartedPlayer, DepartureKind};
        use crate::utils::random::engine::RandomEngine;
        let _seed = RandomEngine::hold_seed_for_test(17);
        for foreign in [false, true] {
            for offer in [20_000_000.0, 40_000_000.0] {
                RandomEngine::with_country_stream(1701, || {
                    let date = Ff::d(2026, 8, 1);
                    let mut country = Ff::opening_seller(date);
                    let seller = &mut country.clubs[0];
                    let target = 109;
                    let mut departed =
                        DepartedPlayer::read(seller, target, DepartureKind::Sold, date).unwrap();
                    let cover = seller.seller_cover(target, offer, Some(30), date, &[], foreign);
                    let asking = 20_000_000.0;
                    let mut nd = Ff::neg_data(target, offer, asking);
                    if foreign {
                        nd.selling_country_id = Some(2);
                        nd.foreign_seller_cover = Some(cover);
                    }
                    Ff::insert_negotiation(&mut country, offer);
                    let negotiation = country
                        .transfer_market
                        .negotiations
                        .get_mut(&Ff::NEG_ID)
                        .unwrap();
                    negotiation.player_id = target;
                    negotiation.phase = NegotiationPhase::ClubNegotiation {
                        started: date,
                        round: 3,
                    };
                    nd.foreign_seller_cover = Some(cover);
                    let mut outcomes = NegotiationOutcomes {
                        deferred: vec![],
                        free_agent_signings: vec![],
                        free_agent_rejected_ids: vec![],
                        player_signals: vec![],
                    };
                    NegotiationPass::resolve_club_negotiation(
                        &mut country,
                        Ff::NEG_ID,
                        &nd,
                        3,
                        date,
                        &mut outcomes,
                    );
                    let deal = &country.transfer_market.negotiations[&Ff::NEG_ID];
                    let agreed = matches!(deal.phase, NegotiationPhase::PersonalTerms { .. });
                    println!(
                        "seed=1701 date={date} foreign={foreign} seller_days=30 committed=[] forwards=[109,110] level={} asking={asking} offer={offer} forced=false cover={cover:?} phase={:?} reason={:?}",
                        departed.level, deal.phase, deal.rejection_reason
                    );
                    assert_eq!(agreed, offer == 40_000_000.0);
                    if !agreed {
                        assert_eq!(
                            deal.rejection_reason,
                            Some(NegotiationRejectionReason::PlayerTooImportant)
                        );
                    }
                    let seller = &mut country.clubs[0];
                    if agreed {
                        departed.fee = offer;
                        seller
                            .teams
                            .main_mut()
                            .unwrap()
                            .players
                            .take_player(&target);
                        seller.on_player_departed(&departed);
                    }
                    for v in &seller.transfer_plan.vacancies {
                        let holder = seller.shirt_holder(&departed, date.succ_opt().unwrap());
                        println!(
                            "next review={:?} reserve={}",
                            v.judge(holder, date.succ_opt().unwrap()),
                            v.reserve
                        );
                    }
                    assert_eq!(!seller.transfer_plan.vacancies.is_empty(), agreed);
                });
            }
        }
    }

    /// Shared seller squad for the end-to-end floor tests: a recent regular
    /// tagged `NotYetSet` (so the plausibility importance gate does not
    /// fire and only the market-value floor is in play) plus two stronger
    /// squadmates.
    impl Ff {
        fn floor_squad() -> Vec<Player> {
            use crate::club::player::statistics::TestDisplay;
            let mut target = Ff::player(
                100,
                130,
                26,
                2000,
                PlayerSquadStatus::NotYetSet,
                Ff::far_contract(),
            );
            target
                .statistics_history
                .items
                .push(Ff::history_row(2025, 14)); // recent regular
            target.statistics.played = 2; // thin current sample
            let shirt = PlayerPositionType::MidfielderCenter;
            for days_ago in [7, 14] {
                TestDisplay::record(
                    &mut target,
                    Self::date() - chrono::Duration::days(days_ago),
                    shirt,
                    7.5,
                );
            }
            let mut better_a = Ff::player(
                101,
                142,
                27,
                2000,
                PlayerSquadStatus::NotYetSet,
                Ff::far_contract(),
            );
            let mut better_b = Ff::player(
                102,
                138,
                25,
                2000,
                PlayerSquadStatus::NotYetSet,
                Ff::far_contract(),
            );
            TestDisplay::at_level(&mut better_a, Self::date(), 142);
            TestDisplay::at_level(&mut better_b, Self::date(), 138);
            vec![target, better_a, better_b]
        }

        fn insert_negotiation(country: &mut Country, offer_amount: f64) {
            let offer = TransferOffer::new(
                CurrencyValue::new(offer_amount, Currency::Usd),
                Ff::BUYER_ID,
                Ff::date(),
            );
            let neg = TransferNegotiation::new(
                Ff::NEG_ID,
                100,
                0,
                Ff::SELLER_ID,
                Ff::BUYER_ID,
                offer,
                Ff::date(),
                0.75,
                0.40,
                26,
                0.5,
            );
            country.transfer_market.negotiations.insert(Ff::NEG_ID, neg);
        }
    }

    /// Regression #2a: a below-floor bid mid-rounds is NOT an instant
    /// walk-away — the seller stays at the table and the buyer's escalation
    /// is steered up toward the floor, deterministically (a below-floor bid
    /// can never be accepted, so the escalation branch always runs).
    #[test]
    fn below_floor_bid_escalates_toward_floor_instead_of_dying() {
        let mut country = Ff::country(Ff::floor_squad());
        Ff::insert_negotiation(&mut country, 340_000.0);

        // Synthetic-style asking (offer × 1.2) — the exact laundering that
        // made the bug's ratio look healthy. The floor ignores it.
        let nd = Ff::neg_data(100, 340_000.0, 408_000.0);
        let floor = SellerFeeFloor::for_permanent(&country, &nd, Ff::date())
            .expect("assessed first-team player");
        assert!(
            floor.min_fee > nd.offer_amount,
            "bid {} below seller floor {}",
            nd.offer_amount,
            floor.min_fee
        );
        let mut outcomes = NegotiationOutcomes {
            deferred: Vec::new(),
            free_agent_signings: Vec::new(),
            free_agent_rejected_ids: Vec::new(),
            player_signals: Vec::new(),
        };
        NegotiationPass::resolve_club_negotiation(
            &mut country,
            Ff::NEG_ID,
            &nd,
            1,
            Ff::date(),
            &mut outcomes,
        );

        let neg = &country.transfer_market.negotiations[&Ff::NEG_ID];
        assert_eq!(
            neg.status,
            NegotiationStatus::Countered,
            "round 1 must counter (escalate), not terminally reject"
        );
        assert!(
            neg.current_offer.base_fee.amount > 340_000.0,
            "the escalated bid ({}) must move up toward the floor",
            neg.current_offer.base_fee.amount
        );
    }

    /// Regression #2b: end-to-end — a bid still below the market-value
    /// floor on the FINAL round is rejected deterministically (before any
    /// acceptance roll), so no deal can ever CLOSE below the floor. The
    /// low-budget 340K laundered-asking protection is intact, one phase
    /// after the approach.
    #[test]
    fn below_floor_bid_rejected_at_final_round_end_to_end() {
        let mut country = Ff::country(Ff::floor_squad());
        Ff::insert_negotiation(&mut country, 340_000.0);

        let nd = Ff::neg_data(100, 340_000.0, 408_000.0);
        let mut outcomes = NegotiationOutcomes {
            deferred: Vec::new(),
            free_agent_signings: Vec::new(),
            free_agent_rejected_ids: Vec::new(),
            player_signals: Vec::new(),
        };
        NegotiationPass::resolve_club_negotiation(
            &mut country,
            Ff::NEG_ID,
            &nd,
            3,
            Ff::date(),
            &mut outcomes,
        );

        let neg = &country.transfer_market.negotiations[&Ff::NEG_ID];
        assert_eq!(
            neg.status,
            NegotiationStatus::Rejected,
            "a 340K bid for a valued first-team player must be rejected"
        );
        assert_eq!(
            neg.rejection_reason,
            Some(NegotiationRejectionReason::AskingPriceTooHigh),
            "the rejection must come from the market-value fee floor"
        );
    }

    /// P0a regression: a FAIR (at-asking) bid for an important, non-listed
    /// core player must no longer be walled off up front as
    /// `PlayerTooImportant`. Before the floor/ceiling reconciliation the
    /// importance multiplier (~1.85× asking for a core man) was an
    /// unreachable wall, so any at-asking bid died deterministically with
    /// `PlayerTooImportant` before a single acceptance roll — no buyer
    /// could ever sign an established player. The bid may still fail the
    /// acceptance roll (`SellerRefusedToNegotiate`), but never on the wall.
    #[test]
    fn fair_bid_for_core_player_is_not_walled_off_as_too_important() {
        let target = Ff::player(
            100,
            150,
            26,
            5000,
            PlayerSquadStatus::KeyPlayer,
            Ff::far_contract(),
        );
        let mut country = Ff::country(vec![target]);
        // Offer == asking (ratio 1.0), both far above the market-value
        // floor so `SellerFeeFloor` passes and only the (now-removed)
        // importance wall could have rejected it.
        let neg = TransferNegotiation::new(
            Ff::NEG_ID,
            100,
            0,
            Ff::SELLER_ID,
            Ff::BUYER_ID,
            TransferOffer::new(
                CurrencyValue::new(50_000_000.0, Currency::Usd),
                Ff::BUYER_ID,
                Ff::date(),
            ),
            Ff::date(),
            0.75,
            0.40,
            26,
            0.5,
        );
        country.transfer_market.negotiations.insert(Ff::NEG_ID, neg);
        let nd = Ff::neg_data(100, 50_000_000.0, 50_000_000.0);
        let mut outcomes = NegotiationOutcomes {
            deferred: Vec::new(),
            free_agent_signings: Vec::new(),
            free_agent_rejected_ids: Vec::new(),
            player_signals: Vec::new(),
        };
        NegotiationPass::resolve_initial_approach(
            &mut country,
            Ff::NEG_ID,
            &nd,
            Ff::date(),
            &mut outcomes,
        );

        let neg = &country.transfer_market.negotiations[&Ff::NEG_ID];
        assert_ne!(
            neg.rejection_reason,
            Some(NegotiationRejectionReason::PlayerTooImportant),
            "a fair at-asking bid must not be walled off as too-important"
        );
    }

    /// Regression #3: an explicit `NotNeeded` surplus tag is a strong
    /// distressed reason — the importance premium is waived — but a valuable
    /// player still keeps the low distressed residual floor, so a 340K bid is
    /// rejected (the seller would release him free before giving him away).
    #[test]
    fn not_needed_player_keeps_distressed_residual_floor() {
        let target = Ff::player(
            100,
            150,
            26,
            5000,
            PlayerSquadStatus::NotNeeded,
            Ff::far_contract(),
        );
        let country = Ff::country(vec![target]);
        let nd = Ff::neg_data(100, 340_000.0, 408_000.0);

        let v = SellerFeeFloor::for_permanent(&country, &nd, Ff::date())
            .expect("a valuable NotNeeded player keeps a distressed residual floor");
        assert_eq!(v.distress, SellerDistress::Strong);
        assert_eq!(v.fraction, SellerFeeFloor::DISTRESSED_RESIDUAL);
        assert!(
            340_000.0 < v.min_fee,
            "a 340K bid ({}) is still below the distressed floor ({})",
            340_000.0,
            v.min_fee
        );
    }

    /// Regression #4: a transfer-listed first-team player gets only a MODEST
    /// discount — the floor stays at ~60% of market value, never a fraction
    /// of it. "Listed status alone" must not unlock a 340K sale.
    #[test]
    fn listed_first_team_player_keeps_modest_floor() {
        let mut target = Ff::player(
            100,
            150,
            26,
            5000,
            PlayerSquadStatus::FirstTeamRegular,
            Ff::far_contract(),
        );
        target.statuses.add(Ff::date(), PlayerStatusType::Lst);
        let country = Ff::country(vec![target]);
        let nd = Ff::neg_data(100, 340_000.0, 408_000.0);

        let v = SellerFeeFloor::for_permanent(&country, &nd, Ff::date())
            .expect("a listed first-team player still carries a floor");
        assert_eq!(v.asset_class, SquadAssetClass::FirstTeamUseful);
        assert_eq!(v.distress, SellerDistress::Modest);
        assert_eq!(
            v.fraction,
            SellerFeeFloor::FIRST_TEAM_FLOOR - SellerFeeFloor::MODEST_DISCOUNT
        );
        assert!(
            v.fraction >= 0.60,
            "a listed first-team floor must stay at/above 60% of value, got {}",
            v.fraction
        );
        assert!(340_000.0 < v.min_fee);
    }

    /// Regression #5: a genuine low-ability surplus player (well below the
    /// squad level, no distress) carries NO importance floor, so an
    /// around-value 340K sale can complete.
    #[test]
    fn genuine_low_value_surplus_has_no_floor() {
        // Four strong midfielders so the fringe man is clearly below the
        // squad average → inferred TrueSurplus (not via NotNeeded, so no
        // distressed residual either).
        let mut squad: Vec<Player> = (200..204)
            .map(|id| {
                Ff::player(
                    id,
                    140,
                    26,
                    1000,
                    PlayerSquadStatus::NotYetSet,
                    Ff::far_contract(),
                )
            })
            .collect();
        squad.push(Ff::player(
            100,
            95,
            33,
            500,
            PlayerSquadStatus::MainBackupPlayer,
            Ff::far_contract(),
        ));
        let country = Ff::country(squad);
        let nd = Ff::neg_data(100, 340_000.0, 400_000.0);

        assert!(
            SellerFeeFloor::for_permanent(&country, &nd, Ff::date()).is_none(),
            "a genuine low-value surplus player must carry no importance floor"
        );
    }

    /// Regression #6: a contract running down (<6 months) is a strong
    /// distressed reason — the floor collapses to the distressed residual, so
    /// a meaningfully lower fee can complete. Documents the allowed discount.
    #[test]
    fn near_expiry_contract_collapses_floor_to_residual() {
        let target = Ff::player(
            100,
            150,
            26,
            5000,
            PlayerSquadStatus::FirstTeamRegular,
            Ff::d(2026, 11, 1), // ~4 months from the test date
        );
        let country = Ff::country(vec![target]);
        let nd = Ff::neg_data(100, 340_000.0, 408_000.0);

        let v = SellerFeeFloor::for_permanent(&country, &nd, Ff::date())
            .expect("a near-expiry first-team player keeps the residual floor");
        assert_eq!(v.distress, SellerDistress::Strong);
        assert_eq!(v.fraction, SellerFeeFloor::DISTRESSED_RESIDUAL);
        // The allowed discount: the floor is well below the healthy 70%
        // first-team floor — a near-expiry player genuinely goes cheaper.
        assert!(v.fraction < SellerFeeFloor::FIRST_TEAM_FLOOR);
    }

    /// A board that reviewed a man the market would not take has named the
    /// fee it accepts; the importance floor must not re-raise it. Until it
    /// has, the listing leaves the floor exactly where it was.
    #[test]
    fn a_reviewed_board_floor_is_honoured() {
        let mut target = Ff::player(
            100,
            150,
            26,
            5000,
            PlayerSquadStatus::FirstTeamRegular,
            Ff::far_contract(),
        );
        target.statuses.add(Ff::date(), PlayerStatusType::Lst);
        let unlisted = Ff::country(vec![target.clone()]);
        let mut country = Ff::country(vec![target]);
        country.transfer_market.add_listing(TransferListing::new(
            100,
            Ff::SELLER_ID,
            Ff::SELLER_ID,
            CurrencyValue::new(3_000_000.0, Currency::Usd),
            Ff::date(),
            TransferListingType::Transfer,
        ));
        let nd = Ff::neg_data(100, 400_000.0, 3_000_000.0);

        let before = SellerFeeFloor::for_permanent(&unlisted, &nd, Ff::date()).unwrap();
        let listed = SellerFeeFloor::for_permanent(&country, &nd, Ff::date()).unwrap();
        assert_eq!(listed.min_fee, before.min_fee);
        assert!(400_000.0 < listed.min_fee);

        country.transfer_market.listings[0].board_floor = Some(400_000.0);
        let reviewed = SellerFeeFloor::for_permanent(&country, &nd, Ff::date()).unwrap();
        assert_eq!(reviewed.min_fee, 400_000.0);
    }

    /// Regression #8: the stale-listing decay floors an asking price at
    /// 0.6 × original. A core player's fee floor (0.8 × market value) sits
    /// ABOVE that deepest decay, so even a bid at the fully-decayed asking
    /// can't prise him away — the floor tracks his value, not the listing.
    #[test]
    fn decay_cannot_breach_important_player_floor() {
        let target = Ff::player(
            100,
            150,
            26,
            5000,
            PlayerSquadStatus::KeyPlayer,
            Ff::far_contract(),
        );
        let country = Ff::country(vec![target]);
        let nd = Ff::neg_data(100, 340_000.0, 408_000.0);

        let v = SellerFeeFloor::for_permanent(&country, &nd, Ff::date()).unwrap();
        let deepest_decay_bid = v.market_value * 0.6; // market.rs decay floor
        assert!(
            deepest_decay_bid < v.min_fee,
            "a bid at the deepest listing decay ({}) must still fall below the \
             core fee floor ({})",
            deepest_decay_bid,
            v.min_fee
        );
    }
}

#[cfg(test)]
mod saga_visibility_tests {
    //! The formerly-silent middle of the transfer saga: fee agreed →
    //! `TransferTalksExpected` + `Bid`, personal terms agreed → `Trn`,
    //! any death of the deal surrenders the badges, and a foreign
    //! player's beat rides up on `outcomes.player_signals` instead of
    //! being dropped.

    use super::*;
    use crate::PlayerSquadStatus;
    use crate::academy::ClubAcademy;
    use crate::club::player::model::builder::PlayerBuilder;
    use crate::league::{DayMonthPeriod, League, LeagueCollection, LeagueSettings};
    use crate::shared::fullname::FullName;
    use crate::shared::{Currency, CurrencyValue, Location};
    use crate::transfers::deal::negotiation::TransferNegotiation;
    use crate::transfers::deal::offer::TransferOffer;
    use crate::{
        Club, ClubColors, ClubFacilities, ClubFinances, ClubStatus, HappinessEventType,
        PersonAttributes, Player, PlayerAttributes, PlayerClubContract, PlayerCollection,
        PlayerPosition, PlayerPositionType, PlayerPositions, PlayerSkills, StaffCollection, Team,
        TeamCollection, TeamReputation, TeamType, TrainingSchedule,
    };
    use chrono::NaiveTime;

    struct Sv;

    impl Sv {
        const SELLER_ID: u32 = 1;
        const BUYER_ID: u32 = 2;
        const PLAYER_ID: u32 = 100;

        fn date() -> NaiveDate {
            NaiveDate::from_ymd_opt(2026, 7, 10).unwrap()
        }

        fn player(id: u32) -> Player {
            let attrs = PlayerAttributes {
                current_ability: 120,
                potential_ability: 120,
                current_reputation: 2000,
                ..Default::default()
            };
            let mut contract =
                PlayerClubContract::new(50_000, NaiveDate::from_ymd_opt(2029, 6, 30).unwrap());
            contract.squad_status = PlayerSquadStatus::FirstTeamRegular;
            PlayerBuilder::new()
                .id(id)
                .full_name(FullName::new("Saga".to_string(), format!("P{id}")))
                .birth_date(NaiveDate::from_ymd_opt(2000, 1, 1).unwrap())
                .country_id(1)
                .attributes(PersonAttributes::default())
                .skills(PlayerSkills::flat_for_ability(120))
                .positions(PlayerPositions {
                    positions: vec![PlayerPosition {
                        position: PlayerPositionType::MidfielderCenter,
                        level: 18,
                    }],
                })
                .player_attributes(attrs)
                .contract(Some(contract))
                .build()
                .unwrap()
        }

        fn club(id: u32, players: Vec<Player>) -> Club {
            let team = Team::builder()
                .id(id * 10)
                .league_id(Some(1))
                .club_id(id)
                .name(format!("club-{id}"))
                .slug(format!("club-{id}"))
                .team_type(TeamType::Main)
                .players(PlayerCollection::new(players))
                .staffs(StaffCollection::new(Vec::new()))
                .reputation(TeamReputation::new(6000, 6000, 6000))
                .training_schedule(TrainingSchedule::new(
                    NaiveTime::from_hms_opt(9, 0, 0).unwrap(),
                    NaiveTime::from_hms_opt(15, 0, 0).unwrap(),
                ))
                .build()
                .unwrap();
            Club::new(
                id,
                format!("Club {id}"),
                Location::new(1),
                ClubFinances::new(10_000_000, Vec::new()),
                ClubAcademy::new(3),
                ClubStatus::Professional,
                ClubColors::default(),
                TeamCollection::new(vec![team]),
                ClubFacilities::default(),
            )
        }

        fn country(seller_players: Vec<Player>) -> Country {
            let league = League::new(
                1,
                "L".to_string(),
                "l".to_string(),
                1,
                6000,
                LeagueSettings {
                    season_starting_half: DayMonthPeriod::new(1, 8, 31, 12),
                    season_ending_half: DayMonthPeriod::new(1, 1, 31, 5),
                    tier: 1,
                    promotion_spots: 0,
                    relegation_spots: 0,
                    league_group: None,
                    split_season: false,
                },
                false,
            );
            Country::builder()
                .id(1)
                .code("ru".to_string())
                .slug("russia".to_string())
                .name("Russia".to_string())
                .continent_id(1)
                .leagues(LeagueCollection::new(vec![league]))
                .clubs(vec![
                    Self::club(Self::SELLER_ID, seller_players),
                    Self::club(Self::BUYER_ID, Vec::new()),
                ])
                .build()
                .unwrap()
        }

        fn neg_data(selling_country_id: Option<u32>) -> NegotiationData {
            let offer = TransferOffer::new(
                CurrencyValue::new(1_000_000.0, Currency::Usd),
                2,
                Self::date(),
            );
            let phase = TransferNegotiation::new(
                1,
                Self::PLAYER_ID,
                0,
                1,
                2,
                offer,
                Self::date(),
                0.5,
                0.9,
                26,
                0.5,
            )
            .phase
            .clone();
            NegotiationData {
                after_loan: None,
                player_id: Self::PLAYER_ID,
                selling_club_id: Self::SELLER_ID,
                buying_club_id: Self::BUYER_ID,
                offer_amount: 1_000_000.0,
                is_loan: false,
                is_unsolicited: true,
                phase,
                selling_rep: 0.50,
                buying_rep: 0.90,
                player_age: 26,
                player_ambition: 0.5,
                asking_price: 1_000_000.0,
                has_market_listing: true,
                player_is_available: true,
                listing_origin: None,
                selling_country_id,
                selling_continent_id: None,
                selling_country_code: String::new(),
                player_sold_from: None,
                player_name: "Saga Target".to_string(),
                selling_club_name: "Club 1".to_string(),
                offered_annual_wage: Some(60_000),
                staged_reservation_wage: None,
                staged_stance: None,
                staged_sporting_drop: None,
                staged_loan_verdict: None,
                buying_league_reputation: 6000,
                selling_league_reputation: 5_000,
                player_stage_inclination: 0.0,
                sell_on_percentage: None,
                loan_future_fee: None,
                personal_terms: None,
                foreign_seller_importance: None,
                foreign_seller_cover: None,
                foreign_seller_floor: None,
                mandate: None,
                foreign_seller_finances: None,
            }
        }

        fn outcomes() -> NegotiationOutcomes {
            NegotiationOutcomes {
                deferred: Vec::new(),
                free_agent_signings: Vec::new(),
                free_agent_rejected_ids: Vec::new(),
                player_signals: Vec::new(),
            }
        }

        fn target(country: &Country) -> &Player {
            CountryRoster::find(country, Self::PLAYER_ID).expect("target present")
        }

        fn has_event(player: &Player, kind: HappinessEventType) -> bool {
            player
                .happiness
                .recent_events
                .iter()
                .any(|e| e.event_type == kind)
        }
    }

    #[test]
    fn fee_agreed_beat_sets_bid_and_fires_talks_expected() {
        let mut country = Sv::country(vec![Sv::player(Sv::PLAYER_ID)]);
        let mut outcomes = Sv::outcomes();
        let nd = Sv::neg_data(None);

        NegotiationPass::notify_player_stage(
            &mut country,
            &mut outcomes,
            &nd,
            TransferInterestStage::NegotiationsOpened,
            TransferInterestSource::ClubBriefing,
            false,
        );
        NegotiationPass::set_saga_status(&mut country, &nd, PlayerStatusType::Bid, Sv::date());

        let p = Sv::target(&country);
        assert!(
            Sv::has_event(p, HappinessEventType::TransferTalksExpected),
            "the fee-agreed beat must surface as TransferTalksExpected"
        );
        assert!(
            p.statuses.has(PlayerStatusType::Bid),
            "an accepted bid must stamp the Bid badge"
        );
        assert!(
            outcomes.player_signals.is_empty(),
            "domestic beats deliver inline"
        );
    }

    #[test]
    fn mandatory_purchases_need_a_separate_permanent_agreement() {
        use chrono::Duration;
        let mut data = Sv::neg_data(None);
        data.is_loan = true;
        data.loan_future_fee = Some((500_000, true));
        let cfg = AppraisalConfig::default();
        let stance = PlayerStance::on_contract(23, 36, 100_000);
        let offer = OfferView {
            kind: OfferKind::Loan,
            offered_wage: 100_000.,
            contract_years: Some(3),
            available_from: Some(Sv::date()),
            ..OfferView::neutral()
        };
        let refusal = |data: &NegotiationData, offer: &OfferView| {
            NegotiationPass::loan_refusal(data, &stance, offer, 0., &cfg)
        };
        assert_eq!(refusal(&data, &offer), Some(TermsRefusalCause::WageDemand));
        data.personal_terms = Some(PersonalTermsOffer {
            loan_end: Some(Sv::date() + Duration::days(180)),
            contract_years: Some(3),
            annual_wage: Some(2_000),
            ..Default::default()
        });
        assert!(refusal(&data, &offer).is_some());
        data.personal_terms.as_mut().unwrap().annual_wage = Some(350_000);
        assert!(refusal(&data, &offer).is_none());
        assert!(
            refusal(
                &data,
                &OfferView {
                    contract_years: None,
                    ..offer
                }
            )
            .is_some()
        );
        data.loan_future_fee = Some((500_000, false));
        data.personal_terms = None;
        assert!(refusal(&data, &offer).is_none());
    }

    #[test]
    fn terms_agreed_swaps_bid_for_trn() {
        let mut country = Sv::country(vec![Sv::player(Sv::PLAYER_ID)]);
        let nd = Sv::neg_data(None);

        NegotiationPass::set_saga_status(&mut country, &nd, PlayerStatusType::Bid, Sv::date());
        NegotiationPass::set_saga_status(&mut country, &nd, PlayerStatusType::Trn, Sv::date());

        let p = Sv::target(&country);
        assert!(
            !p.statuses.has(PlayerStatusType::Bid),
            "Trn replaces Bid — the deal has moved past the fee stage"
        );
        assert!(
            p.statuses.has(PlayerStatusType::Trn),
            "agreed personal terms must stamp the Trn badge"
        );
    }

    #[test]
    fn dead_saga_clears_the_badges() {
        let mut country = Sv::country(vec![Sv::player(Sv::PLAYER_ID)]);
        let nd = Sv::neg_data(None);
        NegotiationPass::set_saga_status(&mut country, &nd, PlayerStatusType::Trn, Sv::date());

        NegotiationPass::clear_saga_statuses(&mut country, 1, Sv::PLAYER_ID);

        let p = Sv::target(&country);
        assert!(
            !p.statuses.has(PlayerStatusType::Bid) && !p.statuses.has(PlayerStatusType::Trn),
            "a dead deal must surrender both saga badges"
        );
    }

    #[test]
    fn surviving_second_bidder_keeps_the_badge() {
        let mut country = Sv::country(vec![Sv::player(Sv::PLAYER_ID)]);
        let nd = Sv::neg_data(None);
        NegotiationPass::set_saga_status(&mut country, &nd, PlayerStatusType::Bid, Sv::date());

        // A SECOND buyer's negotiation for the same player is already past
        // the fee-agreed line — the dying first deal must not strip the
        // badge the survivor still justifies.
        let offer = TransferOffer::new(
            CurrencyValue::new(2_000_000.0, Currency::Usd),
            2,
            Sv::date(),
        );
        let mut survivor = TransferNegotiation::new(
            99,
            Sv::PLAYER_ID,
            0,
            Sv::SELLER_ID,
            7,
            offer,
            Sv::date(),
            0.5,
            0.9,
            26,
            0.5,
        );
        survivor.advance_to_personal_terms(Sv::date());
        country.transfer_market.negotiations.insert(99, survivor);

        NegotiationPass::clear_saga_statuses(&mut country, 1, Sv::PLAYER_ID);

        let p = Sv::target(&country);
        assert!(
            p.statuses.has(PlayerStatusType::Bid),
            "a live second bid past the fee line keeps the badge alive"
        );
    }

    #[test]
    fn foreign_beat_is_deferred_not_dropped() {
        let mut country = Sv::country(Vec::new());
        let mut outcomes = Sv::outcomes();
        let nd = Sv::neg_data(Some(42));

        NegotiationPass::notify_player_stage(
            &mut country,
            &mut outcomes,
            &nd,
            TransferInterestStage::MoveCollapsed,
            TransferInterestSource::ConfirmedApproach,
            false,
        );

        assert_eq!(
            outcomes.player_signals.len(),
            1,
            "the beat must ride up for Phase C"
        );
        let s = &outcomes.player_signals[0];
        assert_eq!(s.player_id, Sv::PLAYER_ID);
        assert_eq!(s.selling_country_id, 42);
        assert_eq!(s.interested_club_id, Sv::BUYER_ID);
        assert_eq!(s.stage, TransferInterestStage::MoveCollapsed);
        assert_eq!(
            s.buyer_country_id, 1,
            "buyer country is the processing country"
        );
    }

    #[test]
    fn pool_free_agent_gets_no_saga_badges() {
        let mut country = Sv::country(vec![Sv::player(Sv::PLAYER_ID)]);
        let mut nd = Sv::neg_data(None);
        nd.selling_club_id = 0; // global-pool free agent

        NegotiationPass::set_saga_status(&mut country, &nd, PlayerStatusType::Bid, Sv::date());
        let p = Sv::target(&country);
        assert!(
            !p.statuses.has(PlayerStatusType::Bid),
            "pool free agents have their own market-state machinery"
        );
    }
}

#[cfg(test)]
mod seller_windfall_tests {
    use super::SellerWindfall;

    /// A mid-table Super Lig club: roughly $113M a year of income, a $72M
    /// wage bill and a $72M wage budget — the club that held the reported
    /// player for seven seasons.
    struct Exporter;

    impl Exporter {
        const INCOME: i64 = 113_000_000;
        const WAGES: i64 = 71_900_000;
        const WAGE_BUDGET: i64 = 72_200_000;

        fn windfall(fee: f64) -> SellerWindfall {
            SellerWindfall::of(fee, Self::INCOME, Self::WAGES, Self::WAGE_BUDGET)
        }
    }

    #[test]
    fn an_ordinary_fee_changes_nothing() {
        // A $10M bid is 9% of the year — below `W0`. The seller behaves
        // exactly as it always did, which is what keeps peer-to-peer
        // haggling unchanged.
        let w = Exporter::windfall(10_000_000.0);
        assert_eq!(w.ratio, 0.0, "ratio {}", w.ratio);
    }

    #[test]
    fn a_fee_worth_half_the_year_is_answered_by_the_chairman() {
        // $53M against $113M of income — the reported player's own market
        // value. This is the case the whole model exists for.
        let w = Exporter::windfall(53_000_000.0);
        assert!(
            w.ratio > 0.6,
            "a fee worth ~47% of annual income must read as a near-total windfall, got {}",
            w.ratio
        );
        assert!(w.reservation_ease() > 0.15, "{}", w.reservation_ease());
    }

    #[test]
    fn the_windfall_saturates_rather_than_running_away() {
        let huge = Exporter::windfall(500_000_000.0);
        assert_eq!(huge.ratio, 1.0);
        assert!(
            huge.reservation_ease() <= 0.35,
            "the reservation ease must stay bounded, got {}",
            huge.reservation_ease()
        );
    }

    #[test]
    fn a_club_at_its_wage_ceiling_eases_even_on_a_modest_fee() {
        // Wage bill at 99.6% of budget: the sale funds the squad. The ease
        // is real but small — this is acceptance, never availability.
        let pressed = SellerWindfall::of(10_000_000.0, Exporter::INCOME, 72_000_000, 72_200_000);
        assert_eq!(pressed.ratio, 0.0, "the fee itself is ordinary");
        assert!(pressed.wage_pressure > 0.0, "{}", pressed.wage_pressure);
        assert!(
            pressed.reservation_ease() <= 0.10,
            "wage pressure alone must not move the reservation far: {}",
            pressed.reservation_ease()
        );
    }

    #[test]
    fn a_club_with_wage_room_feels_no_pressure() {
        let roomy = SellerWindfall::of(10_000_000.0, Exporter::INCOME, 40_000_000, 72_200_000);
        assert_eq!(roomy.wage_pressure, 0.0);
    }

    #[test]
    fn an_unknown_seller_behaves_exactly_as_before() {
        // No income on record (a freshly generated world, or a foreign
        // seller whose snapshot is missing): the model must be inert, not
        // guess.
        let unknown = SellerWindfall::of(50_000_000.0, 0, 0, 0);
        assert_eq!(unknown.ratio, 0.0);
        assert_eq!(unknown.reservation_ease(), 0.0);
        assert_eq!(SellerWindfall::none().reservation_ease(), 0.0);
    }
}

#[cfg(test)]
mod book_floor_tests {
    use super::*;
    use crate::club::board::ClubBoard;
    use crate::club::board::mandate::{MandateAuthor, MandatePurpose, SigningMandate};
    use crate::club::player::builder::PlayerBuilder;
    use crate::shared::fullname::FullName;
    use crate::transfers::squad::ledger::LedgerPressure;
    use crate::{
        PersonAttributes, Player, PlayerAttributes, PlayerFieldPositionGroup, PlayerPlan,
        PlayerPosition, PlayerPositionType, PlayerPositions, PlayerSkills,
    };

    /// Replaces `sunk_cost_floor_tests`. Same shape, different owner: the
    /// paid fee is no longer a decay constant on the player but an
    /// unamortised balance on his mandate, and how much of it the club
    /// will write off is its board's decision.
    struct BookFixtures;

    impl BookFixtures {
        const PAID: f64 = 18_000_000.0;

        fn d(y: i32, m: u32, day: u32) -> NaiveDate {
            NaiveDate::from_ymd_opt(y, m, day).unwrap()
        }

        fn bought(contract_started: NaiveDate, last_transfer: NaiveDate) -> Player {
            let attrs = PlayerAttributes {
                current_ability: 140,
                ..Default::default()
            };
            let mut player = PlayerBuilder::new()
                .id(1)
                .full_name(FullName::new("Marquee".to_string(), "Signing".to_string()))
                .birth_date(Self::d(1998, 1, 1))
                .country_id(1)
                .attributes(PersonAttributes::default())
                .skills(PlayerSkills::default())
                .positions(PlayerPositions {
                    positions: vec![PlayerPosition {
                        position: PlayerPositionType::Striker,
                        level: 18,
                    }],
                })
                .player_attributes(attrs)
                .build()
                .unwrap();
            player.sold_from = Some((99, Self::PAID));
            player.last_transfer_date = Some(last_transfer);
            player.install_permanent_contract_with_terms(
                contract_started,
                6000,
                6000,
                Some(2_000_000),
                None,
            );
            if let Some(contract) = player.contract.as_mut() {
                contract.started = Some(contract_started);
            }
            player.plan = Some(PlayerPlan::from_mandate(
                SigningMandate::new(
                    MandatePurpose::Starter,
                    PlayerFieldPositionGroup::Forward,
                    28,
                    last_transfer,
                    MandateAuthor::Manager,
                )
                .with_money(Self::PAID, 24_000_000.0),
                last_transfer,
            ));
            player
        }

        fn quiet() -> LedgerPressure {
            LedgerPressure {
                cash_need: 0.0,
                wage_pressure: 0.0,
            }
        }
    }

    /// The Galatasaray → Gaziantep shape: bought in the summer, on the
    /// market in January. The fee has to still be a floor.
    #[test]
    fn a_fee_paid_five_months_ago_still_floors_the_sale() {
        let bought_on = BookFixtures::d(2026, 7, 1);
        let player = BookFixtures::bought(bought_on, bought_on);
        let floor = ClubBoard::new().book_floor(
            player.book_value(BookFixtures::d(2026, 12, 1)),
            &BookFixtures::quiet(),
        );
        assert!(
            floor > BookFixtures::PAID * 0.70,
            "five months after an 18M purchase the floor read {floor}"
        );
    }

    /// `contract.started` is re-stamped by every renewal. The book is
    /// anchored on the TRANSFER, so an extension changes nothing.
    #[test]
    fn a_renewal_does_not_reinstate_the_floor_on_an_old_purchase() {
        let bought_on = BookFixtures::d(2023, 7, 1);
        let renewed_on = BookFixtures::d(2026, 7, 1);
        let player = BookFixtures::bought(renewed_on, bought_on);
        assert_eq!(
            player.book_value(BookFixtures::d(2027, 8, 1)),
            0.0,
            "a four-year-old fee has been amortised to nothing"
        );
    }

    /// A player who arrived for nothing never had one.
    #[test]
    fn a_free_arrival_has_no_book() {
        let bought_on = BookFixtures::d(2026, 7, 1);
        let mut free_arrival = BookFixtures::bought(bought_on, bought_on);
        free_arrival.plan = Some(PlayerPlan::from_mandate(
            SigningMandate::new(
                MandatePurpose::Cover,
                PlayerFieldPositionGroup::Forward,
                28,
                bought_on,
                MandateAuthor::Board,
            ),
            bought_on,
        ));
        assert_eq!(free_arrival.book_value(BookFixtures::d(2026, 12, 1)), 0.0);
    }

    /// The difference the doctrine makes: the same book, two boards. The
    /// one that needs the money books the loss; the solvent one does not,
    /// and the player's own transfer request has no say in either.
    #[test]
    fn what_a_club_writes_off_is_its_boards_decision_not_the_players() {
        let bought_on = BookFixtures::d(2026, 7, 1);
        let player = BookFixtures::bought(bought_on, bought_on);
        let book = player.book_value(BookFixtures::d(2026, 12, 1));

        let solvent = ClubBoard::new().book_floor(book, &BookFixtures::quiet());
        let squeezed = ClubBoard::new().book_floor(
            book,
            &LedgerPressure {
                cash_need: 1.0,
                wage_pressure: 1.0,
            },
        );
        assert!(squeezed < solvent * 0.5, "{squeezed} vs {solvent}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::club::player::mind::{CareerArc, CareerPlanView, PlanStage};
    use crate::club::player::transfer::{LevelFloor, StandingReading};
    use crate::transfers::loan::agreement::{ParentReading, ParentWillingness};
    use crate::transfers::loan::guard::LoanAssetGuard;
    use crate::{ClubLevelAnchor, ClubPhilosophy, PathwayStage, PlayerFieldPositionGroup};

    struct Fx;

    impl Fx {
        const BACK: PlayerFieldPositionGroup = PlayerFieldPositionGroup::Defender;

        /// A first-choice full-back at a big club, out of the side, who has
        /// decided he is going out to play — the archetype the old
        /// `Untouchable` verdict made unloanable however loudly he asked.
        fn asking_first_choice() -> ParentWillingness {
            ParentWillingness::of(&ParentReading {
                key_man: true,
                starter_share: 0.1,
                runway: 0.8,
                placement_cost: 0.0,
                previous_underuse: None,
                development: false,
                group_count: 8,
                group_min_needed: 4,
                rank: 0,
                stage: PathwayStage::Prospect,
                philosophy: ClubPhilosophy::Balanced,
                plan_push: Self::asking_plan().loan_push(),
                requested: false,
            })
        }

        fn asking_plan() -> CareerPlanView {
            CareerPlanView {
                priority: None,
                arc: Some(CareerArc::ProveOnLoan),
                stage: Some(PlanStage::Asking),
                band_floor: -0.2,
                band_floor_home: -0.2,
                band_target: 0.9,
                deadline_pressure: 0.3,
                attempts: 0,
                strength: 0.8,
                follows: None,
            }
        }

        /// A club one band below the parent, with room on its wage bill.
        fn one_band_down() -> LoanBorrowerProfile {
            LoanBorrowerProfile {
                income: 60_000_000,
                wage_bill: 30_000_000,
                top_earner: 3_000_000,
                wage_headroom: 6_000_000,
                best_in_group: 120,
                anchor: ClubLevelAnchor::for_reputation(0.62),
                world_rep: 6_200,
                league_rep: 7_000,
            }
        }

        fn full_back() -> LoanAssetGuard {
            LoanAssetGuard::new(
                135,
                22,
                Self::BACK,
                ClubLevelAnchor::for_reputation(0.88),
                0,
                1,
                140,
                9_200,
                14_000_000.0,
                2_000_000,
                false,
                false,
                0.0,
                LevelFloor::of(&StandingReading {
                    level: 135,
                    group: Self::BACK,
                    effective_rep: 6_000,
                    league_rep: 9_200,
                    starter_share: 0.9,
                    caps: 0,
                    age: 22,
                    resignation: 0.0,
                    plan_widening: 0.0,
                    held_summit: 0,
                    recency: 0.0,
                }),
            )
        }
    }

    /// The whole point of the agreement: a man his club would lend, at a
    /// club that can carry him, gets a conversation rather than a 9 %
    /// roll against a `-60` refusal.
    #[test]
    fn a_first_choice_who_has_asked_to_go_gets_a_real_conversation() {
        let willingness = Fx::asking_first_choice();
        assert!(
            willingness.score >= ParentWillingness::ENTERTAINS,
            "his own plan opens the hold: {willingness:?}"
        );
        let verdict = Fx::full_back().assess(&Fx::one_band_down(), willingness.score, 0.0);
        assert!(verdict.within_reach(), "{verdict:?}");
        let chance = NegotiationPass::engagement_chance(true, false, true, Some(&verdict));
        assert!(chance >= 60.0, "{chance} from {verdict:?}");
    }

    /// And the same deal at a borrower that can only cover a fifth of the
    /// wage is priced lower when the parent pays nothing, not refused
    /// when it pays everything.
    #[test]
    fn a_parent_that_pays_the_wage_keeps_a_poor_borrower_in_the_conversation() {
        let poor = LoanBorrowerProfile {
            income: 12_000_000,
            wage_bill: 7_000_000,
            top_earner: 500_000,
            wage_headroom: 1_400_000,
            ..Fx::one_band_down()
        };
        let guard = Fx::full_back();
        let unpaid = guard.assess(&poor, 1.0, 0.0);
        let subsidised = guard.assess(&poor, 1.0, 1.0);
        assert!(
            subsidised.affordability > unpaid.affordability,
            "{subsidised:?} {unpaid:?}"
        );
        assert!(
            NegotiationPass::engagement_chance(true, false, true, Some(&subsidised))
                > NegotiationPass::engagement_chance(true, false, true, Some(&unpaid)),
            "a development loan the parent is funding is a better conversation"
        );
    }
}

#[cfg(test)]
mod medical_stage_tests {
    //! What the medical checks before it rolls: a refused move is never
    //! rolled or accepted, and a staged free-agent pursuit is let go when
    //! the buyer has filled the position while it was in flight.

    use super::*;
    use crate::academy::ClubAcademy;
    use crate::club::player::model::builder::PlayerBuilder;
    use crate::league::{DayMonthPeriod, League, LeagueCollection, LeagueSettings};
    use crate::shared::fullname::FullName;
    use crate::shared::{Currency, CurrencyValue, Location};
    use crate::transfers::deal::negotiation::{FreeAgentArrival, TransferNegotiation};
    use crate::transfers::deal::offer::TransferOffer;
    use crate::{
        Club, ClubColors, ClubFacilities, ClubFinances, ClubStatus, PersonAttributes, Player,
        PlayerAttributes, PlayerClubContract, PlayerCollection, PlayerFieldPositionGroup,
        PlayerPosition, PlayerPositionType, PlayerPositions, PlayerSkills, StaffCollection, Team,
        TeamCollection, TeamReputation, TeamType, TrainingSchedule,
    };
    use chrono::NaiveTime;

    struct Med;

    impl Med {
        const SELLER_ID: u32 = 1;
        const BUYER_ID: u32 = 2;
        const PLAYER_ID: u32 = 100;
        const NEG_ID: u32 = 7;

        fn date() -> NaiveDate {
            NaiveDate::from_ymd_opt(2026, 7, 10).unwrap()
        }

        fn keeper(id: u32, ca: u8) -> Player {
            let mut player = PlayerBuilder::new()
                .id(id)
                .full_name(FullName::new("Keeper".to_string(), format!("K{id}")))
                .birth_date(NaiveDate::from_ymd_opt(1999, 1, 1).unwrap())
                .country_id(1)
                .attributes(PersonAttributes::default())
                .skills(PlayerSkills::default())
                .positions(PlayerPositions {
                    positions: vec![PlayerPosition {
                        position: PlayerPositionType::Goalkeeper,
                        level: 18,
                    }],
                })
                .player_attributes(PlayerAttributes {
                    current_ability: ca,
                    potential_ability: ca,
                    ..Default::default()
                })
                .contract(Some(PlayerClubContract::new(
                    40_000,
                    NaiveDate::from_ymd_opt(2029, 6, 30).unwrap(),
                )))
                .build()
                .unwrap();
            use crate::club::player::statistics::TestDisplay;
            TestDisplay::at_level(&mut player, Self::date(), ca);
            player
        }

        fn club(id: u32, players: Vec<Player>) -> Club {
            let team = Team::builder()
                .id(id * 10)
                .league_id(Some(1))
                .club_id(id)
                .name(format!("club-{id}"))
                .slug(format!("club-{id}"))
                .team_type(TeamType::Main)
                .players(PlayerCollection::new(players))
                .staffs(StaffCollection::new(Vec::new()))
                .reputation(TeamReputation::new(6000, 6000, 6000))
                .training_schedule(TrainingSchedule::new(
                    NaiveTime::from_hms_opt(9, 0, 0).unwrap(),
                    NaiveTime::from_hms_opt(15, 0, 0).unwrap(),
                ))
                .build()
                .unwrap();
            Club::new(
                id,
                format!("Club {id}"),
                Location::new(1),
                ClubFinances::new(10_000_000, Vec::new()),
                ClubAcademy::new(3),
                ClubStatus::Professional,
                ClubColors::default(),
                TeamCollection::new(vec![team]),
                ClubFacilities::default(),
            )
        }

        fn country(seller: Vec<Player>, buyer: Vec<Player>) -> Country {
            let league = League::new(
                1,
                "L".to_string(),
                "l".to_string(),
                1,
                6000,
                LeagueSettings {
                    season_starting_half: DayMonthPeriod::new(1, 8, 31, 12),
                    season_ending_half: DayMonthPeriod::new(1, 1, 31, 5),
                    tier: 1,
                    promotion_spots: 0,
                    relegation_spots: 0,
                    league_group: None,
                    split_season: false,
                },
                false,
            );
            Country::builder()
                .id(1)
                .code("en".to_string())
                .slug("england".to_string())
                .name("England".to_string())
                .continent_id(1)
                .leagues(LeagueCollection::new(vec![league]))
                .clubs(vec![
                    Self::club(Self::SELLER_ID, seller),
                    Self::club(Self::BUYER_ID, buyer),
                ])
                .build()
                .unwrap()
        }

        /// A free move of the keeper, staged as a depth pursuit.
        fn stage(country: &mut Country, arrival: Option<FreeAgentArrival>) -> NegotiationData {
            let offer = TransferOffer::new(
                CurrencyValue::new(0.0, Currency::Usd),
                Self::BUYER_ID,
                Self::date(),
            );
            let mut negotiation = TransferNegotiation::new(
                Self::NEG_ID,
                Self::PLAYER_ID,
                0,
                Self::SELLER_ID,
                Self::BUYER_ID,
                offer,
                Self::date(),
                0.5,
                0.6,
                27,
                0.5,
            );
            negotiation.free_agent_arrival = arrival;
            let phase = negotiation.phase.clone();
            country
                .transfer_market
                .negotiations
                .insert(Self::NEG_ID, negotiation);
            NegotiationData {
                after_loan: None,
                player_id: Self::PLAYER_ID,
                selling_club_id: Self::SELLER_ID,
                buying_club_id: Self::BUYER_ID,
                offer_amount: 0.0,
                is_loan: false,
                is_unsolicited: false,
                phase,
                selling_rep: 0.5,
                buying_rep: 0.6,
                player_age: 27,
                player_ambition: 0.5,
                asking_price: 0.0,
                has_market_listing: true,
                player_is_available: true,
                listing_origin: None,
                selling_country_id: None,
                selling_continent_id: None,
                selling_country_code: String::new(),
                player_sold_from: None,
                player_name: "Keeper".to_string(),
                selling_club_name: "Club 1".to_string(),
                offered_annual_wage: Some(40_000),
                staged_reservation_wage: Some(40_000),
                staged_stance: None,
                staged_sporting_drop: None,
                staged_loan_verdict: None,
                buying_league_reputation: 6000,
                selling_league_reputation: 6000,
                player_stage_inclination: 0.0,
                sell_on_percentage: None,
                loan_future_fee: None,
                personal_terms: None,
                foreign_seller_importance: None,
                foreign_seller_cover: None,
                foreign_seller_floor: None,
                mandate: None,
                foreign_seller_finances: None,
            }
        }

        fn run(country: &mut Country, neg_data: &NegotiationData) -> TransferNegotiation {
            let mut outcomes = NegotiationOutcomes {
                deferred: Vec::new(),
                free_agent_signings: Vec::new(),
                free_agent_rejected_ids: Vec::new(),
                player_signals: Vec::new(),
            };
            NegotiationPass::resolve_medical(
                country,
                1,
                Self::NEG_ID,
                neg_data,
                Self::date(),
                &mut TransferActivitySummary::new(),
                &mut outcomes,
            );
            country.transfer_market.negotiations[&Self::NEG_ID].clone()
        }

        fn arrival(ca: u8) -> FreeAgentArrival {
            FreeAgentArrival {
                group: PlayerFieldPositionGroup::Goalkeeper,
                ability: ca,
                potential: ca,
                age: 27,
            }
        }
    }

    #[test]
    fn a_refused_move_is_never_rolled_or_accepted() {
        // The player has already left the selling club.
        let mut country = Med::country(Vec::new(), Vec::new());
        let neg_data = Med::stage(&mut country, None);

        let negotiation = Med::run(&mut country, &neg_data);

        assert_eq!(negotiation.status, NegotiationStatus::Rejected);
        assert_eq!(
            negotiation.rejection_reason,
            Some(NegotiationRejectionReason::SellerRefusedToNegotiate)
        );
    }

    #[test]
    fn expired_loan_terms_leave_no_player_refusal() {
        use crate::transfers::pipeline::TransferNeedReason;
        for withdrawn in [false, true] {
            let day = Med::date();
            let mut country = Med::country(vec![Med::keeper(Med::PLAYER_ID, 110)], Vec::new());
            let mut data = Med::stage(&mut country, None);
            data.is_loan = true;
            data.personal_terms = Some(PersonalTermsOffer {
                loan_end: Some(day),
                ..Default::default()
            });
            let loan = country
                .transfer_market
                .negotiations
                .get_mut(&Med::NEG_ID)
                .unwrap();
            loan.is_loan = true;
            loan.current_offer.personal_terms = data.personal_terms.clone();
            loan.advance_to_personal_terms(day);
            if withdrawn {
                loan.reason.key = TransferNeedReason::StaffRecommendation
                    .as_signing_reason_key()
                    .into();
            }
            data.phase = loan.phase.clone();
            NegotiationPass::set_saga_status(&mut country, &data, PlayerStatusType::Bid, day);
            let mut outcomes = NegotiationOutcomes {
                deferred: Vec::new(),
                free_agent_signings: Vec::new(),
                free_agent_rejected_ids: Vec::new(),
                player_signals: Vec::new(),
            };
            NegotiationPass::resolve_personal_terms(
                &mut country,
                Med::NEG_ID,
                &data,
                0,
                day,
                &MarketMap::default(),
                &mut outcomes,
            );
            let talk = &country.transfer_market.negotiations[&Med::NEG_ID];
            if withdrawn {
                assert_eq!(talk.status, NegotiationStatus::Rejected);
                assert_eq!(
                    talk.rejection_reason,
                    Some(NegotiationRejectionReason::SquadNoLongerNeedsHim)
                );
            } else {
                assert_eq!(talk.status, NegotiationStatus::Expired);
                assert!(talk.rejection_reason.is_none());
            }
            assert!(talk.terms_refusal_cause.is_none());
            let player = CountryRoster::find(&country, Med::PLAYER_ID).unwrap();
            assert!(!player.statuses.has(PlayerStatusType::Bid));
        }
    }

    #[test]
    fn a_withdrawn_loan_only_keeps_the_transfer_status_for_a_live_second_bid() {
        for competing in [false, true] {
            let mut country = Med::country(vec![Med::keeper(Med::PLAYER_ID, 110)], Vec::new());
            let mut data = Med::stage(&mut country, None);
            data.is_loan = true;
            data.personal_terms = Some(PersonalTermsOffer {
                full_retention: true,
                borrower_wage: Some(40_000),
                loan_match_fee: Some(0),
                ..Default::default()
            });
            let talks = &mut country.transfer_market.negotiations;
            let loan = talks.get_mut(&Med::NEG_ID).unwrap();
            loan.is_loan = true;
            loan.current_offer.personal_terms = data.personal_terms.clone();
            loan.advance_to_medical(Med::date());
            data.phase = loan.phase.clone();
            if competing {
                let mut other = loan.clone();
                other.id = Med::NEG_ID + 1;
                other.buying_club_id = 7;
                talks.insert(other.id, other);
            }
            NegotiationPass::set_saga_status(
                &mut country,
                &data,
                PlayerStatusType::Trn,
                Med::date(),
            );
            let negotiation = Med::run(&mut country, &data);
            assert_eq!(
                negotiation.rejection_reason,
                Some(NegotiationRejectionReason::SquadNoLongerNeedsHim)
            );
            let player = CountryRoster::find(&country, Med::PLAYER_ID).unwrap();
            assert_eq!(player.statuses.has(PlayerStatusType::Trn), competing);
        }
    }

    #[test]
    fn a_staged_free_agent_is_let_go_once_the_position_is_filled() {
        let mut country = Med::country(
            vec![Med::keeper(Med::PLAYER_ID, 110)],
            vec![
                Med::keeper(1, 140),
                Med::keeper(2, 130),
                Med::keeper(3, 120),
            ],
        );
        let neg_data = Med::stage(&mut country, Some(Med::arrival(110)));

        let negotiation = Med::run(&mut country, &neg_data);

        assert_eq!(
            negotiation.rejection_reason,
            Some(NegotiationRejectionReason::SquadNoLongerNeedsHim)
        );
        assert!(
            country
                .clubs
                .iter()
                .find(|c| c.id == Med::SELLER_ID)
                .unwrap()
                .teams
                .contains_player(Med::PLAYER_ID),
            "the keeper never moves"
        );
    }

    #[test]
    fn a_staged_free_agent_with_a_role_still_goes_to_the_medical() {
        let mut country = Med::country(
            vec![Med::keeper(Med::PLAYER_ID, 110)],
            vec![Med::keeper(1, 140)],
        );
        let neg_data = Med::stage(&mut country, Some(Med::arrival(110)));

        let negotiation = Med::run(&mut country, &neg_data);

        assert_ne!(
            negotiation.rejection_reason,
            Some(NegotiationRejectionReason::SquadNoLongerNeedsHim)
        );
    }
}

#[cfg(test)]
mod tournament_contacts {
    use super::*;
    use crate::SimulatorData;
    use crate::country::result::CountryResult;

    impl LoanPipeline {
        pub(crate) fn settle_loan(
            world: &mut SimulatorData,
            market: u32,
            player: u32,
            day: NaiveDate,
        ) -> bool {
            use crate::country::result::transfers::TransferExecutor;
            let mut arrived = false;
            for days in 1..=35 {
                let date = day + chrono::Duration::days(days);
                let result = NegotiationPass::resolve_pending_negotiations(
                    world.country_mut(market).unwrap(),
                    date,
                    &MarketMap::default(),
                    &[],
                    &mut TransferActivitySummary::new(),
                );
                for registration in result
                    .deferred
                    .into_iter()
                    .filter(|r| r.player_id == player)
                {
                    assert!(!arrived);
                    assert!(registration.is_loan);
                    assert!(TransferExecutor::one(world, &registration, date));
                    assert!(!TransferExecutor::one(world, &registration, date));
                    arrived = true;
                }
            }
            arrived
        }
    }

    impl CountryResult {
        pub(crate) fn resolve_observed_offers(
            country: &mut Country,
            player: u32,
            day: NaiveDate,
        ) -> [usize; 3] {
            let map = MarketMap::default();
            let mut activity = TransferActivitySummary::new();
            for days in 1..=12 {
                NegotiationPass::resolve_pending_negotiations(
                    country,
                    day + chrono::Duration::days(days),
                    &map,
                    &[],
                    &mut activity,
                );
            }
            [
                InterestStage::Watch,
                InterestStage::Enquiry,
                InterestStage::Offer,
            ]
            .map(|stage| {
                country
                    .clubs
                    .iter()
                    .filter(|club| {
                        club.transfer_plan
                            .appearance_interest
                            .get(&player)
                            .is_some_and(|rows| rows.iter().any(|r| r.stage == stage))
                    })
                    .count()
            })
        }
    }

    use crate::transfers::scouting::watch::FormWatch;

    #[test]
    fn a_borrowers_continental_appearances_draw_an_additional_foreign_loan_enquiry() {
        use crate::utils::random::engine::RandomEngine;
        let _seed = RandomEngine::hold_seed_for_test(17);
        let scan = |cup, solvent| {
            RandomEngine::with_country_stream(1707, || {
                let (talks, mut abroad, mut home, id, date) =
                    LoanPipeline::matched_borrower_markets(cup, solvent);
                let foreign = CountryResult::resolve_observed_offers(&mut abroad, id, date);
                let domestic = CountryResult::resolve_observed_offers(&mut home, id, date);
                (talks, foreign, domestic)
            })
        };
        let cup = scan(true, true);
        let league = scan(false, true);
        let blocked = scan(true, false);
        println!(
            "matched loans (foreign bidders, foreign stages, home stages) cup={cup:?} league={league:?} no_wage_room={blocked:?}"
        );
        assert_eq!(cup.0, vec![20]);
        assert!(league.0.is_empty() && blocked.0.is_empty());
        assert_eq!(blocked.2[1], 0);
    }

    #[test]
    fn a_pathway_for_an_existing_u18_player_is_not_a_new_purchase() {
        use crate::club::player::PlayerPlan;
        use crate::utils::random::engine::RandomEngine;
        let _seed = RandomEngine::hold_seed_for_test(193);
        let (mut country, day) = LoanPipeline::right_back_market(true);
        let player = country.clubs[0].teams.teams[1]
            .players
            .find_mut(200)
            .unwrap();
        let mut plan = PlayerPlan::from_graduation(player.position().position_group(), day);
        plan.owner = Some(1);
        player.plan = Some(plan);
        assert!(player.signing_protection_active(day));
        LoanPipeline::broadcast_listed_loans(&mut country, day);
        let id = country
            .transfer_market
            .negotiations
            .values()
            .find(|n| n.player_id == 200)
            .unwrap()
            .id;
        let talk = &country.transfer_market.negotiations[&id];
        assert!(
            talk.has_option_to_buy
                && talk
                    .current_offer
                    .loan_future_fee()
                    .is_some_and(|(_, binding)| !binding)
        );
        let reply = talk.phase_expiry;
        NegotiationPass::resolve_pending_negotiations(
            &mut country,
            reply,
            &MarketMap::default(),
            &[],
            &mut TransferActivitySummary::new(),
        );
        assert_ne!(
            country.transfer_market.negotiations[&id].rejection_reason,
            Some(NegotiationRejectionReason::PlayerTooImportant)
        );
    }

    #[test]
    fn a_paid_loan_keeps_its_shirt_or_refunds_the_reservation_if_an_arrival_takes_it() {
        use crate::SimulatorData;
        use crate::competitions::global::GlobalCompetitions;
        use crate::continent::Continent;
        use crate::country::result::transfers::{DeferredTransferOps, TransferTick};
        use crate::shared::{Currency, CurrencyValue};
        use crate::transfers::squad::arrival::ArrivalProjection;
        use crate::utils::random::engine::RandomEngine;
        let _seed = RandomEngine::hold_seed_for_test(18);
        let settle = |filled: bool| {
            let (mut country, day) = LoanPipeline::right_back_market(true);
            country.clubs[1].finance.transfer_budget =
                Some(CurrencyValue::new(1_500.0, Currency::Usd));
            LoanPipeline::scan_loan_market(&mut country, day);
            let talk = country
                .transfer_market
                .negotiations
                .values_mut()
                .find(|n| n.player_id == 200)
                .unwrap();
            let id = talk.id;
            let terms = talk.current_offer.personal_terms.clone().unwrap();
            let listings = &mut country.transfer_market.listings;
            let index = talk.listing_id as usize;
            let renewed = listings[index].clone();
            listings[index].withdraw();
            listings.push(renewed);
            talk.current_offer.base_fee.amount = 1_500.0;
            talk.advance_to_medical(day);
            let date = talk.phase_expiry;
            assert!(ArrivalProjection::still_offered(&country, 2, &terms, date));
            let registration = NegotiationPass::resolve_pending_negotiations(
                &mut country,
                date,
                &MarketMap::default(),
                &[],
                &mut TransferActivitySummary::new(),
            )
            .deferred;
            assert_eq!(registration.len(), 1);
            assert_eq!(country.clubs[1].transfer_plan.reserved, 1500.0);
            if filled {
                let starter = country.clubs[0].teams.teams[0]
                    .players
                    .take_player(&101)
                    .unwrap();
                country.clubs[1].teams.teams[0].players.add(starter);
                assert!(!ArrivalProjection::still_offered(&country, 2, &terms, date));
            }
            let mut world = SimulatorData::new(
                date.and_hms_opt(12, 0, 0).unwrap(),
                vec![Continent::new(1, "Europe".into(), vec![country], vec![])],
                GlobalCompetitions::new(vec![]),
            );
            for _ in 0..2 {
                let mut ops = DeferredTransferOps::empty(1);
                ops.deferred_transfers = registration.clone();
                let tail = TransferTick::apply_deferred_transfer_ops(&mut world, ops, date);
                TransferTick::conclude(&mut world, vec![tail], date);
                let country = world.country(1).unwrap();
                let buyer = &country.clubs[1];
                let seller = &country.clubs[0];
                assert_eq!(buyer.transfer_plan.reserved, 0.0);
                assert_eq!(buyer.teams.contains_player(200), !filled);
                assert_eq!(seller.teams.contains_player(200), filled);
                assert_eq!(
                    country.transfer_market.transfer_history.len(),
                    usize::from(!filled)
                );
                assert!(!country.transfer_market.negotiations[&id].reserves_arrival());
                let fee = if filled { 0 } else { 1500 };
                assert_eq!(buyer.finance.balance.expense_loan_fees, fee);
                assert_eq!(seller.finance.balance.income_loan_fees, fee);
                assert_eq!(
                    buyer.finance.transfer_budget.as_ref().unwrap().amount,
                    1500.0 - fee as f64
                );
            }
        };
        // Keep the medical outcome the same in both branches, independent
        // of the thread running this test.
        for filled in [false, true] {
            RandomEngine::with_country_stream(1, || settle(filled));
        }
    }

    #[test]
    fn new_first_team_need_stops_a_parent_invitation_until_cover_or_expiry() {
        use crate::utils::random::engine::RandomEngine;
        use std::mem;
        let _seed = RandomEngine::hold_seed_for_test(165);
        let (mut country, day) = LoanPipeline::right_back_market(true);
        LoanPipeline::broadcast_listed_loans(&mut country, day);
        let id = country
            .transfer_market
            .negotiations
            .values()
            .find(|n| n.player_id == 200)
            .unwrap()
            .id;
        // The parent loses its first-team alternatives between the invitation and the reply.
        let teams = &mut country.clubs[0].teams.teams;
        let player = teams[1].players.take_player(&200).unwrap();
        let mut cover = mem::take(&mut teams[0].players.players);
        teams[0].players.add(player);
        let reply = country.transfer_market.negotiations[&id].phase_expiry;
        NegotiationPass::resolve_pending_negotiations(
            &mut country,
            reply,
            &MarketMap::default(),
            &[],
            &mut TransferActivitySummary::new(),
        );
        assert_eq!(
            country.transfer_market.negotiations[&id].rejection_reason,
            Some(NegotiationRejectionReason::PlayerTooImportant)
        );
        let next = reply + chrono::Duration::days(1);
        let barred = |c: &Country, date| LoanRefusal::stands(&c.clubs[1], 200, 1, date, Some(c));
        assert!(barred(&country, next));
        let buyer = &country.clubs[1];
        assert!(!LoanRefusal::stands(buyer, 201, 1, next, Some(&country)));
        assert!(!LoanRefusal::stands(buyer, 200, 3, next, Some(&country)));
        assert!(!LoanRefusal::stands(
            &country.clubs[0],
            200,
            1,
            next,
            Some(&country)
        ));
        assert!(!barred(
            &country,
            buyer.transfer_plan.loan_approach_standoffs[0].until
        ));
        LoanPipeline::scan_loan_market(&mut country, next);
        LoanPipeline::broadcast_listed_loans(&mut country, next);
        assert_eq!(
            country
                .transfer_market
                .negotiations
                .values()
                .filter(|n| n.player_id == 200)
                .count(),
            1
        );
        country.clubs[0].teams.teams[0]
            .players
            .add(cover.pop().unwrap());
        assert!(!barred(&country, next));
        // A single replacement opens consideration, but the depleted parent still needs him.
        assert!(
            !LoanAssetGuard::willingness_for(
                &country.clubs[0],
                country.clubs[0].teams.teams[0].players.find(200).unwrap(),
                next
            )
            .entertains()
        );
    }

    #[test]
    fn lower_tier_right_back_can_register_from_the_u18s_or_as_senior_cover() {
        use crate::SimulatorData;
        use crate::competitions::global::GlobalCompetitions;
        use crate::continent::Continent;
        use crate::country::result::transfers::TransferExecutor;
        use crate::utils::random::engine::RandomEngine;
        use crate::{Person, PlayerPositionType, TeamType};
        let _seed = RandomEngine::hold_seed_for_test(17);
        for youth in [true, false] {
            let mut arrived = 0;
            for stream in [7, 17, 29, 43, 61, 89, 107, 120] {
                RandomEngine::with_country_stream(stream, || {
                    let (mut country, day) = LoanPipeline::right_back_market(youth);
                    // The player's private disposition is keyed to the negotiation.
                    country.transfer_market.next_negotiation_id = stream as u32;
                    LoanPipeline::scan_loan_market(&mut country, day);
                    let talk = country
                        .transfer_market
                        .negotiations
                        .values()
                        .find(|n| n.player_id == 200)
                        .unwrap();
                    let terms = talk.current_offer.personal_terms.clone().unwrap();
                    assert_eq!(terms.development_loan, youth);
                    let mut world = SimulatorData::new(
                        day.and_hms_opt(12, 0, 0).unwrap(),
                        vec![Continent::new(1, "Europe".into(), vec![country], vec![])],
                        GlobalCompetitions::new(vec![]),
                    );
                    for days in 1..=35 {
                        let date = day + chrono::Duration::days(days);
                        let result = NegotiationPass::resolve_pending_negotiations(
                            world.country_mut(1).unwrap(),
                            date,
                            &MarketMap::default(),
                            &[],
                            &mut TransferActivitySummary::new(),
                        );
                        for registration in
                            result.deferred.into_iter().filter(|r| r.player_id == 200)
                        {
                            assert!(registration.is_loan);
                            assert!(TransferExecutor::one(&mut world, &registration, date));
                            let (player, team) = world.player_with_team(200).unwrap();
                            assert_eq!(
                                (team.club_id, team.team_type, team.league_id),
                                (2, TeamType::Main, Some(2))
                            );
                            let contract = player.contract_loan.as_ref().unwrap();
                            assert_eq!(contract.loan_from_club_id, Some(1));
                            assert_eq!(contract.loan_from_team_id, Some(11));
                            assert_eq!(Some(contract.salary), terms.borrower_wage);
                            assert_eq!(Some(contract.expiration), terms.loan_end);
                            let time = contract.loan_playing_time.as_ref().unwrap();
                            assert_eq!(time.position, PlayerPositionType::DefenderRight);
                            assert_eq!(time.share, terms.playing_time.as_ref().unwrap().share);
                            assert!(time.share >= 0.25);
                            if youth {
                                assert!(player.age(date) < 18);
                            }
                            arrived += 1;
                        }
                    }
                });
            }
            assert!(arrived > 0, "youth={youth}");
        }
    }

    #[test]
    fn a_returnee_can_agree_a_second_loan_with_a_regular_shirt_after_eleven_minutes_in_his_first() {
        use crate::SimulatorData;
        use crate::competitions::global::GlobalCompetitions;
        use crate::continent::Continent;
        use crate::country::result::transfers::TransferExecutor;
        use crate::utils::random::engine::RandomEngine;
        let _seed = RandomEngine::hold_seed_for_test(17);
        let mut registrations = 0;
        for seed in [7, 17, 29, 43] {
            registrations += RandomEngine::with_country_stream(seed, || {
                let (_, _, country, id, day) = LoanPipeline::matched_borrower_markets(true, true);
                let mut world = SimulatorData::new(
                    day.and_hms_opt(12, 0, 0).unwrap(),
                    vec![Continent::new(1, "Europe".into(), vec![country], vec![])],
                    GlobalCompetitions::new(vec![]),
                );
                let first = *world
                    .player(id)
                    .unwrap()
                    .statistics_history
                    .completed_loans
                    .last()
                    .unwrap();
                assert_eq!(first.spell.minutes, 11);
                let owner = world.player_with_team(id).unwrap().1.club_id;
                assert_eq!(owner, first.parent_club_id);
                for days in 1..=35 {
                    let date = day + chrono::Duration::days(days);
                    let result = NegotiationPass::resolve_pending_negotiations(
                        world.country_mut(1).unwrap(),
                        date,
                        &MarketMap::default(),
                        &[],
                        &mut TransferActivitySummary::new(),
                    );
                    for registration in result.deferred {
                        if registration.player_id == id
                            && registration.is_loan
                            && TransferExecutor::one(&mut world, &registration, date)
                        {
                            let (player, team) = world.player_with_team(id).unwrap();
                            assert_eq!(team.club_id, 40);
                            let loan = player.contract_loan.as_ref().unwrap();
                            assert_eq!(loan.loan_from_club_id, Some(owner));
                            assert!(
                                loan.loan_playing_time
                                    .as_ref()
                                    .is_some_and(|r| r.share >= 0.50)
                            );
                            assert_eq!(player.statistics_history.completed_loans.len(), 1);
                            return 1;
                        }
                    }
                }
                0
            });
        }
        assert!(registrations > 0);
        println!(
            "returned player registered a second loan in {registrations} of four matched markets"
        );
    }

    #[test]
    fn after_two_rollovers_a_funded_foreign_tip_reaches_registration_subject_to_the_quota() {
        use crate::utils::random::engine::RandomEngine;
        let _seed = RandomEngine::hold_seed_for_test(17);
        for blocked in [false, true] {
            RandomEngine::with_country_stream(1707, || {
                let (mut data, target, opened, watched) =
                    FormWatch::madrid_pursuit_in(true, true, false, true, blocked);
                assert!(
                    watched,
                    "a recent observation must get a hearing after two rollovers"
                );
                let buyer = data.country(1).unwrap().clubs[0].id;
                let country = data.country(1).unwrap();
                let talks: Vec<_> = country
                    .transfer_market
                    .negotiations
                    .values()
                    .filter(|t| t.player_id == target && !t.is_loan)
                    .collect();
                if blocked {
                    let limits = SquadRegistrationLimits::new(1, &country.regulations);
                    assert!(
                        limits
                            .count(&country.clubs[0])
                            .would_block(data.player(target).unwrap().country_id)
                    );
                    assert!(talks.is_empty());
                    assert!(country.transfer_market.transfer_history.is_empty());
                    return;
                }
                assert_eq!(talks.len(), 1);
                let mut summary = TransferActivitySummary::new();
                for days in 1..=48 {
                    let date = opened + chrono::Duration::days(days);
                    let outcomes = NegotiationPass::resolve_pending_negotiations(
                        data.country_mut(1).unwrap(),
                        date,
                        &MarketMap::default(),
                        &[],
                        &mut summary,
                    );
                    let moves = super::super::execution::TransferExecutor::move_all(
                        &mut data,
                        &outcomes.deferred,
                        date,
                    );
                    assert!(moves.failed.is_empty());
                }
                let country = data.country(1).unwrap();
                let rows: Vec<_> = country
                    .transfer_market
                    .transfer_history
                    .iter()
                    .filter(|r| r.player_id == target)
                    .collect();
                assert_eq!(
                    rows.len(),
                    1,
                    "talks {:?}",
                    country
                        .transfer_market
                        .negotiations
                        .values()
                        .map(|n| (&n.phase, &n.status, &n.rejection_reason))
                        .collect::<Vec<_>>()
                );
                assert_eq!((rows[0].from_club_id, rows[0].to_club_id), (300, buyer));
                assert!(rows[0].fee.amount > 0.0 && country.clubs[0].teams.contains_player(target));
            });
        }
    }

    #[test]
    fn tournament_file_can_become_a_paid_foreign_approach_in_the_next_window() {
        use crate::utils::random::engine::RandomEngine;
        let _seed = RandomEngine::hold_seed_for_test(17);
        let scan = |tournament, affordable, domestic| {
            RandomEngine::with_country_stream(1707, || {
                let (mut data, player_id, opened, watched) =
                    FormWatch::madrid_pursuit(tournament, affordable, domestic);
                let map = MarketMap::default();
                let home = data.country_mut(1).unwrap();
                let talks = home
                    .transfer_market
                    .negotiations
                    .values()
                    .filter(|n| n.player_id == player_id && !n.is_loan)
                    .count();
                let mut activity = TransferActivitySummary::new();
                for days in 1..=12 {
                    NegotiationPass::resolve_pending_negotiations(
                        home,
                        opened + chrono::Duration::days(days),
                        &map,
                        &[],
                        &mut activity,
                    );
                }
                let offered = home.clubs[0]
                    .transfer_plan
                    .appearance_interest
                    .get(&player_id)
                    .is_some_and(|rows| rows.iter().any(|r| r.stage == InterestStage::Offer));
                (watched, talks, offered)
            })
        };
        let cup = scan(true, true, false);
        let league = scan(false, true, false);
        let blocked = scan(true, false, false);
        let home_cup = scan(true, true, true);
        let home_league = scan(false, true, true);
        println!(
            "matched paid home (watch, enquiry, offer) continental={home_cup:?} league={home_league:?}"
        );
        assert!(
            cup.0 && cup.1 > 0,
            "continental {cup:?}, league {league:?}, blocked {blocked:?}"
        );
        assert!(!league.0 && league.1 == 0);
        println!(
            "matched paid foreign (watch, enquiry, offer) continental={cup:?} league={league:?} no_wage_room={blocked:?}"
        );
        assert_eq!(blocked.1, 0);
    }
}
