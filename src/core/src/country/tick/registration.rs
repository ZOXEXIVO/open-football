//! Per-season squad registration enforcement.
//!
//! Runs once on the season-start tick. For each club in the country,
//! we apply the country's `foreign_player_limit` to the main team's
//! roster — the weakest excess foreigners get marked as
//! Unregistered (`PlayerStatusType::Unr`) and receive the
//! `SquadRegistrationOmitted` happiness event so the player feed
//! reflects the snub.
//!
//! Salary cap and homegrown requirements are surfaced as warnings via
//! the `CountryRegulations` helpers but not yet auto-fixed at the
//! squad level — they tie into transfer-time enforcement and the FFP
//! lifecycle, both of which live closer to the financial pipeline.

use crate::club::HappinessEventType;
use crate::transfers::pipeline::TransferTrace;
use crate::world::SimulatorData;
use crate::{
    Player, PlayerStatusType, RegulationEventContext, RegulationOutcomeKind, RegulationSlotKind,
};
use chrono::NaiveDate;
use log::debug;
use rayon::prelude::*;

impl SimulatorData {
    /// Walk every club in `country_id`'s main team and drop the
    /// weakest foreign surplus from the registered squad. The omitted
    /// player gets:
    ///   * `PlayerStatusType::Unr` added to their statuses (squad
    ///     selection already filters Unr out via the existing status
    ///     gate).
    ///   * A `SquadRegistrationOmitted` happiness event so the
    ///     feedback is durable in the player history.
    pub(crate) fn enforce_squad_registration(&mut self, country_id: u32, date: NaiveDate) {
        // Snapshot the country's foreign-limit configuration up front
        // so we can release the read borrow before mutating clubs.
        let (foreign_limit, club_country_id) = match self.country(country_id) {
            Some(c) => (c.regulations.foreign_player_limit, c.id),
            None => return,
        };
        if foreign_limit.is_none() {
            // No rule configured — nothing to enforce.
            return;
        }

        let Some(country) = self.country_mut(country_id) else {
            return;
        };

        // Split the country borrow: regulations are shared (`&`) across
        // workers, clubs get the mutable iter so each rayon worker
        // mutates only its own club's main-team roster.
        let regulations = &country.regulations;
        country.clubs.par_iter_mut().for_each(|club| {
            // Only the main team is registered with the league. Reserve /
            // youth squads have their own rosters and aren't filtered.
            let Some(main_team) = club.teams.main_mut() else {
                return;
            };
            let player_refs: Vec<&Player> = main_team.players.players.iter().collect();
            let omitted_ids = regulations.omitted_for_foreign_limit(&player_refs, club_country_id);
            drop(player_refs);

            if omitted_ids.is_empty() {
                return;
            }
            debug!(
                "📋 Squad registration: club {} omits {} foreign players",
                club.id,
                omitted_ids.len()
            );
            for player in &mut main_team.players.players {
                if !omitted_ids.contains(&player.id) {
                    continue;
                }
                if !player.statuses.has(PlayerStatusType::Unr) {
                    player.statuses.add(date, PlayerStatusType::Unr);
                }
                // The pass the seller-side funnel suspects most. An omitted
                // registration is not a listing, but it is the FIRST link in
                // the chain that produces one: he plays no football, the
                // surplus machinery reads that as a player nobody picks, and
                // four months later a marquee signing is on the market. The
                // trace has to be able to show that first link.
                TransferTrace::exit(
                    player,
                    date,
                    "registration_foreign_limit",
                    "omitted_from_squad",
                );
                let ctx = RegulationEventContext::new(
                    RegulationOutcomeKind::Omitted,
                    RegulationSlotKind::NonEuQuota,
                );
                player.on_registration_event(
                    HappinessEventType::SquadRegistrationOmitted,
                    ctx,
                    365,
                );
            }
        });
        // Suppress unused-variable warning when the path stays generic.
        let _ = foreign_limit;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::academy::ClubAcademy;
    use crate::club::player::builder::PlayerBuilder;
    use crate::competitions::GlobalCompetitions;
    use crate::continent::Continent;
    use crate::league::{DayMonthPeriod, League, LeagueCollection, LeagueSettings};
    use crate::shared::Location;
    use crate::shared::fullname::FullName;
    use crate::{
        Club, ClubColors, ClubFinances, ClubStatus, Country, CountryRegulations, PersonAttributes,
        PlayerAttributes, PlayerCollection, PlayerPosition, PlayerPositionType, PlayerPositions,
        PlayerSkills, StaffCollection, TeamBuilder, TeamCollection, TeamReputation, TeamType,
        TrainingSchedule,
    };

    fn d(y: i32, m: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, day).unwrap()
    }

    fn make_player(id: u32, country_id: u32, ability: u8) -> crate::Player {
        let attrs = PlayerAttributes {
            current_ability: ability,
            ..Default::default()
        };
        PlayerBuilder::new()
            .id(id)
            .full_name(FullName::new("T".to_string(), "P".to_string()))
            .birth_date(d(1995, 1, 1))
            .country_id(country_id)
            .attributes(PersonAttributes::default())
            .skills(PlayerSkills::default())
            .positions(PlayerPositions {
                positions: vec![PlayerPosition {
                    position: PlayerPositionType::MidfielderCenter,
                    level: 15,
                }],
            })
            .player_attributes(attrs)
            .build()
            .unwrap()
    }

    fn make_training_schedule() -> TrainingSchedule {
        use chrono::NaiveTime;
        TrainingSchedule::new(
            NaiveTime::from_hms_opt(9, 0, 0).unwrap(),
            NaiveTime::from_hms_opt(15, 0, 0).unwrap(),
        )
    }

    #[test]
    fn a_foreign_loan_does_not_need_or_consume_a_domestic_registration() {
        use crate::PlayerClubContract;
        let mut regs = CountryRegulations::new();
        let mut borrowed = make_player(2, 99, 150);
        borrowed.contract_loan = Some(PlayerClubContract::new_loan(0, d(2027, 5, 1), 2, 20, 1));
        let permanent = make_player(3, 99, 70);
        regs.foreign_player_limit = Some(0);
        assert_eq!(
            regs.omitted_for_foreign_limit(&[&permanent, &borrowed], 1),
            vec![3]
        );
        regs.foreign_player_limit = Some(1);
        assert!(
            regs.omitted_for_foreign_limit(&[&permanent, &borrowed], 1)
                .is_empty()
        );
    }

    #[test]
    fn omitted_for_foreign_limit_picks_weakest_excess() {
        let mut regs = CountryRegulations::new();
        regs.foreign_player_limit = Some(1);
        let players = [
            make_player(1, 1, 100),  // domestic — keeps slot
            make_player(2, 99, 70),  // foreign weak — drop
            make_player(3, 99, 150), // foreign strong — keep
        ];
        let refs: Vec<&crate::Player> = players.iter().collect();
        let omitted = regs.omitted_for_foreign_limit(&refs, 1);
        assert_eq!(omitted, vec![2]);
    }

    /// Smoke test that the season-start hook actually walks a country's
    /// clubs without panicking and applies the Unr status to omitted
    /// players. Detailed semantics of "who gets dropped" are covered
    /// by the rules-helper tests above.
    #[test]
    fn enforce_squad_registration_marks_omitted_player_as_unr() {
        // Country with a strict foreign limit of 0 — every non-domestic
        // player must be omitted.
        let mut regulations = CountryRegulations::new();
        regulations.foreign_player_limit = Some(0);

        let domestic = make_player(1, 1, 100);
        let foreigner = make_player(2, 99, 90);
        let team = TeamBuilder::new()
            .id(10)
            .league_id(Some(1))
            .club_id(100)
            .name("T".to_string())
            .slug("t".to_string())
            .team_type(TeamType::Main)
            .players(PlayerCollection::new(vec![domestic, foreigner]))
            .staffs(StaffCollection::new(Vec::new()))
            .reputation(TeamReputation::new(100, 100, 200))
            .training_schedule(make_training_schedule())
            .build()
            .unwrap();
        let club = Club::new(
            100,
            "Club".to_string(),
            Location::new(1),
            ClubFinances::new(1_000_000, Vec::new()),
            ClubAcademy::new(3),
            ClubStatus::Professional,
            ClubColors::default(),
            TeamCollection::new(vec![team]),
            crate::ClubFacilities::default(),
        );
        let league = League::new(
            1,
            "L".to_string(),
            "l".to_string(),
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
        );
        let country = Country::builder()
            .id(1)
            .code("EN".to_string())
            .slug("en".to_string())
            .name("England".to_string())
            .continent_id(1)
            .leagues(LeagueCollection::new(vec![league]))
            .clubs(vec![club])
            .regulations(regulations)
            .build()
            .unwrap();

        // Build SimulatorData with this single country.
        let mut sim = SimulatorData::new(
            chrono::NaiveDateTime::new(
                d(2032, 8, 1),
                chrono::NaiveTime::from_hms_opt(0, 0, 0).unwrap(),
            ),
            vec![Continent::new(
                1,
                "Europe".to_string(),
                vec![country],
                Vec::new(),
            )],
            GlobalCompetitions::new(Vec::new()),
        );

        sim.enforce_squad_registration(1, d(2032, 8, 1));

        // Foreigner (id 2) must now carry Unr; domestic (id 1) does not.
        let foreigner = sim.player(2).unwrap();
        assert!(foreigner.statuses.has(PlayerStatusType::Unr));
        let domestic = sim.player(1).unwrap();
        assert!(!domestic.statuses.has(PlayerStatusType::Unr));
    }
}
