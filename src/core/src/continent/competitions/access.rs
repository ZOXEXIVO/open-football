//! Qualification is committed before the first draw. Changes in a new
//! domestic season cannot move a club between the August fields.
use super::registration::Review;
use super::{
    CHAMPIONS_LEAGUE_ID, CONFERENCE_LEAGUE_ID, COPA_LIBERTADORES_ID, CompetitionStage,
    CompetitionTier, ContinentalMatch, ContinentalQualification, EUROPA_LEAGUE_ID,
};
use crate::competitions::rules::{ClubFormat, FootballRules};
use crate::continent::Continent;
use crate::r#match::MatchRules;
use crate::{CompetitionId, Country, InternationalCalendar};
use chrono::{Datelike, Duration, NaiveDate, Weekday};
use rand::SeedableRng;
use rand::rngs::SmallRng;
use rand::seq::SliceRandom;
use rustc_hash::{FxHashMap, FxHashSet};

/// A certified finishing order in club ids. Without an opening record,
/// the seeded pool represents eligible clubs for preliminary games only.
#[derive(Clone, Debug)]
pub struct DomesticSource {
    pub association: u32,
    pub source_year: u16,
    pub league_ids: Vec<u32>,
    pub clubs: Vec<u32>,
    pub cup: Option<u32>,
    pub preliminary: bool,
}

impl DomesticSource {
    pub fn freeze(country: &Country, draw: NaiveDate) -> Option<Self> {
        let calendar = ContinentalQualification::qualifying_league(country)?
            .settings
            .season_calendar();
        let mut source_year = draw.year() as u16;
        while calendar.playing_window(source_year).1 >= draw {
            source_year = source_year.checked_sub(1)?;
        }
        let league_ids: Vec<_> = ContinentalQualification::top_flights(country)
            .map(|l| l.id)
            .collect();
        let clubs: FxHashMap<_, _> = country
            .clubs
            .iter()
            .filter_map(|c| c.teams.main_team_id().map(|team| (team, c.id)))
            .collect();
        let rows = ContinentalQualification::frozen_rows(country, source_year);
        let preliminary = rows.is_none();
        let ordered = if let Some(rows) = rows {
            rows.iter()
                .filter_map(|r| clubs.get(&r.team_id).copied())
                .collect()
        } else {
            // No invented champion. Shuffle a canonical set with the
            // edition and association as the seed, then play for admission.
            let seed = (u64::from(country.id) << 32) | u64::from(source_year);
            let mut field: Vec<_> = country
                .clubs
                .iter()
                .filter(|c| c.league_id().is_some_and(|id| league_ids.contains(&id)))
                .map(|club| club.id)
                .collect();
            field.sort_unstable();
            field.shuffle(&mut SmallRng::seed_from_u64(seed));
            field
        };
        let cup = country
            .domestic_cup
            .as_ref()
            .and_then(|cup| {
                let year = i32::from(source_year);
                if cup.season_start_year == year {
                    cup.champion(&country.clubs)
                } else {
                    cup.past_champions
                        .iter()
                        .find(|r| r.season_start_year == year)
                        .map(|r| r.champion_team_id)
                }
            })
            .and_then(|id| clubs.get(&id).copied());
        Some(Self {
            association: country.id,
            source_year,
            league_ids,
            clubs: ordered,
            cup,
            preliminary,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EntryRoute {
    Opening,
    Holder,
    Cup,
    League(usize),
    Replacement,
    Preliminary,
    QualifyingExit(CompetitionTier),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Nomination {
    pub club: u32,
    pub route: EntryRoute,
}

/// Evidence attached to each player reaction when a main field is committed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ContinentalEntry {
    pub club: u32,
    pub year: u16,
    pub tier: CompetitionTier,
    pub league_phase: bool,
}

#[derive(Clone, Debug)]
pub struct FieldAccess {
    pub tier: CompetitionTier,
    pub draw_on: NaiveDate,
    pub version: u16,
    pub rules: MatchRules,
    pub places: usize,
    pub direct_places: usize,
    pub league_phase: bool,
    pub nominations: Vec<Nomination>,
    pub direct: Vec<u32>,
    pub confirmed: Vec<u32>,
    pub deferred: Option<String>,
    pub feeder: Option<CompetitionTier>,
    pub eliminated: Vec<u32>,
    pub qualifying: Vec<u32>,
    pending: Vec<(u32, u32)>,
    recorded: usize,
    pub started: bool,
}

impl FieldAccess {
    pub fn new(tier: CompetitionTier, year: u16, rules: &FootballRules) -> Self {
        let (id, day, feeder) = match tier {
            CompetitionTier::ChampionsLeague => (CHAMPIONS_LEAGUE_ID, 15, None),
            CompetitionTier::EuropaLeague => {
                (EUROPA_LEAGUE_ID, 20, Some(CompetitionTier::ChampionsLeague))
            }
            CompetitionTier::ConferenceLeague => (
                CONFERENCE_LEAGUE_ID,
                25,
                Some(CompetitionTier::EuropaLeague),
            ),
            CompetitionTier::CopaLibertadores => (COPA_LIBERTADORES_ID, 16, None),
        };
        let profile = rules.club(CompetitionId::Continental(id), year);
        let format = profile.and_then(|p| match &p.format {
            ClubFormat::Continental(f) => Some(f),
            _ => None,
        });
        let places = format.map_or(32, |f| usize::from(f.field));
        let direct_places = format.map_or(if id == COPA_LIBERTADORES_ID { 32 } else { 12 }, |f| {
            usize::from(f.direct_places)
        });
        let (month, day) = format.map_or((8, day), |f| {
            (u32::from(f.draw_month), u32::from(f.draw_day))
        });
        Self {
            tier,
            draw_on: NaiveDate::from_ymd_opt(year.into(), month, day)
                .expect("validated draw calendar"),
            version: profile.map_or(1, |p| p.version),
            rules: profile.map_or_else(MatchRules::modern, |p| p.match_rules),
            places,
            direct_places,
            league_phase: format.is_some_and(|f| f.groups == 1),
            nominations: Vec::new(),
            direct: Vec::new(),
            confirmed: Vec::new(),
            deferred: None,
            feeder: feeder.filter(|_| direct_places < places),
            eliminated: Vec::new(),
            qualifying: Vec::new(),
            pending: Vec::new(),
            recorded: 0,
            started: false,
        }
    }

    fn competition(&self) -> CompetitionId {
        CompetitionId::Continental(match self.tier {
            CompetitionTier::ChampionsLeague => CHAMPIONS_LEAGUE_ID,
            CompetitionTier::EuropaLeague => EUROPA_LEAGUE_ID,
            CompetitionTier::ConferenceLeague => CONFERENCE_LEAGUE_ID,
            CompetitionTier::CopaLibertadores => COPA_LIBERTADORES_ID,
        })
    }

    fn nominate(&mut self, club: u32, route: EntryRoute, claimed: &mut FxHashSet<u32>) -> bool {
        if club == 0 || !claimed.insert(club) {
            return false;
        }
        self.nominations.push(Nomination { club, route });
        true
    }

    /// The published cup route replaces the last domestic nomination.
    /// Higher-tier overlap passes the vacancy down that association's table.
    pub(crate) fn domestic(
        &mut self,
        rank: usize,
        source: &DomesticSource,
        claimed: &mut FxHashSet<u32>,
    ) {
        let Some((skip, take)) = ContinentalQualification::band(&self.tier, rank) else {
            return;
        };
        let mut left = take;
        if matches!(
            self.tier,
            CompetitionTier::EuropaLeague | CompetitionTier::CopaLibertadores
        ) && let Some(id) = source.cup
            && self.nominate(id, EntryRoute::Cup, claimed)
        {
            left -= 1;
        }
        let start = if source.preliminary { 0 } else { skip };
        for (index, &club) in source.clubs.iter().enumerate().skip(start) {
            if left == 0 {
                break;
            }
            let route = if source.preliminary {
                EntryRoute::Preliminary
            } else if index >= skip + take {
                EntryRoute::Replacement
            } else {
                EntryRoute::League(index + 1)
            };
            if self.nominate(club, route, claimed) {
                left -= 1;
            }
        }
    }

    /// A short access list is filled in finishing-position order across
    /// eligible associations. Preliminary entrants must earn a place.
    fn fill_vacancies(&mut self, sources: &[DomesticSource], claimed: &mut FxHashSet<u32>) {
        let all_preliminary = self
            .nominations
            .iter()
            .all(|n| n.route == EntryRoute::Preliminary);
        let target = if all_preliminary {
            self.places * 2
        } else {
            self.places
        };
        let depth = sources
            .iter()
            .map(|s| s.clubs.len())
            .max()
            .unwrap_or_default();
        for index in 0..depth {
            for (rank, source) in sources.iter().enumerate() {
                if self.nominations.len() >= target {
                    return;
                }
                if ContinentalQualification::band(&self.tier, rank).is_none() {
                    continue;
                }
                if let Some(&club) = source.clubs.get(index) {
                    let route = if source.preliminary {
                        EntryRoute::Preliminary
                    } else {
                        EntryRoute::Replacement
                    };
                    self.nominate(club, route, claimed);
                }
            }
        }
        if all_preliminary && self.nominations.len() < target {
            self.deferred = Some(format!(
                "Opening qualifying field needs {} more eligible clubs",
                target - self.nominations.len()
            ));
        }
    }

    pub fn enter(&mut self, exits: &[u32]) {
        if self.started {
            return;
        }
        self.started = true;
        if let Some(feeder) = &self.feeder {
            for &club in exits {
                if !self.nominations.iter().any(|n| n.club == club) {
                    self.nominations.push(Nomination {
                        club,
                        route: EntryRoute::QualifyingExit(feeder.clone()),
                    });
                }
            }
        }
        if self.nominations.len() < self.places {
            self.deferred = Some(format!(
                "Missing {} of {} places",
                self.places - self.nominations.len(),
                self.places
            ));
            return;
        }
        // A completely direct format with surplus claims must play off
        // the contested last places instead of truncating the nominees.
        let excess = self.nominations.len() - self.places;
        let direct = if self.direct_places == self.places {
            self.places.saturating_sub(excess)
        } else {
            self.direct_places
        };
        for n in &self.nominations {
            if self.direct.len() < direct
                && !matches!(
                    n.route,
                    EntryRoute::QualifyingExit(_) | EntryRoute::Preliminary
                )
            {
                self.direct.push(n.club);
            } else {
                self.qualifying.push(n.club);
            }
        }
    }

    fn accept_round(&mut self, results: &[(u32, u32)]) -> bool {
        let expected = self.recorded + self.pending.len();
        let Some(played) = results.get(self.recorded..expected) else {
            return false;
        };
        let mut lost = FxHashSet::default();
        for &(home, away) in &self.pending {
            let Some(&(_, loser)) = played
                .iter()
                .find(|&&(w, l)| (w, l) == (home, away) || (w, l) == (away, home))
            else {
                return false;
            };
            lost.insert(loser);
        }
        self.recorded = expected;
        self.eliminated.extend(
            self.qualifying
                .iter()
                .filter(|&id| lost.contains(id))
                .copied(),
        );
        self.qualifying.retain(|id| !lost.contains(id));
        self.pending.clear();
        true
    }

    fn qualifying_date(&self, today: NaiveDate) -> Option<NaiveDate> {
        (1..=28)
            .map(|days| today + Duration::days(days))
            .find(|&day| {
                let night = match self.tier {
                    CompetitionTier::ChampionsLeague | CompetitionTier::CopaLibertadores => {
                        Weekday::Wed
                    }
                    _ => Weekday::Thu,
                };
                day.weekday() == night && InternationalCalendar::window_on(day).is_none()
            })
    }

    /// The highest seeds receive byes. Every other club must win a
    /// single-match qualifier before the next draw can take place.
    pub fn progress(&mut self, today: NaiveDate, results: &[(u32, u32)]) -> Vec<ContinentalMatch> {
        if !self.started
            || self.deferred.is_some()
            || !self.confirmed.is_empty()
            || !self.accept_round(results)
        {
            return Vec::new();
        }
        let excess = (self.qualifying.len() + self.direct.len()).saturating_sub(self.places);
        let count = excess.min(self.qualifying.len() / 2);
        if count == 0 {
            return Vec::new();
        }
        let Some(date) = self.qualifying_date(today) else {
            self.deferred = Some(format!(
                "No qualifying date after {today} for {:?}",
                self.qualifying
            ));
            return Vec::new();
        };
        let field = &self.qualifying[self.qualifying.len() - 2 * count..];
        let mut games = Vec::with_capacity(count);
        for i in 0..count {
            let (home, away) = (field[i], field[field.len() - 1 - i]);
            self.pending.push((home, away));
            games.push(ContinentalMatch {
                date,
                home_team: home,
                away_team: away,
                stage: CompetitionStage::Qualifying,
                match_id: String::new(),
                result: None,
            });
        }
        games
    }

    pub fn ready(&self) -> bool {
        self.started
            && self.deferred.is_none()
            && self.pending.is_empty()
            && self.direct.len() + self.qualifying.len() == self.places
    }

    pub fn entrants(&self) -> Vec<u32> {
        self.direct
            .iter()
            .chain(&self.qualifying)
            .copied()
            .collect()
    }
}

#[derive(Clone, Debug)]
pub struct ContinentalAllocation {
    pub year: u16,
    pub sources: Vec<DomesticSource>,
    pub associations: FxHashMap<u32, u32>,
    pub fields: Vec<FieldAccess>,
}

impl ContinentalAllocation {
    pub fn freeze(continent: &Continent, rules: &FootballRules, today: NaiveDate) -> Option<Self> {
        let year = today.year() as u16;
        let mut fields: Vec<_> = ContinentalQualification::tiers(continent)
            .iter()
            .map(|t| FieldAccess::new(t.clone(), year, rules))
            .collect();
        let first = fields.iter().map(|f| f.draw_on).min()?;
        if today < first - Duration::days(42) {
            return None;
        }
        let sources: Vec<_> = ContinentalQualification::ranked_countries(continent)
            .into_iter()
            .filter_map(|country| DomesticSource::freeze(country, first))
            .collect();
        let associations: FxHashMap<_, _> = continent
            .countries
            .iter()
            .flat_map(|country| country.clubs.iter().map(move |club| (club.id, country.id)))
            .collect();
        let clubs: FxHashMap<_, _> = continent
            .countries
            .iter()
            .flat_map(|country| &country.clubs)
            .map(|club| (club.id, club))
            .collect();
        let mut claimed = FxHashSet::default();
        for field in &mut fields {
            if let Some(entry) = rules.opening.entries.iter().find(|r| {
                r.edition.competition == field.competition()
                    && r.edition.start_year == year
                    && r.edition.profile_version == field.version
            }) {
                field.feeder = None;
                field.direct_places = field.places;
                for &club in &entry.club_ids {
                    if !associations.contains_key(&club)
                        || !field.nominate(club, EntryRoute::Opening, &mut claimed)
                    {
                        field.deferred =
                            Some(format!("Invalid or overlapping opening entrant {club}"));
                    }
                }
                continue;
            }
            if sources.iter().all(|s| s.preliminary) {
                field.feeder = None;
                if today >= first {
                    field.deferred =
                        Some("Opening draw deferred until a complete source season".into());
                    continue;
                }
            }
            let cups = &continent.continental_competitions;
            let holder = match field.tier {
                CompetitionTier::ChampionsLeague => cups.champions_league.final_result(),
                CompetitionTier::EuropaLeague => cups.europa_league.final_result(),
                CompetitionTier::ConferenceLeague => cups.conference_league.final_result(),
                CompetitionTier::CopaLibertadores => cups.copa_libertadores.final_result(),
            };
            if let Some((id, _)) = holder
                && associations.contains_key(&id)
            {
                field.nominate(id, EntryRoute::Holder, &mut claimed);
            }
            // Only the seeded pool for missing historical standings is
            // discretionary. Keep certified results and explicit entries intact.
            let review = Review::for_stage(&field.tier, year, CompetitionStage::Qualifying, rules);
            let day = field.qualifying_date(today).unwrap_or(field.draw_on);
            let mut candidates = sources.clone();
            for (rank, source) in candidates.iter_mut().enumerate() {
                if source.preliminary {
                    source.clubs.retain(|id| {
                        clubs
                            .get(id)
                            .is_some_and(|club| review.has_keeper_cover(club, day))
                    });
                }
                field.domestic(rank, source, &mut claimed);
            }
            field.fill_vacancies(&candidates, &mut claimed);
        }
        Some(Self {
            year,
            sources,
            associations,
            fields,
        })
    }
}
