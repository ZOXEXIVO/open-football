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
use progress::Display;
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

#[derive(Default)]
struct Samples {
    weight: f32,
    total: f32,
}

impl Samples {
    fn add(&mut self, level: f32, weight: f32) {
        self.weight += weight;
        self.total += weight * level;
    }

    fn reading(&self) -> Option<RoleReading> {
        (self.weight > 0.0).then(|| RoleReading {
            level: self.total / self.weight,
            confidence: self.weight / (self.weight + 4.0),
        })
    }
}

#[derive(Default)]
struct RoleSamples {
    latest_match: Option<NaiveDate>,
    introduction: Option<u32>,
    recent_start: bool,
    aerial_standard: Samples,
    established: Samples,
    recent: Samples,
    duty: Samples,
    aerial: Samples,
    penalties: Samples,
    displays: Vec<Display>,
    sessions: Vec<Display>,
    pub(crate) contrast: Samples,
    elite_minutes: f32,
    role: Option<(PlayerFieldPositionGroup, TacticalDuty)>,
    development_weight: f32,
    training_weight: f32,
    match_weight: Option<f32>,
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
        .observed_by(FootballObserver::External(scout), player)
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
        let mut groups: [[RoleSamples; 3]; 4] = Default::default();
        let roles = [
            TacticalDuty::Defend,
            TacticalDuty::Support,
            TacticalDuty::Attack,
        ];
        for appearance in Self::distinct(player.public_appearances(date)) {
            let Some(line) = appearance.performance else {
                continue;
            };
            let slot = appearance.position.unwrap_or(match line.group {
                PlayerFieldPositionGroup::Goalkeeper => PlayerPositionType::Goalkeeper,
                PlayerFieldPositionGroup::Defender => PlayerPositionType::DefenderCenter,
                PlayerFieldPositionGroup::Midfielder => PlayerPositionType::MidfielderCenter,
                PlayerFieldPositionGroup::Forward => PlayerPositionType::ForwardCenter,
            });
            let readings = &mut groups[slot.position_group().index()];
            for (samples, duty) in readings.iter_mut().zip(roles) {
                samples.played(appearance, slot, duty, date);
            }
        }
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
                for (samples, duty) in readings.iter_mut().zip(roles) {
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
        duty: TacticalDuty,
        date: NaiveDate,
    ) -> Self {
        let mut samples = RoleSamples::default();
        for row in Self::distinct(rows.iter().copied()) {
            samples.played(row, shirt, duty, date);
        }
        Self::interpret(
            samples,
            FootballObserver::Public,
            player.id,
            Some(player.birth_date),
            date,
        )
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
        for appearance in Self::distinct(player.public_appearances(date)) {
            samples.played(appearance, slot, duty, date);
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
        let mut samples = RoleSamples::default();
        for appearance in Self::distinct(player.public_appearances(date)) {
            samples.played(appearance, slot, duty, date);
        }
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
        let trend = Display::change(&mut samples.displays, false)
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

impl RoleSamples {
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
            self.recent_start = true;
        } else if appearance.starts == Some(0)
            && appearance.minutes.is_some_and(|m| (1..=45).contains(&m))
        {
            self.introduction = context.club_id;
        }
    }

    fn played(
        &mut self,
        appearance: &AppearanceEvidence,
        slot: PlayerPositionType,
        duty: TacticalDuty,
        as_of: NaiveDate,
    ) {
        let Some(line) = appearance.performance else {
            return;
        };
        let Some(date) = appearance.context.date else {
            return;
        };
        let days = (as_of - date).num_days() as f32;
        let group = slot.position_group();
        if days < 0.0
            || appearance
                .position
                .map_or(line.group, |p| p.position_group())
                != group
        {
            return;
        }
        let context = &appearance.context;
        let youth = context.age_group();
        let friendly = context.competition == Some(AppearanceCompetition::Friendly)
            && !appearance.competitive_youth();
        let standard = context.observable_standard();
        let anchor = ClubLevelAnchor::for_reputation(standard.unwrap_or(0.35));
        let base = f32::from(anchor.starter_level(group));
        // A position group and a duty are the resolution of the squad grid.
        // Familiarity with a particular slot is applied by the selecting coach.
        let minutes = appearance
            .minutes
            .map_or(0.12, |m| (m as f32 / 90.0).min(1.0));
        let context_weight = match (context.league_reputation, context.opponent_reputation) {
            (Some(_), Some(_)) => 1.0,
            (None, None) => 0.55,
            _ => 0.85,
        };
        let weight = minutes
            * context_weight
            * if appearance.position.is_some() {
                1.0
            } else {
                0.6
            }
            * if youth { 0.65 } else { 1.0 }
            * if friendly { 0.25 } else { 1.0 }
            * Self::decay(days).0;
        if weight <= 0.0 {
            return;
        }
        self.role = Some((group, duty));
        self.specialties(&line, base, weight);
        let actions = Actions::evaluate(&line, duty, minutes);
        let grade = line
            .rating
            .map(|g| ((g - PlayerStatistics::neutral_rating(group)) * 30.0).clamp(-57.0, 62.0));
        let (delta, detail) = match (grade, actions) {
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
        if let Some((a, coverage)) = actions {
            self.duty
                .add((base + a * leverage).clamp(1.0, 200.0), weight * coverage);
        }
        if !youth && !friendly && base >= 110.0 && delta >= 15.0 {
            self.elite_minutes += weight;
        }
        let reliability = Actions::evaluate(&line, TacticalDuty::Defend, minutes);
        let creation = Actions::evaluate(&line, TacticalDuty::Support, minutes)
            .or_else(|| Actions::evaluate(&line, TacticalDuty::Attack, minutes));
        if group != PlayerFieldPositionGroup::Goalkeeper
            && let (Some((a, _)), Some((b, _))) = (creation, reliability)
        {
            self.contrast.add(a - b, weight);
        }
        self.established.add(level, weight);
        self.recent.add(level, weight * Self::decay(days).1);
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
        } else if !self.recent_start
            && self.introduction.is_some()
            && self.introduction == session.place.club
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
            if self.displays.len() < 4 {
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
        static RECENCY: LazyLock<[(f32, f32); 731]> =
            LazyLock::new(|| from_fn(|day| RoleSamples::factors(day as f32)));
        RECENCY
            .get(days as usize)
            .copied()
            .unwrap_or_else(|| Self::factors(days))
    }

    fn factors(age: f32) -> (f32, f32) {
        ((-age / 180.0).exp2(), (age / 180.0 - age / 28.0).exp2())
    }
}
