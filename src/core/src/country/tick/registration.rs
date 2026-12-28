//! Record only observed playing spells and publish each competition's list.
#[cfg(test)]
use crate::PlayerStatusType;
use crate::club::player::model::registration::EmploymentRules;
use crate::competitions::rules::Registration;
use crate::competitions::{AssociationId, CompetitionId, EditionId, TeamLevel};
use crate::country::rules::registration::DomesticSheet;
use crate::world::SimulatorData;
use chrono::NaiveDate;
use rayon::prelude::*;

impl SimulatorData {
    /// Historical data never inferred from passports or a player's current club.
    pub fn initialize_registration(&mut self) {
        let rules = self.football_rules.clone();
        for row in &rules.opening.registrations {
            if let Some(p) = self.player_mut(row.player_id) {
                p.playing_record.file(row);
            }
        }
        for (&id, passports) in &rules.opening.additional_citizenship {
            if let Some(p) = self.player_mut(id) {
                p.playing_record.citizenship.clone_from(passports);
            }
        }
        for entry in &rules.opening.exceptions {
            if let Some(p) = self.player_mut(entry.player_id) {
                p.playing_record.approvals.push(entry.clone());
            }
        }
        self.observe_registrations(true);
    }

    pub(crate) fn observe_registrations(&mut self, opening: bool) {
        let date = self.date.date();
        let countries: Vec<_> = self
            .continents
            .iter_mut()
            .flat_map(|c| &mut c.countries)
            .collect();
        let mut reviews = Vec::new();
        for country in countries {
            let employment = EmploymentRules::for_code(&country.code);
            for club in &mut country.clubs {
                for player in club.teams.players_mut() {
                    player.playing_record.employment = employment;
                    player.playing_record.imminent_abroad = false;
                    player.record_registration(club.id, country.id, date);
                }
            }
            if opening || DomesticSheet::scheduled(date) {
                reviews.push(country.id);
            }
        }
        for country in reviews {
            self.enforce_squad_registration(country, date);
        }
        self.review_transfer_clearances(date);
    }

    pub(crate) fn enforce_squad_registration(&mut self, country_id: u32, date: NaiveDate) {
        let rules = self.football_rules.clone();
        let wales = self
            .country_info
            .values()
            .find(|c| c.slug == "wales")
            .map(|c| c.id);
        let Some(country) = self.country_mut(country_id) else {
            return;
        };
        let fallback = country
            .regulations
            .foreign_player_limit
            .map_or(Registration::Open, |limit| Registration::Passport { limit });
        let leagues = &country.leagues.leagues;
        country.clubs.par_iter_mut().for_each(|club| {
            let Some(id) = club.teams.main().and_then(|t| t.league_id) else {
                return;
            };
            let Some(league) = leagues.iter().find(|l| l.id == id) else {
                return;
            };
            let year = league
                .settings
                .season_calendar()
                .season_of(date)
                .opening_year as u16;
            let competition = CompetitionId::DomesticLeague(id);
            let edition = rules.edition(competition, year).unwrap_or(EditionId {
                competition,
                association: AssociationId::Domestic(country_id),
                start_year: year,
                profile_version: league.profile_version,
                level: TeamLevel::Senior,
            });
            let registration = rules
                .club(competition, year)
                .map_or(fallback, |r| r.registration);
            DomesticSheet::submit(club, edition, registration, date, wales);
        });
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
        Player, PlayerAttributes, PlayerCollection, PlayerPosition, PlayerPositionType,
        PlayerPositions, PlayerSkills, StaffCollection, TeamBuilder, TeamCollection,
        TeamReputation, TeamType, TrainingSchedule,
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
    fn training_dates_not_passports_determine_reserved_places() {
        use crate::club::player::model::registration::TrainingCredit;
        use crate::competitions::rules::RegistrationRecord;
        let mut player = make_player(1, 99, 110);
        let date = d(2026, 8, 1);
        let home = AssociationId::Domestic(1);
        let credit = |p: &Player| {
            p.playing_record
                .training(p.birth_date, date, false, |s| s.association == home)
        };
        assert_eq!(credit(&player), TrainingCredit::Unknown);
        let mut period = RegistrationRecord {
            player_id: 1,
            club_id: 3,
            association: home,
            from: d(2010, 7, 1),
            through: d(2012, 6, 30),
            loan: false,
            source: "association file".into(),
        };
        player.playing_record.file(&period);
        period.loan = true;
        period.club_id = 4;
        player.playing_record.file(&period);
        assert_eq!(credit(&player), TrainingCredit::TooShort);
        period.from = d(2012, 7, 1);
        period.through = d(2013, 6, 30);
        player.playing_record.file(&period);
        assert_eq!(credit(&player), TrainingCredit::Qualified);
        player.country_id = 1;
        assert_eq!(credit(&player), TrainingCredit::Qualified);
        for spell in &mut player.playing_record.spells {
            spell.association = AssociationId::Domestic(99);
        }
        assert_eq!(credit(&player), TrainingCredit::TooShort);
    }

    #[test]
    fn an_english_submission_counts_seniors_and_keeps_its_omission_history() {
        use crate::transfers::tests::kit::{TestClub, TestTeam};
        let opening = d(2026, 9, 1);
        let mut pool = Vec::new();
        for id in 1..=25 {
            let mut p = make_player(id, 99, 110);
            if id <= 6 {
                p.record_registration(1, 1, d(2010, 7, 1));
            }
            if id == 25 {
                p.birth_date = d(2005, 1, 1);
            }
            if id == 24 {
                p.birth_date = d(2004, 12, 31);
            }
            pool.push(p);
        }
        let team = TestTeam::new(10).club_id(1).players(pool).build();
        let mut club = TestClub::new(1).teams(vec![team]).build();
        let edition = EditionId {
            competition: CompetitionId::DomesticLeague(5),
            association: AssociationId::Domestic(1),
            level: TeamLevel::Senior,
            start_year: 2026,
            profile_version: 1,
        };
        let rule = Registration::English {
            senior: 25,
            unrestricted: 17,
        };
        DomesticSheet::submit(&mut club, edition, rule, opening, None);
        DomesticSheet::submit(&mut club, edition, rule, opening, None);
        let sheet = club.domestic_squad.clone().unwrap();
        let id = {
            let mut players = club.teams.players_mut();
            let omitted = players.find(|p| !sheet.admits(p, 1, opening)).unwrap();
            let id = omitted.id;
            use crate::club::player::model::registration::NextSubmission;
            assert_eq!(omitted.playing_record.decisions.len(), 1);
            assert_eq!(
                omitted.playing_record.decisions[0].next,
                Some(NextSubmission::Domestic(d(2027, 1, 1)))
            );
            assert!(omitted.statuses.has(PlayerStatusType::Unr));
            assert_ne!(id, 25);
            id
        };
        let mut total = 0;
        for player in club.teams.players_mut() {
            total += usize::from(sheet.admits(player, 1, opening));
        }
        assert_eq!(total, 24);
        let departing = if id == 7 { 8 } else { 7 };
        club.teams
            .main_mut()
            .unwrap()
            .players
            .take_player(&departing)
            .unwrap();
        let january = d(2027, 1, 1);
        DomesticSheet::submit(&mut club, edition, rule, january, None);
        let admitted = club.teams.main().unwrap().players.find(id).unwrap();
        assert_eq!(admitted.playing_record.decisions.len(), 2);
        assert!(!admitted.statuses.has(PlayerStatusType::Unr));
        assert!(
            club.domestic_squad
                .as_ref()
                .unwrap()
                .admits(admitted, 1, january)
        );
        assert!(!sheet.admits(admitted, 1, opening));
    }

    #[test]
    fn a_loan_counts_until_a_passport_exemption_is_established() {
        use crate::PlayerClubContract;
        let mut regs = CountryRegulations::new();
        let mut borrowed = make_player(2, 99, 150);
        borrowed.contract_loan = Some(PlayerClubContract::new_loan(0, d(2027, 5, 1), 2, 20, 1));
        let permanent = make_player(3, 99, 70);
        regs.foreign_player_limit = Some(0);
        assert_eq!(
            regs.omitted_for_foreign_limit(&[&permanent, &borrowed], 1),
            vec![2, 3]
        );
        borrowed.playing_record.citizenship.push(1);
        regs.foreign_player_limit = Some(1);
        assert!(
            regs.omitted_for_foreign_limit(&[&permanent, &borrowed], 1)
                .is_empty()
        );
    }

    #[test]
    fn omitted_for_foreign_limit_uses_stable_ties() {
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
