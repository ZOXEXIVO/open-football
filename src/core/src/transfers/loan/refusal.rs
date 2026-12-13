//! What would need to change before the same clubs should talk again.
use crate::transfers::deal::{NegotiationRejectionReason, NegotiationStatus, TransferNegotiation};
use crate::transfers::view::player::PlayerView;
use crate::{Club, Country, PlayerPositionType, RoleLevels};
use chrono::NaiveDate;

#[derive(Clone, Copy, Debug)]
pub(crate) struct LoanRefusal {
    pub parent: u32,
    objection: Objection,
}

#[derive(Clone, Copy, Debug)]
enum Objection {
    Cover(PlayerPositionType, usize),
    Vacancy(PlayerPositionType, usize),
    Other,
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
        let objection = match talk.rejection_reason.as_ref()? {
            NegotiationRejectionReason::PlayerTooImportant => {
                let club = country.club(parent)?;
                let position = PlayerView::find_player_in_club(club, player)?.position();
                Objection::Cover(position, Self::options(club, player, position))
            }
            NegotiationRejectionReason::SquadNoLongerNeedsHim => {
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
            _ => Objection::Other,
        };
        Some(Self { parent, objection })
    }

    pub(crate) fn remember(country: &mut Country, id: u32, date: NaiveDate) {
        let Some(talk) = country.transfer_market.negotiations.get(&id) else {
            return;
        };
        let Some(reason) = Self::from_talk(country, talk) else {
            return;
        };
        if let Some(buyer) = country
            .clubs
            .iter_mut()
            .find(|c| c.id == talk.buying_club_id)
        {
            buyer
                .transfer_plan
                .record_loan_refusal(talk.player_id, date, Some(reason));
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
                        Objection::Other => true,
                    }
            })
    }
}
