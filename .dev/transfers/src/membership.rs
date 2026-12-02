use chrono::{Datelike, NaiveDate};
use core::transfers::deal::TransferType;
use core::{Player, SimulatorData};
use std::collections::{BTreeMap, HashMap, HashSet};

#[derive(Clone, Copy, PartialEq, Eq)]
struct Member {
    club: u32,
    country: u32,
    nationality: u32,
    parent: Option<u32>,
    due: Option<NaiveDate>,
    main: bool,
    measured: bool,
    academy: bool,
}

impl Member {
    fn new(p: &Player, club: u32, country: u32, main: bool, measured: bool, academy: bool) -> Self {
        Self {
            club,
            country,
            nationality: p.country_id,
            parent: p.parent_club_id(),
            due: p.contract_loan.as_ref().map(|loan| loan.expiration),
            main,
            measured,
            academy,
        }
    }

    fn population(self) -> Option<(u32, bool)> {
        self.measured
            .then_some((self.country, self.nationality != self.country))
    }
}

#[derive(Default, Debug, PartialEq)]
struct Headcount {
    total: i32,
    foreign: i32,
}

impl Headcount {
    fn add(&mut self, foreign: bool, n: i32) {
        self.total += n;
        self.foreign += i32::from(foreign) * n;
    }
}

pub(super) struct DivisionMembership {
    previous: HashMap<u32, Member>,
    opening: BTreeMap<u32, Headcount>,
    flows: BTreeMap<(u32, &'static str, i32), Headcount>,
}

impl DivisionMembership {
    pub fn at_opening(data: &SimulatorData) -> Self {
        let previous = Self::snapshot(data);
        Self {
            opening: Self::counts(&previous),
            previous,
            flows: BTreeMap::new(),
        }
    }

    fn snapshot(data: &SimulatorData) -> HashMap<u32, Member> {
        let mut players = HashMap::new();
        for country in data.continents.iter().flat_map(|c| &c.countries) {
            let league = country
                .leagues
                .leagues
                .iter()
                .max_by_key(|l| l.reputation)
                .map(|l| l.id);
            for club in &country.clubs {
                let main = club.teams.main().map(|t| t.id);
                for team in club.teams.iter() {
                    let measured =
                        Some(team.id) == main && league.is_some() && team.league_id == league;
                    for p in team.players.iter() {
                        players.insert(
                            p.id,
                            Member::new(
                                p,
                                club.id,
                                country.id,
                                Some(team.id) == main,
                                measured,
                                false,
                            ),
                        );
                    }
                }
                for p in club.academy.players.iter() {
                    players
                        .entry(p.id)
                        .or_insert_with(|| Member::new(p, club.id, country.id, false, false, true));
                }
            }
        }
        players
    }

    fn counts(members: &HashMap<u32, Member>) -> BTreeMap<u32, Headcount> {
        let mut totals: BTreeMap<u32, Headcount> = BTreeMap::new();
        for (country, foreign) in members.values().filter_map(|m| m.population()) {
            totals.entry(country).or_default().add(foreign, 1);
        }
        totals
    }

    pub fn observe(&mut self, data: &SimulatorData, day: NaiveDate) {
        let now = Self::snapshot(data);
        if day.day() == 1 || day.day() >= 28 {
            for (&player, m) in &now {
                if let Some(due) = m.due.filter(|due| *due <= day) {
                    log::debug!(target: "recruitment_census",
                        "unresolved_loan day={day} player={player} borrower={} owner={} due={due}",
                        m.club, m.parent.unwrap_or(0));
                }
            }
        }
        let mut moves = HashMap::new();
        let mut retired = HashSet::new();
        for country in data.continents.iter().flat_map(|c| &c.countries) {
            for row in country
                .transfer_market
                .transfer_history
                .iter()
                .rev()
                .take_while(|r| r.transfer_date >= day)
            {
                if row.transfer_date != day {
                    continue;
                }
                let reason = match &row.transfer_type {
                    _ if row.to_club_id == 0 => "release",
                    _ if row.reason.key.starts_with("signing_reason_academy_") => "academy",
                    TransferType::Free => "free",
                    TransferType::Permanent => "permanent",
                    TransferType::Loan(_) => "loan",
                };
                moves.insert((row.player_id, row.to_club_id, true), reason);
                moves.insert((row.player_id, row.from_club_id, false), reason);
            }
            retired.extend(country.retired_players.iter().map(|p| p.id));
        }
        let old = std::mem::replace(&mut self.previous, now);
        for id in old
            .keys()
            .chain(self.previous.keys().filter(|id| !old.contains_key(id)))
        {
            let before = old.get(id).copied();
            let after = self.previous.get(id).copied();
            if before == after {
                continue;
            }
            let spell = |m: Member| m.due.map(|due| (m.club, m.parent.unwrap_or(0), due));
            if before.and_then(spell) != after.and_then(spell)
                && let Some((borrower, owner, due)) = before.and_then(spell)
            {
                log::debug!(target: "recruitment_census",
                    "spell_closed day={day} player={id} borrower={borrower} owner={owner} due={due} destination={}",
                    after.map_or(0, |m| m.club));
            }
            if before.map(|m| m.club) != after.map(|m| m.club) {
                log::debug!(target: "recruitment_census",
                    "placement day={day} player={id} club={}", after.map_or(0, |m| m.club));
            }
            if before.and_then(Member::population) == after.and_then(Member::population) {
                continue;
            }
            for (here, other, sign) in [(before, after, -1), (after, before, 1)] {
                let Some(member) = here.filter(|m| m.measured) else {
                    continue;
                };
                let movement = moves.get(&(*id, member.club, sign == 1)).copied();
                let cause =
                    Self::cause(member, other, movement, before, after, retired.contains(id));
                let foreign = member.nationality != member.country;
                self.flows
                    .entry((member.country, cause, sign))
                    .or_default()
                    .add(foreign, sign);
                log::debug!(target: "recruitment_census",
                    "membership day={day} player={id} association={} club={} foreign={foreign} sign={sign} cause={cause}",
                    member.country, member.club);
            }
        }
    }

    fn cause(
        member: Member,
        other: Option<Member>,
        movement: Option<&'static str>,
        before: Option<Member>,
        after: Option<Member>,
        retired: bool,
    ) -> &'static str {
        if let Some(reason) = movement {
            return reason;
        }
        if before.is_some_and(|m| m.due.is_some())
            && before.map(|m| m.club) != after.map(|m| m.club)
        {
            return "loan_return";
        }
        if retired {
            return "retirement";
        }
        if before.is_none_or(|m| m.academy) && after.is_some() {
            return "academy";
        }
        if let Some(other) = other.filter(|m| m.club == member.club) {
            return if other.main && member.main {
                "division"
            } else {
                "squad"
            };
        }
        "unclassified"
    }

    pub fn report(&self, data: &SimulatorData) {
        let totals = Self::counts(&self.previous);
        let mut contracted = 0;
        let mut listed = 0;
        let mut youth = 0;
        for country in data.continents.iter().flat_map(|c| &c.countries) {
            for team in country.clubs.iter().flat_map(|c| c.teams.iter()) {
                for player in team.players.iter() {
                    youth += usize::from(team.team_type.is_youth());
                    if let Some(contract) = &player.contract {
                        contracted += 1;
                        listed += usize::from(contract.is_transfer_listed);
                    }
                }
            }
        }
        let external = data.external_registrations.players.len();
        for (&player, m) in &self.previous {
            if let Some(due) = m.due
                && m.parent
                    .is_none_or(|id| data.find_club_main_team(id).is_none())
            {
                println!(
                    "outside_loan day={} player={player} borrower={} owner={} due={due}",
                    data.date.date(),
                    m.club,
                    m.parent.unwrap_or(0)
                );
            }
        }
        for (&player, r) in &data.external_registrations.players {
            println!(
                "outside_employment day={} player={player} owner={} expiry={:?}",
                data.date.date(),
                r.owner.unwrap_or(0),
                r.player.contract.as_ref().map(|c| c.expiration)
            );
        }
        println!(
            "registration_inventory day={} contracted={contracted} flagged={listed} youth={youth} outside={external}",
            data.date.date()
        );
        for country in data.continents.iter().flat_map(|c| &c.countries) {
            let profile = data.market_map.profile(country.id).foreign_share;
            if profile <= 0.0 {
                continue;
            }
            let Some(actual) = totals.get(&country.id) else {
                continue;
            };
            let mut closed = Headcount::default();
            if let Some(start) = self.opening.get(&country.id) {
                closed.total = start.total;
                closed.foreign = start.foreign;
            }
            for (&(id, cause, sign), n) in &self.flows {
                if id == country.id {
                    closed.total += n.total;
                    closed.foreign += n.foreign;
                    println!(
                        "division_flow day={} country={} cause={cause} sign={sign} total={} foreign={}",
                        data.date.date(),
                        country.code,
                        n.total,
                        n.foreign
                    );
                }
            }
            assert_eq!(&closed, actual, "division account for {}", country.code);
            println!(
                "division day={} country={} total={} foreign={} actual={:.5} profile={profile:.5}",
                data.date.date(),
                country.code,
                actual.total,
                actual.foreign,
                actual.foreign as f32 / actual.total as f32
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_foreign_national_enters_from_the_same_association_by_transfer_or_promotion() {
        let lower = Member {
            club: 15,
            country: 2,
            nationality: 7,
            parent: None,
            due: None,
            main: true,
            measured: false,
            academy: false,
        };
        let promoted = Member {
            measured: true,
            ..lower
        };
        let bought = Member {
            club: 24,
            ..promoted
        };
        for (arriving, movement, expected) in [
            (bought, Some("permanent"), "permanent"),
            (promoted, None, "division"),
        ] {
            assert_eq!(lower.country, arriving.country);
            assert_eq!(
                DivisionMembership::cause(
                    arriving,
                    Some(lower),
                    movement,
                    Some(lower),
                    Some(arriving),
                    false
                ),
                expected
            );
            let before = DivisionMembership::counts(&HashMap::from([(8, lower)]));
            let after = DivisionMembership::counts(&HashMap::from([(8, arriving)]));
            assert!(before.is_empty());
            assert_eq!(
                after[&2],
                Headcount {
                    total: 1,
                    foreign: 1
                }
            );
        }
    }
}
