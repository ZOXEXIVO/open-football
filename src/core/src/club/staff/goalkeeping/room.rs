//! The keeper room — every goalkeeper at the club, seen as one group.
//!
//! Nothing in the sim held the club's keepers together. Squad depth was
//! computed per team, the transfer desk read the first team only, and the
//! academy sides were a different world entirely. So the one position where
//! the whole club shares a single shirt was the one position nobody managed
//! as a unit: a forty-year-old could hold the gloves for a decade while two
//! deputies in their prime and a promising boy in the under-eighteens all
//! waited for a season that never came.
//!
//! A real goalkeeping department starts from the opposite end. It counts the
//! keepers it has — first team, reserves, under-twenty-ones, under-eighteens
//! — and asks one question of the group: is there a number one, is there
//! someone who could go in tomorrow without the team dropping, and is there
//! anybody coming. [`KeeperRoom`] is that census, and it reads only what a
//! coach can actually see.

use chrono::NaiveDate;

use crate::PlayerPositionType;
use crate::Staff;
use crate::club::staff::mind::organs::judgements::CoachMemory;
use crate::club::staff::perception::{
    DevelopmentFormEvidence, FootballObserver, MindsetEstimate, MindsetEstimator, PerceptionNoise,
    RoleAssessment, SeniorRole,
};
use crate::club::team::TeamType;
use crate::r#match::engine::teamplay::standard::MatchStandard;
use crate::r#match::squad::selection::TacticalDuty;
use crate::utils::DateUtils;
use crate::{Player, PlayerSquadStatus, PlayerStatusType, Team};

/// One goalkeeper as the department sees him.
///
/// Every field is observable: assessed level and ceiling from the
/// perception layer, appearances from the stat ledger, age from the birth
/// date. The hidden ability digits are never read here — a goalkeeping
/// coach watches training and matches like everybody else.
#[derive(Debug, Clone)]
pub struct RoomKeeper {
    pub player_id: u32,
    /// Here on loan: he takes his place in the order on his level, and the
    /// succession, which concerns the keepers the club owns, looks past him.
    pub borrowed: bool,
    /// The squad he is rostered with.
    pub team_id: u32,
    pub team_type: TeamType,
    pub age: u8,
    /// Level the department has observed at this standard.
    pub level: u8,
    pub(crate) assessed: Option<u8>,
    pub(super) confirmed_drills: bool,
    pub(crate) documented: Option<u8>,
    pub(crate) confidence: f32,
    pub(crate) senior_exposure: f32,
    /// Projected level when the department has a dated development trend.
    pub ceiling: u8,
    /// Senior competitive appearances this season (league + domestic cup).
    pub senior_apps: u16,
    /// Appearances in whichever competition actually carries his football —
    /// the academy leagues are friendly-flagged, so a youth keeper's season
    /// lives in the friendly bucket.
    pub development_apps: u16,
    /// Sample-regressed rating over that same bucket.
    pub form: f32,
    pub(crate) repeated_claim_errors: bool,
    pub days_idle: u16,
    pub squad_status: Option<PlayerSquadStatus>,
    pub is_injured: bool,
    /// Days left on his contract, when he has one.
    pub contract_days_left: Option<i64>,
    /// The shirt the club BOUGHT him for, when it named one, and the date
    /// it means the handover to happen. A keeper the board paid a fee to
    /// inherit the gloves is not a candidate the department has to infer
    /// from birth years — he is a decision the club already took.
    pub named_heir_to: Option<u32>,
    pub handover: Option<NaiveDate>,
    /// The department's read of his state of mind — silent until the room
    /// has been perceived through somebody's eye.
    pub mindset: MindsetEstimate,
}

impl RoomKeeper {
    /// A keeper old enough that the club is buying his present, not his
    /// future. Keepers mature late — the band runs past where an outfield
    /// prospect's would end.
    pub const DEVELOPMENT_AGE: u8 = 23;

    /// Read one keeper.
    pub fn read(player: &Player, team_id: u32, team_type: TeamType, today: NaiveDate) -> Self {
        Self::observed(
            player,
            team_id,
            team_type,
            today,
            FootballObserver::Public,
            None,
        )
    }

    fn observed(
        player: &Player,
        team_id: u32,
        team_type: TeamType,
        today: NaiveDate,
        observer: FootballObserver<'_>,
        main: Option<&Team>,
    ) -> Self {
        let read = RoleAssessment::read(
            player,
            PlayerPositionType::Goalkeeper,
            TacticalDuty::Defend,
            observer,
            today,
        );
        let shirt = PlayerPositionType::Goalkeeper;
        let evidence =
            main.map(|team| SeniorRole::from_assessment(player, shirt, team, today, read));
        let confidence = read.for_shirt().map_or(0.0, |r| r.confidence);
        let documented = main
            .zip(evidence)
            .and_then(|(team, e)| e.documented_level(team, shirt));
        let assessed = read
            .for_shirt()
            .filter(|r| r.confidence >= 0.20)
            .map(|r| r.level.round() as u8);
        let level = if confidence < 0.5 {
            assessed.max(documented)
        } else {
            assessed
        };
        let arrival = player.contract_loan.as_ref().and_then(|loan| {
            let grade = loan.arrival_grade(main?.club_id, today)?;
            Some((grade, loan.loan_drills_confirmed))
        });
        let stats = &player.statistics;
        let cup = &player.cup_statistics;
        RoomKeeper {
            player_id: player.id,
            borrowed: player.is_on_loan(),
            team_id,
            team_type,
            age: DateUtils::age(player.birth_date, today),
            level: level.or_else(|| arrival.map(|a| a.0)).unwrap_or_default(),
            confirmed_drills: level.is_none() && arrival.is_some_and(|a| a.1),
            assessed,
            documented,
            confidence,
            senior_exposure: evidence.map_or(0.0, |e| e.involvement),
            ceiling: read.projection().map_or(0, |r| r.level.round() as u8),
            senior_apps: stats.played + stats.played_subs + cup.played + cup.played_subs,
            development_apps: DevelopmentFormEvidence::games(player),
            form: DevelopmentFormEvidence::regressed_rating(player),
            repeated_claim_errors: player.claim_problems(today),
            days_idle: player.player_attributes.days_since_last_match,
            squad_status: player.contract.as_ref().map(|c| c.squad_status.clone()),
            is_injured: player.player_attributes.is_injured,
            contract_days_left: player
                .contract
                .as_ref()
                .map(|c| (c.expiration - today).num_days()),
            named_heir_to: player.mandate().and_then(|m| m.incumbent_id()),
            handover: player.mandate().and_then(|m| m.handover()),
            mindset: MindsetEstimate::silent(MatchStandard::CALIBRATION),
        }
    }

    pub(super) fn assessment_margin(&self, incumbent: &Self) -> Option<i16> {
        self.assessed
            .filter(|_| self.confidence >= 0.35)
            .map(|assessment| i16::from(assessment) - i16::from(incumbent.level))
    }

    /// He is rostered with a squad that plays senior football.
    pub fn is_senior(&self) -> bool {
        !self.team_type.is_youth()
    }

    /// He is still young enough to be a project rather than a purchase.
    pub fn is_pathway_age(&self) -> bool {
        self.age <= Self::DEVELOPMENT_AGE
    }

    /// Where a keeper sits on his own arc. Keepers peak late and decline
    /// late — a twenty-four-year-old is a project, a thirty-four-year-old is
    /// still a number one, and the two facts have to be held at once.
    /// Answers "what will he be worth in `years` time", never "how good is
    /// he today".
    pub fn projected_level(&self, years: u8) -> f32 {
        let then = self.age.saturating_add(years);
        let now = KeeperAgeCurve::of(self.age);
        let later = KeeperAgeCurve::of(then);
        // Growth toward the ceiling is what the curve buys before the peak;
        // after it, the same curve takes level away.
        let headroom = (self.ceiling as f32 - self.level as f32).max(0.0);
        let gain = headroom * ((later - now).max(0.0) / (1.0 - now).max(0.05));
        let decay = self.level as f32 * ((now - later).max(0.0) / now.max(0.05));
        (self.level as f32 + gain - decay).max(1.0)
    }
}

/// The goalkeeping age curve, normalised to 1.0 across the peak.
///
/// Real keepers arrive late and leave late: a twenty-year-old is raw
/// however good his hands are, the position is learned through the
/// twenties, the peak sits around thirty and holds into the mid-thirties,
/// and the fall after that is slower than at any outfield position. Every
/// age judgement the department makes routes through here rather than
/// through an outfield age band.
pub struct KeeperAgeCurve;

impl KeeperAgeCurve {
    /// First age at which a keeper is plausibly a senior number one.
    pub const SENIOR_FROM: u8 = 21;
    /// The plateau — a keeper is at his best across this whole band.
    pub const PEAK_FROM: u8 = 27;
    pub const PEAK_UNTIL: u8 = 33;
    /// Past here the club should have a successor under contract.
    pub const SUCCESSION_FROM: u8 = 31;
    /// The late-career tail: still selectable, but no longer a plan.
    pub const LATE_CAREER: u8 = 36;

    /// Fraction of his peak a keeper is at `age`.
    pub fn of(age: u8) -> f32 {
        match age {
            0..=16 => 0.42,
            17..=20 => 0.42 + (age - 16) as f32 * 0.055,
            21..=26 => 0.64 + (age - 20) as f32 * 0.060,
            27..=33 => 1.0,
            34..=38 => 1.0 - (age - 33) as f32 * 0.045,
            _ => 0.74,
        }
    }
}

/// Every keeper at the club, ordered as the department orders them.
///
/// Built once per review from whatever squads the caller offers, which is
/// deliberately every squad the club owns — the first team's problem may
/// well be sitting in the under-eighteens.
#[derive(Debug, Clone, Default)]
pub struct KeeperRoom {
    keepers: Vec<RoomKeeper>,
    /// The standard the first team plays at, as the perceiving eye read it.
    first_team_standard: Option<f32>,
}

impl KeeperRoom {
    /// Add only the information the recruiting department has about an
    /// outsider. His parent's standing supplies no senior experience.
    pub(crate) fn consider(
        &mut self,
        team: u32,
        id: u32,
        age: u8,
        level: u8,
        confidence: f32,
        confirmed_drills: bool,
    ) {
        self.keepers.retain(|p| p.player_id != id);
        self.keepers.push(RoomKeeper {
            player_id: id,
            borrowed: true,
            team_id: team,
            team_type: TeamType::Main,
            age,
            level,
            assessed: (confidence >= 0.2).then_some(level),
            confirmed_drills,
            documented: None,
            confidence,
            senior_exposure: 0.,
            ceiling: level,
            senior_apps: 0,
            development_apps: 0,
            form: 0.,
            repeated_claim_errors: false,
            days_idle: 0,
            squad_status: None,
            is_injured: false,
            contract_days_left: None,
            named_heir_to: None,
            handover: None,
            mindset: MindsetEstimate::silent(MatchStandard::CALIBRATION),
        });
        Self::rank(&mut self.keepers);
    }

    /// Assemble the room from `(team_id, team_type, player)` triples: every
    /// goalkeeper who can play for the club this season, a borrowed one
    /// included. A keeper the club has lent out is rostered with his
    /// borrower and is somebody else's team sheet.
    pub fn assemble<'a, I>(squads: I, today: NaiveDate) -> Self
    where
        I: IntoIterator<Item = (u32, TeamType, &'a Player)>,
    {
        Self::for_observer(squads, today, FootballObserver::Public, None)
    }

    pub(crate) fn for_observer<'a>(
        squads: impl IntoIterator<Item = (u32, TeamType, &'a Player)>,
        today: NaiveDate,
        observer: FootballObserver<'_>,
        main: Option<&Team>,
    ) -> Self {
        let mut keepers: Vec<RoomKeeper> = squads
            .into_iter()
            .filter(|(_, _, p)| Self::available_member(p))
            .map(|(team_id, team_type, p)| {
                RoomKeeper::observed(p, team_id, team_type, today, observer, main)
            })
            .collect();

        Self::rank(&mut keepers);
        KeeperRoom {
            keepers,
            first_team_standard: None,
        }
    }

    fn rank(keepers: &mut [RoomKeeper]) {
        keepers.sort_by(|a, b| {
            b.level
                .cmp(&a.level)
                .then_with(|| b.senior_exposure.total_cmp(&a.senior_exposure))
                .then_with(|| a.player_id.cmp(&b.player_id))
        });
    }

    pub(crate) fn available_member(player: &Player) -> bool {
        player.positions.is_goalkeeper()
            && !player.move_is_agreed()
            && !player.statuses.has(PlayerStatusType::Abs)
            && !player.statuses.has(PlayerStatusType::Frt)
    }

    /// Read every keeper's head through `lead`'s eye. `seen` gives, for a
    /// keeper, the standard of the side he belongs to and the dossier his
    /// own coach keeps on him.
    pub fn perceive<'a>(
        &mut self,
        lead: &Staff,
        first_team_standard: f32,
        seen: impl Fn(u32, u32) -> (f32, Option<&'a CoachMemory>),
        today: NaiveDate,
    ) {
        self.first_team_standard = Some(first_team_standard);
        let week = PerceptionNoise::week(today);
        for k in &mut self.keepers {
            let (team_standard, memory) = seen(k.team_id, k.player_id);
            k.mindset = MindsetEstimator::estimate(lead, memory, team_standard, k.player_id, week);
        }
    }

    pub fn first_team_standard(&self) -> Option<f32> {
        self.first_team_standard
    }

    pub fn is_empty(&self) -> bool {
        self.keepers.is_empty()
    }

    pub fn len(&self) -> usize {
        self.keepers.len()
    }

    pub fn iter(&self) -> impl Iterator<Item = &RoomKeeper> {
        self.keepers.iter()
    }

    pub fn get(&self, player_id: u32) -> Option<&RoomKeeper> {
        self.keepers.iter().find(|k| k.player_id == player_id)
    }

    /// Keepers rostered with a squad that plays senior football, strongest
    /// first.
    pub fn seniors(&self) -> impl Iterator<Item = &RoomKeeper> {
        self.keepers.iter().filter(|k| k.is_senior())
    }

    /// Keepers still in the academy pathway, strongest first.
    pub fn pathway(&self) -> impl Iterator<Item = &RoomKeeper> {
        self.keepers.iter().filter(|k| k.team_type.is_youth())
    }

    /// The strongest keeper in the building, whatever squad he trains with.
    pub fn best(&self) -> Option<&RoomKeeper> {
        self.keepers.first()
    }

    /// Assessed level of the `index`-th best senior keeper, when the room is
    /// that deep. The bar an academy keeper is measured against is this one
    /// — the third choice, not the number one.
    pub fn senior_level_at(&self, index: usize) -> Option<u8> {
        self.seniors().nth(index).map(|k| k.level)
    }

    /// Whether the room carries a senior keeper inside an age band.
    pub fn has_senior_aged(&self, from: u8, to: u8) -> bool {
        self.seniors().any(|k| k.age >= from && k.age <= to)
    }
}
