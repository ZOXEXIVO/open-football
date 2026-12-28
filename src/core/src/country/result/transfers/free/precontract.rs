//! Pre-contract (Bosman) staging for the country transfer market.
//!
//! Real clubs don't wait for a useful player to become an unattached free
//! agent — once he's inside the final months of an expiring deal and his
//! club clearly won't keep him, a rival agrees a *pre-contract*: a free
//! transfer signed now, effective the day the current contract lapses.
//! The player is NOT moved early; he plays out his deal, then the expiry
//! pass in `handle_free_agents` routes the free move to the agreed club
//! instead of dropping him into the open pool.
//!
//! This module owns the *staging* half — deciding who gets pre-signed by
//! whom and on what terms — and stamps a [`PreContractAgreement`] onto the
//! player. Execution lives in `free_agents.rs`
//! (`collect_pre_contract_signings`), which reuses the ordinary in-country
//! free-agent signing path.
//!
//! Domestic-only for now: the buyer is always a club in the same country,
//! so the move executes through `execute_transfer_within_country`. A
//! cross-border Bosman would need the deferred cross-country queue and is
//! left for later.

use super::pricing::{BuyerRoleFit, FreeAgentMarketCalculator};
use crate::Club;
use crate::club::player::calculators::WageCalculator;
use crate::club::player::contract::RENEWAL_REJECTED_LABEL;
use crate::club::player::statistics::RecruitmentExperience;
use crate::club::player::transfer::{LevelFloor, MarketStage, PreContractAgreement};
use crate::club::staff::coach::projection::ArrivalCandidate;
use crate::club::staff::perception::AbilityEstimator;
use crate::club::staff::perception::PotentialEstimator;
use crate::club::team::squad_life::SquadLadder;
use crate::country::result::transfers::config::TransferConfig;
use crate::shared::{Currency, CurrencyValue};
use crate::transfers::MarketMap;
use crate::transfers::deal::offer::{
    ArrivalTerm, PersonalTermsOffer, PromisedSquadStatus, TransferOffer,
};
use crate::transfers::deal::pitch::{PitchResponse, RecruitmentPitch};
use crate::transfers::gate::appraisal::{
    AppraisalConfig, OfferKind, PlayerDisposition, PlayerOfferAppraisal,
};
use crate::transfers::gate::fit::{SquadFitSnapshot, SquadRegistrationLimits};
use crate::transfers::gate::stance::{OfferViewBuilder, PlayerStanceBuilder, StanceInputs};
use crate::transfers::loan::LoanPipeline;
use crate::transfers::market::{PreContractContact, PreContractSources};
use crate::transfers::pipeline::{TransferNeedReason, TransferRequest, TransferRequestStatus};
use crate::transfers::squad::arrival::ArrivalProjection;
use crate::transfers::squad::youth::YouthRecruitment;
use crate::transfers::view::club::ArrivalRoom;
#[cfg(test)]
use crate::transfers::view::club::ClubView;
use crate::utils::IntegerUtils;
use crate::{
    ClubAffair, Country, Player, PlayerClubContract, PlayerFieldPositionGroup, PlayerSquadStatus,
    PlayerStatusType, Team,
};
use chrono::{Days, NaiveDate};
use log::debug;
use rayon::prelude::*;
use rustc_hash::FxHashMap;

/// A staged pre-contract decision produced by the read phase, applied to
/// the player in the write phase. Split so the matcher can scan clubs
/// immutably while it decides, then mutate one player at a time.
struct StagedPreContract {
    joining: NaiveDate,
    request_id: u32,
    arrival: ArrivalCandidate,
    player_id: u32,
    agreement: PreContractAgreement,
    to_club_id: u32,
    /// The club he is walking away from. Carried through the write
    /// phase only so both boardroom diaries can record the day — the
    /// club that has lost him for nothing has as much of a story as
    /// the one that got him that way.
    from_club_id: u32,
}

impl StagedPreContract {
    fn available(&self, country: &Country, date: NaiveDate) -> bool {
        country
            .clubs
            .iter()
            .find(|c| c.id == self.from_club_id)
            .and_then(|c| c.teams.iter().find_map(|t| t.players.find(self.player_id)))
            .is_some_and(|p| {
                p.pending_pre_contract().is_none()
                    && p.future_purchase.is_none()
                    && p.contract.is_some()
                    && p.permits_contract(date, self.agreement.contract_years)
                    && p.cleared_to_register(
                        Some(country.id),
                        country.id,
                        self.to_club_id,
                        self.joining,
                    )
            })
    }

    fn record_mandate(
        &mut self,
        country: &Country,
        terms: &PersonalTermsOffer,
        date: NaiveDate,
    ) -> bool {
        let mandate = ArrivalProjection::free_mandate(
            country,
            self.to_club_id,
            self.arrival,
            self.agreement.signing_reason.unwrap_or_default(),
            Some(self.request_id),
            date,
        );
        if let Some(mandate) = mandate {
            let offer = TransferOffer::new(
                CurrencyValue::new(0.0, Currency::Usd),
                self.to_club_id,
                date,
            )
            .with_personal_terms(terms.clone());
            let Some(mut assessed) =
                ArrivalProjection::project_prospect(country, self.arrival, &offer, mandate, date)
            else {
                return false;
            };
            assessed.bridge = terms.bridge;
            self.agreement.mandate = Some(Box::new(assessed));
        }
        true
    }

    fn offered_terms(&self, country: &Country, date: NaiveDate) -> Option<PersonalTermsOffer> {
        let terms = PersonalTermsOffer {
            annual_wage: Some(self.agreement.annual_wage),
            squad_status_promise: self
                .agreement
                .promised_status
                .as_ref()
                .and_then(PromisedSquadStatus::of_status),
            ..Default::default()
        };
        let mut offer = TransferOffer::new(
            CurrencyValue::new(0.0, Currency::Usd),
            self.to_club_id,
            date,
        )
        .with_personal_terms(terms);
        ArrivalProjection::offer_requested_team(country, &mut offer, Some(self.request_id));
        let term = ArrivalTerm::permanent(self.joining, self.agreement.contract_years);
        if !ArrivalProjection::prepare_during(
            country,
            self.arrival,
            &mut offer,
            false,
            false,
            date,
            term,
        ) {
            return None;
        }
        offer.personal_terms
    }
}

/// One expiring player worth pre-signing, lifted out of the roster scan so
/// the buyer search doesn't hold a borrow on the whole club list.
struct LeavingPlayer {
    experience: RecruitmentExperience,
    arrival: ArrivalCandidate,
    player_id: u32,
    current_club_id: u32,
    group: PlayerFieldPositionGroup,
    ability: u8,
    /// What a buying club can see of his ceiling — never hidden PA.
    potential: u8,
    recent_growth: f32,
    current_reputation: i16,
    age: u8,
    days_to_expiry: i64,
    /// He is still employed, so this is the floor he has where he plays.
    level_floor: LevelFloor,
}

impl LeavingPlayer {
    fn trace_development(
        &self,
        buyer: u32,
        request: &TransferRequest,
        role: BuyerRoleFit,
        date: NaiveDate,
    ) {
        if request.reason == TransferNeedReason::DevelopmentSigning {
            log::debug!(target: "recruitment_census",
                "development_case day={date} buyer={} player={} request={} route=pre_contract \
                 age={} min={} max={} level={} ceiling={} growth={} role={role:?}",
                buyer, self.player_id, request.id, self.age, request.preferred_age_min,
                request.preferred_age_max, self.arrival.level, self.potential,
                self.recent_growth,
            );
        }
    }
}

/// A club's open requests and roster do not change until the agreements
/// have all been staged. Build these once, even in a large expiry window.
struct PreContractBuyer<'a> {
    club: &'a Club,
    fits: FxHashMap<NaiveDate, [SquadFitSnapshot; PlayerFieldPositionGroup::COUNT]>,
    main: &'a Team,
    ladder: SquadLadder,
    recruitment: Option<YouthRecruitment>,
    requests: Vec<&'a TransferRequest>,
    league_reputation: u16,
}

impl<'a> PreContractBuyer<'a> {
    fn read(country: &'a Country, date: NaiveDate) -> Vec<Self> {
        country
            .clubs
            .par_iter()
            .filter_map(|club| {
                let plan = &club.transfer_plan;
                if !plan.initialized || club.teams.teams.is_empty() {
                    return None;
                }
                let main = club.first_team()?;
                let requests: Vec<_> = plan
                    .transfer_requests
                    .iter()
                    .filter(|r| {
                        r.board_approved != Some(false)
                            && !matches!(
                                r.status,
                                TransferRequestStatus::Fulfilled | TransferRequestStatus::Abandoned
                            )
                    })
                    .collect();
                if requests.is_empty() {
                    return None;
                }
                let recruitment = requests
                    .iter()
                    .any(|r| r.youth_team().is_some())
                    .then(|| YouthRecruitment::at(club, date));
                Some(Self {
                    club,
                    fits: FxHashMap::default(),
                    main,
                    ladder: main.squad_ladder(),
                    recruitment,
                    requests,
                    league_reputation: LoanPipeline::club_league_reputation(country, club),
                })
            })
            .collect()
    }

    fn request(
        &self,
        player: &LeavingPlayer,
        config: &TransferConfig,
    ) -> Option<(&'a TransferRequest, BuyerRoleFit)> {
        let senior_role =
            BuyerRoleFit::arriving(&self.ladder, player.ability, player.age, player.group);
        self.requests
            .iter()
            .copied()
            .filter(|r| {
                r.position.position_group() == player.group
                    && r.admits(player.ability, config.free_agent_ability_slack)
            })
            .filter_map(|request| {
                let role = if let Some(team) = request.youth_team() {
                    self.recruitment
                        .as_ref()?
                        .offers(team, player.group, player.age)
                        .then_some(BuyerRoleFit::YouthProspect)?
                } else {
                    senior_role?
                };
                request
                    .supports_development(
                        player.age,
                        player.arrival.level,
                        player.potential,
                        player.recent_growth,
                        role.offers_development_minutes(),
                    )
                    .then_some((request, role))
            })
            .max_by(|(a, _), (b, _)| {
                a.age_preference(player.age)
                    .total_cmp(&b.age_preference(player.age))
            })
    }
}

pub(crate) struct PreContractManager;

impl PreContractManager {
    /// Stage pre-contracts for the country. Runs year-round (a Bosman is
    /// window-independent) and is capped hard so most expiring players
    /// still run their deal down and reach the open market.
    pub(crate) fn stage(country: &mut Country, date: NaiveDate, config: &TransferConfig) {
        let cap = config.max_pre_contracts_per_country_per_day;
        if cap == 0 {
            return;
        }

        // Phase A (read): find leaving players and a domestic buyer for
        // each. The chosen agreements are collected; nothing mutates yet.
        let leaving = Self::collect_leaving_players(country, date, config);
        if leaving.is_empty() {
            return;
        }

        let mut buyers = None;
        let mut staged: Vec<StagedPreContract> = Vec::new();
        for player in &leaving {
            if staged.len() >= cap {
                break;
            }
            // A pre-contract becomes more likely as expiry nears: a deal
            // six months out is rare, one a few weeks out is common.
            let progress = ((config.pre_contract_window_days - player.days_to_expiry).max(0)
                as f32)
                / config.pre_contract_window_days.max(1) as f32;
            let chance = 3.0 + progress * 9.0; // 3% at the window edge → 12% near expiry
            let roll = IntegerUtils::random(1, 1000) as f32 / 10.0;
            if roll > chance {
                continue;
            }
            let buyers = buyers.get_or_insert_with(|| PreContractBuyer::read(country, date));
            if let Some(decision) = Self::choose_from(country, player, date, config, buyers) {
                staged.push(decision);
            }
        }

        if staged.is_empty() {
            return;
        }

        // Destination names for the decision register — resolved before
        // the write loop takes its mutable borrow on the rosters.
        let club_names: FxHashMap<u32, String> = country
            .clubs
            .iter()
            .map(|c| (c.id, c.name.clone()))
            .collect();

        // Both boardrooms' half of each agreement, collected as the
        // write loop confirms them and filed after it — the loop holds
        // a mutable borrow on every roster in the country, so a club's
        // diary cannot be written inside it.
        let mut agreed: Vec<(u32, u32, u32)> = Vec::new();

        // Phase B (write): stamp the agreement onto each chosen player.
        for mut decision in staged {
            if !decision.available(country, date) {
                continue;
            }
            if !Self::reserve(country, &mut decision, date) {
                continue;
            }
            let to_name = club_names
                .get(&decision.to_club_id)
                .cloned()
                .unwrap_or_default();
            let Some(player) = country
                .clubs
                .iter_mut()
                .flat_map(|c| c.teams.teams.iter_mut())
                .flat_map(|t| t.players.players.iter_mut())
                .find(|p| p.id == decision.player_id)
            else {
                continue;
            };
            debug!(
                "Pre-contract staged: player {} (id {}) → club {} effective on expiry \
                 (${}/y, {}y)",
                player.full_name,
                player.id,
                decision.to_club_id,
                decision.agreement.annual_wage,
                decision.agreement.contract_years,
            );
            player.stage_pre_contract(decision.agreement, date);
            // A Bosman agreed in advance is one of the register's most
            // consequential rows — it used to be completely invisible
            // until an ordinary-looking free move months later.
            player.decision_history.add(
                date,
                format!("→ {to_name}"),
                "dec_pre_contract_agreed".to_string(),
                String::new(),
            );
            agreed.push((
                decision.player_id,
                decision.from_club_id,
                decision.to_club_id,
            ));
            if let Some(sources) = country.transfer_market.pre_contract_sources.get_mut() {
                sources
                    .entry(decision.to_club_id)
                    .or_default()
                    .push((decision.from_club_id, decision.player_id));
            }
        }

        Self::record_agreements(country, agreed, date);
    }

    fn record_agreements(country: &mut Country, agreed: Vec<(u32, u32, u32)>, date: NaiveDate) {
        for (player_id, from_club_id, to_club_id) in agreed {
            for club in country.clubs.iter_mut() {
                if club.id == to_club_id {
                    club.record_affair(
                        ClubAffair::PreContractAgreed {
                            player_id,
                            other_club_id: from_club_id,
                            arriving: true,
                        },
                        date,
                    );
                } else if club.id == from_club_id {
                    club.record_affair(
                        ClubAffair::PreContractAgreed {
                            player_id,
                            other_club_id: to_club_id,
                            arriving: false,
                        },
                        date,
                    );
                }
            }
        }
    }

    fn reserve(country: &mut Country, decision: &mut StagedPreContract, date: NaiveDate) -> bool {
        let Some(mut terms) = decision.offered_terms(country, date) else {
            return false;
        };
        let buyer = decision.to_club_id;
        let player = decision.player_id;
        let request = Some(decision.request_id);
        if !country
            .clubs
            .iter()
            .find(|c| c.id == buyer)
            .is_some_and(|c| {
                c.transfer_plan.transfer_requests.iter().any(|r| {
                    r.id == decision.request_id
                        && r.board_approved != Some(false)
                        && !matches!(
                            r.status,
                            TransferRequestStatus::Abandoned | TransferRequestStatus::Fulfilled
                        )
                })
            })
        {
            return false;
        }
        if !decision.record_mandate(country, &terms, date) {
            return false;
        }
        let (eligible, pitch) = RecruitmentPitch::for_arrival(
            country,
            buyer,
            player,
            request,
            &terms,
            date,
            decision.joining,
        );
        terms.pitch_eligible = Some(eligible);
        terms.pitch = pitch;
        if eligible {
            RecruitmentPitch::record_decision(country, buyer, player, request, &terms);
        }
        let prior = Self::previous_refusal(country, decision, request);
        if pitch.is_none()
            && prior.is_some_and(|c| {
                c.annual_wage >= decision.agreement.annual_wage
                    && c.promised_role == terms.squad_status_promise
            })
        {
            return false;
        }
        let response = if pitch.is_some() || prior.is_some() {
            let Some(answer) =
                Self::pitch_response(country, decision, &terms, decision.request_id, date)
            else {
                return false;
            };
            Some(answer)
        } else {
            None
        };
        let agreed = response != Some(PitchResponse::Declined);
        country
            .transfer_market
            .pre_contract_contacts
            .push(PreContractContact {
                proposed_on: date,
                player_id: player,
                player_age: decision.arrival.age,
                from_club_id: decision.from_club_id,
                to_club_id: buyer,
                opening_id: request,
                pitch_eligible: eligible,
                pitch,
                response: response.filter(|_| pitch.is_some()),
                agreed,
                annual_wage: decision.agreement.annual_wage,
                promised_role: terms.squad_status_promise,
            });
        if !agreed {
            return false;
        }
        decision.agreement.pitch = pitch.filter(|_| response == Some(PitchResponse::Accepted));
        decision.agreement.pitch_eligible = Some(eligible);
        decision.agreement.promised_status = terms
            .squad_status_promise
            .map(|role| role.as_squad_status());
        decision.agreement.playing_time = terms.playing_time;
        true
    }

    fn previous_refusal<'a>(
        country: &'a Country,
        decision: &StagedPreContract,
        request: Option<u32>,
    ) -> Option<&'a PreContractContact> {
        country
            .transfer_market
            .pre_contract_contacts
            .iter()
            .rev()
            .find(|c| {
                c.player_id == decision.player_id
                    && c.from_club_id == decision.from_club_id
                    && c.to_club_id == decision.to_club_id
                    && c.opening_id == request
            })
            .filter(|c| !c.agreed)
    }

    fn pitch_response(
        country: &Country,
        decision: &StagedPreContract,
        terms: &PersonalTermsOffer,
        opening: u32,
        date: NaiveDate,
    ) -> Option<PitchResponse> {
        let seller = country
            .clubs
            .iter()
            .find(|c| c.id == decision.from_club_id)?;
        let player = seller
            .teams
            .iter()
            .find_map(|t| t.players.find(decision.player_id))?;
        let reputation = |club: &Club| {
            club.teams
                .main()
                .map_or(0.0, |t| t.reputation.overall_score())
        };
        let buying_rep = country
            .clubs
            .iter()
            .find(|c| c.id == decision.to_club_id)
            .map_or(0.0, reputation);
        let drop = reputation(seller) - buying_rep;
        let stance = PlayerStanceBuilder::build(&StanceInputs {
            player,
            seller_country: country,
            seller_club: seller,
            buyer_club_id: decision.to_club_id,
            rep_diff: -drop,
            importance: player.happiness.starter_ratio.clamp(0.0, 1.0),
            listed_by_club: false,
            available: true,
            months_to_tournament: u8::MAX,
            date,
        });
        let mut offer = OfferViewBuilder::build(
            OfferKind::Permanent,
            country,
            decision.to_club_id,
            &stance,
            f64::from(decision.agreement.annual_wage),
            terms.squad_status_promise,
            drop,
            buying_rep,
            &MarketMap::default(),
        );
        offer.available_from = Some(decision.joining);
        OfferViewBuilder::apply_terms(
            &mut offer,
            country,
            player.id,
            Some(terms),
            &stance,
            &MarketMap::default(),
        );
        let config = AppraisalConfig::default();
        let disposition = PlayerDisposition::for_negotiation(
            country.id,
            opening,
            player.id,
            decision.to_club_id,
            config.disposition_sigma,
        );
        Some(PlayerOfferAppraisal::consider_pitch(&stance, &offer, disposition, &config).1)
    }

    /// Scan every club's roster for players in the final months of an
    /// expiring deal who are clearly heading for the exit and worth
    /// pre-signing.
    fn collect_leaving_players(
        country: &mut Country,
        date: NaiveDate,
        config: &TransferConfig,
    ) -> Vec<LeavingPlayer> {
        // Preserve roster order for equal recognition and the subsequent
        // capped draws, while each club reads its own contracts independently.
        let scans: Vec<_> = country
            .clubs
            .par_iter()
            .map(|club| {
                let mut out = Vec::new();
                let mut pending = Vec::new();
                let league_rep = LoanPipeline::club_league_reputation(country, club);
                for team in &club.teams.teams {
                    for player in &team.players.players {
                        if let Some(agreement) = player.pending_pre_contract() {
                            pending.push((agreement.to_club_id, (club.id, player.id)));
                            continue;
                        }
                        if player.future_purchase.is_some()
                            || player.is_on_loan()
                            || player.is_retired()
                        {
                            continue;
                        }
                        let Some(contract) = player.contract.as_ref() else {
                            continue;
                        };
                        let days_to_expiry = (contract.expiration - date).num_days();
                        if days_to_expiry < 1 || days_to_expiry > config.pre_contract_window_days {
                            continue;
                        }
                        let ability = AbilityEstimator::level_on(player, date);
                        if ability < config.pre_contract_min_ability {
                            continue;
                        }
                        if !Self::is_leaving(player, contract, date) {
                            continue;
                        }
                        out.push(LeavingPlayer {
                            experience: RecruitmentExperience::read(player, date),
                            arrival: ArrivalCandidate::observed(player, date),
                            player_id: player.id,
                            current_club_id: club.id,
                            group: player.position().position_group(),
                            ability,
                            potential: PotentialEstimator::observable_ceiling(player, date),
                            recent_growth: PotentialEstimator::recent_growth(player, date),
                            current_reputation: player.player_attributes.current_reputation,
                            age: player.registration_age(date),
                            days_to_expiry,
                            level_floor: player.level_floor(date, league_rep),
                        });
                    }
                }
                (out, pending)
            })
            .collect();

        let mut out = Vec::new();
        let mut sources = PreContractSources::default();
        for (players, pending) in scans {
            out.extend(players);
            for (buyer, source) in pending {
                sources.entry(buyer).or_default().push(source);
            }
        }
        country.transfer_market.pre_contract_sources = sources.into();
        out.sort_by(|a, b| {
            b.experience
                .recognition()
                .total_cmp(&a.experience.recognition())
        });
        out
    }

    /// A player is "leaving" — and so a valid pre-contract target — when
    /// his club has signalled it won't keep him: he is listed / released,
    /// surplus to the squad plan, has just had renewal talks collapse, or
    /// is being actively chased by rival clubs while running his deal down.
    fn is_leaving(player: &Player, contract: &PlayerClubContract, date: NaiveDate) -> bool {
        if player.statuses.has(PlayerStatusType::Lst) || player.statuses.has(PlayerStatusType::Frt)
        {
            return true;
        }
        if contract.is_transfer_listed
            || matches!(contract.squad_status, PlayerSquadStatus::NotNeeded)
        {
            return true;
        }
        // Renewal talks collapsed in the last ~5 months — the club tried
        // and failed, so a rival can step in.
        let renewal_failed = player
            .decision_history
            .items
            .iter()
            .any(|d| d.decision == RENEWAL_REJECTED_LABEL && (date - d.date).num_days() <= 150);
        if renewal_failed {
            return true;
        }
        // Wanted by rivals while inside the Bosman window.
        player.statuses.has(PlayerStatusType::Wnt)
            || player.statuses.has(PlayerStatusType::Enq)
            || player.statuses.has(PlayerStatusType::Bid)
    }

    #[cfg(test)]
    fn choose_buyer(
        country: &Country,
        player: &LeavingPlayer,
        date: NaiveDate,
        config: &TransferConfig,
    ) -> Option<StagedPreContract> {
        let mut buyers = PreContractBuyer::read(country, date);
        Self::choose_from(country, player, date, config, &mut buyers)
    }

    /// Pick the best domestic buyer for a leaving player: a club (other
    /// than his current one) with an open transfer request whose terms he
    /// meets, roster room, a role for him that does not leave him surplus,
    /// and a tier whose quality band fits him. Among candidates the strongest fitting club wins — the
    /// realistic destination a player negotiates toward. Returns the
    /// staged agreement with priced terms, or `None` when no club fits.
    fn choose_from(
        country: &Country,
        player: &LeavingPlayer,
        date: NaiveDate,
        config: &TransferConfig,
        buyers: &mut [PreContractBuyer<'_>],
    ) -> Option<StagedPreContract> {
        let joining = date.checked_add_days(Days::new(player.days_to_expiry.max(0) as u64))?;
        let registration = SquadRegistrationLimits::new(country.id, &country.regulations);
        let mut best: Option<(f32, StagedPreContract)> = None;
        for buyer in buyers {
            let club = buyer.club;
            if club.id == player.current_club_id {
                continue;
            }
            let Some((request, role)) = buyer.request(player, config) else {
                continue;
            };
            let main_team = buyer.main;
            let age_preference = request.age_preference(player.age);
            let league_reputation = buyer.league_reputation;
            // The division he will not drop to weighs on a club as it weighs
            // on every other offer he hears, and a full span under it is out.
            let floor_allows = 1.0 - player.level_floor.below(league_reputation as f32);
            if floor_allows <= 0.0 {
                continue;
            }
            let club_score = main_team.reputation.overall_score().clamp(0.0, 1.0);
            // Low pressure: the player is employed and weighing a
            // considered move, not a desperate one — the quality band
            // stays tight so a club only pre-signs a player who fits its
            // level.
            let cp = 0.1;
            let min_ca = FreeAgentMarketCalculator::min_acceptable_ca(club_score, player.group, cp);
            let max_ca = FreeAgentMarketCalculator::max_acceptable_ca(club_score, player.group, cp);
            if (request.youth_team().is_none() && player.ability < min_ca)
                || player.ability > max_ca
            {
                continue;
            }
            // Many expiring contracts end on the same day. Keep each
            // buyer's projected roster only for this staging pass.
            if request.youth_team().is_none() {
                let fit = buyer
                    .fits
                    .entry(joining)
                    .or_insert_with(|| SquadFitSnapshot::by_group(club, joining, registration))
                    [player.group.index()];
                if !fit.is_emergency()
                    && fit.surplus_for(request.horizon(), player.ability, player.potential, 0.5)
                {
                    continue;
                }
            }

            // Prefer the strongest fitting club — a leaving player moves
            // up where he can.
            let preference = club_score * floor_allows * age_preference;
            if best
                .as_ref()
                .map(|(score, _)| preference > *score)
                .unwrap_or(true)
            {
                let negotiator_skill = main_team
                    .staffs
                    .find_negotiator()
                    .map(|s| (s.staff_attributes.mental.man_management as u32 * 5).min(100) as u8)
                    .unwrap_or(50);

                let (annual_wage, contract_years, promised_status) = Self::price_terms(
                    player,
                    role,
                    club_score,
                    league_reputation,
                    negotiator_skill,
                    country.reputation,
                );
                let term = ArrivalTerm::permanent(joining, contract_years);
                if !ArrivalRoom::for_team(
                    country,
                    club,
                    player.player_id,
                    term,
                    request.youth_team(),
                )
                .admits(player.arrival.nationality, 0.0, annual_wage)
                {
                    continue;
                }
                player.trace_development(club.id, request, role, date);
                let to_club_id = club.id;
                best = Some((
                    preference,
                    StagedPreContract {
                        joining,
                        request_id: request.id,
                        arrival: player.arrival,
                        player_id: player.player_id,
                        to_club_id,
                        from_club_id: player.current_club_id,
                        agreement: PreContractAgreement {
                            mandate: None,
                            signing_reason: Some(request.reason.as_signing_reason_key()),
                            request_id: Some(request.id),
                            pitch: None,
                            pitch_eligible: None,
                            playing_time: None,
                            to_club_id,
                            to_country_id: country.id,
                            annual_wage,
                            contract_years,
                            promised_status,
                            agreed_on: date,
                        },
                    },
                ));
            }
        }
        best.map(|(_, decision)| decision)
    }

    /// Price the pre-contract through the shared free-agent wage chain so
    /// the deal sits on the same scale as the rest of the market. A
    /// pre-contract player is treated as `Fresh` (still employed, not
    /// desperate) so he lands a proper multi-year deal, not a trial.
    fn price_terms(
        player: &LeavingPlayer,
        role: BuyerRoleFit,
        club_score: f32,
        league_reputation: u16,
        negotiator_skill: u8,
        country_reputation: u16,
    ) -> (u32, u8, Option<PlayerSquadStatus>) {
        let market_wage = WageCalculator::expected_annual_wage_raw(
            player.ability,
            player.current_reputation,
            player.group == PlayerFieldPositionGroup::Forward,
            player.group == PlayerFieldPositionGroup::Goalkeeper,
            player.age,
            club_score,
            league_reputation,
        );
        let annual_wage = FreeAgentMarketCalculator::offer_wage(
            market_wage,
            role,
            negotiator_skill,
            country_reputation,
            // Reservation ≈ market wage for an employed player weighing a
            // move; he isn't decaying his demand on the open market.
            market_wage,
            0.0,
        );
        let contract_years = FreeAgentMarketCalculator::stage_contract_years(
            MarketStage::Fresh,
            player.age,
            player.ability,
        );
        (annual_wage, contract_years, role.promised_status())
    }
}

#[cfg(test)]
mod tests {
    //! Spec test #4: the pre-contract flow must STAGE a future free
    //! transfer without moving the player before his contract expires, and
    //! then route the move to the agreed club once it does lapse.
    use crate::country::result::transfers::free::{FreeAgentLedger, FreeAgentWorld};

    use super::*;
    use crate::RoleLevels;
    use crate::club::academy::ClubAcademy;
    use crate::club::board::SeasonTargets;
    use crate::club::player::builder::PlayerBuilder;
    use crate::club::player::contract::{RENEWAL_OFFERED_LABEL, RENEWAL_REJECTED_LABEL};
    use crate::country::result::transfers::free::FreeAgentPass;
    use crate::country::result::transfers::types::TransferActivitySummary;
    use crate::handlers::AcceptContractHandler;
    use crate::league::{DayMonthPeriod, League, LeagueCollection, LeagueSettings};
    use crate::shared::Location;
    use crate::shared::fullname::FullName;
    use crate::transfers::MarketMap;
    use crate::transfers::pipeline::{TransferNeedPriority, TransferNeedReason, TransferRequest};
    use crate::{
        Club, ClubColors, ClubFacilities, ClubFinances, ClubStatus, PersonAttributes, Player,
        PlayerAttributes, PlayerClubContract, PlayerCollection, PlayerPosition, PlayerPositionType,
        PlayerPositions, PlayerSkills, StaffCollection, Team, TeamCollection, TeamReputation,
        TeamType, TrainingSchedule,
    };
    use crate::{PlayerContractProposal, PlayerMessage, PlayerMessageType};
    use chrono::NaiveTime;

    struct PreContractFixtures;

    impl PreContractFixtures {
        fn d(y: i32, m: u32, day: u32) -> NaiveDate {
            NaiveDate::from_ymd_opt(y, m, day).unwrap()
        }

        /// A useful, transfer-listed midfielder whose deal expires in
        /// `days_to_expiry` days — a textbook leaving player.
        fn leaving_player(id: u32, today: NaiveDate, days_to_expiry: i64) -> Player {
            let attrs = PlayerAttributes {
                current_ability: 80,
                potential_ability: 85,
                current_reputation: 2400,
                ..Default::default()
            };
            let mut p = PlayerBuilder::new()
                .id(id)
                .full_name(FullName::new("Lea".to_string(), format!("Ving{id}")))
                .birth_date(today - chrono::Duration::days(27 * 365))
                .country_id(1)
                .attributes(PersonAttributes::default())
                .skills(PlayerSkills::default())
                .positions(PlayerPositions {
                    positions: vec![PlayerPosition {
                        position: PlayerPositionType::MidfielderCenter,
                        level: 16,
                    }],
                })
                .player_attributes(attrs)
                .build()
                .unwrap();
            let mut contract =
                PlayerClubContract::new(60_000, today + chrono::Duration::days(days_to_expiry));
            contract.is_transfer_listed = true;
            p.contract = Some(contract);
            use crate::club::player::statistics::TestDisplay;
            TestDisplay::at_level(&mut p, today, 80);
            p
        }

        fn team(id: u32, club_id: u32, players: Vec<Player>) -> Team {
            Team::builder()
                .id(id)
                .league_id(Some(1))
                .club_id(club_id)
                .name(format!("Team{id}"))
                .slug(format!("team-{id}"))
                .team_type(TeamType::Main)
                .players(PlayerCollection::new(players))
                .staffs(StaffCollection::new(Vec::new()))
                .reputation(TeamReputation::new(2000, 2000, 4000))
                .training_schedule(TrainingSchedule::new(
                    NaiveTime::from_hms_opt(9, 0, 0).unwrap(),
                    NaiveTime::from_hms_opt(15, 0, 0).unwrap(),
                ))
                .build()
                .unwrap()
        }

        fn club(id: u32, main: Team) -> Club {
            Club::new(
                id,
                format!("Club{id}"),
                Location::new(1),
                ClubFinances::new(1_000_000, Vec::new()),
                ClubAcademy::new(3),
                ClubStatus::Professional,
                ClubColors::default(),
                TeamCollection::new(vec![main]),
                ClubFacilities::default(),
            )
        }

        /// Buyer club with an open midfielder request and roster room.
        fn buyer_club(id: u32) -> Club {
            let mut club = Self::club(id, Self::team(id * 10, id, Vec::new()));
            club.transfer_plan.initialized = true;
            club.transfer_plan
                .transfer_requests
                .push(TransferRequest::new(
                    1,
                    PlayerPositionType::MidfielderCenter,
                    TransferNeedPriority::Critical,
                    TransferNeedReason::SquadPadding,
                    50,
                    90,
                    0.0,
                ));
            club
        }

        fn country(clubs: Vec<Club>) -> Country {
            Country::builder()
                .id(1)
                .code("en".to_string())
                .slug("england".to_string())
                .name("England".to_string())
                .continent_id(1)
                .reputation(5000)
                .leagues(LeagueCollection::new(vec![League::new(
                    1,
                    "L".to_string(),
                    "english".to_string(),
                    1,
                    5000,
                    LeagueSettings {
                        season_starting_half: DayMonthPeriod::new(1, 8, 31, 12),
                        season_ending_half: DayMonthPeriod::new(1, 1, 31, 5),
                        tier: 1,
                        promotion_spots: 0,
                        relegation_spots: 0,
                        league_group: None,
                        split_season: false,
                    },
                    false,
                )]))
                .clubs(clubs)
                .build()
                .unwrap()
        }

        fn find_player(country: &Country, player_id: u32) -> Option<(u32, &Player)> {
            country.clubs.iter().find_map(|c| {
                c.teams
                    .teams
                    .iter()
                    .flat_map(|t| t.players.players.iter())
                    .find(|p| p.id == player_id)
                    .map(|p| (c.id, p))
            })
        }
    }

    #[test]
    fn precontract_shortlist_orders_the_matched_madrid_teens_by_official_involvement() {
        use crate::continent::competitions::{CompetitionStage, CompetitionTier};
        use crate::league::result::appearances::Madrid;
        let day = PreContractFixtures::d(2027, 4, 5);
        let mut players = Vec::new();
        for (id, cup, minutes) in [
            (1, false, &[][..]),
            (2, false, &[8, 3][..]),
            (3, true, &[8, 3][..]),
        ] {
            let tournament =
                cup.then_some((CompetitionTier::EuropaLeague, CompetitionStage::GroupStage));
            let mut player = Madrid::recruitment_player(tournament, minutes, false);
            player.id = id;
            player.contract = PreContractFixtures::leaving_player(id, day, 1).contract;
            players.push(player);
        }
        let seller = PreContractFixtures::club(100, PreContractFixtures::team(11, 100, players));
        let mut country = PreContractFixtures::country(vec![seller]);
        let leaving = PreContractManager::collect_leaving_players(
            &mut country,
            day,
            &TransferConfig::default(),
        );
        assert_eq!(
            leaving.iter().map(|p| p.player_id).collect::<Vec<_>>(),
            [3, 2, 1]
        );
        assert_eq!(
            leaving[0].experience.sample().unwrap().side_total.minutes,
            Some(11)
        );
        assert_eq!(
            leaving[1].experience.sample().unwrap().side_total.minutes,
            Some(11)
        );
        assert!(leaving[2].experience.sample().is_none());
    }

    #[test]
    fn a_youth_precontract_requires_an_eligible_place_on_the_joining_date() {
        use crate::transfers::pipeline::TransferRequestSource;
        use crate::{StaffClubContract, StaffPosition, StaffStatus, StaffStub};
        let today = PreContractFixtures::d(2026, 3, 1);
        let mut player = PreContractFixtures::leaving_player(42, today, 90);
        player.birth_date = PreContractFixtures::d(2006, 6, 1);
        let arrival = ArrivalCandidate::observed(&player, today);
        let seller =
            PreContractFixtures::club(100, PreContractFixtures::team(11, 100, vec![player]));
        let mut buyer = PreContractFixtures::buyer_club(200);
        let mut youth = PreContractFixtures::team(22, buyer.id, vec![]);
        youth.team_type = TeamType::U19;
        let mut coach = StaffStub::build();
        coach.id = 800;
        coach.contract = Some(StaffClubContract::new(
            10_000,
            PreContractFixtures::d(2029, 6, 30),
            StaffPosition::U19Manager,
            StaffStatus::Active,
        ));
        youth.staffs.push(coach);
        buyer.teams.teams.push(youth);
        let request = &mut buyer.transfer_plan.transfer_requests[0];
        request.reason = TransferNeedReason::DevelopmentSigning;
        request.source = TransferRequestSource::YouthTeam {
            team: 22,
            coach: 800,
            max_age: 19,
        };
        let mut decision = StagedPreContract {
            joining: PreContractFixtures::d(2026, 5, 31),
            request_id: request.id,
            arrival,
            player_id: 42,
            from_club_id: seller.id,
            to_club_id: buyer.id,
            agreement: PreContractFixtures::agreement_to(buyer.id, today),
        };
        decision.agreement.promised_status = Some(PlayerSquadStatus::HotProspectForTheFuture);
        let country = PreContractFixtures::country(vec![seller, buyer]);
        assert_eq!(
            decision
                .offered_terms(&country, today)
                .unwrap()
                .agreed_youth_team(),
            Some(22)
        );
        decision.joining = PreContractFixtures::d(2026, 6, 1);
        assert!(decision.offered_terms(&country, today).is_none());
    }

    #[test]
    fn pre_contract_is_staged_without_moving_the_player_before_expiry() {
        let today = PreContractFixtures::d(2026, 3, 1);
        let config = TransferConfig::default();
        // Current club (B = 100) holds the leaving midfielder, 120 days
        // from expiry. A domestic rival (A = 200) wants a midfielder.
        let leaver = PreContractFixtures::leaving_player(1, today, 120);
        let club_b =
            PreContractFixtures::club(100, PreContractFixtures::team(10, 100, vec![leaver]));
        let club_a = PreContractFixtures::buyer_club(200);
        let mut country = PreContractFixtures::country(vec![club_b, club_a]);

        // Staging is probabilistic per tick; once it lands it sticks.
        let mut staged = false;
        for _ in 0..3000 {
            PreContractManager::stage(&mut country, today, &config);
            if PreContractFixtures::find_player(&country, 1)
                .map(|(_, p)| p.pending_pre_contract().is_some())
                .unwrap_or(false)
            {
                staged = true;
                break;
            }
        }
        assert!(
            staged,
            "a leaving useful player must eventually be pre-signed"
        );

        let (club_id, player) =
            PreContractFixtures::find_player(&country, 1).expect("player still present");
        // Crucially: NOT moved. He is still on his current club's roster
        // under his existing, unexpired contract.
        assert_eq!(club_id, 100, "the player must not move before expiry");
        let contract = player
            .contract
            .as_ref()
            .expect("the running contract must be untouched");
        assert!(
            contract.expiration > today,
            "the contract must still be live — no early move"
        );
        // The staged agreement points at the domestic buyer.
        let agreement = player.pending_pre_contract().expect("agreement present");
        let contact = country
            .transfer_market
            .pre_contract_contacts
            .last()
            .unwrap();
        assert!(contact.agreed && !contact.pitch_eligible && contact.pitch.is_none());
        assert_eq!(
            (contact.player_id, contact.from_club_id, contact.to_club_id),
            (1, 100, 200)
        );
        assert_eq!(agreement.to_club_id, 200);
        assert_eq!(agreement.to_country_id, 1);
        assert!(agreement.annual_wage > 0);
        assert!(agreement.contract_years >= 1);
        let (_, reserved) = ClubView::incoming_pre_contracts(&country, 200, 0)
            .next()
            .unwrap();
        assert_eq!(reserved.annual_wage, agreement.annual_wage);
        country.clubs[1].board.season_targets = Some(SeasonTargets {
            max_squad_size: 1,
            ..Default::default()
        });
        assert!(!ClubView::can_reserve_arrival(
            &country,
            200,
            2,
            Some(1),
            0.0
        ));
        country.clubs[0].teams.teams[0].players.players[0].clear_pre_contract();
        assert!(ClubView::can_reserve_arrival(
            &country,
            200,
            2,
            Some(1),
            0.0
        ));
    }

    #[test]
    fn refused_precontract_pitch_keeps_its_speaker_and_a_repeat_is_no_new_contact() {
        use crate::{StaffClubContract, StaffPosition, StaffStatus, StaffStub};
        use chrono::Duration;
        let today = PreContractFixtures::d(2026, 3, 1);
        let mut leaver = PreContractFixtures::leaving_player(1, today, 120);
        leaver.contract.as_mut().unwrap().salary = 2_000_000;
        let arrival = ArrivalCandidate::observed(&leaver, today);
        let seller =
            PreContractFixtures::club(100, PreContractFixtures::team(10, 100, vec![leaver]));
        let mut buyer = PreContractFixtures::buyer_club(200);
        let mut manager = StaffStub::build();
        manager.id = 31;
        manager.contract = Some(StaffClubContract::new(
            40_000,
            today + Duration::days(730),
            StaffPosition::Manager,
            StaffStatus::Active,
        ));
        buyer.teams.main_mut().unwrap().staffs = StaffCollection::new(vec![manager]);
        buyer.transfer_plan.transfer_requests[0].named_target = Some(1);
        let mut country = PreContractFixtures::country(vec![seller, buyer]);
        let opening = (1..300)
            .find(|id| {
                country.clubs[1].transfer_plan.transfer_requests[0].id = *id;
                RecruitmentPitch::for_offer(
                    &country,
                    200,
                    1,
                    Some(*id),
                    &PersonalTermsOffer::default(),
                    today,
                )
                .1
                .is_some()
            })
            .expect("the coach chooses one supported opening");
        let mut decision = StagedPreContract {
            joining: today + Duration::days(120),
            request_id: opening,
            arrival,
            player_id: 1,
            from_club_id: 100,
            to_club_id: 200,
            agreement: PreContractFixtures::agreement_to(200, today),
        };
        decision.agreement.annual_wage = 1;
        assert!(!PreContractManager::reserve(
            &mut country,
            &mut decision,
            today
        ));
        assert!(!PreContractManager::reserve(
            &mut country,
            &mut decision,
            today + Duration::days(1)
        ));
        assert_eq!(country.transfer_market.pre_contract_contacts.len(), 1);
        let row = &country.transfer_market.pre_contract_contacts[0];
        assert_eq!(
            (
                row.player_id,
                row.from_club_id,
                row.to_club_id,
                row.opening_id
            ),
            (1, 100, 200, Some(opening))
        );
        assert_eq!(row.proposed_on, today);
        assert_eq!(row.pitch.unwrap().manager_id, 31);
        assert_eq!(
            row.pitch.unwrap().until,
            decision.joining + Duration::days(365)
        );
        assert_eq!(row.response, Some(PitchResponse::Declined));
        assert!(!row.agreed && row.pitch_eligible);
        assert!(country.transfer_market.negotiations.is_empty());
    }

    #[test]
    fn staged_pre_contract_executes_the_free_move_on_expiry() {
        let today = PreContractFixtures::d(2026, 6, 30);
        // The leaving player's contract lapses TODAY, with a pre-contract
        // already agreed with the domestic buyer (200).
        let mut leaver = PreContractFixtures::leaving_player(1, today, 0);
        leaver.contract.as_mut().unwrap().is_transfer_listed = false;
        // The owner offered a pay cut before expiry. His refusal leaves
        // the rival's agreement effective.
        leaver.decision_history.add(
            today.pred_opt().unwrap(),
            "1y".into(),
            RENEWAL_OFFERED_LABEL.into(),
            "Coach".into(),
        );
        leaver.mailbox.push(PlayerMessage {
            message_type: PlayerMessageType::ContractProposal(PlayerContractProposal::basic(
                10_000, 1, 10, 0, 0, None,
            )),
        });
        leaver.stage_pre_contract(
            PreContractAgreement {
                mandate: None,
                signing_reason: None,
                request_id: None,
                pitch: None,
                pitch_eligible: None,
                to_club_id: 200,
                playing_time: None,
                to_country_id: 1,
                annual_wage: 70_000,
                contract_years: 2,
                promised_status: Some(PlayerSquadStatus::FirstTeamRegular),
                agreed_on: PreContractFixtures::d(2026, 3, 1),
            },
            today,
        );
        let club_b =
            PreContractFixtures::club(100, PreContractFixtures::team(10, 100, vec![leaver]));
        let club_a = PreContractFixtures::buyer_club(200);
        let mut country = PreContractFixtures::country(vec![club_b, club_a]);

        let mut summary = TransferActivitySummary::new();
        let config = TransferConfig::default();
        let mut domestic = Vec::new();
        let mut offered = Vec::new();
        let mut rejected = Vec::new();
        let mut blocked = Vec::new();
        let _ = FreeAgentPass::handle_free_agents(
            &mut country,
            today,
            &FreeAgentWorld {
                global_pool: &[],
                market_map: &MarketMap::default(),
                config: &config,
            },
            &mut FreeAgentLedger {
                summary: &mut summary,
                domestic_signed_ids: &mut domestic,
                global_offered_ids: &mut offered,
                global_rejected_ids: &mut rejected,
                global_blocked: &mut blocked,
            },
        );

        let (club_id, player) = PreContractFixtures::find_player(&country, 1)
            .expect("player must still exist somewhere in the country");
        assert!(player.mailbox.is_empty());
        for label in [RENEWAL_OFFERED_LABEL, RENEWAL_REJECTED_LABEL] {
            assert_eq!(
                player
                    .decision_history
                    .items
                    .iter()
                    .filter(|d| d.decision == label)
                    .count(),
                1
            );
        }
        assert_eq!(
            club_id, 200,
            "the expiring pre-contract must move the player to the agreed club"
        );
        assert!(
            player
                .contract
                .as_ref()
                .is_some_and(|c| c.expiration > today),
            "the buyer must install a fresh contract on arrival"
        );
        assert!(
            player.pending_pre_contract().is_none(),
            "the consumed agreement must be cleared after the move"
        );
        PreContractFixtures::run_free_agents(&mut country, today.succ_opt().unwrap());
        let moves: Vec<_> = country
            .transfer_market
            .transfer_history
            .iter()
            .filter(|t| t.player_id == 1)
            .collect();
        assert_eq!(moves.len(), 1);
        assert_eq!((moves[0].from_club_id, moves[0].to_club_id), (100, 200));
        assert_eq!(moves[0].reason.key, "pre_contract");
    }

    // ── Edge-case helpers (spec #2 + #4) ───────────────────────────────
    impl PreContractFixtures {
        /// A standard staged agreement pointing at `to_club_id`.
        fn agreement_to(to_club_id: u32, today: NaiveDate) -> PreContractAgreement {
            PreContractAgreement {
                mandate: None,
                signing_reason: None,
                request_id: None,
                pitch: None,
                pitch_eligible: None,
                to_club_id,
                playing_time: None,
                to_country_id: 1,
                annual_wage: 70_000,
                contract_years: 2,
                promised_status: Some(PlayerSquadStatus::FirstTeamRegular),
                agreed_on: today,
            }
        }

        /// A domestic club with roster room but NO open transfer request —
        /// a valid pre-contract destination the request matcher won't pick,
        /// so a move there can only come from the binding agreement.
        fn plain_buyer(id: u32) -> Club {
            Self::club(id, Self::team(id * 10, id, Vec::new()))
        }

        /// A domestic club whose squad cap is already reached, so
        /// `ClubView::can_accept_player` rejects it — a buyer that "filled up"
        /// before the pre-contract could execute.
        fn full_buyer(id: u32) -> Club {
            let mut club = Self::plain_buyer(id);
            club.board.season_targets = Some(SeasonTargets {
                transfer_budget: 0,
                wage_budget: 0,
                max_squad_size: 0,
                min_squad_size: 0,
                expected_position: 5,
                min_acceptable_position: 10,
                ..Default::default()
            });
            club
        }

        /// Run the country free-agent pass (expiry release + pre-contract
        /// execution + matcher) the way Phase A does.
        fn run_free_agents(country: &mut Country, today: NaiveDate) {
            let mut summary = TransferActivitySummary::new();
            let config = TransferConfig::default();
            let mut domestic = Vec::new();
            let mut offered = Vec::new();
            let mut rejected = Vec::new();
            let mut blocked = Vec::new();
            let _ = FreeAgentPass::handle_free_agents(
                country,
                today,
                &FreeAgentWorld {
                    global_pool: &[],
                    market_map: &MarketMap::default(),
                    config: &config,
                },
                &mut FreeAgentLedger {
                    summary: &mut summary,
                    domestic_signed_ids: &mut domestic,
                    global_offered_ids: &mut offered,
                    global_rejected_ids: &mut rejected,
                    global_blocked: &mut blocked,
                },
            );
        }

        /// True when a pre-contract (Bosman) free move to `to_club_id` was
        /// actually executed — identified by the `pre_contract` reason on
        /// the country transfer log, so an unrelated emergency / request
        /// signing to the same club can't be mistaken for one.
        fn pre_contract_move_to(country: &Country, to_club_id: u32) -> bool {
            country
                .transfer_market
                .transfer_history
                .iter()
                .any(|t| t.to_club_id == to_club_id && t.reason.key == "pre_contract")
        }
    }

    #[test]
    fn a_binding_pre_contract_blocks_a_conflicting_renewal_but_allows_spring_selection() {
        use crate::r#match::squad::selection::model::{EligibilityEvaluator, FixtureEligibility};
        let today = PreContractFixtures::d(2026, 3, 1);
        let mut player = PreContractFixtures::leaving_player(1, today, 120);
        let old_end = player.contract.as_ref().unwrap().expiration;
        player.stage_pre_contract(PreContractFixtures::agreement_to(200, today), today);
        player.stage_pre_contract(PreContractFixtures::agreement_to(300, today), today);
        let proposal = PlayerContractProposal::basic(70_000, 3, 10, 0, 0, None);
        AcceptContractHandler::process(&mut player, proposal, today);
        assert_eq!(player.pending_pre_contract().unwrap().to_club_id, 200);
        assert_eq!(player.contract.as_ref().unwrap().expiration, old_end);
        let fixture = |id| FixtureEligibility {
            club_id: Some(id),
            ..Default::default()
        };
        assert!(EligibilityEvaluator::loan_opportunity(
            &player,
            &fixture(100),
            today,
            false
        ));
        assert!(!EligibilityEvaluator::loan_opportunity(
            &player,
            &fixture(200),
            today,
            false
        ));
        player.statuses.add(today, PlayerStatusType::Bid);
        assert!(player.immediate_departure());
        player.statuses.remove(PlayerStatusType::Bid);
        assert!(!player.immediate_departure());
        assert_eq!(player.pending_pre_contract().unwrap().to_club_id, 200);
    }

    /// Spec #4: any club change (sold, swept to the pool, signed elsewhere)
    /// consumes a staged pre-contract.
    #[test]
    fn a_club_change_clears_a_staged_pre_contract() {
        let today = PreContractFixtures::d(2026, 3, 1);
        let mut player = PreContractFixtures::leaving_player(1, today, 120);
        player.stage_pre_contract(PreContractFixtures::agreement_to(200, today), today);
        assert!(player.pending_pre_contract().is_some());

        player.reset_on_club_change();
        assert!(
            player.pending_pre_contract().is_none(),
            "a club change must consume the staged agreement"
        );
    }

    #[test]
    fn a_later_foreign_limit_cannot_void_an_agreed_arrival() {
        let today = PreContractFixtures::d(2026, 6, 30);
        let mut player = PreContractFixtures::leaving_player(1, today, 0);
        player.country_id = 99;
        player.stage_pre_contract(PreContractFixtures::agreement_to(200, today), today);
        let seller =
            PreContractFixtures::club(100, PreContractFixtures::team(10, 100, vec![player]));
        let mut country =
            PreContractFixtures::country(vec![seller, PreContractFixtures::plain_buyer(200)]);
        country.regulations.foreign_player_limit = Some(0);
        PreContractFixtures::run_free_agents(&mut country, today);
        PreContractFixtures::run_free_agents(&mut country, today);
        assert_eq!(
            PreContractFixtures::find_player(&country, 1).unwrap().0,
            200
        );
        assert_eq!(
            country
                .transfer_market
                .transfer_history
                .iter()
                .filter(|t| t.player_id == 1)
                .count(),
            1
        );
    }

    /// Spec #4: the agreement is BINDING at expiry — it executes even when
    /// the buyer no longer carries an open request for the position. The
    /// deal was struck while the player ran his deal down; we honour it
    /// rather than re-validating squad need on expiry day.
    #[test]
    fn pre_contract_is_binding_when_buyer_has_room_but_no_open_request() {
        let today = PreContractFixtures::d(2026, 6, 30);
        let mut player = PreContractFixtures::leaving_player(1, today, 0);
        player.stage_pre_contract(PreContractFixtures::agreement_to(200, today), today);
        let club_b =
            PreContractFixtures::club(100, PreContractFixtures::team(10, 100, vec![player]));
        let club_a = PreContractFixtures::plain_buyer(200);
        let mut country = PreContractFixtures::country(vec![club_b, club_a]);

        PreContractFixtures::run_free_agents(&mut country, today);

        let (club_id, _) =
            PreContractFixtures::find_player(&country, 1).expect("player must still exist");
        assert_eq!(
            club_id, 200,
            "the binding pre-contract must execute regardless of the buyer's request state"
        );
        assert!(PreContractFixtures::pre_contract_move_to(&country, 200));
    }

    #[test]
    fn a_due_precontract_survives_the_release_sweep_while_its_last_place_is_on_loan() {
        use crate::competitions::global::GlobalCompetitions;
        use crate::continent::Continent;
        use crate::{CountryResult, SimulatorData};

        let today = PreContractFixtures::d(2026, 6, 30);
        for already_expired in [false, true] {
            let mut leaver = PreContractFixtures::leaving_player(1, today, 0);
            leaver.stage_pre_contract(PreContractFixtures::agreement_to(200, today), today);
            if already_expired {
                leaver.contract = None;
            }
            let seller =
                PreContractFixtures::club(100, PreContractFixtures::team(10, 100, vec![leaver]));
            let mut cover = PreContractFixtures::leaving_player(2, today, 400);
            cover.contract_loan = Some(PlayerClubContract::new_loan(15_000, today, 300, 3000, 200));
            let mut buyer =
                PreContractFixtures::club(200, PreContractFixtures::team(20, 200, vec![cover]));
            buyer.board.season_targets = Some(SeasonTargets {
                max_squad_size: 1,
                wage_budget: 100_000,
                ..Default::default()
            });
            let owner = PreContractFixtures::plain_buyer(300);
            let country = PreContractFixtures::country(vec![seller, buyer, owner]);
            let continent = Continent::new(1, "Europe".into(), vec![country], Vec::new());
            let mut data = SimulatorData::new(
                today.and_hms_opt(12, 0, 0).unwrap(),
                vec![continent],
                GlobalCompetitions::new(Vec::new()),
            );
            PreContractFixtures::run_free_agents(data.country_mut(1).unwrap(), today);
            let (club, player) =
                PreContractFixtures::find_player(data.country(1).unwrap(), 1).unwrap();
            assert_eq!(club, 100);
            assert!(player.pending_pre_contract().is_some());

            CountryResult::process_loan_returns(&mut data, 1, today);
            data.sweep_released_to_free_agents();
            assert!(data.free_agents.is_empty());
            let country = data.country_mut(1).unwrap();
            PreContractFixtures::run_free_agents(country, today.succ_opt().unwrap());
            assert_eq!(PreContractFixtures::find_player(country, 2).unwrap().0, 300);
            assert_eq!(PreContractFixtures::find_player(country, 1).unwrap().0, 200);
            assert!(PreContractFixtures::pre_contract_move_to(country, 200));
        }
    }

    #[test]
    fn pre_contract_survives_the_buyer_filling_its_squad_at_expiry() {
        let today = PreContractFixtures::d(2026, 6, 30);
        let mut player = PreContractFixtures::leaving_player(1, today, 0);
        player.stage_pre_contract(PreContractFixtures::agreement_to(200, today), today);
        let club_b =
            PreContractFixtures::club(100, PreContractFixtures::team(10, 100, vec![player]));
        let club_a = PreContractFixtures::full_buyer(200);
        let mut country = PreContractFixtures::country(vec![club_b, club_a]);

        PreContractFixtures::run_free_agents(&mut country, today);

        let (club_id, _) =
            PreContractFixtures::find_player(&country, 1).expect("player must still exist");
        assert_eq!(
            club_id, 200,
            "a signed arrival honours the earlier reservation"
        );
        assert!(PreContractFixtures::pre_contract_move_to(&country, 200));
    }

    /// Spec #4: a pre-contract pointing at the player's OWN club is a no-op
    /// — it must never be executed as a self-move.
    #[test]
    fn a_self_club_pre_contract_is_ignored_at_expiry() {
        let today = PreContractFixtures::d(2026, 6, 30);
        let mut player = PreContractFixtures::leaving_player(1, today, 0);
        // Agreement points back at his current club (100).
        player.stage_pre_contract(PreContractFixtures::agreement_to(100, today), today);
        let club_b =
            PreContractFixtures::club(100, PreContractFixtures::team(10, 100, vec![player]));
        let mut country = PreContractFixtures::country(vec![club_b]);

        PreContractFixtures::run_free_agents(&mut country, today);

        let (club_id, _) =
            PreContractFixtures::find_player(&country, 1).expect("player must still exist");
        assert_eq!(
            club_id, 100,
            "a self-club agreement must not move the player"
        );
        assert!(
            !PreContractFixtures::pre_contract_move_to(&country, 100),
            "a self-club pre-contract must be ignored, not executed"
        );
    }

    /// Spec #4: a loaned player is skipped by the expiry / pre-contract
    /// pass even if an agreement is somehow staged on him — his presence at
    /// the club is the borrower's, not a free move to make.
    #[test]
    fn a_loaned_player_is_not_pre_contract_signed_on_parent_expiry() {
        let today = PreContractFixtures::d(2026, 6, 30);
        let mut player = PreContractFixtures::leaving_player(1, today, 0);
        // Parent contract lapsed, but he is physically out on loan.
        player.contract = None;
        player.contract_loan = Some(PlayerClubContract::new(40_000, today));
        player.stage_pre_contract(PreContractFixtures::agreement_to(200, today), today);
        let club_b =
            PreContractFixtures::club(100, PreContractFixtures::team(10, 100, vec![player]));
        let club_a = PreContractFixtures::plain_buyer(200);
        let mut country = PreContractFixtures::country(vec![club_b, club_a]);

        PreContractFixtures::run_free_agents(&mut country, today);

        let (club_id, _) =
            PreContractFixtures::find_player(&country, 1).expect("player must still exist");
        assert_eq!(
            club_id, 100,
            "a loaned player must be skipped by the pre-contract pass"
        );
        assert!(!PreContractFixtures::pre_contract_move_to(&country, 200));
    }

    fn keeper(id: u32, ca: u8) -> Player {
        let mut player = PlayerBuilder::new()
            .id(id)
            .full_name(FullName::new("Keeper".to_string(), format!("K{id}")))
            .birth_date(PreContractFixtures::d(1998, 1, 1))
            .country_id(1)
            .attributes(PersonAttributes::default())
            .skills(PlayerSkills::default())
            .positions(PlayerPositions {
                positions: vec![PlayerPosition {
                    position: PlayerPositionType::Goalkeeper,
                    level: 18,
                }],
            })
            .player_attributes(PlayerAttributes {
                current_ability: ca,
                ..Default::default()
            })
            .build()
            .unwrap();
        use crate::club::player::statistics::TestDisplay;
        TestDisplay::at_level(
            &mut player,
            NaiveDate::from_ymd_opt(2026, 1, 1).unwrap(),
            ca,
        );
        player
    }

    /// A buyer with an open keeper request and these keepers already.
    fn keeper_buyer(id: u32, keepers: &[u8]) -> Club {
        let players = keepers
            .iter()
            .enumerate()
            .map(|(i, &ca)| keeper(id * 100 + i as u32, ca))
            .collect();
        let mut club =
            PreContractFixtures::club(id, PreContractFixtures::team(id * 10, id, players));
        club.transfer_plan.initialized = true;
        club.transfer_plan
            .transfer_requests
            .push(TransferRequest::new(
                1,
                PlayerPositionType::Goalkeeper,
                TransferNeedPriority::Important,
                TransferNeedReason::DepthCover,
                50,
                90,
                0.0,
            ));
        club
    }

    fn leaving_keeper(ability: u8) -> LeavingPlayer {
        LeavingPlayer {
            experience: Default::default(),
            arrival: ArrivalCandidate {
                access: Default::default(),
                record: Default::default(),
                registration: 0,
                evidence: None,
                id: 1,
                position: PlayerPositionType::Goalkeeper,
                roles: RoleLevels::natural(PlayerPositionType::Goalkeeper),
                level: ability,
                age: 27,
                nationality: 1,
            },
            player_id: 1,
            current_club_id: 100,
            group: PlayerFieldPositionGroup::Goalkeeper,
            ability,
            potential: ability,
            recent_growth: 0.0,
            current_reputation: 2400,
            age: 27,
            days_to_expiry: 60,
            level_floor: LevelFloor::none(),
        }
    }

    #[test]
    fn a_free_offer_registers_its_own_brief_and_preserves_the_other_request() {
        let today = PreContractFixtures::d(2026, 3, 1);
        let config = TransferConfig::default();
        for (age, growth, cover) in [(42, 0.0, true), (22, 3.0, false)] {
            let mut candidate = leaving_keeper(80);
            candidate.age = age;
            candidate.arrival.age = age;
            candidate.recent_growth = growth;
            let mut buyer = keeper_buyer(200, &[60]);
            let mut project = TransferRequest::new(
                2,
                PlayerPositionType::Goalkeeper,
                TransferNeedPriority::Important,
                TransferNeedReason::DevelopmentSigning,
                50,
                90,
                0.0,
            );
            project.preferred_age_max = 21;
            if !cover {
                buyer.transfer_plan.transfer_requests.clear();
            }
            buyer.transfer_plan.transfer_requests.insert(0, project);
            let mut original = keeper(1, 80);
            let joining = today + chrono::Duration::days(60);
            original.contract = Some(PlayerClubContract::new(20_000, joining));
            original.birth_date = joining - chrono::Duration::days(i64::from(age) * 365 + 30);
            original.skills = PlayerSkills::flat_for_ability(80);
            original.contract.as_mut().unwrap().is_transfer_listed = true;
            let seller =
                PreContractFixtures::club(100, PreContractFixtures::team(10, 100, vec![original]));
            let mut country = PreContractFixtures::country(vec![seller, buyer]);
            if !cover {
                let mut other = country.clubs[1].transfer_plan.transfer_requests[0].clone();
                other.id = 3;
                other.position = PlayerPositionType::Striker;
                country.clubs[1].transfer_plan.transfer_requests.push(other);
            }
            let mut decision =
                PreContractManager::choose_buyer(&country, &candidate, today, &config).unwrap();
            let terms = decision.offered_terms(&country, today).unwrap();
            decision.agreement.playing_time = terms.playing_time;
            let expected = if cover { 1 } else { 2 };
            assert_eq!(decision.request_id, expected);
            let reason = if cover {
                TransferNeedReason::DepthCover
            } else {
                TransferNeedReason::DevelopmentSigning
            };
            let player = &mut country.clubs[0].teams.teams[0].players.players[0];
            player.stage_pre_contract(decision.agreement, today);
            let mut summary = TransferActivitySummary::new();
            FreeAgentPass::handle_free_agents(
                &mut country,
                joining,
                &FreeAgentWorld {
                    global_pool: &[],
                    market_map: &MarketMap::default(),
                    config: &config,
                },
                &mut FreeAgentLedger {
                    summary: &mut summary,
                    domestic_signed_ids: &mut vec![],
                    global_offered_ids: &mut vec![],
                    global_rejected_ids: &mut vec![],
                    global_blocked: &mut vec![],
                },
            );
            assert_eq!(
                PreContractFixtures::find_player(&country, 1).unwrap().0,
                200,
                "age {age} agreements {} history {:?}",
                summary.signed_pre_contract,
                country
                    .transfer_market
                    .transfer_history
                    .iter()
                    .map(|r| (r.player_id, r.to_club_id, &r.reason.key))
                    .collect::<Vec<_>>()
            );
            assert_eq!(summary.signed_pre_contract, 1);
            let row = country
                .transfer_market
                .transfer_history
                .iter()
                .find(|r| r.player_id == 1 && r.to_club_id == 200)
                .unwrap();
            assert_eq!(row.reason.key, reason.as_signing_reason_key());
            for r in &country.clubs[1].transfer_plan.transfer_requests {
                assert_eq!(
                    r.status == TransferRequestStatus::Fulfilled,
                    r.id == expected
                );
            }
        }
    }

    #[test]
    fn an_employed_mans_pre_contract_reads_the_floor_he_has_where_he_plays() {
        let today = PreContractFixtures::d(2026, 3, 1);
        let config = TransferConfig::default();
        let country = PreContractFixtures::country(vec![keeper_buyer(200, &[60])]);
        let division = LoanPipeline::club_league_reputation(&country, &country.clubs[0]) as f32;

        let regular_two_divisions_up = LeavingPlayer {
            level_floor: LevelFloor {
                standing: division + 3_000.0,
                tolerance: 1_000.0,
                plays_in: division + 3_000.0,
            },
            ..leaving_keeper(80)
        };
        assert!(
            PreContractManager::choose_buyer(&country, &regular_two_divisions_up, today, &config)
                .is_none(),
            "this club is not an acceptable buyer for him"
        );

        let a_man_of_that_level = LeavingPlayer {
            level_floor: LevelFloor {
                standing: division,
                tolerance: 1_000.0,
                plays_in: division,
            },
            ..leaving_keeper(80)
        };
        assert!(
            PreContractManager::choose_buyer(&country, &a_man_of_that_level, today, &config)
                .is_some()
        );

        let a_point_above_it = LeavingPlayer {
            level_floor: LevelFloor {
                standing: division + 1_001.0,
                tolerance: 1_000.0,
                plays_in: division + 1_001.0,
            },
            ..leaving_keeper(80)
        };
        assert!(
            PreContractManager::choose_buyer(&country, &a_point_above_it, today, &config).is_some(),
            "a point under his floor weighs on the club, it does not rule it out"
        );
    }

    #[test]
    fn a_pre_contract_stands_when_the_buyer_has_since_stocked_the_position() {
        let today = PreContractFixtures::d(2026, 6, 30);
        let mut leaving = keeper(1, 80);
        leaving.contract = Some(PlayerClubContract::new(60_000, today));
        leaving.stage_pre_contract(PreContractFixtures::agreement_to(200, today), today);
        let club_b =
            PreContractFixtures::club(100, PreContractFixtures::team(10, 100, vec![leaving]));
        let stocked = keeper_buyer(200, &[140, 130, 120]);
        let mut country = PreContractFixtures::country(vec![club_b, stocked]);

        PreContractFixtures::run_free_agents(&mut country, today);

        assert!(
            PreContractFixtures::pre_contract_move_to(&country, 200),
            "the new manager's choice cannot cancel a signed arrival"
        );
    }

    #[test]
    fn a_precontract_can_use_a_cover_loans_registration_and_shirt_after_its_return() {
        use crate::club::staff::coach::projection::BorrowerPlayingTime;
        use crate::transfers::deal::{TransferClause, TransferNegotiation};
        use chrono::Duration;
        let today = PreContractFixtures::d(2026, 3, 1);
        let joining = today + Duration::days(60);
        let config = TransferConfig::default();
        let mut country = PreContractFixtures::country(vec![
            PreContractFixtures::club(
                100,
                PreContractFixtures::team(
                    10,
                    100,
                    vec![{
                        let mut player = keeper(1, 80);
                        player.contract = Some(PlayerClubContract::new(20_000, joining));
                        player
                    }],
                ),
            ),
            keeper_buyer(200, &[60]),
        ]);
        country.clubs[1].board.season_targets = Some(SeasonTargets {
            max_squad_size: 2,
            wage_budget: 1_000_000,
            ..Default::default()
        });
        let player = leaving_keeper(80);
        let untaken = PreContractManager::choose_buyer(&country, &player, today, &config)
            .unwrap()
            .offered_terms(&country, today)
            .unwrap()
            .playing_time
            .unwrap();
        let offer = TransferOffer::new(CurrencyValue::new(0.0, Currency::Usd), 200, today)
            .with_personal_terms(PersonalTermsOffer {
                loan_end: Some(joining),
                borrower_wage: Some(20_000),
                playing_time: Some(BorrowerPlayingTime {
                    position: PlayerPositionType::Goalkeeper,
                    position_slot: 0,
                    share: 0.9,
                    status: PlayerSquadStatus::FirstTeamRegular,
                }),
                ..Default::default()
            });
        let mut cover =
            TransferNegotiation::new(4, 21, 0, 100, 200, offer, today, 0.4, 0.4, 25, 0.5);
        cover.is_loan = true;
        country.transfer_market.negotiations.insert(4, cover);
        let signed = PreContractManager::choose_buyer(&country, &player, today, &config)
            .unwrap()
            .offered_terms(&country, today)
            .unwrap()
            .playing_time
            .unwrap();
        assert_eq!(signed, untaken);
        country
            .transfer_market
            .negotiations
            .get_mut(&4)
            .unwrap()
            .current_offer
            .personal_terms
            .as_mut()
            .unwrap()
            .loan_end = Some(joining + Duration::days(1));
        assert!(PreContractManager::choose_buyer(&country, &player, today, &config).is_none());

        let talk = country.transfer_market.negotiations.get_mut(&4).unwrap();
        talk.current_offer.personal_terms.as_mut().unwrap().loan_end = Some(joining);
        let fee = CurrencyValue::new(0.0, Currency::Usd);
        talk.current_offer.clauses = vec![TransferClause::LoanOptionToBuy(fee.clone())];
        assert!(PreContractManager::choose_buyer(&country, &player, today, &config).is_some());
        country
            .transfer_market
            .negotiations
            .get_mut(&4)
            .unwrap()
            .current_offer
            .clauses = vec![TransferClause::LoanObligationToBuy(fee)];
        assert!(PreContractManager::choose_buyer(&country, &player, today, &config).is_none());

        let talk = country.transfer_market.negotiations.remove(&4).unwrap();
        let mut loan = PlayerClubContract::new(20_000, joining);
        loan.loan_from_club_id = Some(100);
        loan.loan_playing_time = talk.current_offer.personal_terms.unwrap().playing_time;
        let mut cover = keeper(21, 50);
        cover.contract_loan = Some(loan);
        country.clubs[1].teams.teams[0].players.players.push(cover);
        assert!(PreContractManager::choose_buyer(&country, &player, today, &config).is_some());
        let cover = &mut country.clubs[1].teams.teams[0].players.players[1];
        cover
            .contract_loan
            .as_mut()
            .unwrap()
            .loan_future_fee_obligation = true;
        assert!(PreContractManager::choose_buyer(&country, &player, today, &config).is_none());

        // A binding conversion keeps his registration, while his loan-minute promise ends.
        country.clubs[1]
            .board
            .season_targets
            .as_mut()
            .unwrap()
            .max_squad_size = 3;
        let projected_role = |country: &Country| {
            PreContractManager::choose_buyer(country, &player, today, &config)
                .unwrap()
                .offered_terms(country, today)
                .unwrap()
                .playing_time
                .unwrap()
        };
        let after_buyout = projected_role(&country);
        let cover = &mut country.clubs[1].teams.teams[0].players.players[1];
        cover.contract_loan.as_mut().unwrap().loan_playing_time = None;
        assert_eq!(after_buyout, projected_role(&country));
    }

    #[test]
    fn a_pre_contract_promises_the_role_he_would_hold_at_the_buyer() {
        let today = PreContractFixtures::d(2026, 3, 1);
        let config = TransferConfig::default();

        let behind_two = PreContractFixtures::country(vec![keeper_buyer(200, &[90, 85])]);
        let staged =
            PreContractManager::choose_buyer(&behind_two, &leaving_keeper(80), today, &config)
                .expect("a third keeper still has a backup's role");
        assert_eq!(
            staged.agreement.promised_status, None,
            "a third keeper is a backup, and a backup is promised nothing"
        );

        let first_choice = PreContractFixtures::country(vec![keeper_buyer(200, &[60])]);
        let staged =
            PreContractManager::choose_buyer(&first_choice, &leaving_keeper(80), today, &config)
                .expect("a better keeper than the incumbent has a role");
        assert_eq!(
            staged.agreement.promised_status,
            Some(PlayerSquadStatus::KeyPlayer)
        );
    }
}

#[cfg(test)]
mod pre_contract_badge_tests {
    use crate::club::player::model::builder::PlayerBuilder;
    use crate::shared::fullname::FullName;
    use crate::{
        PersonAttributes, PlayerAttributes, PlayerClubContract, PlayerPosition, PlayerPositionType,
        PlayerPositions, PlayerSkills, PlayerStatusType,
    };

    use super::*;

    fn player_with_contract(expiry: NaiveDate) -> Player {
        let mut contract = PlayerClubContract::new(60_000, expiry);
        contract.squad_status = PlayerSquadStatus::FirstTeamRegular;
        PlayerBuilder::new()
            .id(1)
            .full_name(FullName::new("Bosman".to_string(), "Target".to_string()))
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
            .contract(Some(contract))
            .build()
            .unwrap()
    }

    /// The `Trn` badge travels with the agreement: stamped at staging
    /// (the player has agreed a move that executes at expiry — match
    /// selection protects him accordingly), dropped when the agreement
    /// dies (renewal at his own club, or unhonourable at expiry).
    #[test]
    fn trn_badge_travels_with_the_pre_contract() {
        let today = NaiveDate::from_ymd_opt(2026, 4, 1).unwrap();
        let mut player = player_with_contract(NaiveDate::from_ymd_opt(2026, 6, 30).unwrap());
        player.stage_pre_contract(
            PreContractAgreement {
                mandate: None,
                signing_reason: None,
                request_id: None,
                pitch: None,
                pitch_eligible: None,
                playing_time: None,
                to_club_id: 200,
                to_country_id: 1,
                annual_wage: 70_000,
                contract_years: 2,
                promised_status: Some(PlayerSquadStatus::FirstTeamRegular),
                agreed_on: today,
            },
            today,
        );
        assert!(
            player.statuses.has(PlayerStatusType::Trn),
            "an agreed Bosman must stamp the Trn badge"
        );
        player.clear_pre_contract();
        assert!(
            !player.statuses.has(PlayerStatusType::Trn),
            "dropping the agreement must surrender the badge"
        );
    }
}
