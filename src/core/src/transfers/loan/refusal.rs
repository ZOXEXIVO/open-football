//! What would need to change before the same clubs should talk again.
use crate::club::player::mind::access::Obstacle;
use crate::transfers::deal::{
    NegotiationPhase, NegotiationRejectionReason, NegotiationStatus, TransferNegotiation,
    TransferOffer,
};
use crate::transfers::gate::appraisal::TermsRefusalCause;
use crate::transfers::view::player::PlayerView;
use crate::{Club, Country, PlayerPositionType, RoleLevels};
use chrono::NaiveDate;

#[cfg(test)]
mod tests;

#[derive(Clone, Copy, Debug)]
pub(crate) struct LoanRefusal {
    pub parent: u32,
    objection: Objection,
    party: Party,
    stage: Stage,
    terms: RejectedTerms,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Party {
    Parent,
    Borrower,
    Player,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stage {
    Approach,
    Clubs,
    Personal,
    Medical,
}

#[derive(Clone, Copy, Debug)]
struct RejectedTerms {
    fee: f64,
    wage: Option<u32>,
    charge: Option<u32>,
    share: Option<f32>,
    appearances: Option<u16>,
    end: Option<NaiveDate>,
}

impl RejectedTerms {
    fn read(offer: &TransferOffer) -> Self {
        let t = offer.personal_terms.as_ref();
        Self {
            fee: offer.base_fee.amount,
            wage: t.and_then(|t| t.borrower_wage),
            charge: t.and_then(|t| t.loan_match_fee),
            end: offer.loan_end(),
            share: t.and_then(|t| t.playing_time.as_ref()).map(|r| r.share),
            appearances: t.and_then(|t| t.loan_min_appearances),
        }
    }

    fn cheaper_than(self, old: Self) -> bool {
        self.fee <= old.fee
            && self.wage.is_some()
            && self.wage <= old.wage
            && self.charge.unwrap_or_default() <= old.charge.unwrap_or_default()
            && (self.fee < old.fee || self.wage < old.wage || self.charge < old.charge)
    }
}

#[derive(Clone, Copy, Debug)]
enum Objection {
    Cover(PlayerPositionType, usize),
    Vacancy(PlayerPositionType, usize),
    Price,
    Role,
    Final,
}

impl LoanRefusal {
    /// Count players who could actually cover the shirt. A new centre-back
    /// does not release the only right-back.
    fn options(club: &Club, player: u32, position: PlayerPositionType) -> usize {
        club.teams.main().map_or(0, |team| {
            team.players
                .iter()
                .filter(|p| {
                    p.id != player
                        && p.player_attributes.days_until_available() == 0
                        && RoleLevels::of(&p.positions).can_play(position)
                })
                .count()
        })
    }

    fn from_talk(country: &Country, talk: &TransferNegotiation) -> Option<Self> {
        if !talk.is_loan || talk.status != NegotiationStatus::Rejected {
            return None;
        }
        let parent = talk.selling_club_id;
        let player = talk.player_id;
        let stage = match talk.phase {
            NegotiationPhase::InitialApproach { .. } => Stage::Approach,
            NegotiationPhase::ClubNegotiation { .. } => Stage::Clubs,
            NegotiationPhase::PersonalTerms { .. } => Stage::Personal,
            NegotiationPhase::MedicalAndFinalization { .. } => Stage::Medical,
        };
        let mut party = Party::Parent;
        let objection = match talk.rejection_reason.as_ref()? {
            NegotiationRejectionReason::AskingPriceTooHigh => {
                if talk.borrower_walked {
                    party = Party::Borrower;
                }
                Objection::Price
            }
            NegotiationRejectionReason::PlayerRejectedPersonalTerms
            | NegotiationRejectionReason::SalaryDemandsUnmet
            | NegotiationRejectionReason::ReputationGapTooLarge => {
                party = Party::Player;
                if matches!(talk.terms_refusal_cause, Some(TermsRefusalCause::Role)) {
                    Objection::Role
                } else {
                    Objection::Final
                }
            }
            NegotiationRejectionReason::PlayerTooImportant => {
                let club = country.club(parent)?;
                let position = PlayerView::find_player_in_club(club, player)?.position();
                Objection::Cover(position, Self::options(club, player, position))
            }
            NegotiationRejectionReason::SquadNoLongerNeedsHim => {
                party = Party::Borrower;
                let club = country.club(talk.buying_club_id)?;
                let position = talk
                    .current_offer
                    .personal_terms
                    .as_ref()?
                    .playing_time
                    .as_ref()?
                    .position;
                Objection::Vacancy(position, Self::options(club, player, position))
            }
            NegotiationRejectionReason::MedicalFailed
            | NegotiationRejectionReason::WindowClosed
            | NegotiationRejectionReason::CountryPairRouteBlocked => return None,
            NegotiationRejectionReason::SellerRefusedToNegotiate => Objection::Final,
        };
        Some(Self {
            parent,
            objection,
            party,
            stage,
            terms: RejectedTerms::read(&talk.current_offer),
        })
    }

    pub(crate) fn remember(country: &mut Country, id: u32, date: NaiveDate) {
        let Some(talk) = country.transfer_market.negotiations.get(&id) else {
            return;
        };
        let Some(reason) = Self::from_talk(country, talk) else {
            return;
        };
        let player = talk.player_id;
        if let Some(buyer) = country
            .clubs
            .iter_mut()
            .find(|c| c.id == talk.buying_club_id)
        {
            buyer
                .transfer_plan
                .record_loan_refusal(talk.player_id, date, Some(reason));
        }
        if let Some(p) = country.club_mut(reason.parent).and_then(|c| {
            c.teams
                .teams
                .iter_mut()
                .find_map(|t| t.players.find_mut(player))
        }) {
            let obstacle = match reason.objection {
                Objection::Price if reason.party == Party::Borrower => Obstacle::Cost,
                Objection::Cover(..) => Obstacle::Owner,
                Objection::Vacancy(..) => Obstacle::Vacancy,
                _ => Obstacle::Refusal,
            };
            p.mind.career.history.stalled(obstacle, date);
        }
    }

    /// Screening cannot know the final wage or role. Every offer route
    /// consults the same refusal again once its actual package is known.
    pub(crate) fn permits(
        country: &Country,
        parent: u32,
        player: u32,
        offer: &TransferOffer,
        date: NaiveDate,
    ) -> bool {
        let Some(buyer) = country.club(offer.offering_club_id) else {
            return false;
        };
        if !offer.honours_retention() || Self::stands(buyer, player, parent, date, Some(country)) {
            return false;
        }
        buyer
            .transfer_plan
            .loan_approach_standoffs
            .iter()
            .filter(|s| s.player_id == player && s.until > date)
            .filter_map(|s| s.refusal)
            .filter(|r| r.parent == parent)
            .all(|r| r.reconsider(RejectedTerms::read(offer)))
    }

    fn reconsider(self, now: RejectedTerms) -> bool {
        match (self.party, self.objection) {
            (Party::Borrower, Objection::Price) => now.cheaper_than(self.terms),
            (Party::Parent, Objection::Price) => now.fee > self.terms.fee,
            (Party::Player, Objection::Role) => {
                self.stage == Stage::Personal
                    && now.share > self.terms.share
                    && now.appearances >= self.terms.appearances
                    && now.end <= self.terms.end
            }
            (_, Objection::Cover(..) | Objection::Vacancy(..)) => true,
            _ => false,
        }
    }

    pub(crate) fn stands(
        buyer: &Club,
        player: u32,
        parent: u32,
        date: NaiveDate,
        market: Option<&Country>,
    ) -> bool {
        buyer
            .transfer_plan
            .loan_approach_standoffs
            .iter()
            .any(|entry| {
                if entry.player_id != player || entry.until <= date {
                    return false;
                }
                let Some(refusal) = entry.refusal else {
                    return true;
                };
                refusal.parent == parent
                    && match refusal.objection {
                        Objection::Cover(position, old) => market
                            .and_then(|m| m.club(parent))
                            .is_none_or(|club| Self::options(club, player, position) <= old),
                        Objection::Vacancy(position, old) => {
                            Self::options(buyer, player, position) >= old
                        }
                        Objection::Role | Objection::Price => false,
                        Objection::Final => true,
                    }
            })
    }
}
