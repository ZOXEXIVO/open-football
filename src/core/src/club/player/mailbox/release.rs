//! A clause protects an ambition only if a relevant buyer can meet it
//! while the proposed deal is in force. A live bid records a demonstrated
//! price independently of hidden ability or potential.
use super::PlayerContractProposal;
use crate::club::player::mind::DreamDestination;
use crate::competitions::AssociationId;
use crate::{ContractClauseType, Player, PlayerClubContract};
use chrono::NaiveDate;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ReleaseScope {
    #[default]
    Any,
    Foreign,
    Domestic,
}

impl ReleaseScope {
    pub(crate) fn clause(self) -> ContractClauseType {
        match self {
            Self::Any => ContractClauseType::MinimumFeeRelease,
            Self::Foreign => ContractClauseType::MinimumFeeReleaseToForeignClubs,
            Self::Domestic => ContractClauseType::MinimumFeeReleaseToDomesticClubs,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct ExitInterest {
    pub club: u32,
    pub association: u32,
    pub standing: f32,
    pub fee: u32,
    pub observed: NaiveDate,
    pub available: NaiveDate,
}

impl Player {
    pub(crate) fn note_bid(&mut self, bid: ExitInterest) {
        let bids = &mut self.playing_record.exit_interest;
        bids.retain(|b| b.club != bid.club && (bid.observed - b.observed).num_days() <= 180);
        bids.push(bid);
    }

    pub(crate) fn credible_release(
        &self,
        proposal: &PlayerContractProposal,
        date: NaiveDate,
    ) -> bool {
        let Some(fee) = proposal.release_clause.filter(|v| *v > 0) else {
            return false;
        };
        let Some(expiry) = PlayerClubContract::transfer_expiry(date, proposal.years) else {
            return false;
        };
        self.playing_record.exit_interest.iter().any(|bid| {
            if fee > bid.fee
                || bid.available >= expiry
                || !(0..=180).contains(&(date - bid.observed).num_days())
            {
                return false;
            }
            let domestic = self
                .playing_record
                .current()
                .map(|s| s.association == AssociationId::Domestic(bid.association));
            let qualified = match proposal.release_scope {
                ReleaseScope::Any => true,
                ReleaseScope::Domestic => domestic == Some(true),
                ReleaseScope::Foreign => domestic == Some(false),
            };
            qualified
                && self.mind.career.anchors.dream.is_none_or(|dream| {
                    dream.destination(
                        bid.club,
                        Some(bid.standing),
                        Some(bid.association == self.country_id),
                        false,
                    ) == DreamDestination::Met
                })
        })
    }
}
