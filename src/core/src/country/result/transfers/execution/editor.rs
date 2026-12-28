use super::{DeferredTransfer, PersonalTermsOffer, Registration, TransferExecutor};
use crate::shared::{Currency, CurrencyValue};
use crate::transfers::deal::reason::TransferReason;
use crate::transfers::loan::{LoanLength, LoanTerm};
use crate::transfers::{CompletedTransfer, TransferType};
use crate::world::SimulatorData;

#[derive(Debug, PartialEq, Eq)]
pub enum LoanEditError {
    NotFound,
    InvalidLoan,
}

impl TransferExecutor {
    /// Register the fee-free loan specified by the editor. The decision to lend
    /// has already been taken, so no market reservation or negotiation is needed.
    pub fn editor_loan(
        data: &mut SimulatorData,
        player_id: u32,
        borrower_id: u32,
        seasons: u32,
    ) -> Result<(), LoanEditError> {
        let date = data.date.date();
        let (ci, coi, cli, ti) = data
            .find_player_position(player_id)
            .ok_or(LoanEditError::NotFound)?;
        let country = &data.continents[ci].countries[coi];
        let owner = &country.clubs[cli];
        let source = &owner.teams.teams[ti];
        let player = source
            .players
            .find(player_id)
            .ok_or(LoanEditError::NotFound)?;
        if owner.id == borrower_id || player.is_on_loan() || player.future_purchase.is_some() {
            return Err(LoanEditError::InvalidLoan);
        }
        let (bci, bcoi, bcli, bti) = data
            .find_club_main_team(borrower_id)
            .ok_or(LoanEditError::NotFound)?;
        let borrower_country = &data.continents[bci].countries[bcoi];
        let borrower = &borrower_country.clubs[bcli];
        let destination = borrower
            .teams
            .teams
            .get(bti)
            .ok_or(LoanEditError::NotFound)?;
        let tomorrow = date.succ_opt().ok_or(LoanEditError::InvalidLoan)?;
        // A season on loan is a season the player spends in the BORROWER's
        // league. Anchoring the term to the owner's calendar ends a
        // two-season loan at the owner's turnover — a December close for an
        // Argentine parent — halfway through the borrower's August–May
        // second season. That mid-season return both cuts the borrower's
        // campaign short and leaves a 0-app parent row between two loan
        // rows on the player's history page.
        let league = borrower_country
            .leagues
            .leagues
            .iter()
            .find(|league| Some(league.id) == destination.league_id);
        let term = LoanTerm::resolve(league, tomorrow, LoanLength::Seasons(seasons.clamp(1, 5)))
            .ok_or(LoanEditError::InvalidLoan)?;
        if !player.parent_covers_loan(date, term.end)
            || player.pending_pre_contract().is_some()
            || !player.cleared_to_register(Some(country.id), borrower_country.id, borrower_id, date)
        {
            return Err(LoanEditError::InvalidLoan);
        }
        let mut deal = DeferredTransfer::unnegotiated(
            player_id,
            country.id,
            owner.id,
            borrower_country.id,
            borrower_id,
            0.0,
            0,
            None,
        );
        deal.is_loan = true;
        deal.personal_terms = Some(PersonalTermsOffer {
            loan_end: Some(term.end),
            loan_match_fee: Some(0),
            ..Default::default()
        });
        let mut history = CompletedTransfer::new(
            player_id,
            player.full_name.to_string(),
            owner.id,
            source.id,
            source.name.clone(),
            borrower_id,
            destination.name.clone(),
            date,
            CurrencyValue::new(0.0, Currency::Usd),
            TransferType::Loan(term.end),
        )
        .with_reason(TransferReason::key("signing_reason_manual"))
        .with_origin_country(country.id);
        if !Self::complete_loan(data, Registration::arrival(&deal), term, date) {
            return Err(LoanEditError::InvalidLoan);
        }
        let country = &mut data.continents[bci].countries[bcoi];
        history.loan_registration = country.player(player_id).map(|p| p.registration);
        country.transfer_market.transfer_history.push(history);
        data.reconcile_indexes();
        Self::review_single_arrival(data, &deal, date);
        Ok(())
    }
}
