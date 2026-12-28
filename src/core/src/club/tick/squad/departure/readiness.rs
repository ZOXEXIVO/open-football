//! How ready a club is to replace a player it is being asked to sell.

use super::coverage::FormationCover;
use crate::club::board::promise::PromiseType;
use crate::club::player::PlanMilestone;
use crate::club::player::squad::PathwayStage;
use crate::club::staff::PlannedRole;
use crate::club::staff::perception::SeniorRole;
use crate::r#match::squad::selection::TacticalDuty;
use crate::transfers::pipeline::Handover;
use crate::transfers::pipeline::WatchAvailability;
use crate::transfers::value::PlayerValuationCalculator;
use crate::{Club, PlayerSquadStatus};
use chrono::NaiveDate;

/// The pieces of a club's readiness to replace one man, each 0..1.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ReplacementReadiness {
    /// The plan's next man for his shirt, as near his level as he is.
    pub heir: f32,
    /// Names the desk holds for the shirt at about his level that the fee
    /// would buy, as far as the days left allow a signing.
    pub names: f32,
    pub replacement: Option<u32>,
}

impl ReplacementReadiness {
    /// Perceived levels behind him at which the next man is a ready heir,
    /// and the span over which readiness falls to nothing.
    const HEIR_READY_GAP: f32 = 4.0;
    const HEIR_SPAN: f32 = 16.0;
    /// Perceived levels below him a name may stand and still count.
    const NAME_GAP: u8 = 8;
    /// What one name is worth; each further one closes the same share.
    const NAME: f32 = 0.35;
    /// Days a signing takes to complete from a standing file.
    const SIGNING_DAYS: f32 = 21.0;

    pub fn overall(&self) -> f32 {
        1.0 - (1.0 - self.heir.clamp(0.0, 1.0)) * (1.0 - self.names.clamp(0.0, 1.0))
    }

    fn heir_term(level: u8, next: Option<u8>) -> f32 {
        let Some(next) = next.filter(|&n| n > 0 && level > 0) else {
            return 0.0;
        };
        let gap = f32::from(level) - f32::from(next);
        (1.0 - (gap - Self::HEIR_READY_GAP) / Self::HEIR_SPAN).clamp(0.0, 1.0)
    }

    fn names_term(names: usize, days_left: Option<i64>) -> f32 {
        let held = 1.0 - (1.0 - Self::NAME).powi(names.min(16) as i32);
        // Outside a window there is the whole of the next one to act in.
        let time = days_left.map_or(1.0, |days| {
            (days as f32 / Self::SIGNING_DAYS).clamp(0.0, 1.0)
        });
        held * time
    }
}

/// What a seller knows about losing one man: how ready it is to replace
/// him, and whether he is a first choice.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SellerCover {
    pub readiness: f32,
    pub first_choice: bool,
    pub viable_route: bool,
    pub days_left: Option<i64>,
    pub forced: bool,
    pub release_clause: bool,
    pub marketed: bool,
    pub board_mandated: bool,
    pub hold_to_horizon: bool,
    pub net_cash: f64,
    pub fair_ratio: Option<f64>,
    pub replacement: Option<u32>,
}

impl SellerCover {
    /// Readiness below which a first choice is not sold late in a window.
    const UNREADY: f32 = 0.3;
    /// Days left from which there is no longer time to replace him.
    const TOO_FEW_DAYS: i64 = 7;
    /// An offer this far over the asking price is one the club cannot
    /// refuse, ready or not.
    const IRRESISTIBLE: f64 = 1.5;

    /// A voluntary sale requires a route to cover the shirt. Close to the
    /// deadline that route must already be credible enough to act on.
    pub fn declines(&self, ratio: f64, forced: bool) -> bool {
        (self.hold_to_horizon
            || self.first_choice
                && (!self.viable_route
                    || (self.readiness < Self::UNREADY
                        && self.days_left.is_none_or(|days| days <= Self::TOO_FEW_DAYS))))
            && self.fair_ratio.unwrap_or(ratio) < Self::IRRESISTIBLE
            && !self.board_mandated
            && !forced
            && !self.forced
            && !self.release_clause
    }
}

impl Club {
    pub(crate) fn can_market_plan(&self, player: &crate::Player, date: NaiveDate) -> bool {
        if player.statuses.has(crate::PlayerStatusType::Req) {
            return true;
        }
        if player.held_for_campaign(date) {
            return false;
        }
        if player.plan().is_none_or(|p| {
            !p.stage.is_first_team() || p.intention.milestone != PlanMilestone::ReadySuccessor
        }) {
            return true;
        }
        let (league, club) = PlayerValuationCalculator::seller_context_from_club(self);
        let estimate = player.value(date, league, club);
        self.seller_cover(player.id, estimate, None, date, &[], false)
            .viable_route
    }

    pub(crate) fn handover_successor(
        &self,
        job: Handover,
        required: u8,
        reserved: &[u32],
        date: NaiveDate,
    ) -> Option<u32> {
        let cover = FormationCover::read(self, job.incumbent, job.shirt, date, reserved)?;
        let main = self.teams.main()?;
        if job.team_id != main.id
            || job.duty != TacticalDuty::for_shirt(job.shirt, main.tactics.as_ref())
        {
            return None;
        }
        cover
            .successor_meeting(
                |p| {
                    !p.move_is_agreed()
                        && p.contract
                            .as_ref()
                            .is_some_and(|c| c.expiration > job.due.max(date))
                        && p.contract_loan
                            .as_ref()
                            .is_none_or(|l| l.expiration > job.due.max(date))
                },
                |p, level| {
                    level.saturating_add(8) >= required
                        && SeniorRole::read(p, job.shirt, main, date).involvement >= 4.0
                },
            )
            .map(|(p, _)| p.id)
    }

    pub fn seller_cover(
        &self,
        player_id: u32,
        offer: f64,
        days_left: Option<i64>,
        date: NaiveDate,
        committed: &[u32],
        foreign: bool,
    ) -> SellerCover {
        let main = self.teams.main();
        let player = self
            .teams
            .iter()
            .find_map(|team| team.players.find(player_id));
        let entry = main.and_then(|m| m.staffs.head_coach().squad_plan.entry(player_id));
        let first_choice = entry.map_or_else(
            || {
                main.zip(player)
                    .filter(|(main, p)| main.players.contains(p.id))
                    .is_some_and(|(main, p)| {
                        matches!(
                            p.pathway_stage(),
                            PathwayStage::Core | PathwayStage::Starter
                        ) || (p.contract.as_ref().is_some_and(|c| {
                            matches!(
                                c.squad_status,
                                PlayerSquadStatus::KeyPlayer | PlayerSquadStatus::FirstTeamRegular
                            )
                        }) && SeniorRole::read(p, p.position(), main, date).involvement
                            >= 4.0)
                    })
            },
            |e| {
                e.shirt.is_some() && e.place == 0
                    || matches!(e.role, PlannedRole::Cornerstone | PlannedRole::Starter)
            },
        );
        let readiness = self.replacement_readiness(player_id, offer, days_left, date, committed);
        SellerCover {
            readiness: readiness.overall(),
            first_choice: first_choice || main.is_some_and(|t| t.captain_id == Some(player_id)),
            days_left,
            hold_to_horizon: player
                .and_then(|p| p.plan())
                .is_some_and(|p| p.intention.holds_through(date)),
            board_mandated: self
                .board
                .sale_mandate
                .is_some_and(|m| m.player_id == player_id && offer >= m.asking_price)
                && self
                    .board
                    .promises
                    .active()
                    .any(|p| p.promise_type == PromiseType::SaleMandate && date <= p.due_date),
            net_cash: offer,
            fair_ratio: None,
            replacement: readiness.replacement,
            viable_route: readiness.heir >= 0.75 || readiness.names > 0.0,
            forced: player.is_some_and(|p| p.statuses.has(crate::PlayerStatusType::Req)),
            marketed: self.transfer_plan.is_marketed(player_id)
                || player.is_some_and(|p| p.statuses.has(crate::PlayerStatusType::Lst)),
            release_clause: player
                .and_then(|p| p.contract.as_ref())
                .is_some_and(|c| c.release_clause_triggered(offer, foreign).is_some()),
        }
    }

    pub fn replacement_readiness(
        &self,
        player_id: u32,
        offer: f64,
        days_left: Option<i64>,
        date: NaiveDate,
        committed: &[u32],
    ) -> ReplacementReadiness {
        let none = ReplacementReadiness {
            heir: 0.0,
            names: 0.0,
            replacement: None,
        };
        let Some(main) = self.teams.main() else {
            return none;
        };
        let Some(player) = main.players.find(player_id) else {
            return none;
        };
        let shirt = main
            .staffs
            .head_coach()
            .squad_plan
            .entry(player_id)
            .and_then(|e| e.shirt)
            .unwrap_or_else(|| player.position());
        let Some(formation) = FormationCover::read(self, player_id, shirt, date, committed) else {
            return none;
        };
        let Some(level) = SeniorRole::read(player, shirt, main, date).level(main, shirt) else {
            return none;
        };
        let heir = formation.successor().map(|(_, level)| level);
        let name = if days_left.is_some_and(|days| days >= 3) && formation.other_shirts(None) {
            self.transfer_plan
                .watchlist
                .iter()
                .filter(|e| {
                    e.slot_position == shirt
                        && e.player_id != player_id
                        && !committed.contains(&e.player_id)
                        && e.believed_ability > 0
                        && e.believed_ability
                            .saturating_add(ReplacementReadiness::NAME_GAP)
                            >= level
                        && e.estimated_value <= offer
                        && e.estimated_value > 0.0
                        && (0..=45).contains(&(date - e.last_refreshed).num_days())
                        && matches!(
                            e.availability,
                            WatchAvailability::Listed
                                | WatchAvailability::Requested
                                | WatchAvailability::Circulated
                        )
                })
                .min_by(|a, b| {
                    a.estimated_value
                        .total_cmp(&b.estimated_value)
                        .then_with(|| a.player_id.cmp(&b.player_id))
                })
        } else {
            None
        };
        let heir = ReplacementReadiness::heir_term(level, heir);
        ReplacementReadiness {
            heir,
            names: ReplacementReadiness::names_term(usize::from(name.is_some()), days_left),
            replacement: name.filter(|_| heir < 0.75).map(|e| e.player_id),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_heir_at_his_level_is_full_readiness_and_one_far_behind_is_none() {
        assert_eq!(ReplacementReadiness::heir_term(150, Some(148)), 1.0);
        assert_eq!(ReplacementReadiness::heir_term(150, Some(120)), 0.0);
        assert_eq!(ReplacementReadiness::heir_term(150, None), 0.0);
        let mut previous = 1.0;
        for next in (120..=150).rev() {
            let now = ReplacementReadiness::heir_term(150, Some(next));
            assert!(now <= previous && previous - now < 0.07, "a step at {next}");
            previous = now;
        }
    }

    #[test]
    fn names_count_for_less_the_fewer_days_are_left_to_sign_one() {
        let three = |days| ReplacementReadiness::names_term(3, days);
        assert!(three(Some(30)) > three(Some(10)));
        assert!(three(Some(10)) > three(Some(0)));
        assert_eq!(three(Some(0)), 0.0);
        assert_eq!(three(None), three(Some(30)));
        assert!(ReplacementReadiness::names_term(5, Some(30)) > three(Some(30)));
        assert_eq!(ReplacementReadiness::names_term(0, Some(30)), 0.0);
    }
}
