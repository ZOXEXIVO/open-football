use super::{
    DeferredTransfer, DepartedPlayer, DepartureKind, MandateExit, PlayingSquad, Registration,
    TransferExecution, TransferExecutor,
};
use crate::{Player, SimulatorData, TeamInfo};
use chrono::NaiveDate;

impl TransferExecutor {
    pub(crate) fn deliver_from_parent(
        data: &mut SimulatorData,
        transfer: &DeferredTransfer,
        date: NaiveDate,
    ) {
        if Self::permanent(data, transfer, date) {
            data.finish_purchase(transfer, date);
            Self::review_single_arrival(data, transfer, date);
        }
    }

    /// The player has just left his borrowing squad. All clubs and the
    /// buyer's registration room were checked before the removal.
    pub(crate) fn deliver_from_loan(
        data: &mut SimulatorData,
        transfer: &DeferredTransfer,
        player: Player,
        side: Option<u32>,
        owner_info: &TeamInfo,
        borrower_info: &TeamInfo,
        date: NaiveDate,
    ) {
        let upfront = TransferExecution::upfront_fee(transfer);
        let seller = data.club_mut(transfer.selling_club_id).unwrap();
        let league = seller.league_id();
        let departed =
            DepartedPlayer::away(&player, DepartureKind::BoughtOut, date).for_fee(upfront);
        seller.on_mandate_ended(&player, MandateExit::Sold(upfront), date);
        seller.on_player_departed(&departed);
        let registration = Registration {
            transfer,
            in_place: side,
            squad: if side.is_some() {
                PlayingSquad::Continuing
            } else {
                PlayingSquad::Joining
            },
        };
        if Self::finish_cross_country_move(
            data,
            registration,
            player,
            owner_info,
            borrower_info,
            league,
            upfront,
            date,
        ) {
            data.finish_purchase(transfer, date);
            Self::review_single_arrival(data, transfer, date);
        }
    }
}
