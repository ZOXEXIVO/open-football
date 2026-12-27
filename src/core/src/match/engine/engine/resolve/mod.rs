//! **What the tick does to the ball between subsystem passes.**
//!
//! The ball layer integrates one ball and knows nothing about the other
//! twenty-one players; the player layer moves one man at a time and may
//! not rewrite the ball. Everything in this group is work that needs both
//! at once, so the ball stages an intent and the engine — the only place
//! that holds `&mut MatchField` — finishes it a phase later.
//!
//! * [`set_piece`] — the pending restart teleport, and the corner shape's
//!   station lifecycle from arming to sweep.
//! * [`claim`] — a keeper's claim of a high ball he came for, decided once
//!   and carried out when it reaches him.
//! * `contact` — bodies closing on a player in control of the ball,
//!   before the ball follows his next stride.
//! * [`cross`] — the aerial contest for every lofted delivery, a corner's
//!   included.
//! * [`delivery`] — the arm the contest finishes through: flying the ball
//!   to the man who won it, or hooking it behind, plus its apex / drop
//!   constants.
//! * [`save_credit`] — the keeper / shooter stat pair the physics save
//!   left behind.
//!
//! Every number in here is calibration-critical: the aerial win rate and
//! the save credit are both tracked run to run.

pub mod claim;
mod contact;
pub mod cross;
pub mod delivery;
pub mod save_credit;
pub mod set_piece;
mod smother;
