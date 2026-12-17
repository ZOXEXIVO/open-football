use super::offer::{ArrivalTerm, PersonalTermsOffer, PromisedSquadStatus};
use super::pitch::PitchClaim;
use crate::club::staff::coach::projection::BorrowerPlayingTime;
use crate::club::staff::perception::AbilityEstimator;
use crate::transfers::gate::appraisal::PlayerStance;
use crate::transfers::loan::LoanPipeline;
use crate::transfers::loan::agreement::{ConsentReading, PlacementMinutes, PlayerConsent};
use crate::transfers::squad::arrival::ArrivalProjection;
use crate::transfers::view::club::ArrivalRoom;
use crate::{Club, Country, Player, PlayerSquadStatus};
use chrono::NaiveDate;

/// A condition of the sale, including the former owner's continuing shirt and wage contribution.
#[derive(Clone, Debug, PartialEq)]
pub struct LoanBack {
    pub country: u32,
    pub borrower: u32,
    pub until: NaiveDate,
    pub role: BorrowerPlayingTime,
    pub borrower_wage: u32,
    pub league_level: u16,
    pub standing: f32,
    pub agreed_on: Option<NaiveDate>,
}

impl LoanBack {
    pub(crate) fn propose(
        country: &Country,
        seller: &Club,
        player: &Player,
        new_salary: u32,
        date: NaiveDate,
    ) -> Option<Self> {
        let team = seller.teams.main()?;
        let contract = player.contract.as_ref()?;
        if player.is_on_loan()
            || team.players.find(player.id).is_none()
            || seller.finance.balance.balance < 0
        {
            return None;
        }
        let league = country
            .leagues
            .leagues
            .iter()
            .find(|l| Some(l.id) == team.league_id)?;
        let spots = usize::from(league.settings.promotion_spots);
        let promotion = spots > 0
            && league
                .table
                .rows
                .iter()
                .position(|row| row.team_id == team.id && row.played >= 4)
                .is_some_and(|standing| standing < spots + 2);
        let position = player.position();
        let group = position.position_group();
        let level = AbilityEstimator::observable_level(player);
        let cover = team
            .players
            .iter()
            .filter(|p| {
                p.id != player.id
                    && p.position().position_group() == group
                    && AbilityEstimator::observable_level(p).saturating_add(5) >= level
            })
            .count();
        if !promotion && cover >= group.typical_starters() {
            return None;
        }
        let share = Self::available_share(country, seller, player, date);
        let plan = team.staffs.head_coach().squad_plan.entry(player.id);
        if share < 0.50 {
            return None;
        }
        let until = LoanPipeline::season_end(country, seller.id, date);
        let role = BorrowerPlayingTime {
            position: plan
                .and_then(|p| p.shirt)
                .unwrap_or_else(|| player.position()),
            position_slot: 0,
            share,
            status: PlayerSquadStatus::FirstTeamRegular,
        };
        let term = ArrivalTerm {
            start: date,
            end: Some(until),
        };
        let borrower_wage = contract.salary.min(new_salary);
        if until <= date
            || !ArrivalRoom::read(country, seller, player.id, term).retains(player, borrower_wage)
        {
            return None;
        }
        Some(Self {
            country: country.id,
            borrower: seller.id,
            until,
            role,
            borrower_wage,
            league_level: league.reputation,
            standing: team.reputation.overall_score(),
            agreed_on: None,
        })
    }

    pub(crate) fn available_share(
        country: &Country,
        seller: &Club,
        player: &Player,
        date: NaiveDate,
    ) -> f32 {
        seller
            .teams
            .main()
            .and_then(|t| t.staffs.head_coach().squad_plan.entry(player.id))
            .map_or_else(
                || {
                    if player.happiness.appearances_tracked >= 4 {
                        player.happiness.starter_ratio
                    } else {
                        ArrivalProjection::home_share(country, seller.id, player, date)
                    }
                },
                |p| p.share,
            )
    }

    pub(crate) fn accepts(
        &self,
        stance: &PlayerStance,
        terms: &PersonalTermsOffer,
        date: NaiveDate,
    ) -> bool {
        let home = terms
            .home_share
            .or_else(|| terms.playing_time.as_ref().map(|r| r.share))
            .unwrap_or(0.0);
        let asks_for_home_starts = terms
            .pitch
            .is_some_and(|p| matches!(p.claim, PitchClaim::Start { .. }))
            || matches!(
                terms.squad_status_promise,
                Some(PromisedSquadStatus::KeyPlayer | PromisedSquadStatus::FirstTeamRegular)
            );
        if asks_for_home_starts || self.until <= date {
            return false;
        }
        let reading = ConsentReading {
            minutes: Some(PlacementMinutes {
                job: None,
                borrower: self.borrower,
                away: self.role.share,
                home,
                coaching: 0.0,
            }),
            plan: stance.plan,
            band_here: stance.band_at(self.standing).unwrap_or(0.0),
            below_floor: stance.level_floor.below(f32::from(self.league_level)),
            going_home: stance.nationality_country_id == self.country,
            resignation: stance.market_resignation,
            familiarity: 1.0,
        };
        PlayerConsent::of(&reading).score >= 0.50
    }

    pub(crate) fn sporting_value(&self, base: f64, date: NaiveDate) -> f64 {
        let season = ((self.until - date).num_days() as f64 / 365.0).clamp(0.0, 1.0);
        base * season * f64::from(self.role.share) * 0.40
    }
}
