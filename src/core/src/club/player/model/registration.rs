use super::Player;
use chrono::NaiveDate;

/// A squad assignment is deliberately absent. A loan can span several teams.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct LoanSpellId {
    pub player: u32,
    pub registration: u32,
    pub owner: Option<u32>,
    pub borrower: u32,
    pub started: Option<NaiveDate>,
    pub expires: NaiveDate,
}

impl Player {
    pub(crate) fn begin_registration(&mut self) {
        self.registration += 1;
        self.mind.career.new_registration();
    }

    pub fn loan_spell_id(&self, borrower: u32) -> Option<LoanSpellId> {
        let loan = self.contract_loan.as_ref()?;
        Some(LoanSpellId {
            player: self.id,
            registration: self.registration,
            owner: loan.loan_from_club_id.filter(|id| *id != 0),
            borrower,
            started: loan.started,
            expires: loan.expiration,
        })
    }
}
