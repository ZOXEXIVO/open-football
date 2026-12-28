use super::future::LoanPurchase;
use super::pitch::PitchReply;
use super::revision::LoanRevision;
use crate::PlayerFieldPositionGroup;
use crate::club::board::mandate::SigningMandate;
use crate::club::player::happiness::Arrival;
use crate::club::tick::SellerCover;
use crate::transfers::deal::offer::TransferOffer;
use crate::transfers::deal::reason::TransferReason;
use crate::transfers::gate::appraisal::{PlayerStance, TermsRefusalCause};
use crate::transfers::gate::fit::SquadFitSnapshot;
use crate::transfers::loan::LoanFeeReview;
use crate::transfers::loan::guard::LoanGuardVerdict;
use crate::transfers::squad::plan::BriefTier;
use crate::utils::IntegerUtils;
use chrono::Duration;
use chrono::NaiveDate;

#[derive(Debug, Clone)]
pub enum NegotiationPhase {
    /// Selling club decides whether to engage (1-3 days)
    InitialApproach { started: NaiveDate },
    /// Fee negotiation with counter-offers, up to 3 rounds (3-7 days per round)
    ClubNegotiation { started: NaiveDate, round: u8 },
    /// Player evaluates the move (2-5 days). `round` counts wage-negotiation
    /// passes: a deal that stalls purely on money lets the buyer improve its
    /// offer and the player re-evaluate, up to a small cap.
    PersonalTerms { started: NaiveDate, round: u8 },
    /// Medical exam and paperwork (1-3 days)
    MedicalAndFinalization { started: NaiveDate },
}

/// The sporting basis on which the selling club agreed a permanent fee.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SellerAgreement {
    ReleaseClause,
    AppreciatedLoan,
    BoardMandate,
    RequestedMove,
    ExceptionalFee,
    Marketed,
    Covered,
    SquadDepth,
}

#[derive(Debug, Clone, PartialEq)]
pub enum NegotiationRejectionReason {
    SellerRefusedToNegotiate,
    AskingPriceTooHigh,
    PlayerTooImportant,
    PlayerRejectedPersonalTerms,
    ReputationGapTooLarge,
    SalaryDemandsUnmet,
    MedicalFailed,
    WindowClosed,
    /// The simulation refuses this cross-country move because the buyer
    /// and seller countries sit on the
    /// [`crate::transfers::TransferRoutePolicy`] route block list on the
    /// current sim date (today: Russia ↔ Ukraine after 2022-02-24).
    CountryPairRouteBlocked,
    /// The buyer filled the position while the deal was in flight — the
    /// man it staged the offer for would now arrive surplus.
    SquadNoLongerNeedsHim,
}

/// Who a staged free-agent pursuit expects to sign, as the market read him
/// the day it staged the offer. The deal completes days later, and the
/// squad he is joining can have changed by then.
#[derive(Debug, Clone, Copy)]
pub(crate) struct FreeChoice {
    pub(crate) arrival: Arrival,
    pub(crate) terms_value: f32,
}

#[derive(Debug, Clone, Copy)]
pub struct FreeAgentArrival {
    pub group: PlayerFieldPositionGroup,
    pub ability: u8,
    /// What the buyer can see of his ceiling — never hidden PA.
    pub potential: u8,
    pub age: u8,
}

impl FreeAgentArrival {
    /// Whether he would land surplus in the squad `fit` describes, on the
    /// rule every signing door applies. A side too thin to field still
    /// takes who it can get.
    pub(crate) fn lands_surplus_in(&self, fit: &SquadFitSnapshot) -> bool {
        !fit.is_emergency() && fit.would_be_surplus(self.ability, self.potential, self.age)
    }
}

#[derive(Debug, PartialEq, Clone)]
pub enum NegotiationStatus {
    Pending,
    Accepted,
    Rejected,
    Countered,
    Expired,
}

impl NegotiationStatus {
    /// Still on the table: neither side has ended the talks, and the
    /// seller has not accepted. Every "is this bid live?" question in the
    /// transfer system answers here, so a status added later cannot be
    /// classified differently by two callers.
    pub fn is_active(&self) -> bool {
        matches!(
            self,
            NegotiationStatus::Pending | NegotiationStatus::Countered
        )
    }

    pub fn as_i18n_key(&self) -> &'static str {
        match self {
            NegotiationStatus::Pending => "neg_status_pending",
            NegotiationStatus::Accepted => "neg_status_accepted",
            NegotiationStatus::Rejected => "neg_status_rejected",
            NegotiationStatus::Countered => "neg_status_countered",
            NegotiationStatus::Expired => "neg_status_expired",
        }
    }
}

#[derive(Debug, Clone)]
pub struct TransferNegotiation {
    /// Daily verification against the source register while both
    /// associations are available, before the country-local market pass.
    pub(crate) registration_check: Option<(NaiveDate, bool)>,
    pub after_loan: Option<Box<LoanPurchase>>,
    /// The outside terms actually disclosed by this player's agent, before his answer.
    pub disclosed_offer: Option<(
        NaiveDate,
        u32,
        u32,
        Option<super::offer::PromisedSquadStatus>,
    )>,
    pub pitch_replies: Vec<PitchReply>,
    pub id: u32,
    pub player_id: u32,
    pub listing_id: u32,
    pub selling_club_id: u32,
    pub buying_club_id: u32,
    pub current_offer: TransferOffer,
    pub counter_offers: Vec<TransferOffer>,
    pub status: NegotiationStatus,
    /// Upfront money reserved from agreement until the destination registers the player.
    pub(crate) registration_fee: Option<f64>,
    pub expiry_date: NaiveDate,
    pub created_date: NaiveDate,
    pub is_loan: bool,
    pub(crate) loan_revision: Option<LoanRevision>,
    pub(crate) borrower_walked: bool,
    /// True when the buyer proposed Loan-with-option-to-buy. Recorded as a
    /// contractual option on the resulting loan contract.
    pub has_option_to_buy: bool,
    pub is_unsolicited: bool,
    /// Buying club's league reputation at negotiation start (0–10000).
    /// Anchors the player's reservation wage during PersonalTerms.
    pub buying_league_reputation: u16,
    /// Selling club's league reputation at negotiation start (0–10000).
    /// Paired with the buyer's so personal terms can read the move as a
    /// step up, sideways, or down IN STAGE — which is what a player
    /// chasing a bigger league is actually weighing, and which the club
    /// reputations alone cannot express (a mid-table Spanish side is a
    /// smaller club than Zenit and a far bigger stage).
    pub selling_league_reputation: u16,
    /// The player's big-stage pull (0..1) captured at creation. Foreign
    /// moves cannot re-read the player at resolution time — he lives in
    /// another country's borrow — so his appetite for a bigger stage is
    /// staged here the same way seller importance already is. Domestic
    /// deals recompute it live and ignore this.
    pub player_stage_inclination: f32,

    // Phased negotiation fields
    pub phase: NegotiationPhase,
    pub phase_expiry: NaiveDate,
    /// Annual wage the buying club has staged for the player. None until the
    /// pipeline fills it at negotiation start.
    pub offered_salary: Option<u32>,
    /// The wage the buyer OPENED at, before any personal-terms round
    /// raised it. `None` until the first raise, which is when it is
    /// latched. See [`Self::raise_offered_salary`].
    pub opening_salary: Option<u32>,
    /// The player's reservation wage captured at negotiation start, for
    /// negotiations whose player can't be re-read at resolution time
    /// (foreign moves, global-pool free agents). Foreign moves stage it
    /// ABOVE the opening wage — the relocation premium a player expects for
    /// crossing a border — which is what gives the iterative wage rounds a
    /// real gap to close. Domestic club-to-club deals leave it `None` and
    /// recompute the reservation live from the player.
    pub staged_reservation_wage: Option<u32>,
    pub selling_club_reputation: f32,
    pub buying_club_reputation: f32,
    pub player_age: u8,
    pub player_ambition: f32,
    pub rejection_reason: Option<NegotiationRejectionReason>,

    /// Staff member responsible for negotiating this transfer
    pub negotiator_staff_id: Option<u32>,
    /// Reason for signing (from scout report / transfer request)
    pub reason: TransferReason,
    /// Source country ID (None = same country as buying club)
    pub selling_country_id: Option<u32>,
    /// Selling country's continent_id (for geographic preference checks)
    pub selling_continent_id: Option<u32>,
    /// Selling country's code (for geographic preference checks)
    pub selling_country_code: String,
    /// If the buying club previously sold this player: (club_id, fee).
    /// Used in personal terms — player may resist returning to club that sold them.
    pub player_sold_from: Option<(u32, f64)>,
    /// Cached player name (resolved at negotiation start)
    pub player_name: String,
    /// Cached selling club name (resolved at negotiation start)
    pub selling_club_name: String,
    /// The foreign seller's estimate of his importance, refreshed when it answers the fee round.
    pub foreign_seller_importance: Option<f32>,
    /// Seller-side reading staged for a foreign approach and refreshed at the fee decision.
    pub foreign_seller_cover: Option<SellerCover>,
    pub seller_agreement: Option<SellerAgreement>,
    pub loan_fee_review: Option<Box<LoanFeeReview>>,
    pub(crate) seller_decided_on: Option<NaiveDate>,
    /// Foreign moves only: the absolute floor the SELLER's own books put
    /// under the fee, captured at creation. The seller lives in another
    /// country's borrow at resolution time, so what he still carries this
    /// player at has to travel with the negotiation — without it every
    /// cross-border sale forgot what the club had paid. `None` for
    /// domestic moves, which read the seller's books live.
    pub foreign_seller_floor: Option<f64>,
    /// Foreign moves only: the selling club's annualised income, wage bill
    /// and wage budget, captured at creation. The seller lives in another
    /// country's borrow at resolution time, so the one number that decides
    /// these deals in real life — what the fee is worth against the
    /// club's own year — has to travel with the negotiation. `None` for
    /// domestic moves, which read the seller's books live.
    /// Order: `(annual income, annual wage bill, wage budget)`.
    pub foreign_seller_finances: Option<(i64, i64, i64)>,
    /// Loan-in target's `(position group, ability)` captured at creation.
    /// The borrower depth cap folds pending loans by resolving each
    /// negotiation's player in-country — impossible for FOREIGN targets,
    /// which made in-flight cross-border loans invisible to the cap and
    /// re-opened the loan over-accumulation hole. `None` for permanent
    /// deals and for legacy rows (the fold then falls back to the lookup).
    pub loan_target_profile: Option<(PlayerFieldPositionGroup, u8)>,
    /// Set by the free-agent depth stager: the arrival the medical checks
    /// the buyer's squad against again before the deal completes.
    pub free_agent_arrival: Option<FreeAgentArrival>,
    pub(crate) free_choice: Option<Box<FreeChoice>>,
    /// The highest fee at which this deal is still worth doing to THIS
    /// buyer — the fee where its
    /// [`crate::transfers::UpgradeMath`] value reaches zero,
    /// captured at creation.
    ///
    /// This is what a bidding war resolves on: two clubs keep raising until
    /// one of them reaches its own number and stops. Without it the
    /// escalation had only the seller's asking price to aim at, so every
    /// buyer converged on the same figure and nobody ever outbid anybody.
    /// `None` for negotiations opened by paths that do not value a squad
    /// improvement (loans, free agents, legacy rows); the escalation then
    /// falls back to its budget cap exactly as before.
    /// The board's final number: its walk-away for this purpose, times the
    /// rope its temperament and its recent record earn the deal. Past this
    /// the buyer leaves the table whatever the seller is asking.
    pub buyer_ceiling_fee: Option<f64>,
    /// The fee the board signed off when it heard the proposal, before any
    /// exception. The escalation re-hears the moment it would cross this,
    /// which is what stops a seller's ask dragging a buyer past its own
    /// doctrine one round at a time.
    pub approved_fee: Option<f64>,
    /// Exceptions the board has granted on this deal. One is a decision;
    /// a second is a manager asking twice, and it costs him.
    pub rehearings: u8,
    /// What the board approved the signing FOR — the purpose and the
    /// minutes it promised. Travels to the player's pathway at completion,
    /// which is where "what did we buy him for" stops being derived from
    /// his age and his fee.
    pub mandate: Option<SigningMandate>,
    /// The buying club's request that opened this negotiation.
    pub shortlist_request_id: Option<u32>,
    /// How transformative the buying club means this signing to be — the
    /// [`crate::transfers::squad::plan::BriefTier`] of the request it
    /// answers, captured at creation. Drives the opening ratio and the
    /// deadline premium. `None` for negotiations with no brief behind them.
    pub brief_tier: Option<BriefTier>,
    /// The player's own side of the appraisal, staged at creation.
    ///
    /// Personal terms are resolved by the BUYING country's pass, so on a
    /// cross-border deal the player, his club, his depth chart and his mind
    /// are all inside another country's borrow by the time he is asked.
    /// Every player-side fact the appraisal reads is therefore captured
    /// when the seller's country IS in scope, exactly as
    /// `foreign_seller_importance` and `foreign_seller_finances` already
    /// are. `None` for domestic deals, which rebuild it live each round.
    pub staged_stance: Option<PlayerStance>,
    /// Sporting distance of the move, staged alongside the stance — it
    /// needs both clubs, and only creation has both.
    pub staged_sporting_drop: Option<f32>,
    /// A cross-border recruit's nationality while his club holds his registration abroad.
    pub target_nationality: Option<u32>,
    /// What the parent said about this destination, priced at the approach
    /// where both clubs were readable. The seller of a cross-border loan
    /// is in another country's borrow by the time the room opens, so
    /// without this the engagement roll ran on the base rate alone while a
    /// domestic loan fed it the parent's willingness.
    pub staged_loan_verdict: Option<LoanGuardVerdict>,
    /// Which axis the player refused on, once he has. Written by the
    /// personal-terms resolver for the story, the census and the trace.
    pub terms_refusal_cause: Option<TermsRefusalCause>,
    /// What he said he would go for, in the round he refused. Paired with
    /// the cause so a diagnostic can print "he would go for $31M a year;
    /// we can pay $12M" rather than a bare probability.
    pub terms_reservation_wage: Option<u32>,
}

impl TransferNegotiation {
    pub fn new(
        id: u32,
        player_id: u32,
        listing_id: u32,
        selling_club_id: u32,
        buying_club_id: u32,
        initial_offer: TransferOffer,
        created_date: NaiveDate,
        selling_club_reputation: f32,
        buying_club_reputation: f32,
        player_age: u8,
        player_ambition: f32,
    ) -> Self {
        // Overall deadline: 45 days
        let expiry_date = created_date
            .checked_add_signed(Duration::days(45))
            .unwrap_or(created_date);

        // Initial approach phase: 1 day
        let phase_duration = 1i64;
        let phase_expiry = created_date
            .checked_add_signed(Duration::days(phase_duration))
            .unwrap_or(created_date);

        TransferNegotiation {
            registration_check: None,
            after_loan: None,
            disclosed_offer: None,
            pitch_replies: Vec::new(),
            id,
            player_id,
            listing_id,
            selling_club_id,
            buying_club_id,
            has_option_to_buy: initial_offer
                .loan_future_fee()
                .is_some_and(|(_, binding)| !binding),
            current_offer: initial_offer,
            counter_offers: Vec::new(),
            status: NegotiationStatus::Pending,
            registration_fee: None,
            expiry_date,
            created_date,
            is_loan: false,
            loan_revision: None,
            borrower_walked: false,
            is_unsolicited: false,
            buying_league_reputation: 0,
            selling_league_reputation: 0,
            player_stage_inclination: 0.0,
            phase: NegotiationPhase::InitialApproach {
                started: created_date,
            },
            phase_expiry,
            offered_salary: None,
            opening_salary: None,
            staged_reservation_wage: None,
            selling_club_reputation,
            buying_club_reputation,
            player_age,
            player_ambition,
            rejection_reason: None,
            negotiator_staff_id: None,
            reason: TransferReason::default(),
            selling_country_id: None,
            selling_continent_id: None,
            selling_country_code: String::new(),
            player_sold_from: None,
            player_name: String::new(),
            selling_club_name: String::new(),
            foreign_seller_importance: None,
            foreign_seller_cover: None,
            seller_decided_on: None,
            seller_agreement: None,
            loan_fee_review: None,
            foreign_seller_floor: None,
            foreign_seller_finances: None,
            loan_target_profile: None,
            free_agent_arrival: None,
            free_choice: None,
            buyer_ceiling_fee: None,
            approved_fee: None,
            rehearings: 0,
            mandate: None,
            shortlist_request_id: None,
            brief_tier: None,
            staged_stance: None,
            staged_sporting_drop: None,
            target_nationality: None,
            staged_loan_verdict: None,
            terms_refusal_cause: None,
            terms_reservation_wage: None,
        }
    }

    pub fn counter_offer(&mut self, mut counter: TransferOffer) {
        if !self.status.is_active() {
            return;
        }
        if counter.personal_terms.is_none() {
            counter.personal_terms = self.current_offer.personal_terms.clone();
        }
        if self.is_loan
            && let (Some(previous), Some(revised)) = (
                &self.current_offer.personal_terms,
                &mut counter.personal_terms,
            )
        {
            revised.loan_match_fee = revised.loan_match_fee.or(previous.loan_match_fee);
            revised.borrower_wage = revised.borrower_wage.or(previous.borrower_wage);
            // Neither side can unilaterally increase the owner's commitment.
            revised.loan_start_bonus = previous
                .loan_start_bonus
                .filter(|_| revised.loan_match_fee != Some(0));
        }
        if let Some(terms) = self.current_offer.personal_terms.as_ref()
            && (terms.pitch_eligible.is_some() || terms.pitch.is_some())
        {
            let revised = counter.personal_terms.get_or_insert_with(Default::default);
            revised.pitch = terms.pitch;
            revised.pitch_eligible = terms.pitch_eligible;
        }
        if matches!(self.phase, NegotiationPhase::MedicalAndFinalization { .. })
            && self.current_offer.changes_player_terms(&counter)
        {
            self.advance_to_personal_terms(counter.offered_date);
        }
        self.counter_offers.push(self.current_offer.clone());
        self.has_option_to_buy = counter
            .loan_future_fee()
            .is_some_and(|(_, binding)| !binding);
        self.current_offer = counter;
        self.status = NegotiationStatus::Countered;
    }

    pub fn accept(&mut self) {
        self.status = NegotiationStatus::Accepted;
    }

    pub(crate) fn reserves_arrival(&self) -> bool {
        self.status.is_active()
            || self.delivery_pending()
            || self.status == NegotiationStatus::Accepted && self.registration_fee.is_some()
    }

    pub fn reject(&mut self) {
        self.status = NegotiationStatus::Rejected;
    }

    /// Check if the current phase is ready to be resolved
    pub fn is_phase_ready(&self, current_date: NaiveDate) -> bool {
        current_date >= self.phase_expiry && self.status.is_active()
    }

    /// Leave time for the remaining replies and the medical when the player
    /// has put a deadline on a specific job. Every stage still takes a day
    /// at minimum. If there is too little time, the consent check still fails.
    fn reply_on(&self, today: NaiveDate, days: i64, remaining: i64) -> NaiveDate {
        let permission = self
            .current_offer
            .personal_terms
            .as_ref()
            .filter(|t| self.is_loan && t.loan_job.is_some())
            .and_then(|t| t.placement_request?.preference);
        let wait = permission.map_or(days, |p| {
            let available = (p.expires - today).num_days() - remaining;
            days.min(available.max(1))
        });
        today
            .checked_add_signed(Duration::days(wait))
            .unwrap_or(today)
    }

    pub fn advance_to_club_negotiation(&mut self, current_date: NaiveDate) {
        let duration = IntegerUtils::random(2, 4) as i64;
        self.phase = NegotiationPhase::ClubNegotiation {
            started: current_date,
            round: 1,
        };
        self.phase_expiry = self.reply_on(current_date, duration, 2);
    }

    pub fn advance_club_negotiation_round(&mut self, current_date: NaiveDate) {
        if let NegotiationPhase::ClubNegotiation { round, .. } = self.phase {
            let duration = IntegerUtils::random(2, 4) as i64;
            self.phase = NegotiationPhase::ClubNegotiation {
                started: current_date,
                round: round + 1,
            };
            self.phase_expiry = self.reply_on(current_date, duration, 2);
        }
    }

    pub(crate) fn personal_reply(&self, current_date: NaiveDate) -> NaiveDate {
        let duration = IntegerUtils::random(1, 3) as i64;
        self.reply_on(current_date, duration, 1)
    }

    pub fn advance_to_personal_terms(&mut self, current_date: NaiveDate) {
        self.invite_player(current_date, self.personal_reply(current_date));
    }

    pub(crate) fn invite_player(&mut self, current_date: NaiveDate, reply: NaiveDate) {
        self.phase = NegotiationPhase::PersonalTerms {
            started: current_date,
            round: 0,
        };
        self.phase_expiry = reply;
    }

    /// Re-enter the personal-terms phase for another wage round after the
    /// buyer has improved its offer. Bumps the round counter (the caller caps
    /// the number of rounds) and resets the short phase timer so the player
    /// evaluates the new offer on the next tick.
    pub fn advance_personal_terms_round(&mut self, current_date: NaiveDate) {
        let round = match self.phase {
            NegotiationPhase::PersonalTerms { round, .. } => round.saturating_add(1),
            _ => 1,
        };
        let duration = IntegerUtils::random(1, 2) as i64;
        self.phase = NegotiationPhase::PersonalTerms {
            started: current_date,
            round,
        };
        self.phase_expiry = self.reply_on(current_date, duration, 1);
    }

    /// Table the buyer's OPENING wage — the figure its own level implies.
    ///
    /// Sets the anchor at the same moment as the offer, because the two
    /// are the same number at creation and the anchor is what every later
    /// round's wage power is a stretch on. Leaving `opening_salary` for
    /// `raise_offered_salary` to latch meant a path that never staged a
    /// salary latched `None`, and round two then anchored on the raise —
    /// 1.3 compounding into 1.69.
    pub fn open_salary_at(&mut self, wage: u32) {
        self.offered_salary = Some(wage);
        if self.opening_salary.is_none() {
            self.opening_salary = Some(wage);
        }
        if let Some(terms) = self.current_offer.personal_terms.as_mut() {
            terms.annual_wage = Some(wage);
        }
    }

    /// Raise the wage the buyer is putting on the table during personal-terms
    /// negotiation. Updates both the loose `offered_salary` (which the
    /// acceptance roll reads) and the structured personal-terms package's
    /// annual wage (the authoritative figure installed on completion), so the
    /// wage the player accepts is exactly the wage he is then paid.
    pub fn raise_offered_salary(&mut self, new_wage: u32) {
        // Remember where the buyer opened. Its wage POWER is a stretch on
        // its own level wage, and if that anchor moved with each raise the
        // ceiling would chase the offer up its own ladder — two rounds of
        // 1.3× compounding into a club paying nearly 1.7× what its level
        // says it can. The opening figure is the level; the raises are the
        // stretch. Normally already stamped by `open_salary_at`.
        if self.opening_salary.is_none() {
            self.opening_salary = self.offered_salary;
        }
        self.offered_salary = Some(new_wage);
        if let Some(terms) = self.current_offer.personal_terms.as_mut() {
            terms.annual_wage = Some(new_wage);
        }
    }

    pub fn advance_to_medical(&mut self, current_date: NaiveDate) {
        let duration = 1i64;
        self.phase = NegotiationPhase::MedicalAndFinalization {
            started: current_date,
        };
        self.phase_expiry = current_date
            .checked_add_signed(Duration::days(duration))
            .unwrap_or(current_date);
    }

    pub fn reject_with_reason(&mut self, reason: NegotiationRejectionReason) {
        self.rejection_reason = Some(reason);
        self.status = NegotiationStatus::Rejected;
    }

    pub fn check_expired(&mut self, current_date: NaiveDate) -> bool {
        if current_date >= self.expiry_date && self.status.is_active() {
            self.rejection_reason = Some(NegotiationRejectionReason::WindowClosed);
            self.status = NegotiationStatus::Expired;
            return true;
        }
        false
    }
}

#[cfg(test)]
mod personal_terms_round_tests {
    use super::{NegotiationPhase, NegotiationStatus, TransferNegotiation};
    use crate::shared::{Currency, CurrencyValue};
    use crate::transfers::deal::offer::TransferOffer;
    use chrono::NaiveDate;

    fn negotiation(date: NaiveDate) -> TransferNegotiation {
        let offer = TransferOffer::new(CurrencyValue::new(1_000_000.0, Currency::Usd), 2, date);
        TransferNegotiation::new(1, 100, 0, 10, 2, offer, date, 0.5, 0.5, 25, 0.5)
    }

    #[test]
    fn personal_terms_starts_at_round_zero_then_advances() {
        let date = NaiveDate::from_ymd_opt(2026, 7, 1).unwrap();
        let mut n = negotiation(date);

        n.advance_to_personal_terms(date);
        match n.phase {
            NegotiationPhase::PersonalTerms { round, .. } => assert_eq!(round, 0),
            _ => panic!("expected PersonalTerms phase"),
        }

        n.advance_personal_terms_round(date);
        n.advance_personal_terms_round(date);
        match n.phase {
            NegotiationPhase::PersonalTerms { round, .. } => assert_eq!(round, 2),
            _ => panic!("expected PersonalTerms phase after two wage rounds"),
        }
    }

    #[test]
    fn changing_an_unsigned_loan_role_requires_consent_and_a_signed_offer_is_final() {
        use crate::transfers::deal::offer::{PersonalTermsOffer, PromisedSquadStatus};
        let date = NaiveDate::from_ymd_opt(2026, 7, 1).unwrap();
        let mut talk = negotiation(date);
        talk.is_loan = true;
        let mut terms = PersonalTermsOffer {
            loan_min_appearances: Some(6),
            squad_status_promise: Some(PromisedSquadStatus::FirstTeamRegular),
            ..Default::default()
        };
        talk.current_offer.personal_terms = Some(terms.clone());
        talk.advance_to_medical(date);
        let mut revised = talk.current_offer.clone();
        terms.squad_status_promise = Some(PromisedSquadStatus::MainBackupPlayer);
        revised.personal_terms = Some(terms);
        talk.counter_offer(revised);
        assert!(matches!(talk.phase, NegotiationPhase::PersonalTerms { .. }));
        talk.advance_to_medical(date);
        talk.accept();
        let mut changed = talk.current_offer.clone();
        changed
            .personal_terms
            .as_mut()
            .unwrap()
            .loan_min_appearances = None;
        talk.counter_offer(changed);
        assert_eq!(talk.status, NegotiationStatus::Accepted);
        assert_eq!(
            talk.current_offer
                .personal_terms
                .unwrap()
                .loan_min_appearances,
            Some(6)
        );
    }

    #[test]
    fn loan_fee_changes_require_new_consent_without_raising_the_cap() {
        use crate::transfers::deal::offer::PersonalTermsOffer;
        use crate::transfers::loan::StartBonus;
        let date = NaiveDate::from_ymd_opt(2026, 7, 1).unwrap();
        let mut talk = negotiation(date);
        talk.is_loan = true;
        let bonus = Some(StartBonus {
            per_start: 125,
            limit: 500,
        });
        talk.current_offer.personal_terms = Some(PersonalTermsOffer {
            loan_match_fee: Some(500),
            borrower_wage: Some(10_000),
            loan_start_bonus: bonus,
            ..Default::default()
        });
        for (fee, wage) in [(500, 11_000), (600, 11_000), (0, 11_000)] {
            talk.advance_to_medical(date);
            let mut counter = talk.current_offer.clone();
            let terms = counter.personal_terms.as_mut().unwrap();
            terms.loan_match_fee = Some(fee);
            terms.borrower_wage = Some(wage);
            terms.loan_start_bonus = Some(StartBonus {
                per_start: 1_000,
                limit: 10_000,
            });
            talk.counter_offer(counter);
            assert!(matches!(talk.phase, NegotiationPhase::PersonalTerms { .. }));
            assert_eq!(
                talk.current_offer
                    .personal_terms
                    .as_ref()
                    .unwrap()
                    .loan_start_bonus,
                bonus.filter(|_| fee != 0)
            );
        }
    }

    #[test]
    fn raise_offered_salary_updates_the_loose_wage() {
        let date = NaiveDate::from_ymd_opt(2026, 7, 1).unwrap();
        let mut n = negotiation(date);
        assert!(n.offered_salary.is_none());

        n.raise_offered_salary(80_000);
        assert_eq!(n.offered_salary, Some(80_000));
        // A bare offer carries no structured personal-terms package, so only
        // the loose wage updates — and the call must not panic.
        assert!(n.current_offer.personal_terms.is_none());
    }

    #[test]
    fn only_pending_and_countered_negotiations_are_active() {
        assert!(NegotiationStatus::Pending.is_active());
        assert!(NegotiationStatus::Countered.is_active());
        assert!(!NegotiationStatus::Accepted.is_active());
        assert!(!NegotiationStatus::Rejected.is_active());
        assert!(!NegotiationStatus::Expired.is_active());
    }

    /// A7 — the anchor is stamped WITH the offer, not latched after a
    /// raise. A path that never staged a salary latched `None`, so round
    /// two anchored on the raise itself: 1.3 compounding into 1.69.
    #[test]
    fn the_opening_anchor_is_stamped_with_the_offer_and_never_moves() {
        let date = NaiveDate::from_ymd_opt(2026, 7, 1).unwrap();
        let mut n = negotiation(date);
        assert!(n.opening_salary.is_none());

        n.open_salary_at(1_000_000);
        assert_eq!(n.offered_salary, Some(1_000_000));
        assert_eq!(n.opening_salary, Some(1_000_000));

        // Two rounds of raises. The offer climbs; the anchor does not.
        n.raise_offered_salary(1_200_000);
        n.raise_offered_salary(1_300_000);
        assert_eq!(n.offered_salary, Some(1_300_000));
        assert_eq!(
            n.opening_salary,
            Some(1_000_000),
            "the buyer's LEVEL is where it opened"
        );

        // …and re-opening cannot move it either.
        n.open_salary_at(1_500_000);
        assert_eq!(n.opening_salary, Some(1_000_000));
    }
}
