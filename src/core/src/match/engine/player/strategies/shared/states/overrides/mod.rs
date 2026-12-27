//! **Rules that move a player against his own state's wishes.**
//!
//! Every state machine decides where its player wants to be. These four
//! reach past that decision, because the situation is one no single
//! state can see — and each exists because leaving it to the states
//! produced a visible defect:
//!
//! * [`set_piece_hold`] — [`SetPieceHold`]: stand where the set piece put
//!   you until the ball comes near. Without it the box empties inside
//!   the corner's own lifetime and a wall never forms.
//! * [`restart_carry`] — [`RestartCarry`]: the taker walking the ball
//!   back to the spot. Every chase behaviour reads a ball at your feet
//!   as reached, so he stopped dead the moment he picked it up.
//! * [`keeper_space`] — [`KeeperReleaseSpace`]: back out of the area
//!   when the keeper has it in his hands. Nothing else moved a player
//!   for that, so forwards stood over a keeper holding the ball.
//! * [`loose_ball`] — [`LooseBallChase`]: keep a race a race. The
//!   `TakeBall` states' plain separation pointed away from the rival,
//!   which is to say away from the ball.
//! * [`throw_in`] — [`ThrowInDelivery`]: the man on the touchline with
//!   the ball in his hands. Without it there is no throw-in at all: the
//!   taker was an ordinary carrier, and 99.7% of throw-ins were carried
//!   into play rather than thrown.
//! * [`kickoff`] — [`KickoffDelivery`]: the man on the centre mark.
//!   Same defect, same restart shape: the taker was an ordinary carrier,
//!   so a lone striker set off up the pitch with the kick-off rather
//!   than playing it.
//! * [`set_piece_kick`] — [`SetPieceKick`]: the man over a free kick or
//!   a penalty. Same defect again: a free kick he did not shoot was
//!   dribbled away from the mark.
//!
//! The first three are applied at the single point every state's
//! movement converges on (`StateProcessor::process_inner`), and the
//! order there is load-bearing: they run **ahead of** `ShapeDiscipline`,
//! whose slots would otherwise pull the player straight back into the
//! position he is being moved out of.

pub mod keeper_space;
pub mod kickoff;
pub mod loose_ball;
pub mod restart_carry;
pub mod set_piece_hold;
pub mod set_piece_kick;
pub mod spacing;
pub mod throw_in;

pub use keeper_space::*;
pub use kickoff::*;
pub use loose_ball::*;
pub use restart_carry::*;
pub use set_piece_hold::*;
pub use set_piece_kick::*;
pub use spacing::*;
pub use throw_in::*;
