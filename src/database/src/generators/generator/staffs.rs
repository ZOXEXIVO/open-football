use crate::generators::StaffGenerator;
use core::club::staff::StaffTitle;
use core::transfers::ScoutingRegion;
use core::utils::IntegerUtils;
use core::{RegionFamiliarity, Staff, StaffKnowledge, StaffPosition, TeamType};

use super::DatabaseGenerator;

impl DatabaseGenerator {
    pub(super) fn generate_staffs(
        staff_generator: &StaffGenerator,
        seed: &ScoutMarketSeed<'_>,
        team_reputation: u16,
        team_type: &TeamType,
        mut staffs: Vec<Staff>,
    ) -> Vec<Staff> {
        // Keep every real appointment, even above the normal headcount.
        // Each position is requested once, so only its vacancies are minted.
        let mut fill = |position: StaffPosition, target: usize| {
            let present = staffs
                .iter()
                .filter(|s| s.contract.as_ref().is_some_and(|c| c.position == position))
                .count();
            for _ in present..target {
                staffs.push(staff_generator.generate(
                    seed.country_id,
                    position.clone(),
                    team_reputation,
                ));
            }
        };

        if *team_type == TeamType::Main {
            fill(StaffPosition::Manager, 1);
            fill(StaffPosition::DirectorOfFootball, 1);
            fill(StaffPosition::Director, 1);
            fill(StaffPosition::ChiefScout, 1);
            let (low, high, coaches, physios) = match team_reputation {
                7000.. => (6, 8, 3, 3),
                5000.. => (4, 6, 3, 2),
                3000.. => (2, 4, 2, 2),
                _ => (1, 2, 1, 1),
            };
            fill(
                StaffPosition::Scout,
                IntegerUtils::random(low, high) as usize,
            );
            fill(StaffPosition::AssistantManager, 1);
            fill(StaffPosition::Coach, coaches);
            fill(StaffPosition::GoalkeeperCoach, 1);
            if team_reputation >= 5000 {
                fill(StaffPosition::FitnessCoach, 1);
                fill(StaffPosition::HeadOfPhysio, 1);
            }
            fill(StaffPosition::Physio, physios);
            if team_reputation >= 7000 {
                fill(StaffPosition::DataAnalyst, 1);
                fill(StaffPosition::HeadOfRecruitment, 1);
            }
        } else {
            fill(StaffPosition::AssistantManager, 1);
            fill(StaffPosition::Coach, 3);
            fill(StaffPosition::Physio, 3);
            if team_reputation >= 2500 {
                fill(StaffPosition::GoalkeeperCoach, 1);
            }
        }
        for member in &mut staffs {
            if member.contract.as_ref().is_some_and(|c| {
                matches!(c.position, StaffPosition::ChiefScout | StaffPosition::Scout)
            }) {
                Self::assign_scout_markets(member, seed, team_reputation);
            }
        }
        // Some callers take the first matching role. Put the head coach
        // first and exact holders ahead of related specialists.
        staffs.sort_by_key(Self::appointment_order);
        staffs
    }

    fn appointment_order(member: &Staff) -> u8 {
        let Some(job) = &member.contract else {
            return 4;
        };
        match job.position {
            StaffPosition::Manager => 0,
            StaffPosition::AssistantManager => 1,
            _ if job.appointment.is_some_and(|a| {
                matches!(
                    a.title,
                    StaffTitle::SetPieceCoach
                        | StaffTitle::Owner
                        | StaffTitle::LoanManager
                        | StaffTitle::TechnicalDirector
                        | StaffTitle::HeadDoctor
                        | StaffTitle::Doctor
                        | StaffTitle::HeadOfSportsScience
                        | StaffTitle::SportsScientist
                        | StaffTitle::Manager
                )
            }) =>
            {
                3
            }
            _ => 2,
        }
    }

    /// Give a scout the MARKETS he works — countries first, regions derived.
    ///
    /// A scouting department covers its home market and a handful of foreign
    /// ones, and which ones is not a matter of geography: it is the club's
    /// country's own import habits, because that is who its agents, its
    /// friendly clubs and its previous scouts already know. So the foreign
    /// picks are sampled from the country's `import` card — Galatasaray's
    /// scouts start knowing Brazil and Nigeria, Spartak's start knowing
    /// Brazil and Serbia — and the regions fall out of the countries rather
    /// than the other way round.
    ///
    /// A minority of scouts at well-funded clubs are foreign SPECIALISTS:
    /// the man the club went and found because he knows one market, starting
    /// with real familiarity there. That is the channel a corridor opens
    /// through, at generation and at runtime alike.
    ///
    /// A country with no card (or one whose card names nothing this database
    /// carries) falls back to the region corridor table, which is what the
    /// generator did before the cards existed.
    pub(super) fn assign_scout_markets(
        staff: &mut Staff,
        seed: &ScoutMarketSeed<'_>,
        team_reputation: u16,
    ) {
        let club_region = seed.club_region();
        let specialist_chance = Self::scout_specialist_chance(team_reputation);
        let foreign_count = Self::scout_foreign_market_count(team_reputation);

        let knowledge = &mut staff.staff_attributes.knowledge;
        // Home market first: he lives there.
        knowledge.seed_country(seed.country_id, 100);
        knowledge.known_regions.clear();
        knowledge.known_regions.push(club_region);

        let is_specialist =
            specialist_chance > 0 && IntegerUtils::random(0, 100) < specialist_chance;

        if seed.import_priors.is_empty() {
            // No card for this country. Fall back to the old region sampling
            // so the club still has reach, but seed no foreign COUNTRY — a
            // network with no named market is reach without depth, which is
            // exactly what "we have no idea where this league shops" means.
            Self::seed_region_corridors(knowledge, seed, foreign_count);
            return;
        }

        let sampled = Self::sample_scout_markets(seed, foreign_count);

        // The specialist's region familiarity mirrors his seeded market, so
        // the report-accuracy model reads the same career the country list
        // describes rather than a second, independently-sampled one.
        if let Some(region) = Self::seed_sampled_markets(knowledge, seed, &sampled, is_specialist) {
            knowledge.region_familiarity = vec![RegionFamiliarity {
                region,
                level: 40,
                days_scouted: 400,
            }];
        }
    }

    fn scout_specialist_chance(team_reputation: u16) -> i32 {
        if team_reputation >= 7000 {
            40
        } else if team_reputation >= 5000 {
            25
        } else if team_reputation >= 3000 {
            10
        } else {
            0
        }
    }

    /// How many foreign markets this club's network covers. A giant runs a
    /// department that watches half a dozen; a minnow watches its own
    /// division and maybe a neighbour.
    fn scout_foreign_market_count(team_reputation: u16) -> usize {
        if team_reputation >= 7000 {
            6
        } else if team_reputation >= 5000 {
            4
        } else if team_reputation >= 3000 {
            2
        } else {
            1
        }
    }

    fn seed_region_corridors(
        knowledge: &mut StaffKnowledge,
        seed: &ScoutMarketSeed<'_>,
        foreign_count: usize,
    ) {
        let corridors = seed.club_region().transfer_corridors();
        let total: u32 = corridors.iter().map(|(_, w)| *w as u32).sum();
        if total == 0 {
            return;
        }
        for _ in 0..foreign_count {
            let roll = IntegerUtils::random(0, total as i32) as u32;
            let mut acc = 0u32;
            for (region, weight) in corridors {
                acc += *weight as u32;
                if roll < acc {
                    if !knowledge.known_regions.contains(region) {
                        knowledge.known_regions.push(*region);
                    }
                    break;
                }
            }
        }
    }

    fn sample_scout_markets(seed: &ScoutMarketSeed<'_>, foreign_count: usize) -> Vec<u32> {
        let mut sampled: Vec<u32> = Vec::with_capacity(foreign_count);
        for _ in 0..foreign_count {
            let Some(country) = Self::pick_weighted_country(seed.import_priors, &sampled) else {
                break;
            };
            sampled.push(country);
        }
        sampled
    }

    /// Seed every sampled market into the scout's knowledge. Returns the
    /// region of the specialist's first market, which is the one he was
    /// hired for and arrives already knowing.
    fn seed_sampled_markets(
        knowledge: &mut StaffKnowledge,
        seed: &ScoutMarketSeed<'_>,
        sampled: &[u32],
        is_specialist: bool,
    ) -> Option<ScoutingRegion> {
        let mut specialist_region = None;
        for (index, source_country) in sampled.iter().enumerate() {
            // The specialist's first market is the one he was hired for, and
            // he arrives already knowing it. The rest are markets the
            // department watches — real coverage, no depth yet.
            let level = if is_specialist && index == 0 {
                IntegerUtils::random(40, 61) as u8
            } else {
                IntegerUtils::random(8, 25) as u8
            };
            knowledge.seed_country(*source_country, level);
            if let Some(region) = seed.region_of(*source_country) {
                if !knowledge.known_regions.contains(&region) {
                    knowledge.known_regions.push(region);
                }
                if is_specialist && index == 0 {
                    specialist_region = Some(region);
                }
            }
        }
        specialist_region
    }

    /// Weighted draw from the country's import priors, skipping markets
    /// already sampled. `None` when the card names nothing usable.
    fn pick_weighted_country(priors: &[ScoutMarketPrior], taken: &[u32]) -> Option<u32> {
        let total: f32 = priors
            .iter()
            .filter(|p| !taken.contains(&p.country_id))
            .map(|p| p.weight)
            .sum();
        if total <= 0.0 {
            return None;
        }
        let roll = IntegerUtils::random(0, 10_000) as f32 / 10_000.0 * total;
        let mut acc = 0.0;
        for prior in priors.iter().filter(|p| !taken.contains(&p.country_id)) {
            acc += prior.weight;
            if roll < acc {
                return Some(prior.country_id);
            }
        }
        priors
            .iter()
            .find(|p| !taken.contains(&p.country_id))
            .map(|p| p.country_id)
    }
}

/// One market a country's clubs import from, as the scout seeder reads it.
#[derive(Debug, Clone, Copy)]
pub(super) struct ScoutMarketPrior {
    pub country_id: u32,
    /// Normalised import weight from the country's card, 0..1.
    pub weight: f32,
    pub region: ScoutingRegion,
}

/// Everything the scout seeder needs about the club's own country. Built
/// once per country in `generate_countries` and shared by every club and
/// every scout in it.
pub(super) struct ScoutMarketSeed<'a> {
    pub country_id: u32,
    pub continent_id: u32,
    pub country_code: &'a str,
    /// The country card's import list, resolved to ids and regions. Empty
    /// when the data does not name this country.
    pub import_priors: &'a [ScoutMarketPrior],
}

impl ScoutMarketSeed<'_> {
    fn club_region(&self) -> ScoutingRegion {
        ScoutingRegion::from_country(self.continent_id, self.country_code)
    }

    fn region_of(&self, country_id: u32) -> Option<ScoutingRegion> {
        self.import_priors
            .iter()
            .find(|p| p.country_id == country_id)
            .map(|p| p.region)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::generators::StaffGenerator;
    use crate::generators::generator::appointments::Appointments;
    use crate::loaders::CompiledDatabase;
    use crate::{OdbStaff, StaffOdb, WorldStart};
    use core::PeopleNameGeneratorData;
    use core::StaffCollection;
    use core::transfers::scouting::desk::StaffIdSequence;
    use serde_json::{from_value, json};

    fn make_generator() -> StaffGenerator {
        StaffGenerator::with_people_names(&PeopleNameGeneratorData {
            first_names: vec!["Alex".into(), "Sam".into()],
            last_names: vec!["Smith".into(), "Jones".into()],
            nicknames: vec![],
        })
    }

    /// A scout seed for the tests: England, no import priors, so the
    /// generator falls back to the region corridor table exactly as it did
    /// before the country cards existed.
    fn seed() -> ScoutMarketSeed<'static> {
        ScoutMarketSeed {
            country_id: 1,
            continent_id: 1,
            country_code: "EN",
            import_priors: &[],
        }
    }

    fn count_position(staffs: &[Staff], position: StaffPosition) -> usize {
        staffs
            .iter()
            .filter(|s| {
                s.contract
                    .as_ref()
                    .map(|c| c.position == position)
                    .unwrap_or(false)
            })
            .count()
    }

    #[test]
    fn filling_gaps_preserves_imported_specialists_and_reserves_all_ids() {
        let rows = [
            (19, 1, "Manager"),
            (20, 1, "Coach"),
            (21, 1, "Scout"),
            (22, 1, "Doctor"),
            (23, 1, "Physio"),
            (2_000_594_431, 99, "Coach"),
        ]
        .map(|(id, club_id, position)| {
            from_value::<OdbStaff>(json!({
                "id": id, "club_id": club_id, "position": position,
                "first_name": "Chris", "last_name": "", "country_id": 2
            }))
            .unwrap()
        });
        let index = StaffOdb::new(&rows);
        let max = index.max_staff_id().unwrap();
        StaffIdSequence::seed(max);
        let posts = index
            .for_club(1)
            .iter()
            .map(|r| r.hire(WorldStart::date(), 3500, true))
            .collect();
        let staff = DatabaseGenerator::generate_staffs(
            &make_generator(),
            &seed(),
            3500,
            &TeamType::Main,
            posts,
        );
        assert_eq!(count_position(&staff, StaffPosition::Manager), 1);
        assert_eq!(count_position(&staff, StaffPosition::Coach), 2);
        assert_eq!(count_position(&staff, StaffPosition::Physio), 2);
        let next = StaffIdSequence::next();
        assert!(
            staff
                .iter()
                .filter(|s| !s.origin.is_imported())
                .all(|s| s.id > max && s.id < next)
        );
        let collection = StaffCollection::new(staff);
        assert_eq!(collection.manager().unwrap().id, 19);
        assert_eq!(
            collection
                .find_by_position(StaffPosition::Physio)
                .unwrap()
                .id,
            23
        );
        assert_eq!(
            collection
                .find(21)
                .unwrap()
                .staff_attributes
                .knowledge
                .country_level(1),
            100
        );
    }

    #[test]
    fn arsenal_keeps_both_keeper_coaches_and_three_distinct_manager_posts() {
        let source = CompiledDatabase::get();
        let club = source.clubs.iter().find(|c| c.id == 602).unwrap();
        let index = StaffOdb::new(&source.staff);
        let mut posts =
            Appointments::for_club(&club.teams, index.for_club(602), WorldStart::date());
        for team in &club.teams {
            let side = team.team_type.parse().unwrap();
            let staff = DatabaseGenerator::generate_staffs(
                &make_generator(),
                &seed(),
                team.reputation.world,
                &side,
                posts.remove(&team.id).unwrap(),
            );
            if side == TeamType::Main {
                assert_eq!(count_position(&staff, StaffPosition::GoalkeeperCoach), 2);
                assert_eq!(
                    staff
                        .iter()
                        .filter(|s| matches!(s.id, 29086267 | 4210309))
                        .count(),
                    2
                );
                assert_eq!(staff[0].id, 6701089);
            } else {
                assert_eq!(count_position(&staff, StaffPosition::Manager), 0);
                let expected = if side == TeamType::U20 {
                    28049365
                } else {
                    141936
                };
                assert!(staff.iter().any(|s| s.id == expected));
            }
        }
    }

    #[test]
    fn main_team_has_exactly_one_manager_across_reputations() {
        let generator = make_generator();
        for rep in [800u16, 3500, 6000, 8000] {
            let staffs = DatabaseGenerator::generate_staffs(
                &generator,
                &seed(),
                rep,
                &TeamType::Main,
                vec![],
            );
            assert_eq!(
                count_position(&staffs, StaffPosition::Manager),
                1,
                "exactly one permanent manager expected at rep {rep}"
            );
            // Even a tiny club is never left with zero operational staff.
            assert!(
                staffs.len() >= 3,
                "main team at rep {rep} too thin: {} staff",
                staffs.len()
            );
        }
    }

    #[test]
    fn every_main_team_employs_a_goalkeeping_coach() {
        let generator = make_generator();
        for rep in [400u16, 800, 2900, 3500, 6000, 8000] {
            let staffs = DatabaseGenerator::generate_staffs(
                &generator,
                &seed(),
                rep,
                &TeamType::Main,
                vec![],
            );
            assert_eq!(
                count_position(&staffs, StaffPosition::GoalkeeperCoach),
                1,
                "the keeper room needs somebody to run it at rep {rep}"
            );
            let coach = staffs
                .iter()
                .find(|s| {
                    s.contract
                        .as_ref()
                        .map(|c| c.position == StaffPosition::GoalkeeperCoach)
                        .unwrap_or(false)
                })
                .unwrap();
            let gk = &coach.staff_attributes.goalkeeping;
            let outfield = &coach.staff_attributes.coaching;
            assert!(
                gk.shot_stopping >= outfield.attacking.min(outfield.defending)
                    || gk.shot_stopping > 0,
                "a goalkeeping coach should actually coach goalkeepers at rep {rep}"
            );
        }
    }

    #[test]
    fn a_well_funded_academy_gets_its_own_goalkeeping_coach() {
        let generator = make_generator();
        let big =
            DatabaseGenerator::generate_staffs(&generator, &seed(), 6000, &TeamType::U18, vec![]);
        let small =
            DatabaseGenerator::generate_staffs(&generator, &seed(), 900, &TeamType::U18, vec![]);
        assert_eq!(count_position(&big, StaffPosition::GoalkeeperCoach), 1);
        assert_eq!(count_position(&small, StaffPosition::GoalkeeperCoach), 0);
    }

    #[test]
    fn youth_team_gets_no_manager_seat() {
        let generator = make_generator();
        let staffs =
            DatabaseGenerator::generate_staffs(&generator, &seed(), 5000, &TeamType::U18, vec![]);
        assert_eq!(count_position(&staffs, StaffPosition::Manager), 0);
        assert_eq!(count_position(&staffs, StaffPosition::CaretakerManager), 0);
        assert!(!staffs.is_empty(), "youth team still has support staff");
    }

    #[test]
    fn elite_main_team_has_richer_backroom_than_small_club() {
        let generator = make_generator();
        let elite =
            DatabaseGenerator::generate_staffs(&generator, &seed(), 8000, &TeamType::Main, vec![]);
        let small =
            DatabaseGenerator::generate_staffs(&generator, &seed(), 800, &TeamType::Main, vec![]);
        assert!(
            elite.len() > small.len(),
            "elite backroom ({}) should exceed small club ({})",
            elite.len(),
            small.len()
        );
        // Modern leadership roles only at the very top.
        assert_eq!(count_position(&elite, StaffPosition::HeadOfRecruitment), 1);
        assert_eq!(count_position(&small, StaffPosition::HeadOfRecruitment), 0);
        assert_eq!(count_position(&elite, StaffPosition::HeadOfPhysio), 1);
        assert_eq!(count_position(&small, StaffPosition::HeadOfPhysio), 0);
    }
}
