//! Reference rows from the input and the distinct spells present after hydration.
use crate::run::CensusRun;
use chrono::NaiveDate;
use core::transfers::loan::agreement::LoanTerms;
use core::{Player, SimulatorData};
use database::DatabaseLoader;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashSet};

pub struct OpeningLoans;

impl OpeningLoans {
    pub fn report(data: &SimulatorData, positions_only: bool) {
        let date = data.date.date();
        Self::report_starting_world(data);
        if positions_only {
            Self::report_positions(data);
            return;
        }
        let source = Self::source(date);
        Self::cohort("source", date, &source);
        Self::report_world(data, date, &source);
    }

    /// Record the hydrated primary positions, including generated players, before any market decision.
    fn report_positions(data: &SimulatorData) {
        let players = data
            .continents
            .iter()
            .flat_map(|c| &c.countries)
            .flat_map(|c| &c.clubs)
            .flat_map(|club| {
                club.teams
                    .iter()
                    .flat_map(|t| t.players.iter())
                    .chain(club.academy.players.iter())
            })
            .chain(data.free_agents.iter());
        let positions: BTreeMap<_, _> = players
            .map(|p| (p.id, p.position().position_group()))
            .collect();
        for (player, group) in positions {
            println!("opening_position player={player} group={group:?}");
        }
    }

    fn report_starting_world(data: &SimulatorData) {
        let mut clubs = Vec::new();
        let mut players = Vec::new();
        let roster = |player: &Player, team: u32| {
            (
                player.id,
                team,
                player.player_attributes.current_ability,
                player.player_attributes.potential_ability,
                player.owner_wage(),
            )
        };
        for country in data.continents.iter().flat_map(|c| &c.countries) {
            for club in &country.clubs {
                clubs.push((
                    country.id,
                    club.id,
                    club.finance.balance.balance,
                    club.finance
                        .transfer_budget
                        .as_ref()
                        .map(|b| b.amount.to_bits()),
                    club.finance
                        .wage_budget
                        .as_ref()
                        .map(|b| b.amount.to_bits()),
                ));
                for team in club.teams.iter() {
                    players.extend(team.players.iter().map(|p| roster(p, team.id)));
                }
            }
        }
        players.extend(data.free_agents.iter().map(|p| roster(p, 0)));
        clubs.sort_unstable();
        players.sort_unstable();
        let mut hash = Sha256::new();
        for club in &clubs {
            hash.update(format!("club {club:?}\n"));
        }
        for player in &players {
            hash.update(format!("player {player:?}\n"));
        }
        println!(
            "opening roster_and_budgets_sha256={} clubs={} players={}",
            CensusRun::hex(&hash.finalize()),
            clubs.len(),
            players.len()
        );
    }

    fn source(date: NaiveDate) -> BTreeMap<u32, (u32, u32, u8)> {
        let (clubs, players) = DatabaseLoader::source_clubs_and_players();
        let ids: HashSet<_> = clubs.iter().map(|c| c.id).collect();
        players
            .iter()
            .filter_map(|p| {
                let loan = p.loan.as_ref()?;
                (loan.expiration >= date
                    && p.club_id != loan.to_club_id
                    && ids.contains(&p.club_id)
                    && ids.contains(&loan.to_club_id))
                .then(|| {
                    (
                        p.id,
                        (p.club_id, loan.to_club_id, Self::age(p.birth_date, date)),
                    )
                })
            })
            .collect()
    }

    fn report_world(data: &SimulatorData, date: NaiveDate, source: &BTreeMap<u32, (u32, u32, u8)>) {
        let mut spells = BTreeMap::new();
        let mut excluded = BTreeMap::<&str, usize>::new();
        for country in data.continents.iter().flat_map(|c| &c.countries) {
            for club in &country.clubs {
                for p in club.teams.iter().flat_map(|team| team.players.iter()) {
                    if p.contract_loan.is_some() {
                        match Self::owner(data, p, club.id) {
                            Ok(owner) => {
                                spells
                                    .insert(p.id, (owner, club.id, Self::age(p.birth_date, date)));
                            }
                            Err(reason) => *excluded.entry(reason).or_default() += 1,
                        }
                    }
                }
            }
        }
        Self::cohort("imported", date, &spells);
        for (reason, count) in excluded {
            println!("opening loan excluded={reason} players={count}");
        }
        Self::compare_source(data, source, &spells);
        // Follow a fixed player in each age range through the actual parent reading.
        // Ordered identities keep the cases comparable between runs.
        for (low, high) in [(0, 21), (22, 23), (24, 29), (30, 34), (35, u8::MAX)] {
            if let Some((&id, &(owner, borrower, age))) = spells
                .iter()
                .find(|(_, (_, _, age))| (low..=high).contains(age))
                && let (Some(player), Some(parent)) = (data.player(id), data.club(owner))
            {
                let terms = LoanTerms::of(parent, player, date);
                println!(
                    "opening loan case date={date} player={id} age={age} owner={owner} borrower={borrower} parent_willingness={:.6} parent_open_to_talks={}",
                    terms.willingness.score,
                    terms.willingness.entertains()
                );
            }
        }
    }

    fn compare_source(
        data: &SimulatorData,
        source: &BTreeMap<u32, (u32, u32, u8)>,
        imported: &BTreeMap<u32, (u32, u32, u8)>,
    ) {
        let mut outside_world = 0;
        for (&id, &(owner, borrower, age)) in source {
            if imported.get(&id) == Some(&(owner, borrower, age)) {
                continue;
            }
            if data.club(owner).is_none() || data.club(borrower).is_none() {
                outside_world += 1;
                continue;
            }
            let roster_club = data.player_with_team(id).map(|(_, t)| t.club_id);
            println!(
                "opening loan source_difference player={id} owner={owner} borrower={borrower} roster_club={roster_club:?} imported={:?}",
                imported.get(&id)
            );
        }
        let imported_only = imported
            .keys()
            .filter(|id| !source.contains_key(id))
            .count();
        println!(
            "opening loan source_comparison source_outside_world={outside_world} imported_only={imported_only}"
        );
    }

    pub fn age(birth: NaiveDate, date: NaiveDate) -> u8 {
        date.years_since(birth).unwrap_or(0).min(u8::MAX as u32) as u8
    }

    pub fn owner(
        data: &SimulatorData,
        player: &Player,
        borrower: u32,
    ) -> Result<u32, &'static str> {
        let loan = player.contract_loan.as_ref().ok_or("missing-contract")?;
        let owner = loan.loan_from_club_id.ok_or("unrecorded-owner")?;
        if loan.expiration < data.date.date() {
            return Err("expired-before-opening");
        }
        if owner == borrower {
            return Err("same-club");
        }
        if data.club(owner).is_none() {
            return Err("owner-outside-world");
        }
        if loan.loan_to_club_id != Some(borrower) {
            return Err("borrower-roster-mismatch");
        }
        Ok(owner)
    }

    fn cohort(label: &str, date: NaiveDate, spells: &BTreeMap<u32, (u32, u32, u8)>) {
        let mut lenders = BTreeMap::<u32, usize>::new();
        let mut borrowers = BTreeMap::<u32, usize>::new();
        let mut digest = Sha256::new();
        for (&id, &(owner, borrower, age)) in spells {
            for key in [id, owner, borrower] {
                digest.update(key.to_le_bytes());
            }
            digest.update([age]);
            *lenders.entry(owner).or_default() += 1;
            *borrowers.entry(borrower).or_default() += 1;
        }
        let ages = |lo, hi| {
            spells
                .values()
                .filter(|(_, _, age)| (lo..=hi).contains(age))
                .count()
        };
        println!(
            "opening loan cohort={label} date={date} players={} age_le21={} age22_23={} age_ge24={} age_ge30={} age_ge35={} clubs_ge10_out={} clubs_ge5_in={} identities_sha256={}",
            spells.len(),
            ages(0, 21),
            ages(22, 23),
            ages(24, 255),
            ages(30, 255),
            ages(35, 255),
            lenders.values().filter(|&&n| n >= 10).count(),
            borrowers.values().filter(|&&n| n >= 5).count(),
            CensusRun::hex(&digest.finalize())
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shipped_reference_joins_both_clubs_and_counts_completed_birthdays() {
        let opening = NaiveDate::from_ymd_opt(2026, 8, 1).unwrap();
        let source = OpeningLoans::source(opening);
        let ages = |lo, hi| {
            source
                .values()
                .filter(|(_, _, age)| (lo..=hi).contains(age))
                .count()
        };
        assert_eq!(source.len(), 4003);
        assert_eq!(
            [
                ages(0, 21),
                ages(22, 23),
                ages(24, 255),
                ages(30, 255),
                ages(35, 255)
            ],
            [1665, 869, 1469, 232, 16]
        );
    }
}
