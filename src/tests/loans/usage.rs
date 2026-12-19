use super::LoanAudit;
use chrono::NaiveDate;
use simulator_core::club::player::happiness::{CompletedLoanSpell, LoanReturnReason};
use simulator_core::club::player::model::registration::LoanSpellId;
use simulator_core::r#match::MatchResult;
use simulator_core::r#match::squad::selection::observation::{
    CandidateEligibility, LoanConsideration, SelectionObserver, SelectionPool,
};
use simulator_core::world::SimulatorData;
use simulator_core::{Person, TeamType};
use std::collections::{BTreeMap, HashMap};
use std::mem::take;
use std::sync::Mutex;

type Ending = (LoanSpellId, NaiveDate, &'static str);
static ENDINGS: Mutex<Vec<Ending>> = Mutex::new(Vec::new());

impl LoanAudit {
    /// Compare the standing order with the one the selector would hear
    /// before today's tick. The two can differ after a registration.
    pub(super) fn keeper_orders(&self, world: &SimulatorData, day: NaiveDate) {
        let mut keys: Vec<_> = self.active.keys().copied().collect();
        keys.sort_unstable();
        for (buyer, id) in keys {
            let Some(p) = world.player(id).filter(|p| p.position().is_goalkeeper()) else {
                continue;
            };
            let Some(loan) = p
                .contract_loan
                .as_ref()
                .filter(|l| l.loan_to_club_id == Some(buyer))
            else {
                continue;
            };
            let Some(club) = world.club(buyer) else {
                continue;
            };
            let room = club.keeper_room(day);
            let plan = club.keeper_plan().and_then(|k| k.number_one());
            let brief = club.keeper_selection_brief(day).unwrap_or_default();
            let grade = loan.loan_arrival_assessment.map_or(0, |(_, g)| g);
            let level = |key| {
                room.iter()
                    .find(|k| Some(k.player_id) == key)
                    .map_or(0, |k| k.level)
            };
            println!(
                "gloves {day} {id} {buyer} {grade} {} {} {} {} {} {}",
                loan.loan_drills_confirmed,
                level(Some(id)),
                plan.unwrap_or_default(),
                brief.number_one.unwrap_or_default(),
                level(brief.number_one),
                brief.deputy.unwrap_or_default()
            );
        }
    }
}

#[derive(Default)]
struct Outcome {
    ended: Option<(NaiveDate, &'static str)>,
    home_minutes: u64,
    home_games: u32,
    departed: bool,
}

#[derive(Default)]
pub(super) struct ReturnCensus(BTreeMap<LoanSpellId, Outcome>);

impl ReturnCensus {
    pub fn open(&mut self, id: LoanSpellId) {
        self.0.entry(id).or_default();
    }

    pub fn observe(id: LoanSpellId, spell: &CompletedLoanSpell) {
        use LoanReturnReason::*;
        let date = spell.ended;
        assert_eq!(spell.registration, id.registration);
        assert_eq!(spell.scheduled_end, Some(id.expires));
        assert_eq!(spell.parent_club_id, id.owner.unwrap_or_default());
        assert_eq!(spell.borrower_club_id, id.borrower);
        let decision = spell.returned.unwrap();
        if let Some(job) = decision.job() {
            assert!(date < job.fixture && job.fixture < id.expires);
            assert!(spell.parent_seq.is_some());
        }
        let route = match decision {
            Release(review) | Recall(review) => {
                assert!(review.discussed < review.reviewed && review.reviewed <= date);
                assert!(review.role.share >= 0.25 && review.role.share > review.role.away_share);
                assert!(review.subsequent.eligible >= 3);
                assert!(review.total.eligible >= review.subsequent.eligible + 6);
                for usage in [review.total, review.subsequent] {
                    assert!(usage.tracked);
                    if let Some(share) = spell.promised_share {
                        assert!(2 * usage.minutes < usage.delivery(Some(share)).unwrap().due);
                    } else {
                        assert_eq!((usage.appearances, usage.minutes), (0, 0));
                    }
                }
                if matches!(decision, Release(_)) {
                    "surplus"
                } else {
                    "minutes"
                }
            }
            Emergency { absent, .. } => {
                assert_ne!(absent, id.player);
                "emergency"
            }
            Cancellation => "cancelled",
            EndOfSpell => {
                assert!(date >= id.expires);
                "expiry"
            }
        };
        ENDINGS.lock().unwrap().push((id, date, route));
    }

    pub fn close(&mut self, world: &SimulatorData, day: NaiveDate) {
        for (id, date, reason) in take(&mut *ENDINGS.lock().unwrap()) {
            if let Some(record) = self.0.get_mut(&id) {
                assert!(record.ended.replace((date, reason)).is_none());
            }
        }
        for (id, record) in &mut self.0 {
            if record.departed {
                continue;
            }
            let current = world.player_with_team(id.player);
            if record.ended.is_none()
                && current.is_none_or(|(p, t)| p.loan_spell_id(t.club_id) != Some(*id))
            {
                record.ended = Some((day, "other"));
            }
            if record.ended.is_some() {
                record.departed = day >= id.expires
                    || current
                        .is_none_or(|(p, team)| Some(team.club_id) != id.owner || p.is_on_loan());
            }
        }
    }

    fn played(&mut self, day: NaiveDate, club: u32, player: u32, minutes: u64) {
        let first = LoanSpellId {
            player,
            registration: 0,
            owner: None,
            borrower: 0,
            started: None,
            expires: NaiveDate::MIN,
        };
        for (id, record) in self
            .0
            .range_mut(first..)
            .take_while(|(id, _)| id.player == player)
        {
            if !record.departed
                && id.owner == Some(club)
                && record.ended.is_some_and(|(returned, _)| returned < day)
            {
                record.home_games += 1;
                record.home_minutes += minutes;
            }
        }
    }

    pub fn report(&self, until: NaiveDate) {
        for (id, record) in &self.0 {
            let (date, reason) = record.ended.unwrap_or((until, "open"));
            let Some(started) = id.started else { continue };
            let early = record.early(id, until);
            println!(
                "outcome {} {} {} {} {started} {} {date} {reason} {early} {} {} {}",
                id.player,
                id.registration,
                id.owner.unwrap_or_default(),
                id.borrower,
                id.expires,
                (date - started).num_days(),
                record.home_games,
                record.home_minutes
            );
        }
    }
}

impl Outcome {
    fn early(&self, id: &LoanSpellId, until: NaiveDate) -> bool {
        id.expires < until
            && self.ended.is_some_and(|(date, route)| {
                date < id.expires && matches!(route, "surplus" | "minutes" | "emergency")
            })
    }
}

#[test]
fn count_only_observed_early_returns_from_mature_registrations() {
    let start = NaiveDate::from_ymd_opt(2026, 9, 3).unwrap();
    let id = LoanSpellId {
        player: 42,
        registration: 3,
        owner: Some(1),
        borrower: 2,
        started: Some(start),
        expires: NaiveDate::from_ymd_opt(2027, 5, 18).unwrap(),
    };
    let mut census = ReturnCensus::default();
    census.open(id);
    census.open(id);
    assert_eq!(census.0.len(), 1);
    let until = id.expires.succ_opt().unwrap();
    let record = census.0.get_mut(&id).unwrap();
    assert!(!record.early(&id, until));
    for reason in ["other", "cancelled", "purchase"] {
        record.ended = Some((start, reason));
        assert!(!record.early(&id, until));
    }
    for reason in ["surplus", "minutes", "emergency"] {
        record.ended = Some((id.expires, reason));
        assert!(!record.early(&id, until));
        record.ended = Some((start, reason));
        assert!(!record.early(&id, id.expires));
        assert!(record.early(&id, until));
    }
    census.played(start.succ_opt().unwrap(), 1, 42, 63);
    assert_eq!(census.0[&id].home_minutes, 63);
}

#[derive(Default)]
pub(super) struct Spell {
    pub start: NaiveDate,
    registration: u32,
    owner: u32,
    target: Option<u16>,
    share: Option<f32>,
    official: u32,
    debut: Option<NaiveDate>,
    eligible: u32,
    appearances: u32,
    starts: u32,
    minutes: u64,
    junior: u64,
    missing: u32,
    injured: u32,
    first: Option<NaiveDate>,
}
impl Spell {
    pub fn registered(
        day: NaiveDate,
        id: LoanSpellId,
        target: Option<u16>,
        share: Option<f32>,
    ) -> Self {
        Self {
            start: day,
            registration: id.registration,
            owner: id.owner.unwrap_or(0),
            target,
            share,
            ..Default::default()
        }
    }
    pub fn missed(&mut self) {
        self.missing += 1;
    }

    fn appearance(&mut self, day: NaiveDate, started: bool, minutes: Option<u64>) {
        self.official += 1;
        self.debut.get_or_insert(day);
        self.starts += u32::from(started);
        let Some(minutes) = minutes else {
            self.missing += 1;
            return;
        };
        self.minutes += minutes;
        if minutes > 0 {
            self.first.get_or_insert(day);
            self.appearances += 1;
        }
    }

    fn verdict(&self, closed: bool) -> &'static str {
        if !closed {
            "open"
        } else if self.missing > 0 {
            "incomplete"
        } else if self.eligible == 0 {
            "ineligible"
        } else if self.minutes == 0 {
            "unused"
        } else {
            "played"
        }
    }

    fn delivery(&self) -> Option<bool> {
        let appearances = self.target.map(|t| self.official >= u32::from(t));
        let minutes = self
            .share
            .map(|s| self.minutes >= (90.0 * self.eligible as f32 * s).round() as u64);
        match (appearances, minutes) {
            (Some(a), Some(m)) => Some(a && m),
            _ => appearances.or(minutes),
        }
    }

    pub fn print(&self, club: u32, player: u32, day: NaiveDate, closed: bool) {
        let verdict = self.verdict(closed);
        let delivery = if matches!(verdict, "unused" | "played") {
            self.delivery()
        } else {
            None
        };
        println!(
            "delivery {} {day} {player} {} {club} {} {verdict} {} {} {} {} {} {:?} {:?} {delivery:?}",
            self.start,
            self.owner,
            self.registration,
            self.eligible,
            self.official,
            self.appearances,
            self.starts,
            self.minutes,
            self.debut,
            self.first
        );
        println!(
            "usage {} {player} {club} {day} {closed} {} {} {} {} {} {} {:?} {}",
            self.start,
            self.eligible,
            self.appearances,
            self.starts,
            self.minutes,
            self.junior,
            self.missing,
            self.first,
            self.injured
        );
    }
}
#[test]
fn closed_observed_spells_with_eligible_games_supply_the_unused_count() {
    let day = NaiveDate::from_ymd_opt(2027, 9, 3).unwrap();
    let mut spell = Spell {
        share: Some(0.5),
        target: Some(2),
        ..Default::default()
    };
    assert_eq!(spell.verdict(true), "ineligible");
    spell.eligible = 2;
    assert_eq!(spell.verdict(false), "open");
    spell.appearance(day, false, Some(0));
    assert_eq!((spell.official, spell.appearances), (1, 0));
    assert_eq!(spell.verdict(true), "unused");
    assert_eq!(spell.delivery(), Some(false));
    spell.appearance(day.succ_opt().unwrap(), true, Some(90));
    assert_eq!(spell.delivery(), Some(true));
    assert_ne!(spell.first, spell.debut);
    spell.appearance(day, false, None);
    assert_eq!(spell.verdict(true), "incomplete");
}

struct Sheet {
    club: u32,
    trials: BTreeMap<u32, CandidateEligibility>,
    main: bool,
    loans: Vec<u32>,
    considerations: BTreeMap<u32, (u32, LoanConsideration)>,
    young: Vec<u32>,
    youth_league: Option<u32>,
    residents: Vec<u32>,
    guests: Vec<(u32, bool)>,
}
#[derive(Default)]
pub(super) struct Sheets(Mutex<Vec<Sheet>>);
impl SelectionObserver for Sheets {
    fn selected(&self, pool: SelectionPool<'_>) -> u64 {
        let youth_league = pool
            .team
            .league_id
            .filter(|_| pool.team.team_type.is_youth());
        if pool.context.is_friendly && youth_league.is_none() {
            return 0;
        }
        let club = pool.team.club_id;
        let mut trials = BTreeMap::new();
        let mut considerations = BTreeMap::new();
        if pool.team.team_type == TeamType::Main {
            for p in pool.team.players.iter().chain(pool.offered.iter().copied()) {
                if p.is_loaned_in_at(club)
                    && let Some(view) = pool.consideration(p)
                {
                    if !view.ordinary
                        && view.eligibility.in_pool()
                        && let Some(slot) = view.position
                        && let Some([level, confidence, local, weight]) =
                            pool.loan_evidence(p, slot)
                        && let Some(loan) = p.contract_loan.as_ref()
                    {
                        println!(
                            "loan_evidence {} {} {club} {slot:?} {level} {confidence} {local} {weight} {:?} {}",
                            pool.context.date,
                            p.id,
                            loan.loan_arrival_assessment,
                            loan.loan_drills_confirmed
                        );
                    }
                    considerations
                        .insert(p.id, (p.loan_spell_id(club).unwrap().registration, view));
                }
                let h = &p.mind.career.history;
                if h.owner == club && h.home.trial.is_some() {
                    let own = pool.team.players.contains(p.id);
                    let accepted = pool.available.iter().any(|q| q.id == p.id);
                    trials.insert(p.id, CandidateEligibility::of(&pool, p, own, accepted));
                }
            }
        }
        let mut sheets = self.0.lock().unwrap();
        sheets.push(Sheet {
            club,
            trials,
            considerations,
            main: pool.team.team_type == TeamType::Main,
            youth_league,
            residents: if youth_league.is_some() {
                pool.team.players.iter().map(|p| p.id).collect()
            } else {
                Vec::new()
            },
            guests: pool
                .available
                .iter()
                .filter(|p| pool.context.development_guest_ids.contains(&p.id))
                .map(|p| (p.id, p.position().is_goalkeeper()))
                .collect(),
            loans: pool
                .available
                .iter()
                .filter(|p| p.is_loaned_in_at(club))
                .map(|p| p.id)
                .collect(),
            young: pool
                .available
                .iter()
                .filter(|p| p.age(pool.context.date) <= 21 && !p.is_on_loan())
                .map(|p| p.id)
                .collect(),
        });
        sheets.len() as u64
    }
}
impl Sheets {
    /// League match records also cover the youth games outside the loan census.
    fn guest_starts(day: NaiveDate, games: &[MatchResult], sheets: &[Sheet]) {
        let mut sides = HashMap::<u32, usize>::new();
        for raw in games.iter().filter_map(|g| g.details.as_ref()) {
            for side in [&raw.left_team_players, &raw.right_team_players] {
                for &id in side.main.iter().chain(&side.substitutes_used) {
                    *sides.entry(id).or_default() += 1;
                }
            }
        }
        for game in games {
            let Some(raw) = &game.details else { continue };
            for side in [&raw.left_team_players, &raw.right_team_players] {
                let Some(idx) = side.selection.observation.checked_sub(1) else {
                    continue;
                };
                let sheet = &sheets[idx as usize];
                if sheet.youth_league != Some(game.league_id) {
                    continue;
                }
                let resident = side
                    .main
                    .iter()
                    .filter(|id| sheet.residents.contains(id))
                    .count();
                let mut starts = 0;
                let mut keeper = 0;
                let mut minutes = 0;
                let mut repeated = 0;
                for &(id, gloves) in &sheet.guests {
                    if side.main.contains(&id) {
                        starts += 1;
                        keeper += usize::from(gloves);
                        repeated += usize::from(sides.get(&id) != Some(&1));
                        minutes += raw
                            .player_stats
                            .get(&id)
                            .map_or(0, |s| u32::from(s.minutes_played));
                    }
                }
                println!(
                    "development {day} {} {} {} {} {resident} {starts} {keeper} {minutes} {repeated}",
                    sheet.club,
                    side.team_id,
                    side.main.len(),
                    sheet.guests.len()
                );
            }
        }
    }

    pub fn games(
        &self,
        day: NaiveDate,
        games: &[MatchResult],
        active: &mut HashMap<(u32, u32), Spell>,
        returns: &mut ReturnCensus,
    ) {
        let sheets = take(&mut *self.0.lock().unwrap());
        Self::guest_starts(day, games, &sheets);
        for game in games.iter().filter(|g| !g.friendly) {
            let Some(raw) = &game.details else {
                println!("missing {day} {} {}", game.home_team_id, game.away_team_id);
                continue;
            };
            for side in [&raw.left_team_players, &raw.right_team_players] {
                let Some(idx) = side.selection.observation.checked_sub(1) else {
                    continue;
                };
                let sheet = &sheets[idx as usize];
                if sheet.main {
                    for (&id, eligibility) in &sheet.trials {
                        println!(
                            "trial_sheet {day} {id} {} {} {eligibility:?} {} {} {}",
                            sheet.club,
                            eligibility.in_pool(),
                            side.main.contains(&id),
                            side.substitutes.contains(&id),
                            side.substitutes_used.contains(&id)
                        );
                    }
                    for &id in side.main.iter().chain(&side.substitutes_used) {
                        let played = raw
                            .player_stats
                            .get(&id)
                            .map_or(0, |s| u64::from(s.minutes_played));
                        returns.played(day, sheet.club, id, played);
                    }
                    for (&id, &(registration, view)) in &sheet.considerations {
                        let Some(spell) = active.get_mut(&(sheet.club, id)) else {
                            continue;
                        };
                        if spell.registration != registration {
                            continue;
                        }
                        use simulator_core::r#match::squad::selection::model::EligibilityReason;
                        if view.eligibility
                            == CandidateEligibility::Blocked(EligibilityReason::Injured)
                        {
                            spell.injured += 1;
                        }
                        let started = side.main.contains(&id);
                        let bench = side.substitutes.contains(&id);
                        let entered = side.substitutes_used.contains(&id);
                        println!(
                            "loan_sheet {day} {id} {} {} {registration} {} {:?} {:?} {:?} {} {} {} {} {:?} {started} {bench} {entered} {:?} {:?}",
                            spell.owner,
                            sheet.club,
                            view.eligibility.in_pool(),
                            view.eligibility,
                            view.position,
                            view.fits,
                            view.readiness,
                            view.ordinary,
                            view.starter_pool,
                            view.bench_pool,
                            view.selected_at,
                            view.reason,
                            view.omission(started, bench, entered)
                        );
                    }
                    let youth: u64 = sheet
                        .young
                        .iter()
                        .filter_map(|id| raw.player_stats.get(id))
                        .map(|s| u64::from(s.minutes_played))
                        .sum();
                    println!("youth {day} {} {youth}", sheet.club);
                }
                for &id in &sheet.loans {
                    let Some(spell) = active.get_mut(&(sheet.club, id)) else {
                        continue;
                    };
                    if sheet.main {
                        spell.eligible += 1;
                    }
                    let started = side.main.contains(&id);
                    let minutes = raw
                        .player_stats
                        .get(&id)
                        .map(|s| u64::from(s.minutes_played));
                    if !sheet.main {
                        spell.junior += minutes.unwrap_or_default();
                    } else if started || side.substitutes_used.contains(&id) {
                        spell.appearance(day, started, minutes);
                    }
                }
            }
        }
    }
}
