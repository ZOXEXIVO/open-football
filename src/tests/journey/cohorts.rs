use super::{Report, SimulatorData};
use chrono::{Datelike, NaiveDate};
use simulator_core::club::player::statistics::StuckCareerScan;
use simulator_core::{
    Person, Player, PlayerSquadStatus as Role, PlayerStatusType as Flag, TeamType,
};
use std::collections::{BTreeMap, HashSet};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Snapshot {
    pub club: u32,
    pub owner: u32,
    pub nation: u32,
    pub division: u8,
    pub stature: u16,
    pub role: u8,
    pub age: u8,
    pub level: u8,
    pub wage: u32,
    pub expiry: Option<NaiveDate>,
    pub started: u16,
    pub minutes: u32,
    pub eligible: u16,
    pub keeper: bool,
    pub requested: bool,
    pub listed: bool,
    pub retired: bool,
    pub spells: usize,
    pub last_talk: Option<(u32, NaiveDate)>,
    pub free: bool,
}
#[derive(Clone, Copy, Default)]
pub(super) struct Place {
    pub club: u32,
    pub nation: u32,
    pub division: u8,
    pub stature: u16,
}
#[derive(Default)]
struct Season {
    count: u64,
    seniors: u64,
    loans: u64,
    minutes: u64,
    salary: u64,
    ratings: u64,
    quality: u64,
    goals: u64,
    value: u64,
}
pub(super) struct ArrivalCase {
    pub since: NaiveDate,
    first: Option<NaiveDate>,
    complaint: Option<NaiveDate>,
    request: Option<NaiveDate>,
    pub(super) pressure: &'static str,
    last_response: Option<(bool, bool, bool, bool)>,
    flagged: bool,
}
impl ArrivalCase {
    pub(super) fn unanswered_shortfall(&self, days: i64, owed: f32) -> bool {
        days >= 180 && owed >= 10.0 && self.complaint.is_none() && self.request.is_none()
    }
}

impl Snapshot {
    pub(super) fn take(p: &Player, side: Place, date: NaiveDate) -> Self {
        let role = p.contract.as_ref().map(|c| &c.squad_status);
        let h = &p.happiness;
        Self {
            club: side.club,
            nation: side.nation,
            division: side.division,
            stature: side.stature,
            owner: p
                .contract_loan
                .as_ref()
                .and_then(|l| l.loan_from_club_id)
                .unwrap_or(side.club),
            role: match role {
                Some(Role::KeyPlayer) => 4,
                Some(Role::FirstTeamRegular) => 3,
                Some(Role::FirstTeamSquadRotation) => 2,
                Some(Role::MainBackupPlayer) => 1,
                _ => 0,
            },
            age: p.age(date),
            level: p.player_attributes.current_ability,
            wage: p.contract.as_ref().map_or(0, |c| c.salary),
            expiry: p.contract.as_ref().map(|c| c.expiration),
            started: h.starts_since_join,
            eligible: h.eligible_official_matches_since_join,
            minutes: h.official_minutes_since_join,
            keeper: p.positions.is_goalkeeper(),
            requested: p.statuses.has(Flag::Req),
            listed: p.statuses.has(Flag::Lst),
            retired: p.is_retired(),
            free: side.club == 0,
            spells: p.statistics_history.completed_loans.len(),
            last_talk: p
                .decision_history
                .coaching_plans
                .last()
                .map(|plan| (plan.id.registration, plan.id.made_on)),
        }
    }
    fn band(self) -> String {
        format!(
            "club{}-tier{}-age{}-role{}-level{}-{}-{}-{}",
            self.stature / 2000,
            self.division,
            self.age / 5,
            self.role,
            self.level / 20,
            if self.keeper { "GK" } else { "outfield" },
            if self.club != self.owner {
                "loan"
            } else {
                "owned"
            },
            self.eligible.min(30) / 10
        )
    }
    fn cohort(self, p: &Player, date: NaiveDate) -> Option<&'static str> {
        let big = self.stature >= 7000;
        let regular = self.role >= 3;
        let young = self.age <= 21;
        if self.free {
            return Some("free");
        }
        if big && self.keeper && !regular {
            return Some("backup_keeper");
        }
        if big && regular && self.age >= 32 {
            return Some("veteran");
        }
        if big && young {
            return Some("prospect");
        }
        if !big && young && p.player_attributes.potential_ability >= 155 {
            return Some("wonderkid");
        }
        if big && regular && (23..=30).contains(&self.age) {
            return Some("elite");
        }
        if big && self.role <= 1 {
            return Some("fringe");
        }
        if p.attributes.loyalty >= 14.0
            && StuckCareerScan::club_tenure_days(p, date).is_some_and(|days| days >= 5 * 365)
        {
            return Some("servant");
        }
        if p.country_id != self.nation && (p.happiness.morale < 45.0 || self.requested) {
            return Some("unsettled_abroad");
        }
        if self.division >= 3 {
            return Some("lower");
        }
        if (3000..7000).contains(&self.stature) && self.age > 21 {
            if p.attributes.ambition >= 14.0 {
                return Some("climber");
            }
            if regular {
                return Some("settled");
            }
        }
        None
    }
}
impl Season {
    fn add(&mut self, p: &Player, s: Snapshot, main: bool) {
        self.count += 1;
        self.seniors += u64::from(main);
        self.loans += u64::from(p.is_on_loan());
        self.minutes += u64::from(s.minutes);
        self.salary += u64::from(s.wage);
        self.quality += u64::from(s.level);
        self.goals += u64::from(p.statistics.goals);
        self.ratings += u64::from(p.statistics.average_rating > 0.0);
        self.value = self.value.max(u64::from(s.wage));
    }
}
impl Report {
    pub fn rosters(&mut self, world: &SimulatorData, date: NaiveDate, day: u32, annual: bool) {
        let census = day == 7 || annual;
        let mut totals: BTreeMap<String, Season> = BTreeMap::new();
        let mut seen = HashSet::with_capacity(self.current.len());
        let mut cohorts: BTreeMap<&str, usize> = BTreeMap::new();
        for country in world.continents.iter().flat_map(|area| &area.countries) {
            for club in &country.clubs {
                let Some(main) = club.teams.main() else {
                    continue;
                };
                let side = Place {
                    club: club.id,
                    nation: country.id,
                    stature: main.reputation.world,
                    division: country.club_league(club.id).map_or(0, |l| l.settings.tier),
                };
                if census {
                    let n = main.players.iter().count();
                    self.rate("short_squads", "senior", n < 18);
                    self.rate(
                        "short_keepers",
                        "senior",
                        main.players
                            .iter()
                            .filter(|p| p.positions.is_goalkeeper())
                            .count()
                            < 2,
                    );
                }
                for team in club.teams.iter() {
                    for p in team.players.iter() {
                        if !seen.insert(p.id) {
                            self.failure(
                                date,
                                p.id,
                                "overlap",
                                format!("club={} team={}", club.id, team.id),
                            );
                            continue;
                        }
                        let s = Snapshot::take(p, side, date);
                        self.observe_path(p, Some(team), s, date);
                        self.observe_player(p, s, date, day, annual);
                        if day == 7
                            && let Some(cohort) = s.cohort(p, date)
                        {
                            let count = cohorts.entry(cohort).or_default();
                            if *count < 32 {
                                self.cohort.insert(p.id, cohort);
                                self.event(date, p.id, "cohort", cohort.to_owned());
                            }
                            *count += 1;
                        }
                        if census {
                            let band = format!(
                                "{}:{}:{}:{:?}:{}:{}",
                                date.year(),
                                side.stature / 2000,
                                side.division,
                                p.position().position_group(),
                                if p.is_on_loan() { "loan" } else { "own" },
                                if p.country_id == country.id {
                                    "domestic"
                                } else {
                                    "abroad"
                                }
                            );
                            totals.entry(band).or_default().add(
                                p,
                                s,
                                team.team_type == TeamType::Main,
                            );
                        }
                    }
                }
            }
        }
        for p in world.free_agents.iter() {
            if !seen.insert(p.id) {
                self.failure(date, p.id, "overlap", "free pool".to_string());
                continue;
            }
            let s = Snapshot::take(p, Place::default(), date);
            self.observe_path(p, None, s, date);
            self.observe_player(p, s, date, day, annual);
            if day == 7 && p.id.is_multiple_of(127) {
                self.cohort.insert(p.id, "free");
            }
        }
        self.paths.checkpoint(world, date, &seen);
        if census {
            if self.annual.is_empty() {
                self.annual.push("date\tband\tplayers\tseniors\tloans\tminutes_since_join\twage\tskill_total\tgoals\trated\tmax_wage\tfree_pool".into());
            }
            for (key, t) in totals {
                self.annual.push(format!(
                    "{date}\t{key}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
                    t.count,
                    t.seniors,
                    t.loans,
                    t.minutes,
                    t.salary,
                    t.quality,
                    t.goals,
                    t.ratings,
                    t.value,
                    world.free_agents.len()
                ));
            }
            self.trace_absent(world, date, &seen);
        }
    }
    fn trace_absent(&mut self, world: &SimulatorData, date: NaiveDate, seen: &HashSet<u32>) {
        let absent: Vec<_> = self
            .current
            .iter()
            .filter(|(id, s)| !s.retired && !seen.contains(id))
            .map(|(&id, _)| id)
            .collect();
        for id in absent {
            if let Some(p) = world.retired_player(id) {
                self.event(
                    date,
                    id,
                    "retired",
                    format!("last={:?} name={}", self.current[&id], p.full_name),
                );
                self.current.get_mut(&id).unwrap().retired = true;
            } else {
                self.event(
                    date,
                    id,
                    "unobserved",
                    "no active registration in this snapshot".to_owned(),
                );
            }
        }
    }
    pub(super) fn observe_player(
        &mut self,
        p: &Player,
        s: Snapshot,
        day: NaiveDate,
        number: u32,
        annual: bool,
    ) {
        let id = p.id;
        self.survey.roster(p, s.age, s.free);
        let previous = self.current.insert(id, s);
        if let Some(old) = previous {
            if old.club != s.club
                || old.owner != s.owner
                || old.wage != s.wage
                || old.expiry != s.expiry
                || old.role != s.role
                || old.requested != s.requested
                || old.listed != s.listed
            {
                self.event(
                    day,
                    id,
                    "change",
                    format!(
                        "from={old:?} to={s:?} pathway={:?} goal={:?}",
                        p.pathway_stage(),
                        p.mind.strongest_goal().map(|g| g.kind)
                    ),
                );
            }
            if old.last_talk != s.last_talk
                || p.decision_history
                    .coaching_plans
                    .last()
                    .and_then(|t| t.feedback)
                    .is_some_and(|f| (0..7).contains(&(day - f.day).num_days()))
            {
                self.event(
                    day,
                    id,
                    "coaching",
                    format!("{:?}", p.decision_history.coaching_plans.last()),
                );
            }
            if old.spells < s.spells {
                for spell in &p.statistics_history.completed_loans[old.spells..] {
                    self.event(spell.ended, id, "loan_close", format!("{spell:?}"));
                    if let Some(a) = spell.assessment {
                        let group = if a.practice.is_some() {
                            "supported"
                        } else {
                            "no_work_record"
                        };
                        self.survey
                            .sample("completed_loan_minutes", group, a.games.minutes.into());
                        self.rate(
                            "loan_audition",
                            if a.practice.is_some() {
                                "supported"
                            } else {
                                "no_work_record"
                            },
                            a.home_share.is_some_and(|n| n > 0.0),
                        );
                        if a.games.starts >= 8 && s.spells >= 3 {
                            self.unusual(
                                day,
                                id,
                                "repeated_loan",
                                i64::from(a.games.minutes),
                                format!("spells={} assessment={a:?}", s.spells),
                            );
                        }
                    }
                }
            }
            if s.owner != old.owner
                && old.role >= 3
                && s.division > old.division
                && old.division > 0
            {
                self.unusual(
                    day,
                    id,
                    "division_drop",
                    i64::from(s.division - old.division),
                    format!("from={old:?} to={s:?}"),
                );
            }
            if s.requested && !old.requested {
                self.event(
                    day,
                    id,
                    "request",
                    format!(
                        "salary={} playing_time={} first_seen={day}",
                        p.happiness.factors.salary_satisfaction, p.happiness.factors.playing_time
                    ),
                );
            }
        }
        if previous.is_none() || annual || number == 7 {
            self.event(day,id,if previous.is_none(){"entry"}else{"snapshot"},format!("{} source={} {s:?} position={:?} rating={} goals={} plan={:?} dream={:?} selection={:?}",p.full_name,
                if number==1{"opening"}else if p.is_generated(){"generated"}else{"observed"},p.position(),p.statistics.average_rating,p.statistics.goals,p.mind.career.plan.map(|r|r.arc),p.mind.career.anchors.dream.map(|r|(r.kind,r.state())),self.exposure.get(&id)));
            if !s.free {
                let band = s.band();
                if s.eligible >= 8 {
                    self.rate("underused", &band, s.minutes < u32::from(s.eligible) * 10);
                }
                self.rate("request", &band, s.requested);
                self.rate("listed", &band, s.listed);
            }
        }
        self.observe_arrival(p, day, s);
        self.loan_progress(p, day, s, annual);
        if let Some(plan) = p.decision_history.coaching_plans.last()
            && let Some(review) = plan.feedback
            && review.reviewer != plan.id.speaker
            && (0..7).contains(&(day - review.day).num_days())
        {
            self.event(
                day,
                p.id,
                "reviewer",
                format!("proposal={:?} review={review:?}", plan.id),
            );
        }
    }
    fn observe_arrival(&mut self, p: &Player, day: NaiveDate, s: Snapshot) {
        let Some(job) = p.happiness.arrival.as_deref() else {
            if let Some(a) = self.arrivals.remove(&p.id) {
                self.event(
                    day,
                    p.id,
                    "arrival_end",
                    format!(
                        "since={} concern={:?} complaint={:?} request={:?}",
                        a.since, a.first, a.complaint, a.request
                    ),
                );
            }
            return;
        };
        let id = p.id;
        let pressure = if job.unemployed_since.is_none() {
            "unknown"
        } else if job.alternatives > 0 {
            "alternatives"
        } else if job.initial_relief > 0.5 {
            "high_need"
        } else {
            "other"
        };
        if self
            .arrivals
            .get(&id)
            .is_none_or(|a| a.since != job.registered)
        {
            self.event(
                job.registered,
                id,
                "arrival",
                format!("{job:?} role={} wage={}", s.role, s.wage),
            );
            self.arrivals.insert(
                id,
                ArrivalCase {
                    since: job.registered,
                    first: None,
                    complaint: None,
                    request: None,
                    last_response: None,
                    flagged: false,
                    pressure,
                },
            );
        }
        let review = p.arrival_review(day).unwrap();
        let case = self.arrivals.get_mut(&id).unwrap();
        let age = (day - case.since).num_days();
        let pressure = case.pressure;
        let concern = p.happiness.factors.salary_satisfaction < 0.0;
        let complaint = p
            .happiness
            .last_salary_negotiation
            .is_some_and(|d| d >= case.since);
        let response = (
            review.renewed,
            review.recovered,
            review.breach,
            review.patience >= 0.45,
        );
        let mut changed = case.last_response.is_some_and(|last| last != response);
        case.last_response = Some(response);
        for (start, yes) in [
            (&mut case.first, concern),
            (&mut case.complaint, complaint),
            (&mut case.request, s.requested),
        ] {
            if start.is_none() && yes {
                *start = Some(day);
                changed = true;
            }
        }
        let premature =
            !review.breach && age < 60 && review.patience >= 0.45 && (complaint || s.requested);
        let silent = case.unanswered_shortfall(age, review.owed);
        let flag = !case.flagged && (premature || silent);
        case.flagged |= flag;
        if changed {
            let record = format!(
                "days={age} cohort={pressure} first={:?} negotiation={:?} request={:?} facts={job:?} state={s:?} response={review:?}",
                case.first, case.complaint, case.request
            );
            self.event(day, id, "arrival_response", record);
        }
        if flag {
            let group = if premature {
                "early_demand"
            } else {
                "prolonged_shortfall"
            };
            let score = if premature {
                60 - age
            } else {
                review.owed as i64
            };
            self.unusual(
                day,
                id,
                group,
                score,
                format!("days={age} cohort={pressure} {s:?} {review:?}"),
            );
        }
        let group = format!(
            "{pressure}-months{}-role{}-owed{}",
            age / 30,
            s.role,
            (review.owed.max(0.0) / 5.0) as u16
        );
        self.rate("renewed", &group, review.renewed);
        self.rate("recovery_support", &group, review.recovered);
        if review.breach {
            self.rate("breach_response", &group, complaint || s.requested);
        }
        self.rate("wage_concern", &group, concern);
        self.rate("negotiation", &group, complaint);
        self.rate("request_after_signing", &group, s.requested);
    }
}

impl Report {
    fn loan_progress(&mut self, p: &Player, day: NaiveDate, s: Snapshot, annual: bool) {
        if let Some(l) = p.placement()
            && (annual
                || l.parent
                    .last_attempt
                    .is_some_and(|d| (0..7).contains(&(day - d).num_days()))
                || l.id
                    .started
                    .is_some_and(|d| (0..7).contains(&(day - d).num_days())))
        {
            self.event(day,p.id,"placement",format!("spell={:?} position={:?} parent_role={:?} observer={:?} coach={:?} target={:?} practice={:?} games={:?} parent={:?}",l.id,l.duty,l.parent_role,l.parent.speaker,l.parent.borrower,l.aim,l.practice,l.games,l.parent));
        }
        let Some(spell) = p.statistics_history.completed_loans.last() else {
            return;
        };
        let age = (day - spell.ended).num_days();
        let route = if s.retired {
            "retired"
        } else if s.free {
            "released"
        } else if s.owner != spell.parent_club_id {
            "sold"
        } else if s.owner != s.club {
            "loaned_again"
        } else {
            "returned"
        };
        let ready = age >= 90 || route != "returned";
        let supported = spell.assessment.is_some_and(|a| a.practice.is_some());
        self.trace_loan_outcome(
            p.id,
            spell.registration,
            day,
            supported,
            route,
            s.minutes,
            ready,
        );
    }
}
