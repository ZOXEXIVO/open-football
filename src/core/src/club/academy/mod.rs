//! The academy: the boys, the pathway and the annual intake.
//!
//! [`system::AcademySchedule`] runs the academy's day as an ordered plan of
//! named systems; [`academy::ClubAcademy::simulate`] is its thin façade.

pub mod academy;
mod graduation;
mod intake;
pub mod result;
mod settings;
mod system;
mod training;
mod tuning;

pub use academy::*;
pub use result::*;
pub use system::{AcademySchedule, AcademySystem, AcademyTickContext};
pub use tuning::{AcademyTier, AcademyTuning};
