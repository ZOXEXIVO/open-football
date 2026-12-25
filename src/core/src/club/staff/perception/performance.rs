mod actions;
mod progress;
use super::{CoachProfile, PerceptionNoise};
use crate::PlayerStatistics;
use crate::Staff;
use crate::club::mind::organs::memory::{ActorRef, MindClock};
use crate::club::player::statistics::AppearanceCompetition;
use crate::club::player::statistics::{AppearanceEvidence, MatchPerformance};
use crate::club::player::training::SessionReport;
use crate::r#match::squad::selection::TacticalDuty;
use crate::{
    ClubLevelAnchor, Player, PlayerFieldPositionGroup, PlayerPositionType, TeamType, TrainingType,
};
use actions::Actions;
use chrono::NaiveDate;
use progress::{Display, Trend};
use rustc_hash::FxHashSet;
use std::array::from_fn;
use std::sync::LazyLock;

#[cfg(test)]
mod tests;

/// A point on the staff's 1–200 assessment scale and the evidence supporting it.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct RoleReading {
    pub level: f32,
    pub confidence: f32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RoleAssessment {
    pub(crate) latest_match: Option<NaiveDate>,
    pub(crate) development_share: f32,
    pub(crate) played_duty: Option<TacticalDuty>,
    pub(crate) group: Option<PlayerFieldPositionGroup>,
    pub(crate) contrast: f32,
    pub(crate) form_weight: f32,
    pub(crate) horizon: f32,
    pub(crate) elite: bool,
    pub established: Option<RoleReading>,
    pub form: Option<RoleReading>,
    pub duty: Option<RoleReading>,
    /// Ability demonstrated against an opponent challenging for the same high ball.
    pub aerial: Option<RoleReading>,
    /// Standard of the opposition in the aerial sample, on the same scale as the job.
    pub(crate) aerial_standard: Option<f32>,
    pub penalties: Option<RoleReading>,
    /// Signed change in level at comparable standards. Requires two dated samples.
    pub trend: Option<RoleReading>,
}

#[derive(Clone, Copy)]
pub enum FootballObserver<'a> {
    Public,
    External(&'a CoachProfile),
    Coach {
        staff: &'a Staff,
        profile: &'a CoachProfile,
        club: Option<u32>,
        team: Option<u32>,
    },
    Staff {
        profile: &'a CoachProfile,
        club: Option<u32>,
        team: Option<u32>,
    },
}

impl<'a> FootballObserver<'a> {
    fn training(self, report: &SessionReport) -> bool {
        match self {
            Self::Public | Self::External(_) => false,
            Self::Coach { staff, .. } if staff.id == 0 => false,
            Self::Staff {
                profile,
                club,
                team,
            }
            | Self::Coach {
                profile,
                club,
                team,
                ..
            } => {
                let own = profile.coach_seed != 0 && profile.coach_seed == report.coach;
                match club {
                    Some(id) => report.place.club == Some(id) && report.place.team == team,
                    None => own && matches!(self, Self::Staff { .. }),
                }
            }
        }
    }

    fn profile(self) -> Option<&'a CoachProfile> {
        match self {
            Self::Public => None,
            Self::Coach { staff, .. } if staff.id == 0 => None,
            Self::Staff { profile, .. } if profile.coach_seed == 0 => None,
            Self::External(p) | Self::Staff { profile: p, .. } | Self::Coach { profile: p, .. } => {
                Some(p)
            }
        }
    }

    fn interpret(
        self,
        reading: RoleReading,
        player: u32,
        salt: u32,
        developmental_share: f32,
        role: u32,
    ) -> RoleReading {
        let Some(profile) = self.profile() else {
            return reading;
        };
        let accuracy = if salt == 3 {
            profile.potential_accuracy
        } else {
            profile.judging_accuracy
        };
        let youth = 0.5 + (profile.youth_preference - 0.5) * developmental_share;
        let confidence =
            (reading.confidence * (0.65 + 0.28 * accuracy + 0.07 * youth)).clamp(0.0, 0.98);
        let noise = PerceptionNoise::raw(profile.coach_seed, player, salt + role * 7)
            * (1.0 - accuracy)
            * (1.0 - confidence)
            * if salt == 3 { 28.0 } else { 18.0 };
        // Players proving a role in training or at a lower standard have a wider
        // range of plausible first-team performances. A coach can trust a
        // promising display or discount how well it will translate.
        let translation = if salt <= 2 {
            let trust = profile.youth_preference * 0.6 + profile.risk_tolerance * 0.4;
            developmental_share
                * (trust - 0.5)
                * (1.0 - confidence)
                * 0.66
                * (reading.level - 85.0).clamp(0.0, 40.0)
        } else {
            0.0
        };
        RoleReading {
            level: reading.level + noise + translation,
            confidence,
        }
    }
}

#[derive(Clone, Debug, Default)]
struct Samples {
    weight: f32,
    total: f32,
}

impl Samples {
    fn merge(&mut self, other: Self) {
        self.weight += other.weight;
        self.total += other.total;
    }

    fn scale(&mut self, factor: f32) {
        self.weight *= factor;
        self.total *= factor;
    }

    fn add(&mut self, level: f32, weight: f32) {
        self.weight += weight;
        self.total += weight * level;
    }

    fn reading(&self) -> Option<RoleReading> {
        if self.weight > 0.0 {
            Some(RoleReading {
                level: self.total / self.weight,
                confidence: self.weight / (self.weight + 4.0),
            })
        } else {
            None
        }
    }
}

#[derive(Clone, Debug, Default)]
pub(super) struct RoleSamples {
    latest_match: Option<NaiveDate>,
    introductions: Vec<(NaiveDate, Option<u32>)>,
    latest_start: Option<NaiveDate>,
    aerial_standard: Samples,
    established: Samples,
    recent: Samples,
    duty: Samples,
    aerial: Samples,
    penalties: Samples,
    displays: Vec<Display>,
    match_trend: Option<Trend>,
    enough_displays: bool,
    sessions: Vec<Display>,
    contrast: Samples,
    elite_minutes: f32,
    role: Option<(PlayerFieldPositionGroup, TacticalDuty)>,
    development_weight: f32,
    training_weight: f32,
    match_weight: Option<f32>,
}

/// Only duties with matches occupy space between readings. Retain the
/// trend and training eligibility, never a second copy of the match log.
#[derive(Debug, Default)]
pub(super) struct MatchSamples {
    groups: [Option<Box<[RoleSamples; 3]>>; 4],
    pub(super) shirts: u32,
}

impl MatchSamples {
    const DUTIES: [TacticalDuty; 3] = [
        TacticalDuty::Defend,
        TacticalDuty::Support,
        TacticalDuty::Attack,
    ];

    pub(super) fn collect(player: &Player, date: NaiveDate) -> Self {
        let mut matches = Self::default();
        // The depth chart recognises every recorded shirt, including the
        // second copy of a fixture whose rating only counts once.
        let rows = player.public_appearances(date).inspect(|row| {
            if row.performance.is_some()
                && let Some(slot) = row.position
            {
                matches.shirts |= 1 << slot as u32;
            }
        });
        for appearance in RoleAssessment::distinct(rows) {
            let Some(game) = RatedAppearance::of(appearance, date) else {
                continue;
            };
            let readings = matches.groups[game.group.index()].get_or_insert_with(Default::default);
            for (samples, duty) in readings.iter_mut().zip(Self::DUTIES) {
                samples.include(&game, duty);
            }
        }
        for readings in matches.groups.iter_mut().flatten() {
            for samples in readings.iter_mut() {
                samples.enough_displays = samples.displays.len() >= 4;
                samples.match_trend = Display::trend(&mut samples.displays);
                samples.displays = Vec::new();
            }
        }
        matches
    }

    pub(super) fn squad(&self, elapsed: f32) -> [[RoleSamples; 3]; 4] {
        from_fn(|i| {
            self.groups[i]
                .as_deref()
                .map(|roles| from_fn(|j| roles[j].clone().after(elapsed)))
                .unwrap_or_default()
        })
    }

    pub(super) fn duty(
        &self,
        slot: PlayerPositionType,
        duty: TacticalDuty,
        elapsed: f32,
    ) -> RoleSamples {
        self.groups[slot.position_group().index()]
            .as_ref()
            .map(|readings| readings[duty.index()].clone().after(elapsed))
            .unwrap_or_default()
    }
}

impl RoleAssessment {
    pub(crate) fn relevant_drill(duty: TacticalDuty, drill: &TrainingType) -> bool {
        match duty {
            TacticalDuty::Defend => matches!(
                drill,
                TrainingType::Defending
                    | TrainingType::Positioning
                    | TrainingType::GoalkeeperTraining
            ),
            TacticalDuty::Support => matches!(
                drill,
                TrainingType::Passing | TrainingType::BallControl | TrainingType::TeamShape
            ),
            TacticalDuty::Attack => matches!(
                drill,
                TrainingType::Crossing | TrainingType::Shooting | TrainingType::TransitionPlay
            ),
        }
    }

    fn drill_level(score: f32) -> f32 {
        (96.0 + (score - 10.0) * 5.5).clamp(1.0, 200.0)
    }

    pub(crate) fn witnessed(
        execution: f32,
        player: u32,
        position: PlayerPositionType,
        duty: TacticalDuty,
        scout: &CoachProfile,
    ) -> Option<RoleReading> {
        Self::drill(
            execution,
            player,
            position,
            duty,
            FootballObserver::External(scout),
        )
    }

    pub(crate) fn drill(
        execution: f32,
        player: u32,
        position: PlayerPositionType,
        duty: TacticalDuty,
        observer: FootballObserver<'_>,
    ) -> Option<RoleReading> {
        if !(1.0..=20.0).contains(&execution) {
            return None;
        }
        let mut sample = Samples::default();
        sample.add(Self::drill_level(execution), 0.10);
        Self {
            group: Some(position.position_group()),
            played_duty: Some(duty),
            duty: sample.reading(),
            development_share: 1.0,
            ..Default::default()
        }
        .observed_by(observer, player)
        .for_shirt()
    }

    // Live statistics precede historical copies at rollover. Distinct sides
    // and tournaments may reuse the same local fixture number.
    fn distinct<'a>(
        rows: impl Iterator<Item = &'a AppearanceEvidence>,
    ) -> impl Iterator<Item = &'a AppearanceEvidence> {
        let mut seen = FxHashSet::default();
        rows.filter(move |row| {
            let c = &row.context;
            c.fixture_id.as_deref().is_none_or(|id| {
                seen.insert((
                    id,
                    c.competition_slug.as_str(),
                    c.team_id,
                    c.national_side.map(|s| s.country),
                ))
            })
        })
    }

    pub(crate) fn for_squad(
        player: &Player,
        observer: FootballObserver<'_>,
        date: NaiveDate,
    ) -> [[Self; 3]; 4] {
        Self::for_chart(player, observer, date).0
    }

    pub(crate) fn for_chart(
        player: &Player,
        observer: FootballObserver<'_>,
        date: NaiveDate,
    ) -> ([[Self; 3]; 4], u32) {
        let (groups, shirts) = player.public_assessment.squad(player, date);
        (Self::assess_squad(player, observer, date, groups), shirts)
    }

    pub(super) fn assess_squad(
        player: &Player,
        observer: FootballObserver<'_>,
        date: NaiveDate,
        mut groups: [[RoleSamples; 3]; 4],
    ) -> [[Self; 3]; 4] {
        if matches!(
            observer,
            FootballObserver::Staff { .. } | FootballObserver::Coach { .. }
        ) {
            for report in player
                .training_history
                .session_reports()
                .rev()
                .filter(|s| s.date <= date && observer.training(s))
            {
                let readings = &mut groups[report.position.position_group().index()];
                for (samples, duty) in readings.iter_mut().zip(MatchSamples::DUTIES) {
                    samples.trained(report, report.position, duty, date);
                }
            }
        }
        groups.map(|duties| {
            duties.map(|s| Self::interpret(s, observer, player.id, Some(player.birth_date), date))
        })
    }

    pub(crate) fn campaign(
        player: &Player,
        rows: &[&AppearanceEvidence],
        shirt: PlayerPositionType,
        date: NaiveDate,
    ) -> [Self; 3] {
        let mut readings: [RoleSamples; 3] = Default::default();
        for row in Self::distinct(rows.iter().copied()) {
            if let Some(game) = RatedAppearance::of(row, date)
                && game.group == shirt.position_group()
            {
                for (samples, duty) in readings.iter_mut().zip(MatchSamples::DUTIES) {
                    samples.include(&game, duty);
                }
            }
        }
        readings.map(|samples| {
            Self::interpret(
                samples,
                FootballObserver::Public,
                player.id,
                Some(player.birth_date),
                date,
            )
        })
    }

    pub fn fixture(
        player_id: u32,
        row: &AppearanceEvidence,
        shirt: PlayerPositionType,
        duty: TacticalDuty,
        observer: FootballObserver<'_>,
        date: NaiveDate,
    ) -> Self {
        let mut samples = RoleSamples::default();
        if row.context.date.is_some_and(|played| played <= date) {
            samples.played(row, shirt, duty, date);
        }
        Self::interpret(samples, observer, player_id, None, date)
    }

    pub fn projection(self) -> Option<RoleReading> {
        let current = self.for_shirt()?;
        let trend = self.trend?;
        let gain = (trend.level.max(0.0) * self.horizon * trend.confidence).min(115.0);
        Some(RoleReading {
            level: (current.level + gain).min(200.0),
            confidence: trend.confidence,
        })
    }

    pub fn supported_growth(self) -> f32 {
        self.projection()
            .zip(self.for_shirt())
            .map_or(0.0, |(peak, now)| {
                (peak.level - now.level).max(0.0) * peak.confidence
            })
    }

    /// Only work seen during this registration can replace a temporary
    /// arrival assessment. Use the same samples and confidence as selection.
    pub(crate) fn loan_review(
        player: &Player,
        slot: PlayerPositionType,
        duty: TacticalDuty,
        observer: FootballObserver<'_>,
        since: NaiveDate,
        date: NaiveDate,
    ) -> Option<RoleReading> {
        let FootballObserver::Coach {
            club: Some(club),
            team: Some(team),
            ..
        } = observer
        else {
            return None;
        };
        let mut samples = RoleSamples::default();
        for appearance in Self::distinct(player.public_appearances(date)) {
            let context = &appearance.context;
            if context.club_id == Some(club)
                && context.team_id == Some(team)
                && context.date.is_some_and(|d| d >= since)
                && context
                    .competition
                    .is_some_and(|c| c != AppearanceCompetition::Friendly)
                && appearance.minutes.is_some_and(|m| m > 0)
            {
                samples.played(appearance, slot, duty, date);
            }
        }
        for report in player.training_history.session_reports().rev() {
            if report.registration == player.registration
                && (since..=date).contains(&report.date)
                && report.coach != 0
                && observer.training(report)
                && Self::relevant_drill(duty, &report.session)
            {
                samples.trained(report, slot, duty, date);
            }
        }
        Self::interpret(samples, observer, player.id, Some(player.birth_date), date)
            .for_shirt()
            .filter(|r| r.confidence >= 0.20)
    }

    /// With a thin record, a first youth game should add evidence without
    /// cutting months of practice to a fraction of that one game. The owner
    /// uses its sessions to target a division. The borrower can use only its
    /// own work on this registration to judge the agreed job.
    pub(crate) fn placement(
        player: &Player,
        slot: PlayerPositionType,
        duty: TacticalDuty,
        observer: FootballObserver<'_>,
        date: NaiveDate,
    ) -> Self {
        let mut samples = RoleSamples::default();
        let spell = player.contract_loan.as_ref().filter(|loan| {
            matches!(observer, FootballObserver::Coach { club: Some(id), .. }
                if loan.loan_to_club_id == Some(id))
        });
        for session in player.training_history.session_reports().rev() {
            if session.date <= date
                && observer.training(session)
                && spell.is_none_or(|loan| {
                    session.coach != 0
                        && session.registration == player.registration
                        && loan.started.is_some_and(|start| start <= session.date)
                        && date < loan.expiration
                })
            {
                samples.trained(session, slot, duty, date);
            }
        }
        if let Some(matches) = player.public_assessment.placement(player, slot, duty, date) {
            samples = matches.with_placement_practice(samples);
        } else {
            for appearance in Self::distinct(player.public_appearances(date)) {
                samples.played(appearance, slot, duty, date);
            }
        }
        Self::interpret(samples, observer, player.id, Some(player.birth_date), date)
    }

    pub fn read(
        player: &Player,
        slot: PlayerPositionType,
        duty: TacticalDuty,
        observer: FootballObserver<'_>,
        date: NaiveDate,
    ) -> Self {
        let samples = player.public_assessment.duty(player, slot, duty, date);
        Self::assess_duty(player, slot, duty, observer, date, samples)
    }

    pub(super) fn assess_duty(
        player: &Player,
        slot: PlayerPositionType,
        duty: TacticalDuty,
        observer: FootballObserver<'_>,
        date: NaiveDate,
        samples: Option<RoleSamples>,
    ) -> Self {
        let mut samples = samples.unwrap_or_else(|| {
            let mut samples = RoleSamples::default();
            for appearance in Self::distinct(player.public_appearances(date)) {
                samples.played(appearance, slot, duty, date);
            }
            samples
        });
        if matches!(
            observer,
            FootballObserver::Staff { .. } | FootballObserver::Coach { .. }
        ) {
            samples.practice(player, slot, duty, observer, date);
        }
        Self::interpret(samples, observer, player.id, Some(player.birth_date), date)
    }

    fn interpret(
        mut samples: RoleSamples,
        observer: FootballObserver<'_>,
        player: u32,
        birth: Option<NaiveDate>,
        date: NaiveDate,
    ) -> Self {
        let Some((group, duty)) = samples.role else {
            return Self::default();
        };
        let trend = samples
            .match_trend
            .map(|trend| trend.reading(false))
            .or_else(|| Display::change(&mut samples.displays, false))
            .or_else(|| Display::change(&mut samples.sessions, true));
        let read = Self {
            group: Some(group),
            played_duty: Some(duty),
            contrast: samples.contrast.reading().map_or(0.0, |r| r.level),
            form_weight: 0.15,
            horizon: if trend.is_some() {
                birth.map_or(1.0, |b| Display::horizon(b, date, group))
            } else {
                0.0
            },
            elite: samples.elite_minutes >= 3.0,

            latest_match: samples.latest_match,
            aerial_standard: samples.aerial_standard.reading().map(|r| r.level),
            development_share: (samples.development_weight / samples.established.weight.max(0.1))
                .min(1.0),
            established: samples.established.reading(),
            form: samples.recent.reading(),
            duty: samples.duty.reading(),
            aerial: samples.aerial.reading(),
            penalties: samples.penalties.reading(),
            trend,
        }
        .observed_by(observer, player);
        read.remember(observer, player, date)
    }

    fn remember(mut self, observer: FootballObserver<'_>, player: u32, date: NaiveDate) -> Self {
        let FootballObserver::Coach { staff, .. } = observer else {
            return self;
        };
        let today = MindClock::day(date);
        let Some(prior) = staff
            .mind
            .judgement_of(ActorRef::player(player))
            .filter(|p| {
                p.last_seen < today
                    && p.recorded_role.map(|r| r.position_group()) == self.group
                    && p.recorded_duty == self.played_duty
            })
        else {
            return self;
        };
        if let Some(level) = self.established.as_mut() {
            let weight = 0.24 * prior.confidence(today) * (1.0 - level.confidence);
            level.level += (prior.level() * 200.0 - level.level) * weight;
        }
        self
    }

    pub(crate) fn observed_by(mut self, observer: FootballObserver<'_>, player: u32) -> Self {
        let Some(profile) = observer.profile() else {
            return self;
        };
        let Some(duty) = self.played_duty else {
            return self;
        };
        let role = self.group.map_or(0, |g| g.index() as u32 * 3) + duty.index() as u32;
        let lens = &profile.perception_lens;
        let priority = 0.55 * lens.creativity_focus + 0.45 * lens.attacking_focus - 0.5;
        let contrast = self.contrast.clamp(-45.0, 45.0);
        let view = |r: RoleReading, salt| {
            let mut r = observer.interpret(r, player, salt, self.development_share, role);
            if salt <= 1 {
                r.level += priority * contrast * 0.6 * (1.0 - 0.75 * r.confidence);
            }
            if salt != 3 {
                r.level = r.level.clamp(1.0, 200.0);
            }
            r
        };
        self.form_weight = 0.1 + 0.1 * profile.recency_bias.clamp(0.0, 1.0);
        self.horizon *= 0.8 + 0.25 * profile.youth_preference + 0.15 * profile.risk_tolerance;
        self.established = self.established.map(|r| view(r, 0));
        self.form = self.form.map(|r| view(r, 1));
        self.duty = self.duty.map(|r| view(r, 2));
        self.trend = self.trend.map(|r| view(r, 3));
        self.aerial = self.aerial.map(|r| view(r, 4));
        self.penalties = self.penalties.map(|r| view(r, 5));
        self
    }

    pub fn for_shirt(self) -> Option<RoleReading> {
        let Some(mut level) = self.established else {
            return self.duty;
        };
        if let Some(form) = self.form {
            level.level += (form.level - level.level) * self.form_weight * form.confidence;
        }
        if !self.elite
            && let Some(group) = self.group
        {
            let offset = 100.0 - ClubLevelAnchor::reporting_level(100.0, group);
            level.level = level.level.min(174.0 + offset);
        }
        Some(level)
    }
}

/// The standard, recency and action scores are shared by all three duties.
struct RatedAppearance<'a> {
    appearance: &'a AppearanceEvidence,
    line: &'a MatchPerformance,
    date: NaiveDate,
    days: f32,
    group: PlayerFieldPositionGroup,
    base: f32,
    minutes: f32,
    weight: f32,
    recency: f32,
    youth: bool,
    friendly: bool,
    grade: Option<f32>,
    actions: [Option<(f32, f32)>; 3],
}

impl<'a> RatedAppearance<'a> {
    fn of(appearance: &'a AppearanceEvidence, as_of: NaiveDate) -> Option<Self> {
        let line = appearance.performance.as_ref()?;
        let context = &appearance.context;
        let date = context.date?;
        let days = (as_of - date).num_days() as f32;
        if days < 0.0 {
            return None;
        }
        let group = appearance
            .position
            .map_or(line.group, |p| p.position_group());
        let youth = context.age_group();
        let friendly = context.competition == Some(AppearanceCompetition::Friendly)
            && !appearance.competitive_youth();
        let anchor = ClubLevelAnchor::for_reputation(context.observable_standard().unwrap_or(0.35));
        let base = f32::from(anchor.starter_level(group));
        let minutes = appearance
            .minutes
            .map_or(0.12, |m| (m as f32 / 90.0).min(1.0));
        let context_weight = match (context.league_reputation, context.opponent_reputation) {
            (Some(_), Some(_)) => 1.0,
            (None, None) => 0.55,
            _ => 0.85,
        };
        let (decay, recency) = RoleSamples::decay(days);
        let weight = minutes
            * context_weight
            * if appearance.position.is_some() {
                1.0
            } else {
                0.6
            }
            * if youth { 0.65 } else { 1.0 }
            * if friendly { 0.25 } else { 1.0 }
            * decay;
        if weight <= 0.0 {
            return None;
        }
        let grade = line
            .rating
            .map(|g| ((g - PlayerStatistics::neutral_rating(group)) * 30.0).clamp(-57.0, 62.0));
        let actions = MatchSamples::DUTIES.map(|duty| Actions::evaluate(line, duty, minutes));
        Some(Self {
            appearance,
            line,
            date,
            days,
            group,
            base,
            minutes,
            weight,
            recency,
            youth,
            friendly,
            grade,
            actions,
        })
    }
}

impl RoleSamples {
    /// Keep the full practice allowance that the owner or borrower
    /// established before considering the player's public match record.
    fn with_placement_practice(mut self, practice: Self) -> Self {
        self.established.merge(practice.established);
        self.recent.merge(practice.recent);
        self.duty.merge(practice.duty);
        self.development_weight += practice.development_weight;
        self.sessions = practice.sessions;
        self.role = self.role.or(practice.role);
        self
    }

    /// With no change of evidence, all match weights have the same 180-day
    /// half-life. Form uses 28 days. Scale a copy of the original totals so
    /// advancing a day at a time never compounds rounding or ages practice.
    fn after(mut self, days: f32) -> Self {
        if days > 0.0 {
            let (decay, recency) = Self::decay(days);
            self.established.scale(decay);
            self.recent.scale(decay * recency);
            self.duty.scale(decay);
            self.aerial.scale(decay);
            self.penalties.scale(decay);
            self.elite_minutes *= decay;
            self.development_weight *= decay;
            if let Some(trend) = &mut self.match_trend {
                trend.coverage *= decay;
            }
            // Contrast and aerial standard are used only as weighted
            // means. Their common factor cancels.
        }
        self
    }

    /// Keep a coach's practice evidence through a short introduction to
    /// his senior side. Old matches, a different club and youth games do
    /// not extend the review, even when their statistical weight decays.
    fn introduction(&mut self, appearance: &AppearanceEvidence, days: f32) {
        let context = &appearance.context;
        if days > 42.0
            || context.team_type != Some(TeamType::Main)
            || context
                .competition
                .is_none_or(|c| c == AppearanceCompetition::Friendly)
        {
            return;
        }
        if appearance.starts.is_some_and(|n| n > 0) {
            self.latest_start = self.latest_start.max(context.date);
        } else if appearance.starts == Some(0)
            && appearance.minutes.is_some_and(|m| (1..=45).contains(&m))
            && let Some(date) = context.date
        {
            // A later row with a date at least as recent supersedes every
            // earlier candidate that would expire first.
            while self.introductions.last().is_some_and(|(d, _)| *d <= date) {
                self.introductions.pop();
            }
            self.introductions.push((date, context.club_id));
        }
    }

    fn introduction_at(&self, as_of: NaiveDate) -> Option<u32> {
        if self
            .latest_start
            .is_some_and(|date| (as_of - date).num_days() <= 42)
        {
            return None;
        }
        self.introductions
            .iter()
            .rev()
            .find(|(date, _)| (as_of - *date).num_days() <= 42)
            .and_then(|(_, club)| *club)
    }

    fn played(
        &mut self,
        appearance: &AppearanceEvidence,
        slot: PlayerPositionType,
        duty: TacticalDuty,
        as_of: NaiveDate,
    ) {
        let Some(line) = &appearance.performance else {
            return;
        };
        if appearance
            .position
            .map_or(line.group, |p| p.position_group())
            == slot.position_group()
            && let Some(game) = RatedAppearance::of(appearance, as_of)
        {
            self.include(&game, duty);
        }
    }

    fn include(&mut self, game: &RatedAppearance<'_>, duty: TacticalDuty) {
        let RatedAppearance {
            appearance,
            line,
            date,
            days,
            group,
            base,
            minutes,
            weight,
            recency,
            youth,
            friendly,
            grade,
            actions,
        } = *game;
        self.role = Some((group, duty));
        self.specialties(line, base, weight);
        let action = actions[duty.index()];
        let (delta, detail) = match (grade, action) {
            (Some(g), Some((a, coverage))) => {
                (g + (a - g) * 0.44 * coverage, 0.72 + 0.28 * coverage)
            }
            (Some(g), None) => (g, 0.72),
            (None, Some((a, coverage))) => (a, 0.6 * coverage),
            _ => return,
        };
        let leverage = minutes.sqrt();
        let level = (base + delta * leverage).clamp(1.0, 200.0);
        let weight = weight * detail;
        self.introduction(appearance, days);
        self.latest_match = self.latest_match.max(Some(date));
        if youth || friendly {
            self.development_weight += weight;
        }
        if let Some((a, coverage)) = action {
            self.duty
                .add((base + a * leverage).clamp(1.0, 200.0), weight * coverage);
        }
        if !youth && !friendly && base >= 110.0 && delta >= 15.0 {
            self.elite_minutes += weight;
        }
        let [reliability, support, attack] = actions;
        if group != PlayerFieldPositionGroup::Goalkeeper
            && let (Some((a, _)), Some((b, _))) = (support.or(attack), reliability)
        {
            self.contrast.add(a - b, weight);
        }
        self.established.add(level, weight);
        self.recent.add(level, weight * recency);
        if minutes >= 0.25 && !friendly {
            self.displays.push(Display {
                date,
                level,
                standard: base,
                minutes,
                reliability: weight / minutes,
            });
        }
    }

    fn specialties(&mut self, line: &MatchPerformance, base: f32, weight: f32) {
        if let Some(duels) = line.aerial_duels.filter(|s| s.attempts > 0) {
            let attempts = f32::from(duels.attempts);
            let win_rate = (f32::from(duels.wins) + 1.0) / (attempts + 2.0);
            let exposure = weight * attempts / (attempts + 1.0);
            self.aerial.add(200.0 * win_rate, exposure);
            self.aerial_standard.add(base, exposure);
        }
        if line.penalties[1] > 0 {
            self.penalties.add(
                200.0 * f32::from(line.penalties[0]) / f32::from(line.penalties[1]),
                weight,
            );
        }
    }

    fn practice(
        &mut self,
        player: &Player,
        slot: PlayerPositionType,
        duty: TacticalDuty,
        observer: FootballObserver<'_>,
        date: NaiveDate,
    ) {
        for session in player
            .training_history
            .session_reports()
            .rev()
            .filter(|s| s.date <= date && observer.training(s))
        {
            self.trained(session, slot, duty, date);
        }
    }

    fn trained(
        &mut self,
        session: &SessionReport,
        slot: PlayerPositionType,
        duty: TacticalDuty,
        as_of: NaiveDate,
    ) {
        if session.position.position_group() != slot.position_group() {
            return;
        }
        let days = (as_of - session.date).num_days() as f32;
        let matches = *self.match_weight.get_or_insert(self.established.weight);
        let supporting = (matches * 0.20).min(1.5);
        let cap = if matches == 0.0 {
            2.5
        } else if session.place.club.is_some() && self.introduction_at(as_of) == session.place.club
        {
            (2.5 * (1.0 - matches)).max(supporting)
        } else {
            supporting
        };
        let weight = (0.10 / (1.0 + days / 20.0)).min((cap - self.training_weight).max(0.0));
        if weight <= 0.0 {
            return;
        }
        self.role = Some((slot.position_group(), duty));
        self.training_weight += weight;
        let level = RoleAssessment::drill_level(session.grade);
        self.development_weight += weight;

        let relevant = RoleAssessment::relevant_drill(duty, &session.session);
        let weight = if relevant { weight } else { weight * 0.65 };
        self.established.add(level, weight);
        self.recent.add(level, weight / (1.0 + days / 10.0));
        if relevant {
            if !self.enough_displays && self.displays.len() < 4 {
                self.sessions.push(Display {
                    date: session.date,
                    level,
                    standard: 96.0,
                    minutes: 1.0,
                    reliability: weight,
                });
            }
            self.duty.add(level, weight);
        }
    }

    fn decay(days: f32) -> (f32, f32) {
        // Form's factor is relative to the already decayed long-term weight.
        // After 150 half-lives even the slower factor rounds to zero
        // in f32. Cache the entire non-zero range without a season cutoff.
        static RECENCY: LazyLock<Vec<(f32, f32)>> = LazyLock::new(|| {
            (0..=180 * 150)
                .map(|day| RoleSamples::factors(day as f32))
                .collect()
        });
        RECENCY.get(days as usize).copied().unwrap_or((0.0, 0.0))
    }

    fn factors(age: f32) -> (f32, f32) {
        ((-age / 180.0).exp2(), (age / 180.0 - age / 28.0).exp2())
    }
}
