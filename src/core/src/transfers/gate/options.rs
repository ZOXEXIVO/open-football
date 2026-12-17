//! A dated view of work already on the table. The buyer's market owns
//! the talks, so a seller abroad needs the same morning snapshot as the pool.
use crate::club::player::transfer::LevelFloor;
use crate::transfers::deal::PersonalTermsOffer;
use crate::transfers::deal::{NegotiationPhase, TransferNegotiation};
use crate::transfers::loan::{LoanJob, PlacementRequest};
use crate::transfers::squad::arrival::LoanFootballBoard;
use crate::world::SimulatorData;
use crate::{Club, Country, Person, Player, PlayerPositionType, RoleLevels};
use chrono::NaiveDate;
use rustc_hash::FxHashMap;
use std::cmp::Ordering;

#[cfg(test)]
mod tests;

/// Facts specific to this temporary offer. Neither the borrower contribution
/// nor a fee the player can decline takes away his existing pay or return.
#[derive(Clone, Copy, Debug, Default)]
pub struct LoanProspect {
    pub end: Option<NaiveDate>,
    pub fixtures: Option<u16>,
    pub binding: bool,
    pub job: Option<LoanJob>,
    pub request: Option<PlacementRequest>,
}

impl LoanProspect {
    pub(crate) fn read(
        country: &Country,
        buyer: u32,
        date: NaiveDate,
        terms: &PersonalTermsOffer,
        binding: bool,
    ) -> Self {
        let end = terms.loan_end;
        let remaining = end.and_then(|end| LoanFootballBoard::playable(country, buyer, date, end));
        let fixtures = match (terms.loan_expected_fixtures, remaining) {
            (Some(projected), Some(left)) => Some(projected.min(left)),
            (projected, left) => projected.or(left),
        };
        Self {
            end,
            fixtures,
            binding,
            job: terms.loan_job,
            request: terms.placement_request,
        }
    }

    pub(crate) fn expired(self, start: NaiveDate) -> bool {
        self.end.is_some_and(|end| end <= start)
            || self.job.is_some()
                && self
                    .request
                    .and_then(|r| r.preference)
                    .is_some_and(|p| p.expires < start)
    }

    pub(crate) fn authorised(self, start: NaiveDate) -> bool {
        let Some(request) = self.request else {
            return true;
        };
        // Ordinary roles remain subject to the normal shirt minimum.
        let Some(mut job) = self.job else {
            return true;
        };
        if job.term.start > start || Some(job.term.end) != self.end {
            return false;
        }
        job.term.start = start;
        request.approved(job.duty, job.term)
    }

    pub(crate) fn work(self, start: NaiveDate) -> f32 {
        if self.expired(start) || !self.authorised(start) {
            return 0.;
        }
        // A brief spell can still offer starts. Extra fixtures matter most
        // when there are very few, levelling off over half a campaign.
        self.fixtures.map_or(1., Self::workload)
    }

    fn workload(games: u16) -> f32 {
        (f32::from(games) / 18.).min(1.).sqrt()
    }

    pub(crate) fn secure(self, options: PlayerOptions, start: NaiveDate) -> bool {
        self.fixtures.is_some_and(|n| n > 0)
            && self.authorised(start)
            && options.protected(start, self.end, self.binding)
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Job {
    pub buyer: u32,
    pub loan: bool,
    pub share: f32,
    pub confidence: f32,
}

impl Job {
    pub fn expected(self) -> f32 {
        self.share * self.confidence
    }
}

#[derive(Clone, Copy, Debug)]
struct Bid {
    job: Job,
    position: PlayerPositionType,
    owner: u32,
    domestic: bool,
    end: Option<NaiveDate>,
    wage: u32,
}

impl Bid {
    fn read(n: &TransferNegotiation, date: NaiveDate) -> Option<Self> {
        let (started, mut confidence) = match n.phase {
            NegotiationPhase::PersonalTerms { started, .. } => (started, 0.75),
            NegotiationPhase::MedicalAndFinalization { started } => (started, 1.0),
            _ => return None,
        };
        let offer = &n.current_offer;
        if !n.status.is_active()
            || n.after_loan.is_some()
            || n.created_date > date
            || started > date
            || offer.offered_date > date
            || n.expiry_date <= date
            || n.borrower_walked
        {
            return None;
        }
        let terms = offer.personal_terms.as_ref()?;
        let role = terms.playing_time.as_ref()?;
        let mut share = role.share;
        let wage = n.offered_salary.or(terms.annual_wage).unwrap_or_default();
        if n.is_loan {
            let end = offer.loan_end()?;
            if end <= date
                || offer.loan_future_fee().is_some_and(|(_, binding)| binding)
                || terms.loan_expected_fixtures? == 0
            {
                return None;
            }
            confidence *= LoanProspect::workload(terms.loan_expected_fixtures?);
            if let Some(job) = terms.loan_job {
                if job.term.start > date || job.term.end != end {
                    return None;
                }
                share = share.min(job.forecast);
            }
            if let Some(request) = terms.placement_request
                && (request.minimum > share
                    || request.preference.is_some_and(|p| {
                        p.expires < date
                            || terms
                                .loan_job
                                .is_none_or(|j| !request.approved(j.duty, j.term))
                    }))
            {
                return None;
            }
        } else {
            if wage == 0
                || offer.resolved_contract_years()? == 0
                || terms.loan_back.is_some()
                || n.terms_reservation_wage
                    .is_some_and(|minimum| minimum > wage)
            {
                return None;
            }
            share = share.min(terms.home_share.unwrap_or(share));
        }
        (share > 0.0 && share <= 1.0).then_some(Self {
            job: Job {
                buyer: n.buying_club_id,
                loan: n.is_loan,
                share,
                confidence,
            },
            position: role.position,
            owner: n.selling_club_id,
            domestic: n.selling_country_id.is_none(),
            end: offer.loan_end().filter(|_| n.is_loan),
            wage,
        })
    }
}

#[derive(Clone, Debug, Default)]
pub(crate) struct JobBoard {
    date: Option<NaiveDate>,
    bids: FxHashMap<u32, Vec<Bid>>,
}

impl JobBoard {
    pub(crate) fn stage(data: &mut SimulatorData, date: NaiveDate) {
        let mut markets = FxHashMap::<u32, Self>::default();
        for country in data.continents.iter().flat_map(|area| &area.countries) {
            for n in country.transfer_market.negotiations.values() {
                if let Some(bid) = Bid::read(n, date) {
                    let owner = n.selling_country_id.unwrap_or(country.id);
                    markets
                        .entry(owner)
                        .or_default()
                        .bids
                        .entry(n.player_id)
                        .or_default()
                        .push(bid);
                }
            }
        }
        for country in data
            .continents
            .iter_mut()
            .flat_map(|area| &mut area.countries)
        {
            let mut board = markets.remove(&country.id).unwrap_or_default();
            board.date = Some(date);
            country.transfer_market.jobs = board;
        }
    }
}

/// The two best distinct buyers suffice to remove any one buyer when a
/// shared summary becomes a specific offer. Keep each club only once.
#[derive(Clone, Copy, Debug, Default)]
pub struct PlayerOptions {
    pub known: Option<NaiveDate>,
    pub waiting: u16,
    pub windows: u8,
    pub expires: Option<NaiveDate>,
    pub age: u8,
    pub paid: bool,
    pub home: f32,
    pub(crate) demand: f32,
    pub(crate) roles: Option<RoleLevels>,
    best: [Option<Job>; 2],
}

impl PlayerOptions {
    pub(crate) fn read(
        country: &Country,
        club: &Club,
        p: &Player,
        date: NaiveDate,
        live: bool,
    ) -> Self {
        let history = &p.mind.career.history;
        let mut home = p.market_start_share(club);
        // A trial can support a modest expectation only while its
        // designated first-team fixture still exists.
        if history.home.available
            && history.owner == club.id
            && let Some(trial) = history.home.trial.filter(|t| t.holds(date))
            && let Some(main) = club.teams.main()
            && trial.senior_team == Some(main.id)
            && [trial.fixture, trial.last_fixture]
                .into_iter()
                .flatten()
                .any(|d| {
                    d >= date && d <= trial.until && main.fixture_window.competes_on(d).is_some()
                })
        {
            let matches = main
                .fixture_window
                .domestic
                .upcoming
                .iter()
                .chain(&main.fixture_window.continental.upcoming)
                .filter(|f| f.date >= date)
                .count();
            home = home.max(1.0 / matches.max(1) as f32);
        }
        let mut view = Self {
            known: Some(date),
            waiting: history.waiting_days,
            windows: history.failed_windows,
            age: p.age(date),
            expires: p.contract.as_ref().map(|c| c.expiration),
            paid: p.contract.as_ref().is_some_and(|c| c.salary > 0),
            demand: p.demand_for_football(),
            // The borrower projects converted shirt familiarity too, e.g.
            // the left centre-back in a pair for a natural centre-back.
            roles: Some(RoleLevels::of(&p.positions)),
            home,
            ..Self::default()
        };
        let market = &country.transfer_market;
        let staged = market.jobs.date == Some(date);
        let mut jobs = Vec::new();
        if staged && let Some(bids) = market.jobs.bids.get(&p.id) {
            jobs.extend(bids.iter().copied().filter(|b| !live || !b.domestic));
        }
        if live || !staged {
            jobs.extend(
                market
                    .negotiations
                    .values()
                    .filter(|n| n.player_id == p.id)
                    .filter_map(|n| Bid::read(n, date)),
            );
        }
        view.rank(jobs, club.id, p.owner_wage());
        view
    }

    fn rank(&mut self, bids: Vec<Bid>, owner: u32, wage: u32) {
        let mut jobs = Vec::<Job>::new();
        for bid in bids {
            let mut job = bid.job;
            // A wage cut makes unfinished talks less likely to displace
            // another job. An accepted salary is no longer speculative.
            if !job.loan && job.confidence < 1.0 && wage > 0 {
                job.confidence *= (bid.wage as f32 / wage as f32).min(1.0);
            }
            if bid.owner != owner
                || job.buyer == owner
                || self.roles.is_none_or(|roles| !roles.can_play(bid.position))
                || job.loan
                    && bid
                        .end
                        .zip(self.expires)
                        .is_none_or(|(end, expiry)| expiry < end)
            {
                continue;
            }
            if let Some(old) = jobs.iter_mut().find(|old| old.buyer == job.buyer) {
                if Self::order(&job, old).is_lt() {
                    *old = job;
                }
            } else {
                jobs.push(job);
            }
        }
        jobs.sort_by(Self::order);
        self.best = [jobs.first().copied(), jobs.get(1).copied()];
    }

    fn order(a: &Job, b: &Job) -> Ordering {
        b.expected()
            .total_cmp(&a.expected())
            .then(a.loan.cmp(&b.loan))
            .then(a.buyer.cmp(&b.buyer))
    }

    /// Only the additional work a rival is likely to deliver replaces
    /// part of the player's unmet need. A weak alternative buys little time.
    pub(crate) fn pressure(self, base: f32, buyer: u32) -> f32 {
        let Some(other) = self.other(buyer) else {
            return base;
        };
        let relief = (other.expected() - self.home).clamp(0.0, 1.0);
        base * (1.0 - relief)
    }

    pub(crate) fn floor(self, mut floor: LevelFloor, base: f32, buyer: u32) -> LevelFloor {
        let restored = base - self.pressure(base, buyer);
        floor.tolerance = (floor.tolerance - restored * LevelFloor::RESIGNATION_SPAN).max(0.0);
        floor
    }

    /// The player's temporary permission never changes his ordinary
    /// floor. All routes test the same dates and the same approved duty.
    pub(crate) fn loan_floor(
        self,
        floor: LevelFloor,
        job: LoanJob,
        request: Option<PlacementRequest>,
    ) -> LevelFloor {
        if self.protected(job.term.start, Some(job.term.end), false) {
            job.level(floor, request)
        } else {
            floor
        }
    }

    pub fn protected(self, start: NaiveDate, end: Option<NaiveDate>, binding: bool) -> bool {
        !binding
            && self.paid
            && end
                .zip(self.expires)
                .is_some_and(|(return_on, expiry)| start < return_on && return_on < expiry)
    }

    pub fn other(self, buyer: u32) -> Option<Job> {
        self.best.into_iter().flatten().find(|j| j.buyer != buyer)
    }
}
