//! Private conversations influence which player to check next. A report,
//! playing assessment and public interest still require their own decisions.
use crate::club::player::mind::observation::CareerComparison;
use crate::club::player::statistics::{AppearanceCompetition, AppearanceEvidence};
use crate::transfers::pipeline::{
    ClubTransferPlan, PlayerSummary, TransferRequest, TransferRequestStatus,
};
use crate::transfers::scouting::recruitment::ScoutPlayerMonitoring;
use crate::{Club, Player, PlayerPositionType, SimulatorData, Staff};
use chrono::{Datelike, NaiveDate, Weekday};
use rayon::prelude::*;
use rustc_hash::{FxHashMap, FxHashSet};
use std::cmp::Reverse;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::iter::once;
use std::sync::Arc;

#[cfg(feature = "career-census")]
#[derive(Debug)]
pub struct ScoutLead {
    pub player: u32,
    pub club: u32,
    pub recipient: u32,
    pub independent: usize,
    pub priority: f32,
    pub known: bool,
}

#[derive(Clone, Debug)]
pub(crate) struct ScoutTip {
    player: u32,
    fielding_club: u32,
    position: PlayerPositionType,
    recipient: u32,
    accounts: Vec<Account>,
}

#[derive(Clone, Debug)]
struct Account {
    club: u32,
    scout: u32,
    fixture: Arc<str>,
    played: NaiveDate,
}

struct Prospect {
    owner: Option<u32>,
    player: u32,
    club: u32,
    position: PlayerPositionType,
    youth: bool,
    league: u16,
    accounts: Vec<Account>,
}

#[derive(Default)]
struct ScoutNetwork {
    markets: FxHashMap<u32, FxHashMap<u32, Prospect>>,
}

impl Account {
    fn from_file(
        file: &ScoutPlayerMonitoring,
        club: u32,
        date: NaiveDate,
    ) -> Option<(Self, &AppearanceEvidence)> {
        if file.scout_passed
            || !file.is_active_interest()
            || file.last_observed >= date
            || file.times_watched == 0
            || file.confidence <= 0.0
        {
            return None;
        }
        let source = file
            .basis
            .as_ref()
            .and_then(|b| b.evidence.as_ref())
            .or_else(|| file.appearance_at_discovery.as_ref().map(|(_, e)| e))?;
        let row = &source.example;
        let played = row.context.date?;
        if played > file.last_observed || !(1..=42).contains(&(date - played).num_days()) {
            return None;
        }
        let fixture = row.context.fixture_id.clone().filter(|id| !id.is_empty())?;
        Some((
            Self {
                club,
                scout: file.scout_staff_id,
                fixture,
                played,
            },
            row,
        ))
    }

    fn strong(row: &AppearanceEvidence) -> bool {
        let c = &row.context;
        let competitive = matches!(
            c.competition,
            Some(AppearanceCompetition::League | AppearanceCompetition::DomesticCup)
        ) || c.youth_league(&c.competition_slug);
        competitive
            && c.national_side.is_none()
            && row.appearances == 1
            && row.minutes.is_some_and(|n| n >= 45)
            && row
                .performance
                .and_then(|m| m.rating)
                .is_some_and(|r| r >= 7.3)
    }

    fn run(player: &Player, source: &AppearanceEvidence, date: NaiveDate) -> bool {
        let mut days = 0u64;
        for row in player.public_appearances(date) {
            let Some(day) = row.context.date else {
                continue;
            };
            let age = (date - day).num_days();
            if (1..=42).contains(&age)
                && row.context.team_id == source.context.team_id
                && row.context.club_id == source.context.club_id
                && row.position == source.position
                && Self::strong(row)
            {
                days |= 1 << age;
            }
        }
        days.count_ones() >= 3
    }
}

type Contacts<'a> = FxHashMap<(u32, PlayerPositionType), Vec<Listener<'a>>>;
type Inbox = FxHashMap<u32, Vec<ScoutTip>>;

#[derive(Clone, Copy)]
struct Listener<'a> {
    club: &'a Club,
    scout: &'a Staff,
    division: u16,
    familiarity: u8,
}

impl Listener<'_> {
    /// Personal ties come first, followed by familiarity with this country.
    /// Stable pairs of scouts work the same circuit on subsequent Mondays.
    fn rank(&self, source: &Account) -> (Reverse<i16>, Reverse<u8>, u64, u32, u32) {
        let bond = self
            .scout
            .relations
            .get_staff(source.scout)
            .map_or(0, |r| r.level as i16);
        let mut h = DefaultHasher::new();
        (source.scout, self.scout.id).hash(&mut h);
        (
            Reverse(bond),
            Reverse(self.familiarity),
            h.finish(),
            self.club.id,
            self.scout.id,
        )
    }
}

impl Prospect {
    /// Independent scouts may introduce the player to different circles.
    /// Retelling one performance never grows the audience.
    fn sources(&self) -> Vec<&Account> {
        let mut sources: Vec<&Account> = Vec::new();
        for story in &self.accounts {
            if sources.iter().any(|a| {
                a.fixture == story.fixture || a.club == story.club || a.scout == story.scout
            }) {
                continue;
            }
            sources.push(story);
            if sources.len() == 3 {
                break;
            }
        }
        sources
    }
    fn audience<'a>(&'a self, listeners: &[Listener<'_>]) -> Vec<(&'a Account, Vec<(u32, u32)>)> {
        self.sources()
            .into_iter()
            .map(|source| {
                let informed: FxHashSet<_> = self
                    .accounts
                    .iter()
                    .filter(|a| a.fixture == source.fixture)
                    .map(|a| a.club)
                    .collect();
                let mut candidates: Vec<_> = listeners
                    .iter()
                    .filter(|l| {
                        l.club.id != self.club
                            && Some(l.club.id) != self.owner
                            && (self.youth || (self.league > 0 && self.league < l.division))
                            && !informed.contains(&l.club.id)
                            && l.scout.id != source.scout
                            && !l.club.is_rival(source.club)
                    })
                    .map(|l| (l.rank(source), l))
                    .collect();
                candidates.sort_unstable_by_key(|(rank, _)| *rank);
                let mut told = FxHashSet::default();
                let recipients = candidates
                    .into_iter()
                    .filter(|(_, l)| told.insert(l.club.id))
                    .take(4)
                    .map(|(_, l)| (l.club.id, l.scout.id))
                    .collect();
                (source, recipients)
            })
            .collect()
    }

    fn share(
        &self,
        audience: Vec<(&Account, Vec<(u32, u32)>)>,
        inbox: &mut Inbox,
        shared: &mut FxHashMap<u32, u8>,
    ) {
        let mut heard = FxHashMap::default();
        for (source, recipients) in audience {
            let count = shared.entry(source.scout).or_default();
            for (club, recipient) in recipients {
                if *count >= 8 {
                    break;
                }
                let tip = heard.entry(club).or_insert_with(|| ScoutTip {
                    player: self.player,
                    fielding_club: self.club,
                    position: self.position,
                    recipient,
                    accounts: Vec::new(),
                });
                tip.accounts.push(source.clone());
                *count += 1;
            }
        }
        for (club, tip) in heard {
            inbox.entry(club).or_default().push(tip);
        }
    }
}

impl ScoutTip {
    fn weight(&self, date: NaiveDate) -> f32 {
        self.accounts
            .iter()
            .zip([10.0, 5.0, 2.5])
            .filter_map(|(a, w)| {
                let age = (date - a.played).num_days();
                (1..=42)
                    .contains(&age)
                    .then_some(w * (1.0 - (age as f32 - 7.0).max(0.0) / 35.0))
            })
            .sum()
    }
    pub(super) fn player(&self) -> u32 {
        self.player
    }

    pub(super) fn matches(&self, target: &PlayerSummary) -> bool {
        self.player == target.player_id
            && self.fielding_club == target.club_id
            && target.coverage.covers(self.position)
    }
}

impl ClubTransferPlan {
    fn open_brief(request: &TransferRequest) -> bool {
        !matches!(
            request.status,
            TransferRequestStatus::Abandoned | TransferRequestStatus::Fulfilled
        )
    }

    fn interested_in(&self, position: PlayerPositionType) -> bool {
        self.transfer_requests
            .iter()
            .any(|r| r.position == position && Self::open_brief(r))
    }

    /// One row for a real scout who has heard a live lead. An existing file
    /// stays distinguishable from a newly introduced name.
    #[cfg(feature = "career-census")]
    pub fn scout_leads(&self, date: NaiveDate) -> impl Iterator<Item = ScoutLead> + '_ {
        self.scout_tips.iter().filter_map(move |tip| {
            let priority = tip.weight(date);
            if priority <= 0.0 || !self.interested_in(tip.position) {
                return None;
            }
            Some(ScoutLead {
                player: tip.player,
                club: tip.fielding_club,
                recipient: tip.recipient,
                independent: tip.accounts.len(),
                priority,
                known: self
                    .scout_monitoring
                    .iter()
                    .any(|file| file.player_id == tip.player && file.last_observed < date),
            })
        })
    }

    pub(crate) fn tip_priority(&self, target: &PlayerSummary, date: NaiveDate) -> f32 {
        self.scout_tips
            .iter()
            .find(|t| t.matches(target) && self.interested_in(t.position))
            .map_or(0.0, |t| t.weight(date))
    }
}

impl ScoutNetwork {
    fn collect(data: &SimulatorData, date: NaiveDate) -> Self {
        let reports: Vec<_> = data
            .continents
            .par_iter()
            .flat_map(|area| area.countries.par_iter())
            .flat_map(|country| country.clubs.par_iter())
            .flat_map_iter(|club| {
                let plan = &club.transfer_plan;
                plan.scout_monitoring.iter().filter_map(move |file| {
                    let (story, row) = Account::from_file(file, club.id, date)?;
                    if !Account::strong(row)
                        || !club.teams.scouts(date).any(|s| s.id == story.scout)
                    {
                        return None;
                    }
                    let (market, prospect) =
                        Self::prospect(data, file.player_id, &story, row, date)?;
                    Some((market, prospect, story))
                })
            })
            .collect();
        let mut network = Self::default();
        for (market, prospect, story) in reports {
            let player = network
                .markets
                .entry(market)
                .or_default()
                .entry(prospect.player);
            let (position, club) = (prospect.position, prospect.club);
            let player = player.or_insert(prospect);
            if player.position == position && player.club == club {
                player.accounts.push(story);
            }
        }
        for players in network.markets.values_mut() {
            for p in players.values_mut() {
                p.accounts
                    .sort_by_key(|a| (Reverse(a.played), a.club, a.scout));
            }
        }
        network
    }

    fn prospect(
        data: &SimulatorData,
        id: u32,
        story: &Account,
        row: &AppearanceEvidence,
        date: NaiveDate,
    ) -> Option<(u32, Prospect)> {
        let context = &row.context;
        let (club, team, position) = (context.club_id?, context.team_id?, row.position?);
        let side = data.team(team).filter(|s| s.club_id == club)?;
        let country = data.country_by_club(club)?;
        let p = side.players.find(id)?;
        if p.parent_club_id() == Some(story.club)
            || story.club == club
            || !Account::run(p, row, date)
        {
            return None;
        }
        let league = context
            .league_reputation
            .unwrap_or_else(|| country.club_league(club).map_or(0, |l| l.reputation));
        Some((
            country.id,
            Prospect {
                owner: p.parent_club_id(),
                player: id,
                club,
                position,
                youth: side.team_type.is_youth(),
                league,
                accounts: Vec::new(),
            },
        ))
    }

    fn contacts<'a>(&self, data: &'a SimulatorData, date: NaiveDate) -> Contacts<'a> {
        let mut contacts = Contacts::default();
        for country in data.continents.iter().flat_map(|c| &c.countries) {
            for club in &country.clubs {
                let mut positions = FxHashSet::default();
                for request in &club.transfer_plan.transfer_requests {
                    if ClubTransferPlan::open_brief(request) {
                        positions.insert(request.position);
                    }
                }
                if positions.is_empty() {
                    continue;
                }
                let division = country.club_league(club.id).map_or(0, |l| l.reputation);
                for scout in club.teams.scouts(date) {
                    let knowledge = &scout.staff_attributes.knowledge;
                    let known = knowledge
                        .known_countries
                        .iter()
                        .filter(|c| c.level > 0 && c.country_id != country.id)
                        .map(|c| (c.country_id, c.level));
                    for (market, familiarity) in once((country.id, 100)).chain(known) {
                        if !self.markets.contains_key(&market) {
                            continue;
                        }
                        let listener = Listener {
                            club,
                            scout,
                            division,
                            familiarity,
                        };
                        for &position in &positions {
                            contacts
                                .entry((market, position))
                                .or_default()
                                .push(listener);
                        }
                    }
                }
            }
        }
        contacts
    }

    fn circulate(&self, data: &SimulatorData, date: NaiveDate) -> Inbox {
        let contacts = self.contacts(data, date);
        let mut inbox = Inbox::default();
        let mut stories: Vec<_> = self
            .markets
            .iter()
            .flat_map(|(&market, players)| players.values().map(move |p| (market, p)))
            .collect();
        stories.par_sort_unstable_by_key(|(_, p)| (Reverse(p.accounts[0].played), p.player));
        // Rank prospective listeners independently. A scout's limit of
        // eight conversations still goes to the most recent stories first.
        let audiences: Vec<_> = stories
            .into_par_iter()
            .filter_map(|(market, player)| {
                let listeners = contacts.get(&(market, player.position))?;
                Some((player, player.audience(listeners)))
            })
            .collect();
        let mut shared = FxHashMap::default();
        for (player, audience) in audiences {
            player.share(audience, &mut inbox, &mut shared);
        }
        inbox
            .par_iter_mut()
            .for_each(|(_, tips)| Self::prioritise(tips, date));
        inbox
    }

    fn prioritise(heard: &mut Vec<ScoutTip>, date: NaiveDate) {
        heard.sort_by_key(|t| {
            (
                Reverse((t.weight(date) * 100.0) as u16),
                t.player,
                t.recipient,
            )
        });
        let mut counts = FxHashMap::default();
        heard.retain(|t| {
            let n = counts.entry(t.recipient).or_insert(0);
            *n += 1;
            *n <= 2
        });
        heard.truncate(6);
    }
}

impl SimulatorData {
    pub(crate) fn share_scout_tips(&mut self, date: NaiveDate) {
        if date.weekday() != Weekday::Mon || !CareerComparison::enabled() {
            return;
        }
        let mut inbox = ScoutNetwork::collect(self, date).circulate(self, date);
        for country in self.continents.iter_mut().flat_map(|c| &mut c.countries) {
            for club in &mut country.clubs {
                club.transfer_plan.scout_tips = inbox.remove(&club.id).unwrap_or_default();
            }
        }
    }
}

#[cfg(test)]
mod tests;
