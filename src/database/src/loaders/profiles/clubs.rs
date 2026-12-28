use super::RuleLoader;
use crate::loaders::{DOMESTIC_CUP_ID_BASE, LeagueEntity};
use core::competitions::rules::{
    ClubFormat, ClubRules, ContinentalFormat, CupDraw, Discipline, FootballRules, ProfileSource,
    Registration,
};
use core::continent::{
    CHAMPIONS_LEAGUE_ID, CONFERENCE_LEAGUE_ID, COPA_LIBERTADORES_ID, ContinentalRegulations,
    EUROPA_LEAGUE_ID,
};
use core::league::TieBreakPolicy;
use core::r#match::MatchRules;
use core::{AssociationId, CompetitionId, CountryRegulations};

impl RuleLoader<'_> {
    pub(super) fn clubs(&self, rules: &mut FootballRules) -> Result<(), String> {
        for league in self.db.leagues.iter().filter(|l| l.enabled) {
            let association = self
                .country_ids
                .get(league.country_code.as_str())
                .copied()
                .or_else(|| {
                    rules
                        .affiliations
                        .contains_key(&league.country_id)
                        .then_some(league.country_id)
                })
                .ok_or_else(|| {
                    format!(
                        "{} ({}) edition 1: missing association {}",
                        league.name, league.id, league.country_code
                    )
                })?;
            let profiles = self.domestic(league, association);
            let id = CompetitionId::DomesticLeague(league.id);
            if rules.club_profiles.insert(id, profiles).is_some() {
                return Err(format!("{id:?} edition 1: duplicate competition"));
            }
            if league.settings.season_starting_half.from_month == 0 {
                return Err(format!("{id:?} edition 1: missing start month"));
            }
        }
        for row in &self.db.football_rules.domestic {
            if !rules
                .club_profiles
                .contains_key(&CompetitionId::DomesticLeague(row.league_id))
            {
                return Err(format!(
                    "league {} edition {}: unknown league id",
                    row.league_id, row.from_year
                ));
            }
        }
        for country in &self.db.countries {
            let mut leagues = self
                .db
                .leagues
                .iter()
                .filter(|l| l.enabled && l.country_code == country.code);
            let Some(primary) = leagues
                .clone()
                .filter(|l| l.tier == 1)
                .min_by_key(|l| l.id)
                .or_else(|| leagues.by_ref().min_by_key(|l| l.id))
            else {
                continue;
            };
            let cup_id = DOMESTIC_CUP_ID_BASE
                .checked_add(country.id)
                .ok_or_else(|| format!("cup {} edition 1: invalid association", country.id))?;
            let mut profiles = self.domestic(primary, country.id);
            for profile in &mut profiles {
                let mut settings = primary.runtime_settings();
                settings.tier = 0;
                settings.promotion_spots = 0;
                settings.relegation_spots = 0;
                settings.league_group = None;
                settings.split_season = false;
                let draw = self
                    .db
                    .football_rules
                    .domestic
                    .iter()
                    .find(|row| row.league_id == primary.id && row.from_year == profile.from_year)
                    .and_then(|row| row.cup_draw)
                    .unwrap_or(CupDraw::Open);
                profile.format = ClubFormat::Cup {
                    settings,
                    draw,
                    neutral_final: true,
                };
                profile.discipline = Discipline::DomesticCup;
                profile.registration = Registration::Open;
            }
            rules
                .club_profiles
                .insert(CompetitionId::DomesticCup(cup_id), profiles);
        }
        self.continental(rules)
    }

    fn domestic(&self, league: &LeagueEntity, association: u32) -> Vec<ClubRules> {
        let national = CountryRegulations::for_country_code(&league.country_code);
        let english = league.country_code == "gb";
        let registration = if english {
            Registration::English {
                senior: 25,
                unrestricted: 17,
            }
        } else {
            national
                .foreign_player_limit
                .map_or(Registration::Open, |limit| Registration::Passport { limit })
        };
        let build =
            |from_year, version, source, contested_promotions, playoff_entrants| ClubRules {
                from_year,
                version,
                source,
                registration,
                association: AssociationId::Domestic(association),
                format: ClubFormat::League {
                    settings: league.runtime_settings(),
                    contested_promotions,
                    playoff_entrants,
                },
                match_rules: MatchRules::modern(),
                tiebreak: TieBreakPolicy::default(),
                discipline: if english {
                    Discipline::EnglishLeague
                } else {
                    Discipline::League
                },
            };
        let mut rows: Vec<_> = self
            .db
            .football_rules
            .domestic
            .iter()
            .filter(|input| input.league_id == league.id)
            .map(|r| {
                build(
                    r.from_year,
                    r.version,
                    ProfileSource::Database,
                    r.contested_promotions,
                    r.playoff_entrants,
                )
            })
            .collect();
        if !rows.iter().any(|r| r.from_year == 1) {
            let (places, entrants) = if english && league.slug == "championship" {
                (1, 4)
            } else {
                (0, 0)
            };
            rows.push(build(1, 1, ProfileSource::LegacyDefault, places, entrants));
        }
        rows
    }

    fn continental(&self, rules: &mut FootballRules) -> Result<(), String> {
        for row in &self.db.football_rules.continental {
            if !matches!(
                row.competition_id,
                CHAMPIONS_LEAGUE_ID
                    | EUROPA_LEAGUE_ID
                    | CONFERENCE_LEAGUE_ID
                    | COPA_LIBERTADORES_ID
            ) {
                return Err(format!(
                    "continental competition {} edition {}: unknown id",
                    row.competition_id, row.from_year
                ));
            }
        }
        for (id, conf, draw_day, games) in [
            (CHAMPIONS_LEAGUE_ID, 1, 15, 8),
            (EUROPA_LEAGUE_ID, 1, 20, 8),
            (CONFERENCE_LEAGUE_ID, 1, 25, 6),
            (COPA_LIBERTADORES_ID, 3, 16, 6),
        ] {
            let mut rows = Vec::new();
            for entry in self
                .db
                .football_rules
                .continental
                .iter()
                .filter(|r| r.competition_id == id)
            {
                if !self.confederations.contains(&conf) {
                    return Err(format!(
                        "{id} edition {}: missing confederation {conf}",
                        entry.from_year
                    ));
                }
                rows.push(Self::club_cup(
                    entry.from_year,
                    entry.version,
                    conf,
                    entry.format.clone(),
                    ProfileSource::Database,
                ));
            }
            if !self.confederations.contains(&conf) {
                continue;
            }
            if rows.is_empty() {
                let groups = ContinentalFormat {
                    field: 32,
                    groups: 8,
                    matches_per_club: 6,
                    pots: 4,
                    max_opponents_per_association: 3,
                    automatic: 16,
                    playoff_teams: 0,
                    direct_places: if conf == 3 { 32 } else { 12 },
                    qualifying_places: if conf == 3 { 0 } else { 20 },
                    draw_month: 8,
                    draw_day,
                    neutral_final: true,
                };
                if conf == 1 {
                    let direct = match id {
                        CHAMPIONS_LEAGUE_ID => 29,
                        EUROPA_LEAGUE_ID => 13,
                        _ => 0,
                    };
                    let phase = ContinentalFormat {
                        field: 36,
                        groups: 1,
                        matches_per_club: games,
                        pots: if games == 8 { 4 } else { 6 },
                        max_opponents_per_association: 2,
                        automatic: 8,
                        playoff_teams: 16,
                        direct_places: direct,
                        qualifying_places: 36 - direct,
                        ..groups
                    };
                    rows.push(Self::club_cup(
                        2024,
                        2,
                        conf,
                        phase,
                        ProfileSource::LegacyDefault,
                    ));
                }
                rows.push(Self::club_cup(
                    1,
                    1,
                    conf,
                    groups,
                    ProfileSource::LegacyDefault,
                ));
            }
            rules
                .club_profiles
                .insert(CompetitionId::Continental(id), rows);
        }
        Ok(())
    }

    fn club_cup(
        from_year: u16,
        version: u16,
        conf: u32,
        format: ContinentalFormat,
        source: ProfileSource,
    ) -> ClubRules {
        ClubRules {
            from_year,
            version,
            source,
            association: AssociationId::Confederation(conf),
            format: ClubFormat::Continental(format),
            match_rules: MatchRules {
                bench_size: usize::from(ContinentalRegulations::BENCH_SIZE),
                ..MatchRules::modern()
            },
            tiebreak: TieBreakPolicy::default(),
            registration: if conf == 1 {
                Registration::Uefa {
                    senior: 25,
                    local: 8,
                    club_trained: 4,
                    amendments: 3,
                }
            } else {
                Registration::Libertadores
            },
            discipline: Discipline::Continental,
        }
    }
}
