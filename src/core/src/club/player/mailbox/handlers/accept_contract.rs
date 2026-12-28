use crate::{
    ContractBonus, ContractBonusType, ContractClause, ContractClauseType, ContractType, Player,
    PlayerClubContract, PlayerContractProposal, PlayerSquadStatus,
};
use chrono::Duration;
use chrono::NaiveDate;

pub struct AcceptContractHandler;

impl AcceptContractHandler {
    pub fn process(player: &mut Player, proposal: PlayerContractProposal, now: NaiveDate) {
        if player.future_purchase.is_some()
            || player.pending_pre_contract().is_some()
            || !player.permits_contract(now, proposal.years)
        {
            return;
        }
        let expiration = now
            .checked_add_signed(Duration::days(365 * proposal.years as i64))
            .unwrap_or(now);

        // Preserve existing shirt number; squad status is taken from the
        // proposal promise when supplied (negotiated role), otherwise we
        // inherit the current role.
        player.review_final_campaign(now, expiration, proposal.years);
        if let Some(job) = player.happiness.arrival.as_deref_mut()
            && now > job.registered
            && player.contract.is_some()
        {
            job.treatment.renewed = true;
        }
        let (shirt_number, current_status) = player
            .contract
            .as_ref()
            .map(|c| (c.shirt_number, c.squad_status.clone()))
            .unwrap_or((None, PlayerSquadStatus::FirstTeamRegular));

        // The role the club promised survives the paperwork. A renewal that
        // wins him a role above the one he holds binds it for a season, as
        // a signing promise does; one that restates his role binds nothing
        // new, and an unexpired promise it replaces carries over with its
        // own expiry.
        let negotiated = proposal
            .squad_status_promise
            .as_ref()
            .filter(|promised| promised.seniority_rank() > current_status.seniority_rank())
            .map(|promised| {
                (
                    promised.clone(),
                    now + Duration::days(PlayerClubContract::PROMISE_BINDING_DAYS),
                )
            });
        let carried = player
            .contract
            .as_ref()
            .and_then(|c| c.promised_squad_status.clone())
            .filter(|(_, until)| now <= *until);
        let promised_squad_status = negotiated.or(carried);

        let squad_status = proposal
            .squad_status_promise
            .clone()
            .unwrap_or(current_status);

        let mut bonuses = Self::build_bonuses(&proposal);
        let mut clauses = Self::build_clauses(&proposal);
        // Strip inert types so a future code path can't sneak a
        // decorative bonus or clause onto a contract — those would
        // inflate the perceived package value (happiness / acceptance
        // scoring) without ever costing the club anything.
        bonuses.retain(|b| !b.bonus_type.is_inert());
        clauses.retain(|c| !c.bonus_type.is_inert());

        // Anchor the cap-bonus baseline at the player's CURRENT caps so
        // pre-existing international caps do NOT trigger a retroactive
        // payout on the next monthly finance pass. Without this, a
        // 30-cap player signing a contract with an InternationalCapFee
        // would be credited 30 cap bonuses on day one.
        let installs_cap_bonus = proposal.international_cap_bonus.unwrap_or(0) > 0;
        if installs_cap_bonus {
            player.last_intl_caps_paid = player.player_attributes.international_apps;
        }

        // `signing_bonus_paid = false` defers the actual cash transfer to
        // the next monthly finance pass — it scans contracts for unpaid
        // signing bonuses, pushes them as expenses, and flips the flag.
        // Storing the bonus inside `contract.bonuses` keeps it visible to
        // happiness / package-value scoring throughout the contract.
        player.contract = Some(PlayerClubContract {
            shirt_number,
            salary: proposal.salary,
            contract_type: ContractType::FullTime,
            squad_status,
            is_transfer_listed: false,
            transfer_status: Option::None,
            started: Some(now),
            expiration,
            loan_from_club_id: None,
            loan_from_team_id: None,
            loan_to_club_id: None,
            loan_match_fee: None,
            loan_payments: None,
            loan_wage_contribution_pct: None,
            loan_future_fee: None,
            loan_future_fee_obligation: false,
            loan_recall_available_after: None,
            loan_min_appearances: None,
            loan_expected_fixtures: None,
            loan_playing_time: None,
            loan_arrival_assessment: None,
            loan_drills_confirmed: false,
            loan_review_due: None,
            bonuses,
            clauses,
            last_yearly_rise_year: None,
            last_loyalty_paid_year: None,
            signing_bonus_paid: false,
            parent_wages_paid_on: None,
            promised_squad_status,
        });

        // Accepting a proposal installs a fresh deal, so any pre-contract
        // the player agreed with a rival is now void — he either renewed
        // (staying put) or signed a new deal here. This is the single
        // chokepoint every accepted proposal installs through (mailbox
        // renewals via `accept_and_clear`, the synchronous expiry-day pass
        // via `ProcessContractHandler`), so clearing here voids the stale
        // agreement before the country expiry pass could ever fire it.
        player.clear_pre_contract();
    }
}

impl AcceptContractHandler {
    fn build_bonuses(p: &PlayerContractProposal) -> Vec<ContractBonus> {
        let mut bonuses = Vec::new();

        if p.signing_bonus > 0 {
            bonuses.push(ContractBonus::new(
                p.signing_bonus as i32,
                ContractBonusType::SigningBonus,
            ));
        }
        if p.loyalty_bonus > 0 {
            bonuses.push(ContractBonus::new(
                p.loyalty_bonus as i32,
                ContractBonusType::LoyaltyBonus,
            ));
        }
        Self::push_optional(
            &mut bonuses,
            p.appearance_fee,
            ContractBonusType::AppearanceFee,
        );
        Self::push_optional(
            &mut bonuses,
            p.unused_sub_fee,
            ContractBonusType::UnusedSubstitutionFee,
        );
        Self::push_optional(&mut bonuses, p.goal_bonus, ContractBonusType::GoalFee);
        Self::push_optional(
            &mut bonuses,
            p.clean_sheet_bonus,
            ContractBonusType::CleanSheetFee,
        );
        Self::push_optional(
            &mut bonuses,
            p.promotion_bonus,
            ContractBonusType::PromotionFee,
        );
        Self::push_optional(
            &mut bonuses,
            p.avoid_relegation_bonus,
            ContractBonusType::AvoidRelegationFee,
        );
        Self::push_optional(
            &mut bonuses,
            p.international_cap_bonus,
            ContractBonusType::InternationalCapFee,
        );

        bonuses
    }

    fn build_clauses(p: &PlayerContractProposal) -> Vec<ContractClause> {
        let mut clauses = Vec::new();

        if let Some(release) = p.release_clause {
            clauses.push(ContractClause::new(
                release.min(i32::MAX as u32) as i32,
                p.release_scope.clause(),
            ));
        }
        if let Some(release) = p.relegation_release {
            clauses.push(ContractClause::new(
                release as i32,
                ContractClauseType::RelegationFeeRelease,
            ));
        }
        if let Some(release) = p.non_promotion_release {
            clauses.push(ContractClause::new(
                release as i32,
                ContractClauseType::NonPromotionRelease,
            ));
        }
        if let Some(pct) = p.yearly_wage_rise_pct
            && pct > 0
        {
            clauses.push(ContractClause::new(
                pct as i32,
                ContractClauseType::YearlyWageRise,
            ));
        }
        if let Some(pct) = p.promotion_wage_increase_pct
            && pct > 0
        {
            clauses.push(ContractClause::new(
                pct as i32,
                ContractClauseType::PromotionWageIncrease,
            ));
        }
        if let Some(pct) = p.relegation_wage_decrease_pct
            && pct > 0
        {
            clauses.push(ContractClause::new(
                pct as i32,
                ContractClauseType::RelegationWageDecrease,
            ));
        }
        if let Some(years) = p.optional_extension_years
            && years > 0
        {
            clauses.push(ContractClause::new(
                years as i32,
                ContractClauseType::OptionalContractExtensionByClub,
            ));
        }
        if let Some(threshold) = p.appearance_extension_threshold
            && threshold > 0
        {
            clauses.push(ContractClause::new(
                threshold as i32,
                ContractClauseType::OneYearExtensionAfterLeagueGamesFinalSeason,
            ));
        }
        if let Some((threshold, pct)) = p.wage_after_apps {
            // Use explicit threshold + percentage fields so the negotiated
            // rise size survives intact — the previous packed encoding
            // (`threshold * 100 + pct`) silently broke for raw-threshold
            // values like 100 and could not survive a round-trip.
            if threshold > 0 {
                clauses.push(ContractClause::new_threshold_pct(
                    threshold,
                    pct,
                    ContractClauseType::WageAfterReachingClubCareerLeagueGames,
                ));
            }
        }
        if let Some((threshold, pct)) = p.wage_after_caps
            && threshold > 0
        {
            clauses.push(ContractClause::new_threshold_pct(
                threshold,
                pct,
                ContractClauseType::WageAfterReachingInternationalCaps,
            ));
        }
        if p.match_highest_earner {
            clauses.push(ContractClause::new(
                1,
                ContractClauseType::MatchHighestEarner,
            ));
        }

        clauses
    }

    fn push_optional(out: &mut Vec<ContractBonus>, value: Option<u32>, kind: ContractBonusType) {
        if let Some(v) = value
            && v > 0
        {
            out.push(ContractBonus::new(v as i32, kind));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::club::player::builder::PlayerBuilder;
    use crate::shared::fullname::FullName;
    use crate::{
        PersonAttributes, PlayerAttributes, PlayerContractProposal, PlayerPosition,
        PlayerPositionType, PlayerPositions, PlayerSkills,
    };
    use std::mem::discriminant;

    fn rich_proposal() -> PlayerContractProposal {
        let mut p = PlayerContractProposal::basic(150_000, 4, 12, 30_000, 15_000, Some(25_000_000));
        p.appearance_fee = Some(2_000);
        p.unused_sub_fee = Some(500);
        p.goal_bonus = Some(5_000);
        p.clean_sheet_bonus = Some(0); // 0 -> not installed
        p.promotion_bonus = Some(50_000);
        p.avoid_relegation_bonus = Some(40_000);
        p.international_cap_bonus = Some(3_000);
        p.relegation_release = Some(8_000_000);
        p.non_promotion_release = Some(15_000_000);
        p.yearly_wage_rise_pct = Some(8);
        p.promotion_wage_increase_pct = Some(15);
        p.relegation_wage_decrease_pct = Some(20);
        p.optional_extension_years = Some(1);
        p.appearance_extension_threshold = Some(25);
        p.wage_after_apps = Some((100, 20));
        p.wage_after_caps = Some((10, 15));
        p.match_highest_earner = true;
        p
    }

    #[test]
    fn proposal_installs_all_negotiated_bonuses() {
        let proposal = rich_proposal();
        let bonuses = AcceptContractHandler::build_bonuses(&proposal);
        let kinds: Vec<_> = bonuses
            .iter()
            .map(|b| discriminant(&b.bonus_type))
            .collect();
        // Signing + loyalty + appearance + unused_sub + goal + promotion +
        // avoid_relegation + international_cap = 8 (clean_sheet=0 skipped)
        assert_eq!(bonuses.len(), 8, "got {bonuses:?}");
        let _ = kinds; // discriminant equality is hard; len + present checks below
        assert!(
            bonuses
                .iter()
                .any(|b| matches!(b.bonus_type, ContractBonusType::SigningBonus)
                    && b.value == 30_000)
        );
        assert!(
            bonuses
                .iter()
                .any(|b| matches!(b.bonus_type, ContractBonusType::AppearanceFee))
        );
        assert!(
            bonuses
                .iter()
                .any(|b| matches!(b.bonus_type, ContractBonusType::PromotionFee))
        );
        // clean_sheet_bonus value=0 must NOT install
        assert!(
            !bonuses
                .iter()
                .any(|b| matches!(b.bonus_type, ContractBonusType::CleanSheetFee))
        );
    }

    #[test]
    fn proposal_installs_all_negotiated_clauses() {
        let proposal = rich_proposal();
        let clauses = AcceptContractHandler::build_clauses(&proposal);
        // release + relegation_release + non_promotion_release +
        // yearly_wage_rise + promotion_wage_increase + relegation_wage_decrease +
        // optional_extension + appearance_extension + wage_after_apps +
        // wage_after_caps + match_highest_earner = 11
        assert_eq!(clauses.len(), 11, "got {clauses:?}");
        assert!(
            clauses
                .iter()
                .any(|c| matches!(c.bonus_type, ContractClauseType::MinimumFeeRelease))
        );
        assert!(
            clauses
                .iter()
                .any(|c| matches!(c.bonus_type, ContractClauseType::RelegationFeeRelease))
        );
        assert!(
            clauses
                .iter()
                .any(|c| matches!(c.bonus_type, ContractClauseType::NonPromotionRelease))
        );
        assert!(
            clauses
                .iter()
                .any(|c| matches!(c.bonus_type, ContractClauseType::MatchHighestEarner))
        );
    }

    fn player_with_promise(
        status: PlayerSquadStatus,
        promise: Option<(PlayerSquadStatus, NaiveDate)>,
    ) -> Player {
        let mut player = PlayerBuilder::new()
            .id(1)
            .full_name(FullName::new("Re".into(), "Newal".into()))
            .birth_date(NaiveDate::from_ymd_opt(1998, 1, 1).unwrap())
            .country_id(1)
            .attributes(PersonAttributes::default())
            .skills(PlayerSkills::default())
            .positions(PlayerPositions {
                positions: vec![PlayerPosition {
                    position: PlayerPositionType::MidfielderCenter,
                    level: 18,
                }],
            })
            .player_attributes(PlayerAttributes::default())
            .build()
            .unwrap();
        let mut contract =
            PlayerClubContract::new(50_000, NaiveDate::from_ymd_opt(2032, 6, 30).unwrap());
        contract.squad_status = status;
        contract.promised_squad_status = promise;
        player.contract = Some(contract);
        player
    }

    fn today() -> NaiveDate {
        NaiveDate::from_ymd_opt(2031, 11, 1).unwrap()
    }

    #[test]
    fn a_promise_survives_an_extension() {
        let until = today() + Duration::days(240);
        let mut player = player_with_promise(
            PlayerSquadStatus::FirstTeamRegular,
            Some((PlayerSquadStatus::FirstTeamRegular, until)),
        );
        let proposal = PlayerContractProposal::basic(60_000, 4, 10, 0, 0, None);

        AcceptContractHandler::process(&mut player, proposal, today());

        assert_eq!(
            player.contract.unwrap().promised_squad_status,
            Some((PlayerSquadStatus::FirstTeamRegular, until)),
            "an extension that states no role keeps the promise with its own expiry"
        );
    }

    #[test]
    fn a_negotiated_promotion_binds() {
        let mut player = player_with_promise(PlayerSquadStatus::MainBackupPlayer, None);
        let mut proposal = PlayerContractProposal::basic(60_000, 3, 10, 0, 0, None);
        proposal.squad_status_promise = Some(PlayerSquadStatus::FirstTeamSquadRotation);

        AcceptContractHandler::process(&mut player, proposal, today());

        assert_eq!(
            player.contract.unwrap().promised_squad_status,
            Some((
                PlayerSquadStatus::FirstTeamSquadRotation,
                today() + Duration::days(PlayerClubContract::PROMISE_BINDING_DAYS)
            ))
        );
    }

    #[test]
    fn a_restated_role_does_not_bind() {
        let mut player = player_with_promise(PlayerSquadStatus::KeyPlayer, None);
        let mut proposal = PlayerContractProposal::basic(60_000, 4, 10, 0, 0, None);
        proposal.squad_status_promise = Some(PlayerSquadStatus::KeyPlayer);

        AcceptContractHandler::process(&mut player, proposal, today());

        assert_eq!(player.contract.unwrap().promised_squad_status, None);
    }

    #[test]
    fn an_expired_promise_does_not_carry_over() {
        let mut player = player_with_promise(
            PlayerSquadStatus::FirstTeamRegular,
            Some((
                PlayerSquadStatus::FirstTeamRegular,
                today() - Duration::days(1),
            )),
        );
        let proposal = PlayerContractProposal::basic(60_000, 4, 10, 0, 0, None);

        AcceptContractHandler::process(&mut player, proposal, today());

        assert_eq!(player.contract.unwrap().promised_squad_status, None);
    }

    #[test]
    fn zero_or_none_optionals_do_not_install() {
        let proposal = PlayerContractProposal::basic(100_000, 3, 10, 0, 0, None);
        let bonuses = AcceptContractHandler::build_bonuses(&proposal);
        let clauses = AcceptContractHandler::build_clauses(&proposal);
        assert_eq!(bonuses.len(), 0);
        assert_eq!(clauses.len(), 0);
    }
}
