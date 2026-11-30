//! The staff, money and competitive places available to the next development signing.

use crate::TeamType;
use crate::club::board::mandate::MandatePurpose;
use crate::club::staff::coach::projection::BorrowerPlayingTime;
use crate::club::staff::perception::{AbilityEstimator, PotentialEstimator};
use crate::transfers::deal::offer::ArrivalTerm;
use crate::transfers::loan::{LoanMoney, LoanPipeline};
use crate::transfers::market::ClauseTrigger;
use crate::transfers::pipeline::LoanOutReason;
use crate::transfers::pipeline::{LoanOutStatus, TransferNeedReason};
use crate::transfers::value::UpgradeMath;
use crate::transfers::view::{
    club::{ArrivalRoom, ClubView, LoanRegistration},
    player::PlayerView,
};
use crate::utils::FormattingUtils;
use crate::world::SimulatorData;
use crate::{Club, Country, Player, PlayerFieldPositionGroup as Group, PlayerPlanRole};
use crate::{PathwayStage, WageCalculator};
use chrono::NaiveDate;
use rustc_hash::{FxHashMap, FxHashSet};

#[derive(Debug)]
struct Placement {
    group: Group,
    borrower: u32,
    registration: LoanRegistration,
}

#[derive(Default)]
struct BorrowerBookings {
    players: FxHashSet<u32>,
    football: [f32; Group::COUNT],
}

impl BorrowerBookings {
    fn reserve(&mut self, id: u32, role: Option<&BorrowerPlayingTime>) {
        if self.players.insert(id)
            && let Some(role) = role
        {
            self.football[role.position.position_group().index()] += role.share;
        }
    }
}

/// A borrower's weakest first-choice level in each group. A thin group has
/// an empty shirt; a full one needs a player who can challenge the incumbent.
#[derive(Clone, Copy, Debug)]
struct Borrower {
    room: ArrivalRoom,
    term: ArrivalTerm,
    country_id: u32,
    reputation: f32,
    id: u32,
    floor: [u8; Group::COUNT],
}

impl Borrower {
    fn read(
        country: &Country,
        club: &Club,
        bookings: Option<&BorrowerBookings>,
        market: &DevelopmentMarket,
        date: NaiveDate,
    ) -> Option<Self> {
        let team = club.teams.main()?;
        let league = team.league_id?;
        let end = LoanPipeline::league_season_end(Some(league), country, date);
        if end <= date {
            return None;
        }
        let term = ArrivalTerm {
            start: date,
            end: Some(end),
        };
        let room = ArrivalRoom::with_loans(country, club, 0, term, market.loans_at(club.id));
        if !room.admits(0, 0.0, 0) {
            return None;
        }
        let mut levels: [Vec<u8>; Group::COUNT] = Default::default();
        for player in team.players.iter() {
            levels[player.position().position_group().index()]
                .push(AbilityEstimator::observable_level(player));
        }
        let mut floor = [0; Group::COUNT];
        for group in Group::ALL {
            let levels = &mut levels[group.index()];
            levels.sort_unstable_by(|a, b| b.cmp(a));
            if bookings
                .is_some_and(|b| b.football[group.index()] + 0.5 > group.typical_starters() as f32)
            {
                floor[group.index()] = u8::MAX;
                continue;
            }
            floor[group.index()] = levels
                .get(group.typical_starters() - 1)
                .copied()
                .unwrap_or(0);
        }
        Some(Self {
            id: club.id,
            floor,
            term,
            country_id: country.id,
            room,
            reputation: f32::from(team.reputation.world) / 10_000.0,
        })
    }
}

/// Read once before the world is split into country workers. Active loans
/// are indexed by their owner, including men omitted from the transfer pool.
#[derive(Default, Debug)]
pub(crate) struct DevelopmentMarket {
    placements: FxHashMap<u32, Vec<Placement>>,
    borrowers: FxHashMap<u32, Vec<Borrower>>,
}

impl DevelopmentMarket {
    pub(crate) fn loans_at(&self, owner: u32) -> impl Iterator<Item = LoanRegistration> + '_ {
        self.placements
            .get(&owner)
            .into_iter()
            .flatten()
            .map(|p| p.registration)
    }

    pub(crate) fn world(data: &SimulatorData) -> Self {
        Self::countries(
            data.continents
                .iter()
                .flat_map(|continent| continent.countries.iter()),
            data.date.date(),
        )
    }

    pub(crate) fn countries<'a>(
        countries: impl IntoIterator<Item = &'a Country>,
        date: NaiveDate,
    ) -> Self {
        let mut market = Self::default();
        let countries: Vec<_> = countries.into_iter().collect();
        let mut bookings = FxHashMap::<u32, BorrowerBookings>::default();
        for country in &countries {
            for negotiation in country
                .transfer_market
                .negotiations
                .values()
                .filter(|n| n.reserves_arrival())
            {
                let role = negotiation
                    .current_offer
                    .personal_terms
                    .as_ref()
                    .and_then(|t| t.playing_time.as_ref());
                bookings
                    .entry(negotiation.buying_club_id)
                    .or_default()
                    .reserve(negotiation.player_id, role);
            }
            for (&(buyer, id), arrival) in &country.transfer_market.pool_arrivals {
                bookings
                    .entry(buyer)
                    .or_default()
                    .reserve(id, arrival.playing_time.as_ref());
            }
            for club in &country.clubs {
                for player in club.teams.iter().flat_map(|team| team.players.iter()) {
                    if let Some(agreement) = player.pending_pre_contract() {
                        bookings
                            .entry(agreement.to_club_id)
                            .or_default()
                            .reserve(player.id, agreement.playing_time.as_ref());
                    }
                    let Some(loan) = &player.contract_loan else {
                        continue;
                    };
                    let Some(parent) = loan.loan_from_club_id else {
                        continue;
                    };
                    market
                        .placements
                        .entry(parent)
                        .or_default()
                        .push(Placement {
                            group: player.position().position_group(),
                            borrower: club.id,
                            registration: LoanRegistration::new(player, loan),
                        });
                }
            }
        }
        for country in countries {
            let borrowers = country
                .clubs
                .iter()
                .filter_map(|club| {
                    Borrower::read(country, club, bookings.get(&club.id), &market, date)
                })
                .collect();
            market.borrowers.insert(country.id, borrowers);
        }
        market
    }
}

#[derive(Default)]
struct ProjectGroup {
    waiting: usize,
    occupied: FxHashSet<u32>,
    home_floor: u8,
}

/// One club's comparison of a prospective project with its own pipeline.
/// A player may occur in several sources (academy, monitor, staged loan,
/// accepted offer) but earns one staff workload and one claim on football.
pub(crate) struct DevelopmentCapacity<'a> {
    country: Option<&'a Country>,
    borrowers: Vec<Borrower>,
    groups: [ProjectGroup; Group::COUNT],
    staff_places: f32,
    workload: f32,
    pub(crate) fee_room: f64,
    wage_room: f64,
    seen: FxHashSet<u32>,
}

impl<'a> DevelopmentCapacity<'a> {
    pub(crate) fn in_country(
        club: &Club,
        country: &'a Country,
        except: Option<u32>,
        date: NaiveDate,
    ) -> Self {
        let local;
        let market = if let Some(market) = country.transfer_market.development.as_deref() {
            market
        } else {
            local = DevelopmentMarket::countries([country], date);
            &local
        };
        Self::read(club, Some(country), market, except, date)
    }

    pub(crate) fn read(
        club: &Club,
        country: Option<&'a Country>,
        market: &DevelopmentMarket,
        except: Option<u32>,
        date: NaiveDate,
    ) -> Self {
        let mut capacity = Self::at_club(club, except, date);
        capacity.country = country;
        let home = country.map_or(0, |c| c.id);
        for loan in market.placements.get(&club.id).into_iter().flatten() {
            if except == Some(loan.registration.player)
                || !capacity.seen.insert(loan.registration.player)
            {
                continue;
            }
            let group = &mut capacity.groups[loan.group.index()];
            group.occupied.insert(loan.borrower);
            capacity.workload += 0.6;
            capacity.wage_room -= f64::from(loan.registration.retained_wage);
        }
        for (country_id, borrowers) in &market.borrowers {
            let known =
                *country_id == home || club.loan_placements.knowledge(*country_id, date) > 0.0;
            if !known {
                continue;
            }
            capacity
                .borrowers
                .extend(borrowers.iter().filter(|b| b.id != club.id));
        }
        if let Some(country) = country {
            capacity.pending(club, country, except.unwrap_or(0));
        }
        capacity
    }

    fn at_club(club: &Club, except: Option<u32>, date: NaiveDate) -> Self {
        let staff = club
            .teams
            .iter()
            .flat_map(|t| t.staffs.iter())
            .filter(|s| {
                s.contract
                    .as_ref()
                    .is_some_and(|c| c.position.is_coaching())
            })
            .map(|s| 1.0 + f32::from(s.staff_attributes.coaching.working_with_youngsters) / 20.0)
            .sum::<f32>();
        // The academy staff are supervised by the head of youth; the club's
        // academy level is its capacity even when its coaches are ungenerated.
        let staff_places = 1.0 + f32::from(club.academy.level()) / 2.0 + staff;
        let transfer = club
            .finance
            .transfer_budget
            .as_ref()
            .map_or(club.finance.balance.balance.max(0) as f64 * 0.3, |b| {
                b.amount
            });
        let wage = club
            .finance
            .wage_budget
            .as_ref()
            .map_or(transfer, |b| b.amount);
        let (transfer, wage) =
            club.board
                .season_targets
                .as_ref()
                .map_or((transfer, wage), |board| {
                    (
                        transfer.min(
                            club.finance
                                .transfer_money(board.adjusted_transfer_budget() as f64),
                        ),
                        wage.min(board.adjusted_wage_budget() as f64),
                    )
                });
        let reserved: f64 = club.transfer_plan.vacancies.iter().map(|v| v.reserve).sum();
        let mut cap = Self {
            country: None,
            borrowers: Vec::new(),
            groups: Default::default(),
            staff_places,
            workload: 0.0,
            fee_room: transfer - reserved,
            wage_room: wage,
            seen: Default::default(),
        };
        let staged: FxHashSet<_> = club
            .transfer_plan
            .loan_out_candidates
            .iter()
            .filter(|c| c.status != LoanOutStatus::Completed)
            .map(|c| c.player_id)
            .collect();
        let mut seniors: [Vec<u8>; Group::COUNT] = Default::default();
        for team in club.teams.iter() {
            for p in team.players.iter() {
                if except == Some(p.id) || !cap.seen.insert(p.id) {
                    continue;
                }
                cap.wage_room -= f64::from(p.roster_wage());
                let group = p.position().position_group();
                if team.team_type == TeamType::Main {
                    seniors[group.index()].push(AbilityEstimator::observable_level(p));
                }
                if !p.is_on_loan() && (staged.contains(&p.id) || Self::project(p, date)) {
                    cap.groups[group.index()].waiting += 1;
                    cap.workload += 1.0;
                }
            }
        }
        for p in club.academy.players.iter() {
            if except != Some(p.id) && cap.seen.insert(p.id) {
                cap.workload += 0.25;
                if club.academy.pathway_readiness_score(p, date) >= 50 {
                    cap.groups[p.position().position_group().index()].waiting += 1;
                }
            }
        }
        for group in Group::ALL {
            let levels = &mut seniors[group.index()];
            levels.sort_unstable_by(|a, b| b.cmp(a));
            cap.groups[group.index()].home_floor = levels
                .get(group.typical_starters() - 1)
                .copied()
                .unwrap_or(0);
        }
        cap
    }

    fn project(p: &Player, date: NaiveDate) -> bool {
        p.plan.as_ref().map_or_else(
            || PotentialEstimator::believed_growth(p, date) >= 0.20,
            |plan| plan.role == PlayerPlanRole::Development,
        )
    }

    fn pending(&mut self, club: &Club, country: &Country, except: u32) {
        for clause in &country.transfer_market.pending_clauses {
            if clause.buying_club_id == club.id
                && matches!(clause.trigger, ClauseTrigger::Installment { .. })
            {
                self.fee_room -=
                    clause.amount * f64::from(clause.max_fires.saturating_sub(clause.fires_so_far));
            }
        }
        for talk in country.transfer_market.incoming_for(club.id, except) {
            if !self.seen.insert(talk.player_id) {
                continue;
            }
            // The headline includes guaranteed installments. A registration
            // hold has already removed its upfront portion from the live budget.
            self.fee_room -= (talk.current_offer.base_fee.amount
                - talk.registration_fee.unwrap_or(0.0))
            .max(0.0);
            let terms = talk.current_offer.personal_terms.as_ref();
            let wage = if talk.is_loan {
                terms.and_then(|t| t.borrower_wage)
            } else {
                None
            };
            self.wage_room -= f64::from(
                wage.or(talk.offered_salary)
                    .or_else(|| talk.current_offer.resolved_annual_wage())
                    .unwrap_or(0),
            );
            let group = terms
                .and_then(|t| {
                    t.playing_time
                        .as_ref()
                        .map(|r| r.position.position_group())
                        .or_else(|| t.arrival_assessment.map(|p| p.position.position_group()))
                })
                .or_else(|| {
                    club.transfer_plan
                        .known_player(talk.player_id)
                        .map(|p| p.position_group)
                })
                .or_else(|| {
                    PlayerView::find_player_in_country(country, talk.player_id)
                        .map(|p| p.position().position_group())
                });
            let development = !talk.is_loan
                && (talk
                    .mandate
                    .is_some_and(|m| m.purpose == MandatePurpose::Prospect)
                    || talk.reason.key
                        == TransferNeedReason::DevelopmentSigning.as_signing_reason_key());
            if let Some(group) = group {
                self.groups[group.index()].waiting += 1;
                self.workload += if development { 1.0 } else { 0.25 };
            }
        }
        for (player, agreement) in ClubView::incoming_pre_contracts(country, club.id, except) {
            if self.seen.insert(player.id) {
                self.groups[player.position().position_group().index()].waiting += 1;
                self.workload += 0.5;
                self.wage_room -= f64::from(agreement.annual_wage);
            }
        }
        for (&(buyer, id), row) in &country.transfer_market.pool_arrivals {
            if buyer != club.id || id == except || !self.seen.insert(id) {
                continue;
            }
            if let Some(group) = row.fills_group.or_else(|| {
                row.playing_time
                    .as_ref()
                    .map(|t| t.position.position_group())
            }) {
                self.groups[group.index()].waiting += 1;
            }
            self.workload += 0.5;
            self.wage_room -= f64::from(row.annual_wage);
        }
    }

    pub(crate) fn external_place(
        &self,
        group: Group,
        level: u8,
        passport: u32,
        salary: u32,
        value: f64,
    ) -> bool {
        if self.workload + 1.0 > self.staff_places {
            return false;
        }
        let project = &self.groups[group.index()];
        let subsidy = LoanMoney::parent_desire(
            PathwayStage::LoanOut,
            Some(LoanOutReason::DevelopmentPathway),
        );
        let fee = FormattingUtils::round_fee(
            LoanPipeline::development_loan_fee(value) * LoanMoney::OFFER_SHARE,
        );
        self.borrowers
            .iter()
            .filter(|b| {
                if project.occupied.contains(&b.id)
                    || level.saturating_add(5) < b.floor[group.index()]
                {
                    return false;
                }
                let wage = WageCalculator::loan_wage_split_v2(salary, b.reputation, subsidy).0;
                // Domestic offers can consume room after the world snapshot was taken.
                let room = self
                    .country
                    .filter(|c| c.id == b.country_id)
                    .and_then(|c| {
                        c.clubs
                            .iter()
                            .find(|club| club.id == b.id)
                            .map(|club| ArrivalRoom::read(c, club, 0, b.term))
                    })
                    .unwrap_or(b.room);
                room.admits(passport, fee, wage)
            })
            .nth(project.waiting)
            .is_some()
    }

    pub(crate) fn budget(
        &self,
        group: Group,
        level: u8,
        passport: u32,
        confidence: f32,
        proposal: f64,
        wage: f64,
    ) -> f64 {
        self.acquisition_room(group, level, passport, confidence, wage, proposal)
            .map_or(0.0, |room| {
                proposal.min(room / (1.0 + UpgradeMath::agent_fee(1.0)))
            })
    }

    /// A solvent, staffable project can have a fee limit of exactly zero.
    pub(crate) fn acquisition_room(
        &self,
        group: Group,
        level: u8,
        passport: u32,
        confidence: f32,
        wage: f64,
        value: f64,
    ) -> Option<f64> {
        let project = &self.groups[group.index()];
        let home = level.saturating_add(5) >= project.home_floor && project.waiting == 0;
        if self.workload + 1.0 > self.staff_places
            || self.wage_room < wage
            || (!home && !self.external_place(group, level, passport, wage.ceil() as u32, value))
        {
            return None;
        }
        let evidence = 0.4 + 0.6 * f64::from(confidence.clamp(0.0, 1.0));
        Some(self.fee_room.max(0.0) * evidence)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::academy::ClubAcademy;
    use crate::transfers::deal::{TransferNegotiation, TransferOffer};
    use crate::transfers::tests::kit::{TestClub, TestCountry, TestDate, TestPlayer};
    use crate::{PlayerClubContract, PlayerPlan, PlayerPositionType};

    #[test]
    fn a_development_place_requires_room_for_this_players_passport_and_loan_wage() {
        use crate::shared::{Currency, CurrencyValue};
        let date = TestDate::today();
        let incumbent = TestPlayer::new(9).country_id(7).build();
        let mut borrower = TestClub::new(2).players(vec![incumbent]).build();
        let payroll = f64::from(borrower.teams.main().unwrap().get_annual_salary());
        borrower.finance.wage_budget = Some(CurrencyValue::new(payroll + 20_000.0, Currency::Usd));
        let mut country = TestCountry::new(1)
            .clubs(vec![TestClub::new(1).build(), borrower])
            .build();
        country.regulations.foreign_player_limit = Some(1);
        let can_place = |country: &Country, passport, wage| {
            let capacity = DevelopmentCapacity::in_country(&country.clubs[0], country, None, date);
            capacity.external_place(Group::Goalkeeper, 100, passport, wage, 0.0)
        };
        assert!(can_place(&country, 1, 10_000));
        assert!(!can_place(&country, 7, 10_000));
        assert!(!can_place(&country, 1, 2_000_000));
    }

    #[test]
    fn graduate_pending_purchase_and_foreign_placement_each_use_one_place() {
        let date = TestDate::today();
        let group = Group::Defender;
        let make = |id| {
            TestPlayer::new(id)
                .position(PlayerPositionType::DefenderCenter)
                .age(22)
                .ability(96)
                .skills_match_ability()
                .build()
        };
        let mut graduate = make(10);
        graduate.plan = Some(PlayerPlan::from_graduation(group, date));
        let mut owner = TestClub::new(1).players(vec![graduate.clone()]).build();
        owner.academy = ClubAcademy::new(12);
        owner.academy.players.add(graduate);
        let mut away = make(11);
        away.contract = Some(PlayerClubContract::new(20_000, date));
        away.contract_loan = Some(PlayerClubContract::new_loan(8_000, date, 1, 10, 7));
        let foreign = TestCountry::new(2)
            .clubs(vec![TestClub::new(7).players(vec![away]).build()])
            .build();
        let mut country = TestCountry::new(1)
            .clubs(vec![
                owner,
                TestClub::new(2).players(vec![make(12)]).build(),
                TestClub::new(3).build(),
            ])
            .build();
        let market = DevelopmentMarket::countries([&country, &foreign], date);
        let before =
            DevelopmentCapacity::read(&country.clubs[0], Some(&country), &market, None, date);
        assert_eq!(before.groups[group.index()].waiting, 1);
        assert_eq!(before.groups[group.index()].occupied.len(), 1);
        assert_eq!(before.seen.len(), 2);
        let without_foreign = DevelopmentMarket::countries([&country], date);
        let domestic = DevelopmentCapacity::read(
            &country.clubs[0],
            Some(&country),
            &without_foreign,
            None,
            date,
        );
        assert_eq!(domestic.wage_room - before.wage_room, 12_000.0);
        assert!(before.external_place(group, 100, 1, 20_000, 10_000.0));
        let mut talk = TransferNegotiation::new(
            20,
            12,
            0,
            2,
            1,
            TransferOffer::default(),
            date,
            0.5,
            0.4,
            22,
            0.5,
        );
        talk.mandate = Some(PlayerPlan::from_graduation(group, date).mandate);
        country.transfer_market.negotiations.insert(20, talk);
        let after =
            DevelopmentCapacity::read(&country.clubs[0], Some(&country), &market, None, date);
        assert_eq!(after.seen.len(), 3);
        assert_eq!(after.groups[group.index()].waiting, 2);
        assert!(!after.external_place(group, 100, 1, 20_000, 10_000.0));
        assert_eq!(after.budget(group, 100, 1, 1.0, 10_000.0, 0.0), 0.0);
    }
}
