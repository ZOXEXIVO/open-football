//! The club's own money, month by month.
//!
//! [`crate::club::finance`] owns the ledger — balances, revenue curves, debt
//! classification, sponsorship. This module is the club *spending and
//! earning* on it: the monthly pass that bills wages, books income, services
//! debt, and sheds wages when the bill outruns the mandate.
//!
//! [`system::TreasurySchedule`] states that pass as an ordered plan of named
//! systems. Wage-relief selling remains with the squad utilization system,
//! which already owns the listing decision.

mod bonuses;
mod debt;
mod monthly;
mod relief;
mod surplus;
mod system;

pub use relief::WageReliefSale;
