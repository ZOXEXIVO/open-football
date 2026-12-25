//! The staff, money and competitive places available to the next development signing.

use crate::club::board::mandate::PlannedShirt;
use std::array::from_fn;
use std::cmp::Reverse;

use super::vacancies::Vacancies;
use super::youth::YouthRecruitment;
use crate::TeamType;
use crate::club::board::mandate::{MandatePurpose, ProspectDestination};
use crate::club::player::mind::objective::loans::{LoanDuty, LoanPreference};
use crate::club::staff::coach::projection::BorrowerPlayingTime;
use crate::club::staff::perception::{AbilityEstimator, PotentialEstimator};
use crate::transfers::TransferListingType;
use crate::transfers::deal::offer::ArrivalTerm;
use crate::transfers::loan::observation::{LoanCheck, LoanLook, LoanRoute};
use crate::transfers::loan::{BorrowerPositionDepth, LoanMoney, LoanPipeline, LoanSupport};
use crate::transfers::loan::{LoanEnquiry, LoanTerm, PlacementRequest};
use crate::transfers::market::ClauseTrigger;
use crate::transfers::pipeline::{LoanOutReason, RecruitmentHorizon};
use crate::transfers::pipeline::{LoanOutStatus, TransferNeedReason, TransferRequestStatus};
use crate::transfers::value::UpgradeMath;
use crate::transfers::view::club::ArrivalObstacle;
use crate::transfers::view::{
    club::{ArrivalRoom, ClubView, LoanRegistration},
    player::PlayerView,
};
use crate::utils::FormattingUtils;
use crate::world::SimulatorData;
use crate::{Club, Country, Player, PlayerFieldPositionGroup as Group, PlayerPlanRole};
use crate::{PathwayStage, PlayerPositionType, RoleLevels};
use chrono::NaiveDate;
use rayon::prelude::*;
use rustc_hash::{FxHashMap, FxHashSet};

#[derive(Debug)]
struct Placement {
    group: Group,
    borrower: u32,
    registration: LoanRegistration,
    home_shirt: Option<PlannedShirt>,
}

#[derive(Clone, Copy, Debug)]
struct PlacementTerms {
    choice: Option<LoanPreference>,
    look: LoanLook,
    position: PlayerPositionType,
    support: LoanSupport,
    subsidy: f32,
    fee: f64,
}

#[derive(Default)]
struct BorrowerBookings {
    players: FxHashSet<u32>,
    football: Vec<(ArrivalTerm, BorrowerPlayingTime)>,
}

impl BorrowerBookings {
    fn reserve(&mut self, id: u32, role: Option<&BorrowerPlayingTime>, dates: ArrivalTerm) {
        if self.players.insert(id)
            && let Some(role) = role
        {
            self.football.push((dates, role.clone()));
        }
    }

    fn apply(&self, jobs: &mut Vacancies, term: ArrivalTerm) {
        for (dates, role) in &self.football {
            if dates.overlaps(term) {
                jobs.reserve(role);
            }
        }
    }
}

/// A borrower's weakest first-choice level in each group. A thin group has
/// an empty shirt; a full one needs a player who can challenge the incumbent.
#[derive(Clone, Copy, Debug)]
struct Borrower {
    jobs: Vacancies,
    formation: [PlayerPositionType; 11],
    room: ArrivalRoom,
    term: ArrivalTerm,
    country_id: u32,
    reputation: f32,
    id: u32,
    floor: [u8; Group::COUNT],
    depth: [u8; Group::COUNT],
    strongest: [u8; Group::COUNT],
    looking: [bool; Group::COUNT],
    requested: [u8; PlayerPositionType::ALL.len()],
    loan_budget: f64,
}

impl Borrower {
    fn alternative(&self, job: PlacementTerms) -> Option<LoanDuty> {
        let preference = job.choice?;
        let term = LoanTerm {
            start: self.term.start,
            end: self.term.end?,
        };
        [LoanDuty::Rotation, LoanDuty::Deputy, LoanDuty::InjuryCover]
            .into_iter()
            .find(|&d| {
                let mut dates = term;
                if d == LoanDuty::InjuryCover
                    && let Some(back) = self.jobs.relief[job.position.position_group().index()]
                {
                    dates.end = dates.end.min(back);
                }
                self.jobs.open(d, job.position) && preference.considers(d, dates)
            })
    }

    /// A club with several centre-backs can still need a right-back.
    /// The receiving coach checks the actual slot before offering terms.
    fn threshold(&self, group: Group, job: Option<PlacementTerms>, level: u8) -> u8 {
        let floor = self.floor[group.index()];
        if floor != u8::MAX
            && let Some(job) = job
            && self.requested[job.position as usize] <= level
        {
            return floor.min(level);
        }
        floor
    }

    fn funded(&self, job: PlacementTerms) -> bool {
        let world = (self.reputation * 10_000.).round() as u16;
        self.term.end.is_some_and(|end| {
            let fee = job.support.quote(self.id, job.fee, end);
            job.support.funded(self.id, world, fee, end)
        })
    }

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
        let room = ArrivalRoom::with_loans(country, club, 0, term, market.loans_at(club.id), None)
            .for_loan();
        let mut levels: [Vec<u8>; Group::COUNT] = Default::default();
        let mut jobs = Vacancies::read(country, team, term, date);
        if let Some(bookings) = bookings {
            bookings.apply(&mut jobs, term);
        }
        for player in team.players.iter() {
            levels[player.position().position_group().index()]
                .push(AbilityEstimator::observable_level(player));
        }
        let mut floor = [0; Group::COUNT];
        let mut depth = [0; Group::COUNT];
        let mut strongest = [0; Group::COUNT];
        for group in Group::ALL {
            let levels = &mut levels[group.index()];
            levels.sort_unstable_by(|a, b| b.cmp(a));
            strongest[group.index()] = levels.first().copied().unwrap_or(0);
            depth[group.index()] = levels
                .get(group.typical_starters() * 2 - 1)
                .copied()
                .unwrap_or(0);
            if jobs.held[group.index()] + 0.5 > group.typical_starters() as f32 {
                floor[group.index()] = u8::MAX;
                continue;
            }
            floor[group.index()] = levels
                .get(group.typical_starters() - 1)
                .copied()
                .unwrap_or(0);
        }
        let mut looking = [false; Group::COUNT];
        looking[Group::Goalkeeper.index()] =
            jobs.open(LoanDuty::Deputy, PlayerPositionType::Goalkeeper);
        for (index, back) in jobs.relief.iter().enumerate() {
            looking[index] |= back.is_some();
        }
        let mut requested = [u8::MAX; PlayerPositionType::ALL.len()];
        for request in &club.transfer_plan.transfer_requests {
            if matches!(
                request.status,
                TransferRequestStatus::Pending
                    | TransferRequestStatus::ScoutingActive
                    | TransferRequestStatus::Shortlisted
            ) && request.reason != TransferNeedReason::DevelopmentSigning
            {
                looking[request.position.position_group().index()] = true;
                let min = &mut requested[request.position as usize];
                *min = (*min).min(request.min_ability);
            }
        }
        Some(Self {
            id: club.id,
            formation: *team.tactics().positions(),
            jobs,
            looking,
            requested,
            loan_budget: (club.finance.balance.balance.max(0) as f64 * 0.15).min(500_000.0),
            floor,
            depth,
            strongest,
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
    club_countries: FxHashMap<u32, u32>,
    commitments: FxHashMap<u32, u64>,
    placements: FxHashMap<u32, Vec<Placement>>,
    borrowers: FxHashMap<u32, Vec<Borrower>>,
    unavailable: FxHashSet<u32>,
}

impl DevelopmentMarket {
    /// A player and his representatives can introduce clubs back home and
    /// in the league system he came from. This knowledge stays with him.
    pub(crate) fn player_markets(&self, player: &Player) -> [u32; 2] {
        let previous = player
            .sold_from
            .and_then(|(club, _)| self.club_countries.get(&club))
            .copied()
            .unwrap_or(player.country_id);
        [player.country_id, previous]
    }

    /// Rebuild from live obligations, including the other country's offers.
    /// No refund event can run twice and a season reset cannot erase a spell.
    pub(crate) fn reconcile_incentives(&self, data: &mut SimulatorData) {
        for club in data
            .continents
            .iter_mut()
            .flat_map(|c| &mut c.countries)
            .flat_map(|c| &mut c.clubs)
        {
            club.transfer_plan.loan_commitments =
                self.commitments.get(&club.id).copied().unwrap_or_default();
        }
    }

    pub(super) fn returning_shirts(&self, owner: u32) -> impl Iterator<Item = PlannedShirt> + '_ {
        self.placements
            .get(&owner)
            .into_iter()
            .flatten()
            .filter_map(|l| l.home_shirt)
    }

    pub(crate) fn loans_at(&self, owner: u32) -> impl Iterator<Item = LoanRegistration> + '_ {
        self.placements
            .get(&owner)
            .into_iter()
            .flatten()
            .map(|p| p.registration)
    }

    /// Only a club with new room, a new brief or a weaker incumbent can
    /// bring a search forward. Each borrower stores its own last reading.
    pub(crate) fn new_openings(
        &self,
        country: &mut Country,
        day: NaiveDate,
    ) -> [FxHashSet<u32>; Group::COUNT] {
        let mut fresh: [FxHashSet<u32>; Group::COUNT] = Default::default();
        let borrowers: FxHashMap<_, _> = self
            .borrowers
            .get(&country.id)
            .into_iter()
            .flatten()
            .filter(|b| b.term.start <= day && !self.unavailable.contains(&b.id))
            .map(|b| (b.id, b))
            .collect();
        for club in &mut country.clubs {
            let previous = &mut club.transfer_plan.loan_vacancies;
            let Some(b) = borrowers.get(&club.id) else {
                *previous = [None; Group::COUNT];
                continue;
            };
            for (i, old) in previous.iter_mut().enumerate() {
                let floor = b.floor[i];
                let looking = b.looking[i];
                if floor != u8::MAX
                    && old.is_none_or(|(level, wanted)| {
                        level.saturating_sub(floor) >= 5 || looking && !wanted
                    })
                {
                    fresh[i].insert(b.id);
                }
                *old = Some((floor, looking));
            }
        }
        fresh
    }

    pub(crate) fn world(data: &SimulatorData) -> Self {
        Self::countries(
            data.continents
                .iter()
                .flat_map(|continent| continent.countries.iter()),
            data.date.date(),
        )
    }

    fn read_commitments(
        &mut self,
        country: &Country,
        players: Vec<(u32, &Player)>,
        date: NaiveDate,
        bookings: &mut FxHashMap<u32, BorrowerBookings>,
    ) {
        for negotiation in country
            .transfer_market
            .negotiations
            .values()
            .filter(|n| n.reserves_arrival())
        {
            if negotiation.is_loan
                && let Some(bonus) = negotiation
                    .current_offer
                    .personal_terms
                    .as_ref()
                    .and_then(|t| t.loan_start_bonus)
            {
                *self
                    .commitments
                    .entry(negotiation.selling_club_id)
                    .or_default() += u64::from(bonus.limit);
            }
            let role = negotiation
                .current_offer
                .personal_terms
                .as_ref()
                .and_then(|t| t.playing_time.as_ref());
            bookings
                .entry(negotiation.buying_club_id)
                .or_default()
                .reserve(negotiation.player_id, role, negotiation.shirt_term());
        }
        for (&(buyer, id), arrival) in &country.transfer_market.pool_arrivals {
            bookings.entry(buyer).or_default().reserve(
                id,
                arrival.playing_time.as_ref(),
                arrival.term,
            );
        }
        for club in &country.clubs {
            self.club_countries.insert(club.id, country.id);
        }
        for (borrower, player) in players {
            if let Some(agreement) = player.pending_pre_contract() {
                bookings.entry(agreement.to_club_id).or_default().reserve(
                    player.id,
                    agreement.playing_time.as_ref(),
                    ArrivalTerm::permanent(
                        player.contract.as_ref().map_or(date, |c| c.expiration),
                        agreement.contract_years,
                    ),
                );
            }
            let Some(loan) = &player.contract_loan else {
                continue;
            };
            let Some(parent) = loan.loan_from_club_id else {
                continue;
            };
            if let Some(payments) = &loan.loan_payments
                && loan.expiration >= date
            {
                *self.commitments.entry(parent).or_default() += u64::from(payments.remaining());
            }
            self.placements.entry(parent).or_default().push(Placement {
                group: player.position().position_group(),
                borrower,
                registration: LoanRegistration::new(player, loan),
                home_shirt: PlannedShirt::promised(player, date),
            });
        }
    }

    pub(crate) fn countries<'a>(
        countries: impl IntoIterator<Item = &'a Country>,
        date: NaiveDate,
    ) -> Self {
        let mut market = Self::default();
        let countries: Vec<_> = countries.into_iter().collect();
        // Scan squads concurrently. A player can also have a reservation
        // in another country, so merge the sparse results in country order.
        let commitments: Vec<_> = countries
            .par_iter()
            .map(|country| {
                country
                    .clubs
                    .iter()
                    .flat_map(|club| {
                        club.teams
                            .iter()
                            .flat_map(|team| team.players.iter())
                            .filter(|p| {
                                p.contract_loan.is_some() || p.pending_pre_contract().is_some()
                            })
                            .map(move |p| (club.id, p))
                    })
                    .collect()
            })
            .collect();
        let mut bookings = FxHashMap::<u32, BorrowerBookings>::default();
        for (country, players) in countries.iter().zip(commitments) {
            market.read_commitments(country, players, date, &mut bookings);
        }
        // Incoming reservations can cross borders. Once collected, every
        // club can read its own remaining room from the same commitments.
        let readings: Vec<_> = countries
            .into_par_iter()
            .map(|country| {
                let borrowers: Vec<_> = country
                    .clubs
                    .par_iter()
                    .filter_map(|club| {
                        Borrower::read(country, club, bookings.get(&club.id), &market, date)
                    })
                    .collect();
                let active = country.transfer_market.active_negotiation_counts();
                let unavailable: Vec<_> = country
                    .clubs
                    .iter()
                    .filter(|club| {
                        active.get(&club.id).copied().unwrap_or(0)
                            >= club.transfer_plan.max_concurrent_negotiations
                    })
                    .map(|club| club.id)
                    .collect();
                (country.id, borrowers, unavailable)
            })
            .collect();
        for (country_id, borrowers, unavailable) in readings {
            market.unavailable.extend(unavailable);
            market.borrowers.insert(country_id, borrowers);
        }
        market
    }
}

#[derive(Default)]
struct ProjectGroup {
    waiting: usize,
    home_committed: bool,
    occupied: FxHashSet<u32>,
    home_floor: u8,
    home_best: u8,
}

impl ProjectGroup {
    /// An incoming senior can take the home shirt. A project can also need an outside placement.
    fn reserve_arrival(&mut self, needs_placement: bool) {
        if needs_placement {
            self.waiting += 1;
        } else {
            self.home_committed = true;
        }
    }
}

/// A club shopping an existing player for a loan only needs its contacts
/// and the strongest remaining senior in his line. Its own acquisition
/// budget, academy queue and pending signings cannot consume a place.
pub(crate) struct PlacementNetwork {
    owner: u32,
    staff_places: f32,
    countries: Vec<u32>,
    seniors: [Vec<(u32, u8)>; Group::COUNT],
}

impl PlacementNetwork {
    fn countries(club: &Club, home: u32, market: &DevelopmentMarket, date: NaiveDate) -> Vec<u32> {
        let contacts: FxHashSet<u32> = club
            .transfer_plan
            .known_players
            .iter()
            .filter(|p| p.confidence >= 0.6 && (date - p.last_seen).num_days() <= 180)
            .map(|p| p.last_known_country_id)
            .collect();
        market
            .borrowers
            .keys()
            .copied()
            .filter(|id| {
                *id == home
                    || contacts.contains(id)
                    || club.loan_placements.knowledge(*id, date) > 0.0
            })
            .collect()
    }

    pub(crate) fn read(
        club: &Club,
        country: &Country,
        market: &DevelopmentMarket,
        date: NaiveDate,
    ) -> Self {
        let mut seniors: [Vec<_>; Group::COUNT] = Default::default();
        let mut seen = FxHashSet::default();
        for team in club.teams.iter() {
            for p in team.players.iter() {
                if seen.insert(p.id) && team.team_type == TeamType::Main {
                    seniors[p.position().position_group().index()]
                        .push((p.id, AbilityEstimator::observable_level(p)));
                }
            }
        }
        for group in &mut seniors {
            group.sort_unstable_by_key(|a| Reverse(a.1));
            group.truncate(2);
        }
        Self {
            owner: club.id,
            staff_places: DevelopmentCapacity::supervision_places(club),
            countries: Self::countries(club, country.id, market, date),
            seniors,
        }
    }

    /// Discard unavailable borrowers before copying their formation and
    /// reservations. Offers recheck live capacity when they open talks.
    pub(crate) fn contactable<'a>(
        &self,
        country: &'a Country,
        market: &DevelopmentMarket,
        player: &Player,
        date: NaiveDate,
        familiar: [u32; 2],
        new_only: Option<&FxHashSet<u32>>,
    ) -> DevelopmentCapacity<'a> {
        let extra = familiar.into_iter().enumerate().filter_map(|(i, id)| {
            (id != 0 && !self.countries.contains(&id) && !familiar[..i].contains(&id)).then_some(id)
        });
        let borrowers = self
            .countries
            .iter()
            .copied()
            .chain(extra)
            .filter_map(|id| market.borrowers.get(&id))
            .flatten()
            .filter(|b| {
                b.id != self.owner
                    && !market.unavailable.contains(&b.id)
                    && new_only.is_none_or(|clubs| clubs.contains(&b.id))
            })
            .copied()
            .collect();
        let mut capacity = DevelopmentCapacity {
            owner: self.owner,
            country: Some(country),
            borrowers,
            staff_places: self.staff_places,
            ..Default::default()
        }
        .for_placement(player, date);
        let group = player.position().position_group().index();
        capacity.groups[group].home_best = self.seniors[group]
            .iter()
            .find(|(id, _)| *id != player.id)
            .map_or(0, |(_, level)| *level);
        capacity.country = None;
        capacity
    }
}

/// One club's comparison of a prospective project with its own pipeline.
/// A player may occur in several sources (academy, monitor, staged loan,
/// accepted offer) but earns one staff workload and one claim on football.
#[derive(Default)]
pub(crate) struct DevelopmentCapacity<'a> {
    owner: u32,
    pub(crate) youth: YouthRecruitment,
    country: Option<&'a Country>,
    borrowers: Vec<Borrower>,
    groups: [ProjectGroup; Group::COUNT],
    staff_places: f32,
    workload: f32,
    placement: Option<PlacementTerms>,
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
        for id in PlacementNetwork::countries(club, home, market, date) {
            capacity
                .borrowers
                .extend(market.borrowers[&id].iter().filter(|b| b.id != club.id));
        }
        if let Some(country) = country {
            capacity.pending(club, country, except.unwrap_or(0));
        }
        capacity
    }

    fn at_club(club: &Club, except: Option<u32>, date: NaiveDate) -> Self {
        let staff_places = Self::supervision_places(club);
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
            owner: club.id,
            youth: YouthRecruitment::at(club, date),
            country: None,
            borrowers: Vec::new(),
            groups: Default::default(),
            staff_places,
            workload: 0.0,
            placement: None,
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
                    if staged.contains(&p.id)
                        && let Some(place) = p
                            .plan()
                            .and_then(|p| p.mandate.prospect_appraisal)
                            .and_then(|a| {
                                a.destinations
                                    .into_iter()
                                    .flatten()
                                    .find(|d| d.through >= date)
                            })
                    {
                        cap.groups[group.index()].occupied.insert(place.club);
                    }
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
            cap.groups[group.index()].home_best = levels.first().copied().unwrap_or(0);
            cap.groups[group.index()].home_floor = levels
                .get(group.typical_starters() - 1)
                .copied()
                .unwrap_or(0);
        }
        cap
    }

    fn supervision_places(club: &Club) -> f32 {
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
        1.0 + f32::from(club.academy.level()) / 2.0 + staff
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
                && (talk.mandate.is_some_and(|m| {
                    m.purpose == MandatePurpose::Prospect || m.prospect_appraisal.is_some()
                }) || talk.reason.key
                    == TransferNeedReason::DevelopmentSigning.as_signing_reason_key());
            if let Some(group) = group {
                if let Some(team) = talk.current_offer.youth_team().or_else(|| {
                    talk.mandate
                        .and_then(|m| m.prospect_appraisal)
                        .and_then(|a| a.youth_team)
                }) {
                    self.youth.reserve(team, group);
                }
                self.groups[group.index()].reserve_arrival(development);
                if let Some(place) = terms.and_then(|t| t.possible_placement) {
                    self.groups[group.index()].occupied.insert(place.club);
                }
                self.workload += if development { 1.0 } else { 0.25 };
            }
        }
        self.pending_free_arrivals(club, country, except);
    }

    fn pending_free_arrivals(&mut self, club: &Club, country: &Country, except: u32) {
        let request = |id| {
            club.transfer_plan
                .transfer_requests
                .iter()
                .find(|r| Some(r.id) == id)
        };
        for (player, agreement) in ClubView::incoming_pre_contracts(country, club.id, except) {
            if self.seen.insert(player.id) {
                let group = player.position().position_group();
                let request = request(agreement.request_id);
                if let Some(team) = agreement.youth_team() {
                    self.youth.reserve(team, group);
                }
                self.groups[group.index()].reserve_arrival(
                    request.is_some_and(|r| r.horizon() == RecruitmentHorizon::Development),
                );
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
                let request = request(row.request_id);
                if let Some(team) = row.youth_team {
                    self.youth.reserve(team, group);
                }
                self.groups[group.index()].reserve_arrival(
                    request.is_some_and(|r| r.horizon() == RecruitmentHorizon::Development),
                );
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
        self.destinations(group, level, passport, salary, value)
            .next()
            .is_some()
    }

    /// A placement uses the listing fee in its terms. A separate sale
    /// valuation is only needed when pricing a prospective acquisition.
    pub(crate) fn placement_destinations(
        &self,
        group: Group,
        level: u8,
        passport: u32,
        salary: u32,
        original: &[Option<ProspectDestination>],
    ) -> Vec<ProspectDestination> {
        debug_assert!(self.placement.is_some());
        self.ranked_destinations(group, level, passport, salary, 0.0, original)
    }

    /// One foreign club may volunteer its brief even when the owner has
    /// no previous business in the association. Add only this borrower.
    pub(crate) fn with_enquiries(
        mut self,
        market: &DevelopmentMarket,
        enquiries: &[LoanEnquiry],
    ) -> Self {
        for q in enquiries {
            if q.owner != self.owner
                || market.unavailable.contains(&q.borrower)
                || self.borrowers.iter().any(|b| b.id == q.borrower)
            {
                continue;
            }
            if let Some(b) = market.borrowers.get(&q.country).and_then(|list| {
                list.iter()
                    .find(|b| b.id == q.borrower && b.term.end == Some(q.through))
            }) {
                self.borrowers.push(*b);
            }
        }
        self
    }

    /// A shortage in the line is only relevant if the formation contains
    /// a shirt this player can fill under the owner's instructions. Check
    /// that before spending a contact, including on an incoming enquiry.
    pub(crate) fn for_duty(mut self, player: &Player, request: PlacementRequest) -> Self {
        let mut roles = RoleLevels::of(&player.positions);
        roles.retain(|position| request.fits(position));
        self.borrowers
            .retain(|b| b.formation.iter().any(|&p| roles.can_play(p)));
        self
    }

    pub(crate) fn for_placement(mut self, player: &Player, date: NaiveDate) -> Self {
        let fee = self
            .country
            .and_then(|c| {
                c.transfer_market
                    .public_listing(self.owner, player.id, TransferListingType::Loan)
            })
            .map_or(0.0, |l| {
                FormattingUtils::round_fee(l.asking_price.amount * LoanMoney::OFFER_SHARE)
            });
        self.placement = Some(PlacementTerms {
            choice: player.mind.career.history.preference,
            look: LoanLook::new(date, LoanRoute::Destination, player.id, self.owner, 0),
            position: player.position(),
            support: player.loan_support(date),
            subsidy: player.loan_subsidy(),
            fee,
        });
        let group = player.position().position_group().index();
        self.groups[group].waiting = 0;
        // A prospect budget sets aside a destination per signing. A real
        // application is assessed against the duties and registration room.
        self.groups[group].occupied.clear();
        self.workload = 0.0;
        if let Some(last) = player.mind.career.history.last_loan
            && last.disappointed()
            && (0..=365).contains(&(date - last.ended).num_days())
        {
            self.groups[group].occupied.insert(last.club);
        }
        for spell in player.statistics_history.completed_loans.iter().rev() {
            if (0..=365).contains(&(date - spell.ended).num_days())
                && spell.assessment.is_some_and(|a| a.underused)
            {
                self.groups[group].occupied.insert(spell.borrower_club_id);
            }
        }
        self
    }

    pub(crate) fn likely_destinations(
        &self,
        group: Group,
        level: u8,
        passport: u32,
        salary: u32,
        value: f64,
        original: &[Option<ProspectDestination>],
    ) -> [Option<ProspectDestination>; 3] {
        let mut places = self
            .ranked_destinations(group, level, passport, salary, value, original)
            .into_iter();
        from_fn(|_| places.next())
    }

    /// The acquisition appraisal only records three examples. A player we
    /// already own can be offered elsewhere when the first choices say no.
    pub(crate) fn ranked_destinations(
        &self,
        group: Group,
        level: u8,
        passport: u32,
        salary: u32,
        value: f64,
        original: &[Option<ProspectDestination>],
    ) -> Vec<ProspectDestination> {
        let interest: FxHashSet<_> = self
            .borrowers
            .iter()
            .filter(|b| b.looking[group.index()])
            .map(|b| b.id)
            .collect();
        let mut places: Vec<_> = self
            .destinations(group, level, passport, salary, value)
            .collect();
        let prior = |club| {
            original
                .iter()
                .flatten()
                .position(|p| p.club == club)
                .unwrap_or(usize::MAX)
        };
        places.sort_by(|a, b| {
            a.available_from
                .cmp(&b.available_from)
                .then_with(|| prior(a.club).cmp(&prior(b.club)))
                .then_with(|| interest.contains(&b.club).cmp(&interest.contains(&a.club)))
                .then_with(|| b.projected_share.total_cmp(&a.projected_share))
                .then_with(|| b.borrower_wage.cmp(&a.borrower_wage))
                .then_with(|| a.club.cmp(&b.club))
        });
        for place in &mut places {
            if self.placement.is_none()
                && let Some(quoted) = original.iter().flatten().find(|p| p.club == place.club)
            {
                place.loan_fee = place.loan_fee.min(quoted.loan_fee);
            }
        }
        places
    }

    fn terms(&self, value: f64) -> (LoanSupport, f32, f64) {
        if let Some(job) = self.placement {
            return (job.support, job.subsidy, job.fee);
        }
        let subsidy = LoanMoney::parent_desire(
            PathwayStage::LoanOut,
            Some(LoanOutReason::DevelopmentPathway),
        );
        let fee = FormattingUtils::round_fee(
            LoanPipeline::development_loan_fee(value) * LoanMoney::OFFER_SHARE,
        );
        (LoanSupport::default(), subsidy, fee)
    }

    pub(crate) fn destinations(
        &self,
        group: Group,
        level: u8,
        passport: u32,
        salary: u32,
        value: f64,
    ) -> impl Iterator<Item = ProspectDestination> + '_ {
        let project = &self.groups[group.index()];
        let (support, subsidy, fee) = self.terms(value);
        self.borrowers
            .iter()
            .filter_map(move |b| {
                let record = |check| {
                    if let Some(job) = self.placement {
                        LoanLook {
                            borrower: b.id,
                            ..job.look
                        }
                        .record(check);
                    }
                };
                let alternative = self.placement.and_then(|job| b.alternative(job));
                let ordinary = b.threshold(group, self.placement, level);
                let funded = self.placement.is_some_and(|job| b.funded(job));
                let floor = if alternative.is_some() {
                    ordinary.min(level)
                } else if funded && group != Group::Goalkeeper && ordinary != u8::MAX {
                    // The coach can improve the bench of a fully staffed side.
                    // A specific duty and actual minutes are checked on reply.
                    ordinary.min(b.depth[group.index()])
                } else {
                    ordinary
                };
                if self.workload + 1.0 > self.staff_places
                    || project.occupied.contains(&b.id)
                    || level.saturating_add(5) < floor
                    || !funded
                        && alternative.is_none()
                        && !BorrowerPositionDepth::suitable_standard(
                            b.strongest[group.index()],
                            level,
                            project.home_best,
                        )
                {
                    record(LoanCheck::NoRole);
                    return None;
                }
                let mut wage = support.split(salary, b.reputation, subsidy).0;
                // Domestic offers can consume room after the world snapshot was taken.
                let room = self
                    .country
                    .filter(|c| c.id == b.country_id)
                    .and_then(|c| {
                        c.clubs
                            .iter()
                            .find(|club| club.id == b.id)
                            .map(|club| ArrivalRoom::read(c, club, 0, b.term).for_loan())
                    })
                    .unwrap_or(b.room);
                let mut through = b.term.end?;
                if alternative == Some(LoanDuty::InjuryCover) {
                    through = through.min(b.jobs.relief[group.index()]?);
                }
                let advantage = (f32::from(level) - f32::from(floor)) / 65.0;
                // The project can recover its investment through first-team service or resale.
                // A borrower buying a season of football negotiates against its own loan budget.
                let fee = support.quote(b.id, fee, through);
                if self.placement.is_some() && fee > b.loan_budget {
                    record(LoanCheck::FeeBudget);
                    return None;
                }
                let fee = fee.min(b.loan_budget);
                let projected_share = if alternative == Some(LoanDuty::Deputy)
                    && (ordinary > level || b.jobs.starter)
                {
                    f32::from(b.jobs.cup) / (through - b.term.start).num_weeks().max(1) as f32
                } else {
                    (0.50 + advantage).clamp(0.35, 0.85)
                };
                let world = (b.reputation * 10_000.).round() as u16;
                if (support.funded(b.id, world, fee, through) || !room.admits(passport, fee, wage))
                    && support.available(b.id, fee, through)
                    && support.regular(projected_share, 0.0)
                {
                    wage = 0;
                }
                if let Some(block) = room.obstacle(passport, fee, wage) {
                    record(match block {
                        ArrivalObstacle::Fee => LoanCheck::FeeBudget,
                        ArrivalObstacle::Wage => LoanCheck::WageBudget,
                        ArrivalObstacle::Foreign => LoanCheck::ForeignLimit,
                        ArrivalObstacle::Squad => LoanCheck::FullSquad,
                    });
                    return None;
                }
                record(LoanCheck::ProjectedRole);
                Some(ProspectDestination {
                    country: b.country_id,
                    club: b.id,
                    group,
                    borrower_wage: wage,
                    loan_fee: fee.round() as u32,
                    projected_share,
                    available_from: b.term.start,
                    through,
                })
            })
            .skip(project.waiting)
    }

    pub(crate) fn budget(
        &self,
        group: Group,
        age: u8,
        level: u8,
        passport: u32,
        confidence: f32,
        proposal: f64,
        wage: f64,
    ) -> f64 {
        self.acquisition_room(group, age, level, passport, confidence, wage, proposal)
            .map_or(0.0, |room| {
                proposal.min(room / (1.0 + UpgradeMath::agent_fee(1.0)))
            })
    }

    /// A solvent, staffable project can have a fee limit of exactly zero.
    pub(crate) fn acquisition_room(
        &self,
        group: Group,
        age: u8,
        level: u8,
        passport: u32,
        confidence: f32,
        wage: f64,
        value: f64,
    ) -> Option<f64> {
        let project = &self.groups[group.index()];
        let home = level.saturating_add(5) >= project.home_floor
            && project.waiting == 0
            && !project.home_committed;
        if self.workload + 1.0 > self.staff_places
            || self.wage_room < wage
            || (!home
                && self.youth.place(group, age).is_none()
                && !self.external_place(group, level, passport, wage.ceil() as u32, value))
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
    fn shared_placement_network_matches_a_full_review_excluding_each_player() {
        use crate::club::player::statistics::TestDisplay;
        let date = TestDate::on(2026, 8, 21);
        let players = [140, 110, 75]
            .into_iter()
            .map(|level| {
                let mut p = TestPlayer::new(level as u32)
                    .position(PlayerPositionType::Goalkeeper)
                    .build();
                TestDisplay::at_level(&mut p, date, level);
                p
            })
            .collect();
        let owner = TestClub::new(1).players(players).build();
        let home = TestCountry::new(1)
            .code("es")
            .clubs(vec![
                owner,
                TestClub::new(2).build(),
                TestClub::new(3).build(),
            ])
            .build();
        let away = TestCountry::new(4)
            .code("no")
            .clubs(vec![TestClub::new(5).build()])
            .build();
        let mut market = DevelopmentMarket::countries([&home, &away], date);
        market.unavailable.insert(3);
        let club = &home.clubs[0];
        let network = PlacementNetwork::read(club, &home, &market, date);
        let new = FxHashSet::from_iter([5]);
        let group = Group::Goalkeeper;
        for player in club.teams.main().unwrap().players.iter() {
            for fresh in [None, Some(&new)] {
                let mut full =
                    DevelopmentCapacity::read(club, Some(&home), &market, Some(player.id), date)
                        .for_placement(player, date);
                full.country = None;
                full.borrowers
                    .extend(market.borrowers[&away.id].iter().copied());
                full.borrowers.retain(|b| {
                    !market.unavailable.contains(&b.id)
                        && fresh.is_none_or(|ids| ids.contains(&b.id))
                });
                let shared = network.contactable(&home, &market, player, date, [away.id; 2], fresh);
                let ids =
                    |c: &DevelopmentCapacity| c.borrowers.iter().map(|b| b.id).collect::<Vec<_>>();
                assert_eq!(ids(&shared), ids(&full));
                assert_eq!(
                    shared.groups[group.index()].home_best,
                    full.groups[group.index()].home_best
                );
                assert_eq!(
                    shared.placement_destinations(group, 100, home.id, 0, &[]),
                    full.ranked_destinations(group, 100, home.id, 0, 500_000.0, &[])
                );
            }
        }
    }

    #[test]
    fn a_midfield_shortage_cannot_consume_the_search_for_a_number_ten() {
        use crate::r#match::squad::selection::TacticalDuty;
        use crate::{MatchTacticType, Tactics};

        let day = TestDate::today();
        let side = |id, tactic| {
            let mut club = TestClub::new(id).build();
            club.teams.main_mut().unwrap().tactics = Some(Tactics::new(tactic));
            club
        };
        let mut clubs: Vec<_> = (1..=7).map(|id| side(id, MatchTacticType::T442)).collect();
        clubs.push(side(8, MatchTacticType::T4231));
        let country = TestCountry::new(1).clubs(clubs).build();
        let market = DevelopmentMarket::countries([&country], day);
        let cap = DevelopmentCapacity::read(&country.clubs[0], Some(&country), &market, None, day);
        let clubs_for = |position| {
            let player = TestPlayer::new(91).position(position).build();
            let request = PlacementRequest {
                support: Default::default(),
                preference: None,
                owner_allows_alternatives: false,
                coach: 1,
                position,
                duty: TacticalDuty::for_shirt(position, None),
                level: 0,
                minimum: 0.25,
                review_on: day,
            };
            DevelopmentCapacity::read(&country.clubs[0], Some(&country), &market, None, day)
                .for_placement(&player, day)
                .for_duty(&player, request)
                .borrowers
                .into_iter()
                .map(|b| b.id)
                .collect::<Vec<_>>()
        };
        assert_eq!(cap.borrowers.len(), 7);
        assert_eq!(
            clubs_for(PlayerPositionType::AttackingMidfielderCenter),
            [8]
        );
        assert!(
            clubs_for(PlayerPositionType::DefenderCenter).contains(&2),
            "a 4-4-2 has two compatible central defensive roles"
        );
    }

    #[test]
    fn a_deputy_can_find_another_job_at_the_same_club_without_a_purchase_brief() {
        use crate::PlayerSquadStatus;
        use crate::club::player::mind::objective::loans::LoanPreference;
        use crate::club::staff::coach::projection::BorrowerPlayingTime;
        use crate::league::{DomesticCup, ScheduleItem, ScheduleTour};
        use chrono::Duration;
        let day = TestDate::today();
        let end = day + Duration::days(365);
        let keeper = PlayerPositionType::Goalkeeper;
        let mut starter = TestPlayer::new(21)
            .position(keeper)
            .ability(142)
            .proven()
            .fit()
            .build();
        let mut loan = PlayerClubContract::new_loan(1000, end, 1, 1, 2);
        loan.loan_playing_time = Some(BorrowerPlayingTime {
            position: keeper,
            position_slot: 0,
            share: 0.70,
            status: PlayerSquadStatus::FirstTeamRegular,
        });
        starter.contract_loan = Some(loan);
        let mut c = TestCountry::new(1)
            .clubs(vec![
                TestClub::new(1).build(),
                TestClub::new(2).players(vec![starter]).build(),
                TestClub::new(3).build(),
                TestClub::new(4).build(),
            ])
            .build();
        let mut cup = DomesticCup::new(TestCountry::new(3).build().leagues.leagues.remove(0));
        let mut tour = ScheduleTour::new(1, 1);
        let id = c.clubs[1].teams.main().unwrap().id;
        tour.items.push(ScheduleItem::new(
            3,
            "cup".into(),
            id,
            500,
            (day + Duration::weeks(8)).and_hms_opt(15, 0, 0).unwrap(),
            None,
        ));
        cup.league.schedule.tours.push(tour);
        c.domestic_cup = Some(cup);
        let mut player = TestPlayer::new(22)
            .position(keeper)
            .ability(129)
            .proven()
            .fit()
            .build();
        player.mind.career.history.preference = Some(LoanPreference {
            preferred: LoanDuty::Starter,
            alternative: Some(LoanDuty::Deputy),
            short_cover: false,
            lower_division: None,
            offered: day,
            expires: end,
            through: end,
        });
        let places = |country: &Country| {
            let market = DevelopmentMarket::countries([country], day);
            let cap =
                DevelopmentCapacity::read(&country.clubs[0], Some(country), &market, Some(22), day)
                    .for_placement(&player, day);
            cap.destinations(Group::Goalkeeper, 126, 1, 0, 0.)
                .any(|p| p.club == 2)
        };
        assert!(places(&c));
        c.domestic_cup = None;
        assert!(!places(&c));
    }

    #[test]
    fn two_keeper_duties_survive_the_group_screen_in_either_order() {
        use crate::PlayerSquadStatus;
        use chrono::Duration;
        let day = TestDate::today();
        let term = ArrivalTerm {
            start: day,
            end: Some(day + Duration::days(180)),
        };
        let next = ArrivalTerm {
            start: term.end.unwrap(),
            end: None,
        };
        let position = PlayerPositionType::Goalkeeper;
        let starter = BorrowerPlayingTime {
            position,
            position_slot: 0,
            share: 0.7,
            status: PlayerSquadStatus::FirstTeamRegular,
        };
        let deputy = BorrowerPlayingTime {
            share: 2. / 30.,
            status: PlayerSquadStatus::MainBackupPlayer,
            ..starter.clone()
        };
        for (one, two, job) in [
            (&starter, &deputy, LoanDuty::Deputy),
            (&deputy, &starter, LoanDuty::Starter),
        ] {
            let mut bookings = BorrowerBookings::default();
            bookings.reserve(71, Some(one), term);
            bookings.reserve(71, Some(one), term);
            let open = |b: &BorrowerBookings, period| {
                let mut jobs = Vacancies {
                    cup: 2,
                    ..Default::default()
                };
                b.apply(&mut jobs, period);
                jobs
            };
            assert!(open(&bookings, term).open(job, position));
            bookings.reserve(72, Some(two), term);
            for duty in [LoanDuty::Deputy, LoanDuty::Starter] {
                assert!(!open(&bookings, term).open(duty, position));
                assert!(open(&bookings, next).open(duty, position));
            }
        }
    }

    #[test]
    fn a_loan_needs_wage_room_even_though_passport_limits_do_not_apply() {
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
        assert!(can_place(&country, 7, 10_000));
        assert!(!can_place(&country, 1, 2_000_000));
    }

    #[test]
    fn borrowers_with_different_windows_can_register_on_the_same_day() {
        let date = NaiveDate::from_ymd_opt(2026, 8, 21).unwrap();
        let home = TestCountry::new(1)
            .code("es")
            .clubs(vec![TestClub::new(1).build(), TestClub::new(50).build()])
            .build();
        let later = TestCountry::new(2)
            .code("no")
            .clubs(vec![TestClub::new(2).build()])
            .build();
        let market = DevelopmentMarket::countries([&home, &later], date);
        let mut capacity =
            DevelopmentCapacity::read(&home.clubs[0], Some(&home), &market, None, date);
        capacity
            .borrowers
            .extend(market.borrowers[&later.id].iter().copied());
        let earlier = NaiveDate::from_ymd_opt(2026, 8, 14).unwrap();
        let initial_market = DevelopmentMarket::countries([&home, &later], earlier);
        let mut scouting =
            DevelopmentCapacity::read(&home.clubs[0], Some(&home), &initial_market, None, earlier);
        scouting
            .borrowers
            .extend(initial_market.borrowers[&later.id].iter().copied());
        let original = scouting.likely_destinations(Group::Goalkeeper, 100, home.id, 0, 0.0, &[]);
        assert_eq!(original[0].unwrap().club, 2);
        let choices =
            capacity.likely_destinations(Group::Goalkeeper, 100, home.id, 0, 0.0, &original);
        let first = choices[0].unwrap();
        let next = choices[1].unwrap();
        assert!(matches!((first.club, next.club), (2, 50) | (50, 2)));
        assert_eq!((first.available_from, next.available_from), (date, date));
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
        let talk = TransferNegotiation::new(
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
        country.transfer_market.negotiations.insert(20, talk);
        let senior =
            DevelopmentCapacity::read(&country.clubs[0], Some(&country), &market, None, date);
        assert!(senior.groups[group.index()].home_committed);
        assert_eq!(senior.groups[group.index()].waiting, 1);
        assert!(senior.external_place(group, 100, 1, 20_000, 10_000.0));
        country
            .transfer_market
            .negotiations
            .get_mut(&20)
            .unwrap()
            .mandate = Some(PlayerPlan::from_graduation(group, date).mandate);
        let after =
            DevelopmentCapacity::read(&country.clubs[0], Some(&country), &market, None, date);
        assert_eq!(after.seen.len(), 3);
        assert_eq!(after.groups[group.index()].waiting, 2);
        assert!(!after.external_place(group, 100, 1, 20_000, 10_000.0));
        assert_eq!(after.budget(group, 18, 100, 1, 1.0, 10_000.0, 0.0), 0.0);
        country
            .transfer_market
            .negotiations
            .get_mut(&20)
            .unwrap()
            .reject();
        let reopened =
            DevelopmentCapacity::read(&country.clubs[0], Some(&country), &market, None, date);
        assert!(reopened.external_place(group, 100, 1, 20_000, 10_000.0));
    }
}
