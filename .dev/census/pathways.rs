//! Read the same market and career episodes in both censuses, starting at world opening.
#[path = "clubs.rs"]
mod clubs;
#[path = "contacts.rs"]
mod contacts;
#[path = "ownership.rs"]
mod ownership;
#[path = "recruitment.rs"]
mod recruitment;
#[path = "speakers.rs"]
mod speakers;
#[path = "spells.rs"]
mod spells;
use crate::opening::OpeningLoans;
use chrono::NaiveDate;
use clubs::ClubSeasons;
use contacts::ContactCensus;
use core::club::board::mandate::MandatePurpose;
use core::club::staff::perception::PotentialEstimator;
use core::transfers::deal::{
    CompletedTransfer, NegotiationRejectionReason, TransferNegotiation, TransferType,
};
use core::{ClubLevelAnchor, Player, PlayerStatusType, SimulationResult, SimulatorData, TeamType};
use ownership::OwnershipBook;
use spells::Spells;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

const FOLLOW_PER_COHORT: usize = 40;

/// Each country's retirement register is appended to by the normal world tick.
#[derive(Default)]
pub struct RetirementWatch {
    cursors: HashMap<u32, usize>,
}

impl RetirementWatch {
    pub fn new_since<'a>(&mut self, data: &'a SimulatorData) -> Vec<&'a Player> {
        let mut retired = Vec::new();
        for country in data.continents.iter().flat_map(|c| &c.countries) {
            let players = &country.retired_players;
            let cursor = self.cursors.entry(country.id).or_default();
            if *cursor > players.len() {
                *cursor = 0;
            }
            retired.extend((*cursor..players.len()).filter_map(|slot| players.get(slot)));
            *cursor = players.len();
        }
        retired
    }
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
enum Cohort {
    ImportedLoan,
    GeneratedLoan,
    BoughtProspect,
    AcademyGraduate,
    ModestCeilingYouth,
    Established,
    Veteran,
}

impl Cohort {
    const ALL: [Self; 7] = [
        Self::ImportedLoan,
        Self::GeneratedLoan,
        Self::BoughtProspect,
        Self::AcademyGraduate,
        Self::ModestCeilingYouth,
        Self::Established,
        Self::Veteran,
    ];

    fn arrival(row: &CompletedTransfer, player: Option<&Player>) -> Option<Self> {
        match row.transfer_type {
            TransferType::Loan(_) => Some(Self::GeneratedLoan),
            TransferType::Free
                if matches!(
                    row.reason.key.as_str(),
                    "signing_reason_academy_emergency_callup" | "signing_reason_academy_graduation"
                ) =>
            {
                Some(Self::AcademyGraduate)
            }
            TransferType::Permanent
                if row.fee.amount > 0.0
                    && player.and_then(Player::mandate).is_some_and(|m| {
                        matches!(
                            m.purpose,
                            MandatePurpose::Prospect | MandatePurpose::Heir { .. }
                        )
                    }) =>
            {
                Some(Self::BoughtProspect)
            }
            _ => None,
        }
    }

    fn stage(p: &Player, date: NaiveDate) -> Option<Self> {
        match OpeningLoans::age(p.birth_date, date) {
            30.. => Some(Self::Veteran),
            24..=29 => Some(Self::Established),
            0..=23
                if PotentialEstimator::observable_ceiling(p, date)
                    .saturating_sub(PotentialEstimator::visible_ability(p))
                    <= ClubLevelAnchor::REGULAR_BAND as u8 =>
            {
                Some(Self::ModestCeilingYouth)
            }
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Location {
    Club {
        owner: u32,
        borrower: Option<u32>,
        main: bool,
    },
    Free,
    Retired,
    Unknown,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Reading {
    location: Location,
    role: Option<&'static str>,
    promised_role: Option<&'static str>,
    promised_share_basis_points: Option<u16>,
    appearances_clause: Option<u16>,
    eligible: u16,
    starts: u16,
    appearances: u16,
    minutes: u32,
    morale: i16,
    requests_move: bool,
}

impl Reading {
    fn of(p: &Player, location: Location) -> Self {
        let contract = p.contract_loan.as_ref().or(p.contract.as_ref());
        let usage = &p.happiness;
        Self {
            location,
            role: contract
                .map(|c| c.squad_status.i18n_key())
                .filter(|s| !s.is_empty()),
            promised_role: contract
                .and_then(|c| c.promised_squad_status.as_ref())
                .map(|(role, _)| role.i18n_key()),
            appearances_clause: p
                .contract_loan
                .as_ref()
                .and_then(|c| c.loan_min_appearances),
            eligible: usage.eligible_official_matches_since_join,
            promised_share_basis_points: p
                .contract_loan
                .as_ref()
                .and_then(|loan| loan.loan_playing_time.as_ref())
                .map(|role| (role.share * 10_000.0).round() as u16),
            starts: usage.starts_since_join,
            appearances: usage
                .starts_since_join
                .saturating_add(usage.sub_apps_since_join),
            minutes: usage.official_minutes_since_join,
            morale: usage.morale.round() as i16,
            requests_move: p.statuses.has(PlayerStatusType::Req),
        }
    }

    fn owner(&self) -> Option<u32> {
        if let Location::Club { owner, .. } = self.location {
            Some(owner)
        } else {
            None
        }
    }

    fn playing_regularly(&self) -> Option<bool> {
        match self.location {
            Location::Club { main: false, .. } => Some(false),
            Location::Club { main: true, .. } if self.eligible > 0 => {
                Some(self.minutes * 2 >= u32::from(self.eligible) * 90)
            }
            _ => None,
        }
    }
}

#[derive(Default)]
struct Followed {
    last: Option<Reading>,
    free_days: u32,
    returns: u32,
    since_return: Option<u32>,
    home_minutes: u32,
    last_date: Option<NaiveDate>,
    enrolled: Option<NaiveDate>,
    last_main_football: Option<NaiveDate>,
    longest_dry_spell: i64,
    returned_on: Option<NaiveDate>,
    days_to_regular: Vec<i64>,
    days_to_next_permanent: Option<i64>,
    first_regular_in_spell: bool,
}

impl Followed {
    fn observe(&mut self, date: NaiveDate, reading: Reading) -> bool {
        if self.last_date == Some(date) && self.last.as_ref() == Some(&reading) {
            return false;
        }
        self.enrolled.get_or_insert(date);
        if reading.location != Location::Retired
            && let Some(last) = self.last_main_football.or(self.enrolled)
        {
            self.longest_dry_spell = self.longest_dry_spell.max((date - last).num_days());
        }
        if let (Some(previous), Some(last_day)) = (&self.last, self.last_date) {
            if previous.location == Location::Free {
                self.free_days += (date - last_day).num_days().max(0) as u32;
            }
            if let Location::Club {
                owner,
                borrower: Some(_),
                ..
            } = previous.location
                && matches!(reading.location, Location::Club { owner: now, borrower: None, .. } if now == owner)
            {
                self.returns += 1;
                self.since_return = Some(owner);
                self.returned_on = Some(date);
                self.first_regular_in_spell = false;
            } else if previous.location != reading.location && previous.owner() != reading.owner() {
                self.since_return = None;
                self.returned_on = None;
            }
        }
        if !self.first_regular_in_spell
            && let Some(start) = self.returned_on
            && matches!(
                reading.location,
                Location::Club {
                    main: true,
                    borrower: None,
                    ..
                }
            )
            && reading.eligible >= 4
            && reading.playing_regularly() == Some(true)
        {
            self.days_to_regular.push((date - start).num_days());
            self.first_regular_in_spell = true;
        }
        let changed = self.last.as_ref() != Some(&reading);
        self.last_date = Some(date);
        self.last = Some(reading);
        changed
    }
}

type Registration = (NaiveDate, u32, u32, u32, &'static str);

#[derive(Default)]
pub struct PathwayCensus {
    clubs: ClubSeasons,
    contacts: ContactCensus,
    ownership: OwnershipBook,
    spells: Spells,
    eligible: BTreeMap<Cohort, BTreeSet<u32>>,
    sample: BTreeMap<Cohort, Vec<u32>>,
    players: BTreeMap<u32, Followed>,
    history_cursors: HashMap<u32, usize>,
    retirements: RetirementWatch,
    moves: HashSet<Registration>,
    refusals: HashSet<(u32, u32, NaiveDate)>,
    negotiators: HashMap<(u32, u32, NaiveDate), Option<u32>>,
    fees: HashMap<(u32, u32), f64>,
    loan_flows: BTreeMap<(u16, u32), (usize, usize)>,
}

impl PathwayCensus {
    pub fn at_opening(data: &SimulatorData) -> Self {
        let date = data.date.date();
        let mut census = Self::default();
        census.clubs.observe(data, date);
        let mut candidates = Vec::new();
        for country in data.continents.iter().flat_map(|c| &c.countries) {
            census.contacts.listings(data, country, date);
            census
                .retirements
                .cursors
                .insert(country.id, country.retired_players.len());
            census
                .history_cursors
                .insert(country.id, country.transfer_market.transfer_history.len());
            for club in &country.clubs {
                for player in club.teams.iter().flat_map(|t| t.players.iter()) {
                    if player.is_on_loan() && OpeningLoans::owner(data, player, club.id).is_ok() {
                        candidates.push((Cohort::ImportedLoan, player.id));
                        if let Some(loan) = &player.contract_loan
                            && let Some(parent) = loan.loan_from_club_id
                        {
                            census.spells.start(
                                player.id,
                                parent,
                                club.id,
                                census.clubs.year(club.id),
                                loan.started,
                                true,
                            );
                        }
                    }
                    if let Some(stage) = Cohort::stage(player, date) {
                        candidates.push((stage, player.id));
                    }
                }
            }
        }
        for p in &data.free_agents {
            if let Some(stage) = Cohort::stage(p, date) {
                candidates.push((stage, p.id));
            }
        }
        // Mix ids so a cohort does not consist of the first club in export order.
        candidates.sort_unstable_by_key(|&(cohort, id)| (cohort, id.wrapping_mul(2_654_435_761)));
        for (cohort, id) in candidates {
            census.enrol(cohort, id, date);
        }
        census.read_players(data, date);
        census.spells.observe(data, date);
        census
    }

    fn enrol(&mut self, cohort: Cohort, id: u32, date: NaiveDate) {
        if self.eligible.entry(cohort).or_default().insert(id) {
            let group = self.sample.entry(cohort).or_default();
            if group.len() < FOLLOW_PER_COHORT {
                group.push(id);
                self.players.entry(id).or_default();
                println!("pathway enrol date={date} player={id} cohort={cohort:?}");
            }
        }
    }

    pub fn observe(&mut self, data: &SimulatorData, date: NaiveDate, result: &SimulationResult) {
        // The match precedes today's transfer drains. Credit the XI he played
        // for even when the day's final roster already shows his next club.
        self.clubs.observe(data, date);
        self.ownership.payday(date);
        // Index this day's public names before reading any cross-border talks
        // against them. Country iteration order must not conceal a foreign bid.
        self.contacts.begin_day();
        for country in data.continents.iter().flat_map(|c| &c.countries) {
            self.contacts.listings(data, country, date);
        }
        for country in data.continents.iter().flat_map(|c| &c.countries) {
            self.contacts.pre_contract_contacts(data, country);
        }
        self.on_fixtures(data, date, result);
        for player in self.retirements.new_since(data) {
            println!(
                "pathway retirement date={date} player={} age={} followed={}",
                player.id,
                OpeningLoans::age(player.birth_date, date),
                self.players.contains_key(&player.id)
            );
        }
        for country in data.continents.iter().flat_map(|c| &c.countries) {
            let history = &country.transfer_market.transfer_history;
            let cursor = self
                .history_cursors
                .insert(country.id, history.len())
                .unwrap_or(0);
            for row in &history[if cursor <= history.len() { cursor } else { 0 }..] {
                self.on_move(data, row);
            }
        }
        for country in data.continents.iter().flat_map(|c| &c.countries) {
            for n in country.transfer_market.negotiations.values() {
                self.contacts.observe(data, country, n);
                let key = (country.id, n.id, n.created_date);
                if self.negotiators.insert(key, n.negotiator_staff_id)
                    != Some(n.negotiator_staff_id)
                {
                    println!(
                        "pathway negotiation date={date} opened={} player={} age={} country={} negotiation={} seller={} bidder={} negotiator={:?} reason={} recruitment_manager={:?}",
                        n.created_date,
                        n.player_id,
                        n.player_age,
                        country.id,
                        n.id,
                        n.selling_club_id,
                        n.buying_club_id,
                        n.negotiator_staff_id,
                        n.reason.key,
                        n.current_offer
                            .personal_terms
                            .as_ref()
                            .and_then(|t| t.pitch.as_ref())
                            .map(|p| p.manager_id)
                    );
                }
                if self.new_player_refusal(country.id, n) {
                    println!(
                        "pathway refusal date={date} player={} negotiation_country={} negotiation={} owner={} bidder={} reason={:?} negotiator={:?} recruitment_manager={:?}",
                        n.player_id,
                        country.id,
                        n.id,
                        n.selling_club_id,
                        n.buying_club_id,
                        n.rejection_reason,
                        n.negotiator_staff_id,
                        n.current_offer
                            .personal_terms
                            .as_ref()
                            .and_then(|t| t.pitch.as_ref())
                            .map(|p| p.manager_id)
                    );
                }
            }
        }
        self.read_players(data, date);
        self.contacts.observe_promises(data, date);
        self.spells.observe(data, date);
        self.ownership.settlements(data, date, &self.players);
    }

    fn new_player_refusal(&mut self, country: u32, n: &TransferNegotiation) -> bool {
        matches!(
            n.rejection_reason,
            Some(
                NegotiationRejectionReason::PlayerRejectedPersonalTerms
                    | NegotiationRejectionReason::SalaryDemandsUnmet
            )
        ) && self.refusals.insert((country, n.id, n.created_date))
    }

    fn on_fixtures(&mut self, data: &SimulatorData, date: NaiveDate, result: &SimulationResult) {
        for fixture in result.match_results.iter().filter(|m| !m.friendly) {
            let Some(details) = &fixture.details else {
                continue;
            };
            for side in [&details.left_team_players, &details.right_team_players] {
                let Some(team) = data
                    .team(side.team_id)
                    .filter(|t| t.team_type == TeamType::Main)
                else {
                    continue;
                };
                for id in side.main.iter().chain(&side.substitutes_used) {
                    if let Some(stats) = details.player_stats.get(id) {
                        self.spells.home_minutes(
                            *id,
                            team.club_id,
                            u32::from(stats.minutes_played),
                        );
                    }
                    if let Some(story) = self.players.get_mut(id)
                        && let Some(stats) = details.player_stats.get(id)
                        && stats.minutes_played > 0
                    {
                        story.last_main_football = Some(date);
                        if story.since_return == Some(team.club_id) {
                            story.home_minutes += u32::from(stats.minutes_played);
                            self.ownership.integrated(
                                *id,
                                team.club_id,
                                u32::from(stats.minutes_played),
                            );
                        }
                    }
                }
            }
        }
    }

    pub fn reconcile_registrations(&self, data: &SimulatorData) {
        let mut history = HashSet::new();
        let mut rows = 0;
        for row in data
            .continents
            .iter()
            .flat_map(|c| &c.countries)
            .flat_map(|c| &c.transfer_market.transfer_history)
        {
            rows += 1;
            history.insert(Self::registration(row));
        }
        let missing = history.difference(&self.moves).count();
        let extra = self.moves.difference(&history).count();
        println!(
            "registration_reconciliation daily={} history={} missing={missing} extra={extra} rows={rows}",
            self.moves.len(),
            history.len()
        );
        assert_eq!(
            (missing, extra),
            (0, 0),
            "daily and final registration identities"
        );
    }

    fn registration(row: &CompletedTransfer) -> Registration {
        let kind = match row.transfer_type {
            TransferType::Permanent => "permanent",
            TransferType::Free => "free",
            TransferType::Loan(_) => "loan",
        };
        (
            row.transfer_date,
            row.player_id,
            row.from_club_id,
            row.to_club_id,
            kind,
        )
    }

    fn on_move(&mut self, data: &SimulatorData, row: &CompletedTransfer) {
        let identity = Self::registration(row);
        if !self.moves.insert(identity) {
            return;
        }
        let (_, _, _, _, kind) = identity;
        let player = data.player(row.player_id);
        log::debug!(target: "recruitment_census",
            "registration day={} player={} kind={kind} seller={} buyer={} fee={} reason={} development={}",
            row.transfer_date, row.player_id, row.from_club_id, row.to_club_id,
            row.fee.amount, row.reason.key,
            Cohort::arrival(row, player) == Some(Cohort::BoughtProspect));
        self.contacts.moved(row);
        self.clubs
            .moved(row.from_club_id, row.to_club_id, &row.transfer_type);
        if let Some(cohort) = Cohort::arrival(row, player) {
            self.enrol(cohort, row.player_id, row.transfer_date);
        }
        if let Some(stage) = player.and_then(|p| Cohort::stage(p, row.transfer_date)) {
            self.enrol(stage, row.player_id, row.transfer_date);
        }
        if matches!(row.transfer_type, TransferType::Loan(_)) {
            self.spells.start(
                row.player_id,
                row.from_club_id,
                row.to_club_id,
                self.clubs.year(row.to_club_id),
                Some(row.transfer_date),
                false,
            );
            self.loan_flows
                .entry((row.season_year, row.from_club_id))
                .or_default()
                .1 += 1;
            self.loan_flows
                .entry((row.season_year, row.to_club_id))
                .or_default()
                .0 += 1;
        } else if row.to_club_id != 0 {
            self.fees
                .insert((row.player_id, row.to_club_id), row.fee.amount);
        }
        if self.players.contains_key(&row.player_id) {
            self.ownership.moved(data, row);
            if !matches!(row.transfer_type, TransferType::Loan(_))
                && row.to_club_id != 0
                && row.from_club_id != row.to_club_id
                && let Some(story) = self.players.get_mut(&row.player_id)
                && let Some(days) = story
                    .enrolled
                    .map(|start| (row.transfer_date - start).num_days())
                && days > 0
            {
                story.days_to_next_permanent.get_or_insert(days);
            }
            println!(
                "pathway move date={} player={} kind={kind} from={} to={} fee={} reason={}",
                row.transfer_date,
                row.player_id,
                row.from_club_id,
                row.to_club_id,
                row.fee.amount,
                row.reason.key
            );
        }
    }

    fn read_players(&mut self, data: &SimulatorData, date: NaiveDate) {
        for (&id, story) in &mut self.players {
            if story
                .last
                .as_ref()
                .is_some_and(|r| r.location == Location::Retired)
            {
                continue;
            }
            let (p, location) = if let Some(p) = data.free_agents.find(id) {
                (p, Location::Free)
            } else if let Some((p, team)) = data.player_with_team(id) {
                (
                    p,
                    Location::Club {
                        owner: p.parent_club_id().unwrap_or(team.club_id),
                        borrower: p.is_on_loan().then_some(team.club_id),
                        main: team.team_type == TeamType::Main,
                    },
                )
            } else if let Some(p) = data.retired_player(id) {
                (p, Location::Retired)
            } else if let Some(p) = data.player(id) {
                (p, Location::Unknown)
            } else {
                continue;
            };
            let reading = Reading::of(p, location);
            self.ownership.player(p, reading.owner(), date);
            let fee = reading
                .owner()
                .and_then(|club| self.fees.get(&(id, club)).copied());
            if story.observe(date, reading) {
                let level = PotentialEstimator::visible_ability(p);
                let ceiling = PotentialEstimator::observable_ceiling(p, date);
                println!(
                    "pathway reading date={date} player={id} age={} acquisition_fee={fee:?} level={level} assessed_ceiling={ceiling} {:?} parent_verdict={:?}",
                    OpeningLoans::age(p.birth_date, date),
                    story.last.as_ref().unwrap(),
                    p.plan().and_then(|plan| plan.last_verdict)
                );
            }
        }
    }

    pub fn report(&self) {
        self.clubs.report();
        self.contacts.report(&self.clubs);
        self.ownership.report();
        self.spells.report();
        for cohort in Cohort::ALL {
            let ids = self.sample.get(&cohort).map_or(&[][..], Vec::as_slice);
            let stories = || ids.iter().filter_map(|id| self.players.get(id));
            let retired = stories()
                .filter(|s| {
                    s.last
                        .as_ref()
                        .is_some_and(|r| r.location == Location::Retired)
                })
                .count();
            let roles = || stories().filter_map(|s| s.last.as_ref()?.playing_regularly());
            let assessed = roles().count();
            let regular = roles().filter(|&r| r).count();
            let mut longest: Vec<_> = stories().map(|s| s.longest_dry_spell).collect();
            longest.sort_unstable();
            let mut waits: Vec<_> = stories()
                .flat_map(|s| s.days_to_regular.iter().copied())
                .collect();
            waits.sort_unstable();
            let mut permanent: Vec<_> =
                stories().filter_map(|s| s.days_to_next_permanent).collect();
            permanent.sort_unstable();
            println!(
                "pathway time-to-football cohort={cohort:?} sampled={} median_longest_days_without_senior_minutes={:?} regular_after_return_spells={} returned_spells={} median_days_to_half_minutes_over_four_eligible={:?} subsequent_permanent_moves={} median_days_from_enrolment_to_next_permanent={:?}",
                longest.len(),
                longest.get(longest.len() / 2),
                waits.len(),
                stories().map(|s| s.returns).sum::<u32>(),
                waits.get(waits.len() / 2),
                permanent.len(),
                permanent.get(permanent.len() / 2)
            );
            println!(
                "pathway cohort={cohort:?} followed={} eligible={} regular={regular} fringe_or_reserve={} usage_assessed={assessed} returned_spells={} home_minutes_after_return={} free_agent_days={} retired={} still_observed={}",
                ids.len(),
                self.eligible.get(&cohort).map_or(0, BTreeSet::len),
                assessed - regular,
                stories().map(|s| s.returns).sum::<u32>(),
                stories().map(|s| s.home_minutes).sum::<u32>(),
                stories().map(|s| s.free_days).sum::<u32>(),
                retired,
                ids.len() - retired
            );
        }
        for (&(season, club), &(incoming, outgoing)) in &self.loan_flows {
            println!(
                "pathway generated loans season={season} club={club} in={incoming} out={outgoing}"
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::GlobalCompetitions;
    use core::shared::{Currency, CurrencyValue};
    use core::transfers::deal::TransferOffer;

    struct Fixture;

    impl Fixture {
        fn day(day: u32) -> NaiveDate {
            NaiveDate::from_ymd_opt(2026, 8, day).unwrap()
        }

        fn reading(location: Location) -> Reading {
            Reading {
                location,
                role: None,
                promised_role: None,
                promised_share_basis_points: None,
                appearances_clause: None,
                eligible: 0,
                starts: 0,
                appearances: 0,
                minutes: 0,
                morale: 50,
                requests_move: false,
            }
        }

        fn transfer(
            from: u32,
            to: u32,
            day: u32,
            price: f64,
            kind: TransferType,
        ) -> CompletedTransfer {
            CompletedTransfer::new(
                99,
                String::new(),
                from,
                0,
                String::new(),
                to,
                String::new(),
                Self::day(day),
                CurrencyValue::new(price, Currency::Usd),
                kind,
            )
        }
    }

    #[test]
    fn a_refusal_is_one_episode_even_if_negotiations_are_read_again() {
        let mut n = TransferNegotiation::new(
            8,
            99,
            0,
            12,
            34,
            TransferOffer::default(),
            Fixture::day(1),
            0.3,
            0.5,
            26,
            0.5,
        );
        let mut census = PathwayCensus::default();
        n.counter_offer(TransferOffer::default());
        assert!(!census.new_player_refusal(1, &n));
        n.reject_with_reason(NegotiationRejectionReason::PlayerRejectedPersonalTerms);
        assert!(census.new_player_refusal(1, &n));
        assert!(!census.new_player_refusal(1, &n));
        assert!(census.moves.is_empty());
        assert!(n.negotiator_staff_id.is_none());
    }

    #[test]
    fn a_purchase_and_subsequent_loan_keep_one_acquisition_cost_and_two_moves() {
        let data = SimulatorData::new(
            Fixture::day(1).and_hms_opt(0, 0, 0).unwrap(),
            Vec::new(),
            GlobalCompetitions::new(Vec::new()),
        );
        let mut census = PathwayCensus::default();
        let bought = Fixture::transfer(12, 34, 4, 760_000.0, TransferType::Permanent);
        let loaned = Fixture::transfer(34, 56, 9, 88_000.0, TransferType::Loan(Fixture::day(31)));
        for row in [&bought, &loaned, &bought, &loaned] {
            census.on_move(&data, row);
        }
        assert_eq!(census.moves.len(), 2);
        assert_eq!(census.fees.get(&(99, 34)), Some(&760_000.0));
        assert!(!census.fees.contains_key(&(99, 56)));
        assert_eq!(
            census.loan_flows.get(&(loaned.season_year, 56)),
            Some(&(1, 0))
        );
    }

    #[test]
    fn a_second_move_return_and_retirement_have_separate_readings() {
        let mut story = Followed::default();
        let club = |owner, borrower| {
            Fixture::reading(Location::Club {
                owner,
                borrower,
                main: true,
            })
        };
        assert!(story.observe(Fixture::day(1), club(10, Some(20))));
        assert!(story.observe(Fixture::day(2), club(10, None)));
        assert_eq!(story.returns, 1);
        assert_eq!(story.home_minutes, 0);
        assert!(story.observe(Fixture::day(3), club(30, None)));
        assert!(story.observe(Fixture::day(4), Fixture::reading(Location::Free)));
        assert!(!story.observe(Fixture::day(5), Fixture::reading(Location::Free)));
        assert!(story.observe(Fixture::day(6), Fixture::reading(Location::Retired)));
        assert_eq!(story.free_days, 2);
        assert_eq!(story.since_return, None);
        assert!(!story.observe(Fixture::day(6), Fixture::reading(Location::Retired)));
        assert_eq!(story.last.unwrap().location, Location::Retired);
    }
}
