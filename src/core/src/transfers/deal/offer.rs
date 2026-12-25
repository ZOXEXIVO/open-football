use super::retention::LoanBack;
use crate::club::board::mandate::PlannedShirt;
use crate::club::board::mandate::ProspectDestination;
use crate::club::staff::coach::projection::{ArrivalCandidate, BorrowerPlayingTime};
use crate::shared::Currency;
use crate::shared::CurrencyValue;
use crate::transfers::loan::{LoanJob, PlacementRequest, StartBonus};
use crate::{PlayerClubContract, PlayerSquadStatus};
use chrono::{Months, NaiveDate};

/// Occupancy starts on registration and ends on the day a player returns or is released.
#[derive(Clone, Copy, Debug)]
pub(crate) struct ArrivalTerm {
    pub start: NaiveDate,
    pub end: Option<NaiveDate>,
}

impl ArrivalTerm {
    pub fn offer(offer: &TransferOffer, is_loan: bool, start: NaiveDate) -> Self {
        let end = if is_loan {
            // A binding purchase keeps the registration after the loan agreement expires.
            offer
                .loan_end()
                .filter(|_| !offer.loan_future_fee().is_some_and(|(_, binding)| binding))
        } else {
            Self::contract_end(start, offer.resolved_contract_years())
        };
        Self { start, end }
    }

    pub fn playing_time(offer: &TransferOffer, is_loan: bool) -> Self {
        if is_loan {
            Self {
                start: offer.offered_date,
                end: offer.loan_end(),
            }
        } else {
            Self::offer(offer, false, offer.offered_date)
        }
    }

    pub fn permanent(start: NaiveDate, years: u8) -> Self {
        Self {
            start,
            end: Self::contract_end(start, Some(years)),
        }
    }

    fn contract_end(start: NaiveDate, years: Option<u8>) -> Option<NaiveDate> {
        PlayerClubContract::transfer_expiry(start, years.filter(|y| *y > 0)?)
    }

    pub fn overlaps(self, other: Self) -> bool {
        let start = self.start.max(other.start);
        self.end.is_none_or(|end| start < end) && other.end.is_none_or(|end| start < end)
    }
}

/// An offer placed in the transfer market. The base fee + optional
/// clauses model the *club-to-club* side of the deal. The optional
/// [`PersonalTermsOffer`] holds the *club-to-player* package that gets
/// installed on the player's contract once the move closes — keeping
/// the two sides separate avoids the wage/length numbers leaking into
/// the seller-side acceptance maths.
#[derive(Debug, Clone)]
pub struct TransferOffer {
    pub base_fee: CurrencyValue,
    pub clauses: Vec<TransferClause>,
    /// Permanent contract length the buyer is offering the **player**
    /// (in **years**). `None` lets the execution layer fall back to its
    /// age-banded default. Read by `complete_transfer` only for
    /// permanent moves; for loans, see [`loan_duration_months`].
    pub contract_length_years: Option<u8>,
    /// Loan length in **months** the buyer is requesting. It is a
    /// compatibility input converted to an agreed end by
    /// [`Self::loan_end`]; `None` falls back to one season in the buying
    /// club's league during negotiation. Kept separate from
    /// [`contract_length_years`] because callers historically passed a
    /// single `contract_length` field whose units were ambiguous — the
    /// two are different lengths in different units.
    pub loan_duration_months: Option<u8>,
    /// Personal-terms package the buyer is willing to commit to the
    /// player. Populated when the offer flows through the structured
    /// personal-terms phase; falls back to compute-on-execute defaults
    /// when None.
    pub personal_terms: Option<PersonalTermsOffer>,
    pub offering_club_id: u32,
    pub offered_date: NaiveDate,
}

/// Structured personal-terms package the buyer is committing to. Lives
/// next to [`TransferOffer`] so the offer carries everything the
/// execution layer needs to install the resulting contract — no
/// compute-on-execute defaults silently overriding what the negotiation
/// settled.
///
/// Fields are intentionally `Option` where they're "use the calculator
/// default if absent" — the execution layer fills only what is staged.
#[derive(Debug, Clone, Default)]
pub struct PersonalTermsOffer {
    /// The estimate accompanies the actual obligation in playing_time.
    pub loan_job: Option<LoanJob>,
    /// The parent authorised a fee waiver and retained the entire wage.
    pub full_retention: bool,
    /// The playing youth side specified in a development offer.
    pub youth_team: Option<u32>,
    pub bridge: Option<PlannedShirt>,
    pub pitch: Option<super::pitch::RecruitmentPitch>,
    pub pitch_eligible: Option<bool>,
    /// Purchased registration is conditional on returning to the seller on these terms.
    pub loan_back: Option<LoanBack>,
    /// A named borrower that still needs to offer a place and choose the player.
    pub possible_placement: Option<ProspectDestination>,
    /// When the parent and player will review his home and placement options.
    pub placement_review_on: Option<NaiveDate>,
    /// The parent expects to own the player after this development spell.
    pub development_loan: bool,
    /// Last day of the loan when the parties agreed an end date.
    pub loan_end: Option<NaiveDate>,
    /// Football reserved for this arrival. On a loan these are the terms the borrower offers.
    pub playing_time: Option<BorrowerPlayingTime>,
    /// Sporting assessment used to check the offer while it is still unsigned.
    pub arrival_assessment: Option<ArrivalCandidate>,
    /// The alternative football the parent coach plans for him.
    pub home_share: Option<f32>,
    /// Minimum acceptable role. The signed commitment lives in playing_time.
    pub placement_request: Option<PlacementRequest>,
    /// Borrower's annual contribution to the existing loan player's wage.
    pub borrower_wage: Option<u32>,
    /// Agreed per-start fee. Zero waives the fee, absence uses the ordinary loan calculation.
    pub loan_match_fee: Option<u32>,
    pub loan_start_bonus: Option<StartBonus>,
    /// An expressly agreed appearance minimum over the remaining loan term.
    pub loan_min_appearances: Option<u16>,
    /// Expected opportunities over the whole term when the appearance clause was offered.
    pub loan_expected_fixtures: Option<u16>,
    /// Annual salary the buyer commits to.
    pub annual_wage: Option<u32>,
    /// One-off signing bonus paid on contract installation. Captured as
    /// a contract bonus during install.
    pub signing_bonus: Option<u32>,
    /// One-off agent fee paid at signing — flows through the buying
    /// club's finance as a cash outflow at install time.
    pub agent_fee: Option<u32>,
    /// Permanent contract length in **years**. Overrides the
    /// `TransferOffer::contract_length_years` field when both are set —
    /// negotiation-side data is the authoritative source.
    pub contract_years: Option<u8>,
    /// Promised squad role at the buying club. Drives the player's
    /// shock / role-fit events on arrival.
    pub squad_status_promise: Option<PromisedSquadStatus>,
    /// Release-clause fee written into the new contract on install.
    /// Always `None` unless the negotiation explicitly agreed on one.
    pub release_clause_fee: Option<u32>,
}

impl PersonalTermsOffer {
    pub(crate) fn signing_costs(&self) -> f64 {
        f64::from(self.agent_fee.unwrap_or_default())
            + f64::from(self.signing_bonus.unwrap_or_default())
    }

    pub(crate) fn honours_retention(&self, fee: f64, clauses: &[TransferClause]) -> bool {
        !self.full_retention
            || (fee == 0.
                && self.borrower_wage == Some(0)
                && self.loan_match_fee == Some(0)
                && self.signing_bonus.unwrap_or_default() == 0
                && self.agent_fee.unwrap_or_default() == 0
                && !clauses.iter().any(TransferClause::costs_borrower))
    }

    pub(crate) fn agreed_youth_team(&self) -> Option<u32> {
        self.youth_team.filter(|_| {
            self.squad_status_promise == Some(PromisedSquadStatus::HotProspectForTheFuture)
                && self.playing_time.is_none()
                && self.loan_back.is_none()
        })
    }
}

/// Squad role the buyer promises the player as part of personal terms.
/// A subset of [`PlayerSquadStatus`] (only the roles that come up as
/// realistic public promises) so the negotiation can't accidentally
/// commit to internal states like `NotYetSet` or `Invalid`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PromisedSquadStatus {
    KeyPlayer,
    FirstTeamRegular,
    FirstTeamSquadRotation,
    /// A squad man who will get some of it. The rung between rotation
    /// and a boy's label — without it a club promoting a twenty-six-year
    /// -old returnee had to call him a hot prospect.
    MainBackupPlayer,
    HotProspectForTheFuture,
}

impl PromisedSquadStatus {
    /// The squad role this promise installs — and, before that, the role
    /// the buyer's opening WAGE should be priced for.
    ///
    /// A club offering a bench seat used to price the man as the key
    /// player he was leaving behind, and a club offering the shirt priced
    /// him as the backup he had become, because the wage context read his
    /// CURRENT status on both sides. Both are the wrong number for the
    /// deal actually on the table.
    pub fn as_squad_status(self) -> PlayerSquadStatus {
        match self {
            PromisedSquadStatus::KeyPlayer => PlayerSquadStatus::KeyPlayer,
            PromisedSquadStatus::FirstTeamRegular => PlayerSquadStatus::FirstTeamRegular,
            PromisedSquadStatus::FirstTeamSquadRotation => {
                PlayerSquadStatus::FirstTeamSquadRotation
            }
            PromisedSquadStatus::MainBackupPlayer => PlayerSquadStatus::MainBackupPlayer,
            PromisedSquadStatus::HotProspectForTheFuture => {
                PlayerSquadStatus::HotProspectForTheFuture
            }
        }
    }

    /// The promise a club makes by keeping a man on the shirt he already
    /// holds — the inverse of [`Self::as_squad_status`]. `None` for a role
    /// no club promises anybody.
    pub fn of_status(status: &PlayerSquadStatus) -> Option<Self> {
        match status {
            PlayerSquadStatus::KeyPlayer => Some(PromisedSquadStatus::KeyPlayer),
            PlayerSquadStatus::FirstTeamRegular => Some(PromisedSquadStatus::FirstTeamRegular),
            PlayerSquadStatus::FirstTeamSquadRotation => {
                Some(PromisedSquadStatus::FirstTeamSquadRotation)
            }
            PlayerSquadStatus::MainBackupPlayer => Some(PromisedSquadStatus::MainBackupPlayer),
            PlayerSquadStatus::HotProspectForTheFuture => {
                Some(PromisedSquadStatus::HotProspectForTheFuture)
            }
            _ => None,
        }
    }
}

#[derive(Debug, Clone)]
pub enum TransferClause {
    AppearanceFee(CurrencyValue, u32),  // Money after X appearances
    GoalBonus(CurrencyValue, u32),      // Money after X goals
    SellOnClause(f32),                  // Percentage of future transfer
    PromotionBonus(CurrencyValue),      // Money if buying club gets promoted
    Installments(CurrencyValue, u8),    // Money paid over N years
    LoanOptionToBuy(CurrencyValue),     // Optional future permanent fee
    LoanObligationToBuy(CurrencyValue), // Mandatory future permanent fee
}

impl TransferClause {
    fn costs_borrower(&self) -> bool {
        match self {
            Self::LoanOptionToBuy(_) => false,
            Self::LoanObligationToBuy(_) => true,
            Self::SellOnClause(rate) => *rate != 0.,
            Self::AppearanceFee(v, _)
            | Self::GoalBonus(v, _)
            | Self::PromotionBonus(v)
            | Self::Installments(v, _) => v.amount != 0.,
        }
    }

    /// Upfront cash a permanent fee commits now, once installment tranches
    /// are carved out. Shared by the executor and the agreement-time budget
    /// reservation so both agree on what a structured deal actually costs the
    /// buyer up front. `settles_upfront` is true for loans / cross-country
    /// deals, which pay the whole fee now.
    pub(crate) fn upfront_after_installments(
        fee: f64,
        settles_upfront: bool,
        clauses: &[TransferClause],
    ) -> f64 {
        let fee = fee.max(0.0);
        if settles_upfront {
            return fee;
        }
        let deferred: f64 = clauses
            .iter()
            .filter_map(|clause| match clause {
                TransferClause::Installments(amount, years) if *years > 0 => {
                    Some(amount.amount.max(0.0))
                }
                _ => None,
            })
            .sum();
        (fee - deferred.min(fee)).max(0.0)
    }
}

impl Default for TransferOffer {
    fn default() -> Self {
        TransferOffer {
            base_fee: CurrencyValue {
                amount: 0.0,
                currency: Currency::Usd,
            },
            clauses: Vec::new(),
            contract_length_years: None,
            loan_duration_months: None,
            personal_terms: None,
            offering_club_id: 0,
            offered_date: NaiveDate::from_ymd_opt(2000, 1, 1).unwrap(),
        }
    }
}

impl TransferOffer {
    pub(crate) fn honours_retention(&self) -> bool {
        self.personal_terms
            .as_ref()
            .is_none_or(|t| t.honours_retention(self.base_fee.amount, &self.clauses))
    }

    pub(crate) fn youth_team(&self) -> Option<u32> {
        self.personal_terms
            .as_ref()
            .and_then(PersonalTermsOffer::agreed_youth_team)
    }

    pub(crate) fn agreed_future_fee(&self) -> Option<(u32, bool)> {
        self.loan_future_fee()
            .map(|(fee, obligation)| (fee.amount.max(0.0).round() as u32, obligation))
    }

    pub(super) fn changes_player_terms(&self, counter: &Self) -> bool {
        let old = self.personal_terms.as_ref();
        let new = counter.personal_terms.as_ref();
        self.loan_duration_months != counter.loan_duration_months
            || old.and_then(|t| t.loan_job) != new.and_then(|t| t.loan_job)
            || old.is_some_and(|t| t.full_retention) != new.is_some_and(|t| t.full_retention)
            || self.resolved_contract_years() != counter.resolved_contract_years()
            || self.resolved_annual_wage() != counter.resolved_annual_wage()
            || old.and_then(|t| t.youth_team) != new.and_then(|t| t.youth_team)
            || old.and_then(|t| t.home_share) != new.and_then(|t| t.home_share)
            || old.and_then(|t| t.possible_placement) != new.and_then(|t| t.possible_placement)
            || old.and_then(|t| t.placement_review_on) != new.and_then(|t| t.placement_review_on)
            || old.and_then(|t| t.loan_back.as_ref()) != new.and_then(|t| t.loan_back.as_ref())
            || old.and_then(|t| t.pitch) != new.and_then(|t| t.pitch)
            || old.and_then(|t| t.loan_start_bonus) != new.and_then(|t| t.loan_start_bonus)
            || old.and_then(|t| t.loan_match_fee) != new.and_then(|t| t.loan_match_fee)
            || old.and_then(|t| t.borrower_wage) != new.and_then(|t| t.borrower_wage)
            || old.and_then(|t| t.loan_end) != new.and_then(|t| t.loan_end)
            || old.and_then(|t| t.playing_time.as_ref())
                != new.and_then(|t| t.playing_time.as_ref())
            || old.and_then(|t| t.loan_min_appearances) != new.and_then(|t| t.loan_min_appearances)
            || old.and_then(|t| t.squad_status_promise) != new.and_then(|t| t.squad_status_promise)
            || old.and_then(|t| t.signing_bonus) != new.and_then(|t| t.signing_bonus)
            || old.and_then(|t| t.release_clause_fee) != new.and_then(|t| t.release_clause_fee)
    }

    pub(crate) fn loan_end(&self) -> Option<NaiveDate> {
        self.personal_terms
            .as_ref()
            .and_then(|terms| terms.loan_end)
            .or_else(|| {
                self.offered_date
                    .checked_add_months(Months::new(u32::from(self.loan_duration_months?)))
            })
    }

    pub(crate) fn remaining_loan_months(date: NaiveDate, end: NaiveDate) -> u8 {
        ((end - date).num_days() / 30).clamp(1, 12) as u8
    }

    /// Older loan offers may only record the duration on the club-to-club offer.
    pub(crate) fn agreed_personal_terms(&self, is_loan: bool) -> Option<PersonalTermsOffer> {
        let mut terms = self.personal_terms.clone();
        if is_loan && let Some(end) = self.loan_end() {
            terms
                .get_or_insert_with(PersonalTermsOffer::default)
                .loan_end = Some(end);
        }
        terms
    }

    pub fn new(base_fee: CurrencyValue, offering_club_id: u32, offered_date: NaiveDate) -> Self {
        TransferOffer {
            base_fee,
            clauses: Vec::new(),
            contract_length_years: None,
            loan_duration_months: None,
            personal_terms: None,
            offering_club_id,
            offered_date,
        }
    }

    pub fn with_clause(mut self, clause: TransferClause) -> Self {
        self.clauses.push(clause);
        self
    }

    /// Set the permanent-deal contract length (years). Has no effect on
    /// loan duration — see [`with_loan_duration_months`] for that.
    pub fn with_contract_length(mut self, years: u8) -> Self {
        self.contract_length_years = Some(years);
        self
    }

    /// Set the loan duration (months). Independent of
    /// [`contract_length_years`] so callers can't accidentally encode
    /// "1" and have it mean a 1-month loan AND a 1-year permanent
    /// contract at the same time.
    pub fn with_loan_duration_months(mut self, months: u8) -> Self {
        self.loan_duration_months = Some(months);
        self
    }

    /// Attach the agreed personal terms. Overrides legacy fallbacks for
    /// wage / contract length on the execution side.
    pub fn with_personal_terms(mut self, terms: PersonalTermsOffer) -> Self {
        self.personal_terms = Some(terms);
        self
    }

    /// Resolved permanent contract length (years), preferring the
    /// personal-terms package when present.
    pub fn resolved_contract_years(&self) -> Option<u8> {
        self.personal_terms
            .as_ref()
            .and_then(|t| t.contract_years)
            .or(self.contract_length_years)
    }

    /// Resolved annual wage commitment, if any was staged.
    pub fn resolved_annual_wage(&self) -> Option<u32> {
        self.personal_terms.as_ref().and_then(|t| t.annual_wage)
    }

    pub fn total_potential_value(&self) -> f64 {
        let mut total = self.base_fee.amount;

        for clause in &self.clauses {
            match clause {
                TransferClause::AppearanceFee(fee, _) => total += fee.amount * 0.7, // Assume 70% chance of meeting appearances
                TransferClause::GoalBonus(fee, _) => total += fee.amount * 0.5, // Assume 50% chance of meeting goal bonus
                TransferClause::SellOnClause(percentage) => {
                    total += total * (*percentage as f64) * 0.3
                } // Assume 30% chance of future sale
                TransferClause::PromotionBonus(fee) => total += fee.amount * 0.2, // Assume 20% chance of promotion
                // `Installments` is a payment STRUCTURE: it splits the
                // *existing* base fee across N years rather than adding
                // a new cash component on top. So it shouldn't lift
                // `total` (counted twice would double the headline);
                // it only affects timing, which the bid valuation
                // captures via a separate up-front discount factor.
                TransferClause::Installments(_, _) => {}
                TransferClause::LoanOptionToBuy(fee) => total += fee.amount * 0.25,
                TransferClause::LoanObligationToBuy(fee) => total += fee.amount,
            }
        }

        total
    }

    pub fn loan_future_fee(&self) -> Option<(CurrencyValue, bool)> {
        self.clauses.iter().find_map(|clause| match clause {
            TransferClause::LoanOptionToBuy(fee) => Some((fee.clone(), false)),
            TransferClause::LoanObligationToBuy(fee) => Some((fee.clone(), true)),
            _ => None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shared::{Currency, CurrencyValue};

    fn money(amount: f64) -> CurrencyValue {
        CurrencyValue {
            amount,
            currency: Currency::Usd,
        }
    }

    #[test]
    fn a_free_loan_can_include_an_option_but_no_compulsory_charge() {
        let terms = PersonalTermsOffer {
            full_retention: true,
            borrower_wage: Some(0),
            loan_match_fee: Some(0),
            ..Default::default()
        };
        let free = TransferOffer::default().with_personal_terms(terms);
        assert!(free.honours_retention());
        assert!(
            free.clone()
                .with_clause(TransferClause::LoanOptionToBuy(money(40_000.)))
                .honours_retention()
        );
        for clause in [
            TransferClause::LoanObligationToBuy(money(20_000.)),
            TransferClause::Installments(money(5.), 2),
            TransferClause::AppearanceFee(money(1.), 1),
        ] {
            assert!(!free.clone().with_clause(clause).honours_retention());
        }
        let mut charged = free;
        charged.personal_terms.as_mut().unwrap().loan_match_fee = Some(5);
        assert!(!charged.honours_retention());
        charged.personal_terms.as_mut().unwrap().loan_match_fee = Some(0);
        charged.base_fee = money(1.);
        assert!(!charged.honours_retention());
    }

    #[test]
    fn extracts_loan_option_to_buy_as_future_fee() {
        let offer = TransferOffer::default()
            .with_clause(TransferClause::LoanOptionToBuy(money(5_000_000.0)));

        let future_fee = offer.loan_future_fee();

        assert_eq!(
            future_fee.map(|(fee, obligation)| (fee.amount, obligation)),
            Some((5_000_000.0, false))
        );
    }

    #[test]
    fn extracts_loan_obligation_to_buy_as_mandatory_future_fee() {
        let offer = TransferOffer::default()
            .with_clause(TransferClause::LoanObligationToBuy(money(7_000_000.0)));

        let future_fee = offer.loan_future_fee();

        assert_eq!(
            future_fee.map(|(fee, obligation)| (fee.amount, obligation)),
            Some((7_000_000.0, true))
        );
    }

    #[test]
    fn personal_terms_outrank_the_offer_level_contract_length() {
        // The negotiated wage/length package is what the two sides
        // actually shook on; the offer-level field is the opening ask.
        let terms = PersonalTermsOffer {
            contract_years: Some(5),
            annual_wage: Some(120_000),
            ..Default::default()
        };
        let offer = TransferOffer::default()
            .with_contract_length(2)
            .with_personal_terms(terms);
        assert_eq!(offer.resolved_contract_years(), Some(5));
        assert_eq!(offer.resolved_annual_wage(), Some(120_000));
    }

    #[test]
    fn loan_duration_is_independent_of_permanent_contract_years() {
        // Two fields, two units: years for the contract, months for the
        // spell, and neither reads the other.
        let offer = TransferOffer::default()
            .with_contract_length(4)
            .with_loan_duration_months(6);
        assert_eq!(offer.contract_length_years, Some(4));
        assert_eq!(offer.loan_duration_months, Some(6));
    }
}
