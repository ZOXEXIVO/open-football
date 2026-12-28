//! The club ledger: balance, history, sponsorship, revenue and debt.
//!
//! [`system::FinanceSchedule`] opens each month as a named system;
//! [`ClubFinances::simulate`] delegates to it.

mod balance;
mod debt;
mod development;
pub use development::{DevelopmentAccounts, DevelopmentHolding, DevelopmentReturnReview};
mod history;
mod registration;
mod result;
mod revenue;
mod sponsorship;
mod system;

pub use balance::*;
pub use debt::*;
pub use history::*;
pub use registration::*;
pub use result::*;
pub use revenue::*;
pub use sponsorship::*;
pub use system::{FinanceMonthOpenSystem, FinanceSchedule, FinanceSystem, FinanceTickContext};
