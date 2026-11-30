//! The football a club can offer incoming players after its existing commitments.

use super::development::DevelopmentCapacity;
use crate::club::board::mandate::{MandatePurpose, ProspectObjective, SigningMandate};
use crate::club::player::calculators::WageCalculator;
use crate::club::staff::coach::projection::{
    ArrivalCandidate, BorrowerPlayingTime, BorrowerShirts, ShirtReservation,
};
use crate::club::staff::coach::{ShareClimate, SquadDepthChart};
use crate::transfers::deal::offer::{
    ArrivalTerm, PersonalTermsOffer, PromisedSquadStatus, TransferClause, TransferOffer,
};
use crate::transfers::loan::PlacementMinutes;
use crate::transfers::pipeline::TransferNeedReason;
use crate::transfers::pipeline::processor::PlayerSummary;
use crate::transfers::value::UpgradeMath;
use crate::transfers::view::club::{ArrivalRoom, ClubView};
use crate::transfers::view::player::PlayerView;
use crate::{Club, Country, Player, PlayerSquadStatus, Team};
use chrono::{Days, NaiveDate};
use std::ops::Range;
use std::sync::OnceLock;

/// Football the borrowing coach can commit to over the offered term.
pub struct LoanPromise;

impl LoanPromise {
    /// Carry the parent's playing-time plan and the borrower's share of the existing contract.
    pub(crate) fn attach_parent_terms(
        offer: &mut TransferOffer,
        borrower: &Team,
        parent: &Club,
        player: &Player,
    ) {
        let terms = offer
            .personal_terms
            .get_or_insert_with(PersonalTermsOffer::default);
        terms.home_share = Some(LoanFootballBoard::home(parent.teams.main(), player));
        terms.borrower_wage = Some(Self::wage_share(
            borrower,
            player.contract.as_ref().map_or(0, |c| c.salary),
            player.loan_subsidy(),
        ));
    }

    fn wage_share(team: &Team, salary: u32, subsidy: f32) -> u32 {
        WageCalculator::loan_wage_split_v2(
            salary,
            f32::from(team.reputation.world) / 10000.0,
            subsidy,
        )
        .0
    }

    pub(crate) fn domestic(
        country: &Country,
        buyer: u32,
        seller: u32,
        player_id: u32,
        development: bool,
        until: NaiveDate,
        date: NaiveDate,
    ) -> Option<PersonalTermsOffer> {
        let parent = country.clubs.iter().find(|c| c.id == seller)?;
        let player = PlayerView::find_player_in_club(parent, player_id)?;
        let mut terms = Self::terms(
            country,
            buyer,
            ArrivalCandidate::observed(player, date),
            development,
            until,
            date,
        )?;
        terms.home_share = parent
            .teams
            .main()
            .and_then(|team| team.staffs.head_coach().squad_plan.entry(player_id))
            .map(|entry| entry.share);
        Self::fund_wage(
            country,
            buyer,
            player.id,
            player.contract.as_ref().map_or(0, |c| c.salary),
            player.loan_subsidy(),
            terms,
            date,
        )
    }

    pub(crate) fn foreign(
        country: &Country,
        buyer: u32,
        player: &PlayerSummary,
        development: bool,
        until: NaiveDate,
        date: NaiveDate,
    ) -> Option<PersonalTermsOffer> {
        let candidate = ArrivalCandidate::from_market(player);
        let mut terms = Self::terms(country, buyer, candidate, development, until, date)?;
        terms.home_share = player.planned_share;
        Self::fund_wage(
            country,
            buyer,
            player.player_id,
            player.salary,
            player.parent_subsidy,
            terms,
            date,
        )
    }

    fn fund_wage(
        country: &Country,
        buyer: u32,
        player: u32,
        salary: u32,
        subsidy: f32,
        mut terms: PersonalTermsOffer,
        date: NaiveDate,
    ) -> Option<PersonalTermsOffer> {
        let team = country.clubs.iter().find(|c| c.id == buyer)?.teams.main()?;
        let share = Self::wage_share(team, salary, subsidy);
        terms.borrower_wage = Some(share);
        let term = ArrivalTerm {
            start: date,
            end: terms.loan_end,
        };
        ClubView::can_reserve_wage_during(country, buyer, player, share, term).then_some(terms)
    }

    fn terms(
        country: &Country,
        buyer: u32,
        candidate: ArrivalCandidate,
        development: bool,
        until: NaiveDate,
        date: NaiveDate,
    ) -> Option<PersonalTermsOffer> {
        let brief = if development {
            PlayerSquadStatus::FirstTeamRegular
        } else {
            PlayerSquadStatus::FirstTeamSquadRotation
        };
        let days = u16::try_from((until - date).num_days())
            .ok()
            .filter(|days| *days > 0)?;
        let projection = ArrivalProjection::read(country, buyer, candidate, brief, days, date)?;
        let appearances = (projection.fixtures * projection.role.share).floor() as u16;
        Some(PersonalTermsOffer {
            arrival_assessment: Some(candidate),
            loan_end: Some(until),
            squad_status_promise: PromisedSquadStatus::of_status(&projection.role.status),
            playing_time: Some(projection.role),
            loan_min_appearances: (development && appearances > 0).then_some(appearances),
            loan_expected_fixtures: (development && appearances > 0)
                .then_some(projection.fixtures.round().max(1.0) as u16),
            ..PersonalTermsOffer::default()
        })
    }
}

impl ArrivalCandidate {
    pub(crate) fn from_market(player: &PlayerSummary) -> Self {
        Self {
            id: player.player_id,
            position: player.position,
            roles: player.role_levels,
            level: player.observable_level,
            age: player.age,
            nationality: player.nationality_country_id,
        }
    }
}

/// The borrowing coach's chart and existing commitments for this market pass.
pub(crate) struct LoanFootballBoard<'a> {
    country: &'a Country,
    club: &'a Club,
    team: &'a Team,
    room: OnceLock<ArrivalRoom>,
    term: ArrivalTerm,
    date: NaiveDate,
    climate: ShareClimate,
    shirts: OnceLock<BorrowerShirts<'a>>,
    days: u16,
    reserved: Vec<ShirtReservation<'a>>,
    coaching: f32,
}

impl<'a> LoanFootballBoard<'a> {
    pub(crate) fn new(
        country: &'a Country,
        club: &'a Club,
        team: &'a Team,
        date: NaiveDate,
        end: NaiveDate,
    ) -> Self {
        let climate = team.share_climate(date, Some(club.philosophy.development_lean()));
        let coach = team.staffs.head_coach();
        let coaching = f32::from(coach.staff_attributes.coaching.working_with_youngsters) / 20.0;
        let term = ArrivalTerm {
            start: date,
            end: Some(end),
        };
        Self {
            country,
            club,
            team,
            room: OnceLock::new(),
            term,
            date,
            climate,
            shirts: OnceLock::new(),
            days: (end - date).num_days().clamp(1, i64::from(u16::MAX)) as u16,
            reserved: ArrivalProjection::reservations(country, club.id, 0, date, term),
            coaching,
        }
    }

    fn shirts(&self) -> &BorrowerShirts<'a> {
        self.shirts.get_or_init(|| {
            let squad: Vec<_> = self.team.players.iter().collect();
            let chart = SquadDepthChart::build(
                &squad,
                &self.team.tactics(),
                self.team.staffs.keeper_plan(),
                Some(&self.team.staffs.head_coach().coach_memory),
                self.climate.side,
                self.date,
            );
            BorrowerShirts::read(self.team, &chart, &self.climate, self.date, None)
        })
    }

    pub(crate) fn home(parent: Option<&Team>, player: &Player) -> f32 {
        parent
            .and_then(|team| team.staffs.head_coach().squad_plan.entry(player.id))
            .map_or(player.happiness.starter_ratio, |entry| entry.share)
    }

    pub(crate) fn can_fund(&self, passport: u32, fee: f64, salary: u32, subsidy: f32) -> bool {
        if self.term.end.is_some_and(|end| end <= self.date) {
            return false;
        }
        let room = self
            .room
            .get_or_init(|| ArrivalRoom::read(self.country, self.club, 0, self.term));
        room.admits(
            passport,
            fee,
            LoanPromise::wage_share(self.team, salary, subsidy),
        )
    }

    pub(crate) fn opportunity(
        &self,
        candidate: ArrivalCandidate,
        development: bool,
        home: f32,
    ) -> Option<PlacementMinutes> {
        let brief = if development {
            PlayerSquadStatus::FirstTeamRegular
        } else {
            PlayerSquadStatus::FirstTeamSquadRotation
        };
        let observed = ArrivalProjection::assessed_candidate(self.club, candidate);
        let role = self
            .shirts()
            .project(observed, brief, 0..self.days, &self.reserved)?;
        Some(PlacementMinutes {
            away: role.share,
            borrower: self.club.id,
            home,
            coaching: self.coaching,
        })
    }
}

/// The prospective recruit's place in the buying coach's plan.
pub(crate) struct ArrivalProjection {
    role: BorrowerPlayingTime,
    fixtures: f32,
}

impl ArrivalProjection {
    pub(crate) fn home_share(
        country: &Country,
        buyer: u32,
        player: &Player,
        date: NaiveDate,
    ) -> f32 {
        Self::read(
            country,
            buyer,
            ArrivalCandidate::observed(player, date),
            PlayerSquadStatus::FirstTeamRegular,
            365,
            date,
        )
        .map_or(0.0, |p| p.role.share)
    }

    pub(crate) fn free_mandate(
        country: &Country,
        buyer: u32,
        candidate: ArrivalCandidate,
        reason: &str,
        date: NaiveDate,
    ) -> Option<SigningMandate> {
        if reason != TransferNeedReason::DevelopmentSigning.as_signing_reason_key() {
            return None;
        }
        let club = country.clubs.iter().find(|c| c.id == buyer)?;
        Some(
            SigningMandate::new(
                MandatePurpose::Prospect,
                candidate.position.position_group(),
                candidate.age,
                date,
                club.board.mandate_author(),
            )
            .for_owner(&club.philosophy),
        )
    }

    pub(crate) fn supports_prospect(
        country: &Country,
        candidate: ArrivalCandidate,
        offer: &TransferOffer,
        mandate: &SigningMandate,
        date: NaiveDate,
    ) -> bool {
        let Some(club) = country
            .clubs
            .iter()
            .find(|club| club.id == offer.offering_club_id)
        else {
            return false;
        };
        let capacity = DevelopmentCapacity::in_country(club, country, Some(candidate.id), date);
        let belief = club
            .transfer_plan
            .known_player(candidate.id)
            .map(|m| {
                (
                    m.assessed_ability,
                    m.assessed_potential,
                    m.confidence,
                    m.estimated_fee,
                )
            })
            .or_else(|| {
                club.transfer_plan
                    .scouting_reports
                    .iter()
                    .rev()
                    .find(|r| r.player_id == candidate.id)
                    .map(|r| {
                        (
                            r.assessed_ability,
                            r.assessed_potential,
                            r.confidence,
                            r.estimated_value,
                        )
                    })
            });
        let (level, ceiling, confidence, market_value) =
            belief.unwrap_or((candidate.level, candidate.level, 0.35, 0.0));
        let fee = offer.base_fee.amount;
        let terms = offer.personal_terms.as_ref();
        let agent = terms
            .and_then(|t| t.agent_fee)
            .map_or_else(|| UpgradeMath::agent_fee(fee), f64::from);
        let bonus = terms.and_then(|t| t.signing_bonus).map_or(0.0, f64::from);
        let acquisition = fee + agent + bonus;
        let wage = offer
            .resolved_annual_wage()
            .map(f64::from)
            .unwrap_or(mandate.approved_wage);
        if mandate.prospect_objective == Some(ProspectObjective::Resale) {
            let growth = f64::from(ceiling.saturating_sub(level)) * f64::from(confidence);
            let relative_level = 1.0 + growth / f64::from(level.max(1));
            let receipts =
                market_value * relative_level.powi(3) * (0.65 + 0.25 * f64::from(confidence));
            let review_years = f64::from(mandate.minutes.review_horizon().max(1));
            if receipts <= acquisition + wage * review_years {
                return false;
            }
        }
        capacity
            .acquisition_room(
                candidate.position.position_group(),
                level,
                candidate.nationality,
                confidence,
                wage,
                market_value.max(fee),
            )
            .is_some_and(|room| acquisition <= room)
    }

    /// Reserve the expected shirt for a purchase or free signing, or record the actual
    /// playing-time offer for a loan. Run in the writer, after earlier offers are visible.
    pub(crate) fn prepare(
        country: &Country,
        candidate: ArrivalCandidate,
        offer: &mut TransferOffer,
        is_loan: bool,
        foreign: bool,
        date: NaiveDate,
    ) -> bool {
        let term = ArrivalTerm::offer(offer, is_loan, date);
        Self::prepare_during(country, candidate, offer, is_loan, foreign, date, term)
    }

    pub(crate) fn prepare_during(
        country: &Country,
        candidate: ArrivalCandidate,
        offer: &mut TransferOffer,
        is_loan: bool,
        foreign: bool,
        date: NaiveDate,
        term: ArrivalTerm,
    ) -> bool {
        let buyer = offer.offering_club_id;
        let fee = TransferClause::upfront_after_installments(
            offer.base_fee.amount,
            is_loan || foreign,
            &offer.clauses,
        );
        let wage = if is_loan {
            offer
                .personal_terms
                .as_ref()
                .and_then(|terms| terms.borrower_wage)
        } else {
            offer.resolved_annual_wage()
        };
        let Some(club) = country.clubs.iter().find(|club| club.id == buyer) else {
            return false;
        };
        if !ArrivalRoom::read(country, club, candidate.id, term).admits(
            candidate.nationality,
            fee,
            wage.unwrap_or(0),
        ) {
            return false;
        }
        let brief = offer
            .personal_terms
            .as_ref()
            .and_then(|terms| terms.squad_status_promise)
            .map_or(PlayerSquadStatus::MainBackupPlayer, |role| {
                role.as_squad_status()
            });
        let until = offer.loan_end();
        let from = Self::offset(date, term.start);
        let duration = if is_loan {
            until.map_or(365, |end| Self::offset(term.start, end))
        } else {
            365
        };
        if duration == 0 {
            return false;
        }
        let days = from..from.saturating_add(duration);
        let promised = offer
            .personal_terms
            .as_ref()
            .and_then(|terms| terms.squad_status_promise);
        let Some(projection) = Self::read_during(country, buyer, candidate, brief, days, date)
        else {
            return !is_loan
                && promised.is_none_or(|role| {
                    matches!(role, PromisedSquadStatus::HotProspectForTheFuture)
                });
        };
        let terms = offer
            .personal_terms
            .get_or_insert_with(PersonalTermsOffer::default);
        terms.arrival_assessment = Some(candidate);
        if is_loan {
            terms.loan_end = until;
        }
        if is_loan || promised.is_some() {
            terms.squad_status_promise = PromisedSquadStatus::of_status(&projection.role.status);
        }
        terms.playing_time = Some(projection.role);
        true
    }

    fn offset(date: NaiveDate, on: NaiveDate) -> u16 {
        (on - date).num_days().clamp(0, i64::from(u16::MAX)) as u16
    }

    fn reservations(
        country: &Country,
        buyer: u32,
        except: u32,
        date: NaiveDate,
        term: ArrivalTerm,
    ) -> Vec<ShirtReservation<'_>> {
        let market = &country.transfer_market;
        let bids = market.incoming_for(buyer, except).filter_map(|talk| {
            let role = talk
                .current_offer
                .personal_terms
                .as_ref()?
                .playing_time
                .as_ref()?;
            Some((
                role,
                ArrivalTerm::playing_time(&talk.current_offer, talk.is_loan),
            ))
        });
        let future = ClubView::incoming_pre_contracts(country, buyer, except).filter_map(
            |(p, agreement)| {
                let joining = p.contract.as_ref().map_or(date, |c| c.expiration);
                Some((
                    agreement.playing_time.as_ref()?,
                    ArrivalTerm::permanent(joining, agreement.contract_years),
                ))
            },
        );
        let pool = market
            .incoming_from_pool(buyer, except)
            .filter_map(|row| Some((row.playing_time.as_ref()?, row.term)));
        bids.chain(future)
            .chain(pool)
            .filter(|(_, reserved)| term.overlaps(*reserved))
            .map(|(role, reserved)| ShirtReservation {
                role,
                days: Self::offset(date, reserved.start)
                    ..reserved.end.map_or(u16::MAX, |e| Self::offset(date, e)),
            })
            .collect()
    }

    pub(crate) fn still_offered(
        country: &Country,
        buyer: u32,
        terms: &PersonalTermsOffer,
        date: NaiveDate,
    ) -> bool {
        let (Some(original), Some(candidate)) = (&terms.playing_time, terms.arrival_assessment)
        else {
            return true;
        };
        let days = terms.loan_end.map_or(365, |end| {
            (end - date).num_days().clamp(0, i64::from(u16::MAX)) as u16
        });
        if days == 0 {
            return false;
        }
        let candidate = PlayerView::find_player_in_country(country, candidate.id)
            .map_or(candidate, |player| ArrivalCandidate::observed(player, date));
        Self::read(
            country,
            buyer,
            candidate,
            original.status.clone(),
            days,
            date,
        )
        .is_some_and(|now| {
            now.role.position == original.position
                && now.role.share + f32::EPSILON >= original.share
        })
    }

    fn read(
        country: &Country,
        buyer: u32,
        candidate: ArrivalCandidate,
        brief: PlayerSquadStatus,
        days: u16,
        date: NaiveDate,
    ) -> Option<Self> {
        Self::read_during(country, buyer, candidate, brief, 0..days, date)
    }

    pub(crate) fn assessed_candidate(
        club: &Club,
        mut candidate: ArrivalCandidate,
    ) -> ArrivalCandidate {
        let plan = &club.transfer_plan;
        candidate.level = plan
            .scout_monitoring
            .iter()
            .filter(|row| row.player_id == candidate.id && row.is_active_interest())
            .max_by(|a, b| a.confidence.total_cmp(&b.confidence))
            .map(|row| row.current_assessed_ability)
            .or_else(|| {
                plan.scouting_reports
                    .iter()
                    .rev()
                    .find(|row| row.player_id == candidate.id)
                    .map(|row| row.assessed_ability)
            })
            .unwrap_or(candidate.level);
        candidate
    }

    fn read_during(
        country: &Country,
        buyer: u32,
        candidate: ArrivalCandidate,
        brief: PlayerSquadStatus,
        days: Range<u16>,
        date: NaiveDate,
    ) -> Option<Self> {
        let club = country.clubs.iter().find(|club| club.id == buyer)?;
        let team = club.teams.main()?;
        let candidate = Self::assessed_candidate(club, candidate);
        let climate = team.share_climate(date, Some(club.philosophy.development_lean()));
        let term = ArrivalTerm {
            start: date.checked_add_days(Days::new(u64::from(days.start)))?,
            end: date.checked_add_days(Days::new(u64::from(days.end))),
        };
        let reserved = Self::reservations(country, buyer, candidate.id, date, term);
        let duration = days.end.checked_sub(days.start)?;
        let role =
            BorrowerPlayingTime::during(team, candidate, brief, date, &climate, days, &reserved)?;
        let expected_fixtures = f32::from(duration) / 7.0 * climate.fixtures_per_week;
        Some(Self {
            role,
            fixtures: expected_fixtures,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::PlayerPositionType;
    use crate::shared::{Currency, CurrencyValue};
    use crate::transfers::deal::TransferNegotiation;
    use crate::transfers::tests::kit::{TestClub, TestCountry, TestDate, TestPlayer};

    #[test]
    fn loan_pricing_uses_the_assessed_minutes_and_the_parent_can_offer_a_starting_shirt() {
        use crate::transfers::pipeline::{DetailedScoutingReport, ScoutingRecommendation};
        let date = TestDate::today();
        let end = date + chrono::Duration::days(180);
        let keeper = |id, level| {
            TestPlayer::new(id)
                .position(PlayerPositionType::Goalkeeper)
                .position_level(20)
                .ability(level)
                .age(26)
                .skills_match_ability()
                .build()
        };
        let candidate = keeper(11, 145);
        let observed = ArrivalCandidate::observed(&candidate, date);
        let mut country = TestCountry::new(1)
            .clubs(vec![
                TestClub::new(1).build(),
                TestClub::new(2).players(vec![keeper(22, 95)]).build(),
            ])
            .build();
        assert!(ArrivalProjection::home_share(&country, 1, &candidate, date) > 0.60);
        let quote = |world: &Country| {
            let borrower = &world.clubs[1];
            let board =
                LoanFootballBoard::new(world, borrower, borrower.teams.main().unwrap(), date, end);
            let price = board.opportunity(observed, true, 0.0).unwrap();
            let terms = LoanPromise::terms(world, borrower.id, observed, true, end, date).unwrap();
            assert_eq!(price.away, terms.playing_time.unwrap().share);
            price.away
        };
        let unscouted = quote(&country);
        country.clubs[1]
            .transfer_plan
            .scouting_reports
            .push(DetailedScoutingReport {
                player_id: 11,
                assignment_id: 1,
                assessed_ability: 40,
                assessed_potential: 65,
                confidence: 0.9,
                estimated_value: 5_000.0,
                recommendation: ScoutingRecommendation::Pass,
                role_fit: 1.0,
                risk_flags: Vec::new(),
            });
        assert!(quote(&country) < unscouted);
    }

    #[test]
    fn a_future_keeper_and_an_incoming_cover_loan_only_reserve_their_common_days() {
        use crate::PlayerClubContract;
        use crate::club::player::transfer::PreContractAgreement;
        use chrono::Duration;

        let date = TestDate::today();
        let joining = date + Duration::days(150);
        let keeper = |id| {
            TestPlayer::new(id)
                .age(26)
                .position(PlayerPositionType::Goalkeeper)
                .position_level(20)
                .ability(135)
                .skills_match_ability()
                .country_id(1)
                .build()
        };
        let mut future = keeper(11);
        future.contract = Some(PlayerClubContract::new(20_000, joining));
        let promised = BorrowerPlayingTime {
            position: PlayerPositionType::Goalkeeper,
            position_slot: 0,
            share: 0.90,
            status: PlayerSquadStatus::FirstTeamRegular,
        };
        future.stage_pre_contract(
            PreContractAgreement {
                pitch: None,
                pitch_eligible: None,
                playing_time: Some(promised),
                to_club_id: 2,
                to_country_id: 1,
                annual_wage: 20_000,
                contract_years: 2,
                promised_status: None,
                agreed_on: date,
            },
            date,
        );
        let seller = TestClub::new(1).players(vec![future, keeper(12)]).build();
        let buyer = TestClub::new(2).build();
        let world = TestCountry::new(1).clubs(vec![seller, buyer]).build();
        let projected = |term| {
            LoanPromise::domestic(&world, 2, 1, 12, true, term, date)
                .unwrap()
                .playing_time
                .unwrap()
                .share
        };
        let short = projected(date + Duration::days(30));
        assert_eq!(short, projected(joining));
        let overlap = projected(joining + Duration::days(150));
        assert!(short > overlap && overlap > 0.10);
        let full_overlap = ArrivalProjection::read_during(
            &world,
            2,
            ArrivalCandidate::observed(&keeper(12), date),
            PlayerSquadStatus::FirstTeamRegular,
            150..180,
            date,
        )
        .unwrap()
        .role
        .share;
        assert!((full_overlap - 0.10).abs() < 0.001);
    }

    #[test]
    fn a_fee_free_development_signing_spends_only_its_actual_acquisition_costs_and_wages() {
        let date = TestDate::today();
        let candidate = ArrivalCandidate::observed(
            &TestPlayer::new(12)
                .age(21)
                .ability(120)
                .position(PlayerPositionType::DefenderCenter)
                .skills_match_ability()
                .build(),
            date,
        );
        for (fee_room, wage_room, agent, allowed) in [
            (0.0, 100_000.0, 0, true),
            (9_000.0, 100_000.0, 0, true),
            (0.0, 100_000.0, 100, false),
            (9_000.0, 9_999.0, 0, false),
        ] {
            let mut buyer = TestClub::new(2).build();
            buyer.finance.transfer_budget = Some(CurrencyValue::new(fee_room, Currency::Usd));
            buyer.finance.wage_budget = Some(CurrencyValue::new(wage_room, Currency::Usd));
            let world = TestCountry::new(1).clubs(vec![buyer]).build();
            let mandate = ArrivalProjection::free_mandate(
                &world,
                2,
                candidate,
                TransferNeedReason::DevelopmentSigning.as_signing_reason_key(),
                date,
            )
            .unwrap();
            let mut offer = TransferOffer::new(CurrencyValue::new(0.0, Currency::Usd), 2, date);
            offer.personal_terms = Some(PersonalTermsOffer {
                annual_wage: Some(10_000),
                agent_fee: Some(agent),
                ..Default::default()
            });
            assert_eq!(
                ArrivalProjection::supports_prospect(&world, candidate, &offer, &mandate, date),
                allowed
            );
        }
    }

    #[test]
    fn a_second_offer_cannot_promise_the_first_keepers_minutes_money_or_registration() {
        let date = TestDate::today();
        let keepers = (11..=12)
            .map(|id| {
                TestPlayer::new(id)
                    .age(25)
                    .position(PlayerPositionType::Goalkeeper)
                    .position_level(20)
                    .ability(135)
                    .skills_match_ability()
                    .country_id(9)
                    .build()
            })
            .collect();
        let mut buyer = TestClub::new(2).build();
        buyer.finance.transfer_budget = Some(CurrencyValue::new(100.0, Currency::Usd));
        let mut country = TestCountry::new(1)
            .clubs(vec![TestClub::new(1).players(keepers).build(), buyer])
            .build();
        country.regulations.foreign_player_limit = Some(1);
        let quote = |world: &Country, id, months| {
            let until = date
                .checked_add_months(chrono::Months::new(months))
                .unwrap();
            LoanPromise::domestic(world, 2, 1, id, true, until, date)
        };
        let first = quote(&country, 11, 10).unwrap();
        let rival = quote(&country, 12, 10).unwrap();
        assert!(ArrivalProjection::still_offered(&country, 2, &rival, date));
        let half = quote(&country, 11, 5).unwrap();
        assert_eq!(half.playing_time, first.playing_time);
        assert!(half.loan_end < first.loan_end);
        assert!(half.loan_min_appearances.unwrap() < first.loan_min_appearances.unwrap());
        let share = first.playing_time.as_ref().unwrap().share;
        let wage = first.borrower_wage.unwrap();
        assert!(wage > 0);
        let payroll: f64 = country.clubs[1]
            .teams
            .iter()
            .map(|t| f64::from(t.get_annual_salary()))
            .sum();
        country.clubs[1].finance.wage_budget = Some(CurrencyValue::new(
            payroll + f64::from(wage + 50),
            Currency::Usd,
        ));
        let offer = TransferOffer::default().with_personal_terms(first);
        let mut talk = TransferNegotiation::new(1, 11, 0, 1, 2, offer, date, 0.4, 0.4, 25, 0.5);
        talk.is_loan = true;
        talk.current_offer.base_fee = CurrencyValue::new(70.0, Currency::Usd);
        country.transfer_market.negotiations.insert(1, talk);
        assert!(!ArrivalProjection::still_offered(&country, 2, &rival, date));
        let mut expiring = country.transfer_market.negotiations[&1].clone();
        for signed in [false, true] {
            if signed {
                let talk = country.transfer_market.negotiations.get_mut(&1).unwrap();
                talk.accept();
                talk.registration_fee = Some(70.0);
                assert!(country.clubs[1].finance.reserve_transfer_budget(70.0));
            }
            assert!(!ClubView::can_reserve_wage(&country, 2, 12, 51));
            assert!(ClubView::can_reserve_wage(&country, 2, 12, 50));
            let second = ArrivalProjection::read(
                &country,
                2,
                ArrivalCandidate::observed(
                    &country.clubs[0].teams.main().unwrap().players.players[1],
                    date,
                ),
                PlayerSquadStatus::FirstTeamRegular,
                300,
                date,
            )
            .map(|offer| offer.role);
            assert!(share + second.map_or(0.0, |r| r.share) <= 1.0);
            assert!(!ClubView::can_reserve_arrival(
                &country,
                2,
                12,
                Some(9),
                0.0
            ));
            assert!(!ClubView::can_reserve_arrival(
                &country,
                2,
                12,
                Some(1),
                31.0
            ));
            assert!(ClubView::can_reserve_arrival(
                &country,
                2,
                12,
                Some(1),
                30.0
            ));
        }
        country.clubs[1].finance.refund_transfer_budget(70.0);
        let talk = country.transfer_market.negotiations.get_mut(&1).unwrap();
        talk.registration_fee = None;
        talk.reject();
        assert!(ArrivalProjection::still_offered(&country, 2, &rival, date));
        assert!(ClubView::can_reserve_wage(&country, 2, 12, wage));
        assert_eq!(
            quote(&country, 12, 10).unwrap().playing_time.unwrap().share,
            share
        );
        assert!(ClubView::can_reserve_arrival(
            &country,
            2,
            12,
            Some(9),
            100.0
        ));
        expiring.counter_offer(expiring.current_offer.clone());
        assert!(expiring.check_expired(expiring.expiry_date));
        country.transfer_market.negotiations.insert(1, expiring);
        assert_eq!(
            quote(&country, 12, 10).unwrap().playing_time.unwrap().share,
            share
        );
        assert!(ClubView::can_reserve_arrival(
            &country,
            2,
            12,
            Some(9),
            100.0
        ));
    }
}
