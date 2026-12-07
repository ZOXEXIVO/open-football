use super::{CoachProfile, PerceptionNoise};
use crate::club::player::statistics::{AppearanceEvidence, MatchPerformance};
use crate::club::player::training::SessionReport;
use crate::r#match::squad::selection::TacticalDuty;
use crate::{ClubLevelAnchor, Player, PlayerFieldPositionGroup, PlayerPositionType, TrainingType};
use chrono::NaiveDate;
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
    Staff {
        profile: &'a CoachProfile,
        club: Option<u32>,
        team: Option<u32>,
    },
}

impl FootballObserver<'_> {
    fn training(self, report: &SessionReport) -> bool {
        match self {
            Self::Public | Self::External(_) => false,
            Self::Staff {
                profile,
                club,
                team,
            } => {
                (profile.coach_seed != 0 && profile.coach_seed == report.coach)
                    || (club.is_some()
                        && club == report.place.club
                        && team.is_none_or(|id| report.place.team == Some(id)))
            }
        }
    }

    fn interpret(
        self,
        reading: RoleReading,
        player: u32,
        salt: u32,
        developmental_share: f32,
    ) -> RoleReading {
        let profile = match self {
            Self::Public => return reading,
            Self::External(profile) | Self::Staff { profile, .. } => profile,
        };
        let accuracy = if salt == 3 {
            profile.potential_accuracy
        } else {
            profile.judging_accuracy
        };
        let youth = 0.5 + (profile.youth_preference - 0.5) * developmental_share;
        let confidence =
            (reading.confidence * (0.65 + 0.28 * accuracy + 0.07 * youth)).clamp(0.0, 0.98);
        let noise = PerceptionNoise::raw(profile.coach_seed, player, salt)
            * (1.0 - accuracy)
            * (1.0 - confidence)
            * 28.0;
        // Players proving a role in training or at a lower standard have a wider
        // range of plausible first-team performances. A coach can trust a
        // promising display or discount how well it will translate.
        let translation = if salt <= 2 {
            let trust = profile.youth_preference * 0.6 + profile.risk_tolerance * 0.4;
            developmental_share
                * (trust - 0.5)
                * (1.0 - confidence)
                * 1.3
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
    aerial_standard: Samples,
    established: Samples,
    recent: Samples,
    duty: Samples,
    aerial: Samples,
    penalties: Samples,
    earlier: Samples,
    later: Samples,
    development_weight: f32,
}

impl RoleAssessment {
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
        for appearance in player.public_appearances(date) {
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
        if matches!(observer, FootballObserver::Staff { .. }) {
            for report in player
                .training_history
                .session_reports()
                .filter(|s| s.date <= date && observer.training(s))
            {
                let readings = &mut groups[report.position.position_group().index()];
                for (samples, duty) in readings.iter_mut().zip(roles) {
                    samples.trained(report, report.position, duty, date);
                }
            }
        }
        groups.map(|duties| duties.map(|s| Self::interpret(s, observer, player.id)))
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
        Self::interpret(samples, observer, player_id)
    }

    pub fn projection(self) -> Option<RoleReading> {
        let level = self.established?;
        let trend = self.trend?;
        Some(RoleReading {
            level: (level.level + trend.level * trend.confidence).clamp(1.0, 200.0),
            confidence: level.confidence.min(trend.confidence),
        })
    }

    pub fn read(
        player: &Player,
        slot: PlayerPositionType,
        duty: TacticalDuty,
        observer: FootballObserver<'_>,
        date: NaiveDate,
    ) -> Self {
        let mut samples = RoleSamples::default();
        for appearance in player.public_appearances(date) {
            samples.played(appearance, slot, duty, date);
        }
        if matches!(observer, FootballObserver::Staff { .. }) {
            for session in player
                .training_history
                .session_reports()
                .filter(|s| s.date <= date && observer.training(s))
            {
                samples.trained(session, slot, duty, date);
            }
        }
        Self::interpret(samples, observer, player.id)
    }

    fn interpret(samples: RoleSamples, observer: FootballObserver<'_>, player: u32) -> Self {
        Self {
            latest_match: samples.latest_match,
            aerial_standard: samples.aerial_standard.reading().map(|r| r.level),
            development_share: (samples.development_weight / samples.established.weight.max(0.1))
                .min(1.0),
            established: samples.established.reading(),
            form: samples.recent.reading(),
            duty: samples.duty.reading(),
            aerial: samples.aerial.reading(),
            penalties: samples.penalties.reading(),
            trend: samples.trend(),
        }
        .observed_by(observer, player)
    }

    pub(crate) fn observed_by(mut self, observer: FootballObserver<'_>, player: u32) -> Self {
        let view = |r: RoleReading, salt| {
            let mut r = observer.interpret(r, player, salt, self.development_share);
            if salt != 3 {
                r.level = r.level.clamp(1.0, 200.0);
            }
            r
        };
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
        if let Some(role) = self.duty {
            level.level += (role.level - level.level) * (0.35 + 0.4 * role.confidence);
        }
        if let Some(form) = self.form {
            level.level += (form.level - level.level) * 0.2 * form.confidence;
        }
        Some(level)
    }
}

impl RoleSamples {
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
        if appearance
            .position
            .map_or(line.group, |p| p.position_group())
            != group
        {
            return;
        }
        let context = &appearance.context;
        let youth = context
            .team_type
            .map_or(0.0, |t| t.development_weight())
            .max(
                if context.national_side.is_some_and(|s| s.level.is_under21()) {
                    0.8
                } else {
                    0.0
                },
            );
        let standard = context
            .standard
            .or_else(|| context.league_reputation.map(|r| f32::from(r) / 10_000.0))
            .or_else(|| context.opponent_reputation.map(|r| f32::from(r) / 10000.0))
            .unwrap_or(0.5)
            .clamp(0.0, 1.0);
        let position_weight = appearance
            .position
            .map_or(0.35, |pos| if pos == slot { 1.0 } else { 0.6 });
        let weight = position_weight
            * appearance
                .minutes
                .map_or(0.12, |m| (m as f32 / 90.0).min(1.35))
            * (1.0 - 0.55 * youth)
            * (1.0 / (1.0 + days / 480.0));
        let translate = |grade: f32| {
            (93.0 + (grade - 6.5) * 23.0 + (standard - 0.5) * 30.0 - youth * 18.0).clamp(1.0, 200.0)
        };
        self.latest_match = self.latest_match.max(Some(date));
        self.development_weight += weight * youth;
        if let Some(duels) = line.aerial_duels.filter(|s| s.attempts > 0) {
            let attempts = f32::from(duels.attempts);
            let win_rate = (f32::from(duels.wins) + 1.0) / (attempts + 2.0);
            self.aerial.add(200.0 * win_rate, weight * attempts);
            if let Some(opponent) = context.opponent_reputation {
                let anchor = ClubLevelAnchor::for_reputation(f32::from(opponent) / 10_000.0);
                self.aerial_standard
                    .add(f32::from(anchor.starter_level(group)), weight * attempts);
            }
        }
        if line.penalties[1] > 0 {
            let attempts = f32::from(line.penalties[1]);
            self.penalties.add(
                200.0 * f32::from(line.penalties[0]) / attempts,
                weight * attempts,
            );
        }
        if let Some(grade) = line.rating {
            self.sample(translate(grade), weight, days);
        }
        if let Some((grade, exposure)) = Self::actions(&line, group, duty) {
            let weight = weight * exposure;
            self.duty.add(translate(grade), weight);
            self.sample(translate(grade), weight * 0.5, days);
        }
    }

    fn actions(
        s: &MatchPerformance,
        group: PlayerFieldPositionGroup,
        duty: TacticalDuty,
    ) -> Option<(f32, f32)> {
        let ratio = |pair: [u16; 2], average, weight: f32| {
            let attempts = f32::from(pair[1]);
            let delta = (f32::from(pair[0]) - attempts * average) / (attempts + 3.0);
            (6.5 + 6.0 * delta, (attempts / (attempts + 3.0)) * weight)
        };
        let (grade, exposure) = match (group, duty) {
            (PlayerFieldPositionGroup::Goalkeeper, _) => ratio(s.saves, 0.7, 1.0),
            (PlayerFieldPositionGroup::Forward, TacticalDuty::Attack) => {
                let (grade, exposure) = ratio(s.shots, 0.37, 1.0);
                (
                    grade + f32::from(s.goals.min(3)) * 0.7,
                    exposure.max(if s.goals > 0 { 0.4 } else { 0.0 }),
                )
            }
            (_, TacticalDuty::Attack) => {
                let (grade, exposure) = ratio(s.crosses, 0.26, 0.8);
                let actions = f32::from(s.progression)
                    + f32::from(s.chances_created) * 2.0
                    + f32::from(s.assists) * 3.0;
                (
                    grade + (actions / 6.0).min(2.5),
                    exposure.max(actions / (actions + 5.0)),
                )
            }
            (_, TacticalDuty::Defend) => {
                let (grade, exposure) = ratio(s.pressures, 0.35, 1.0);
                let stops = f32::from(s.recoveries) + f32::from(s.blocks);
                let chances = stops + f32::from(s.errors);
                (
                    grade + (stops / 5.0).min(1.5) - f32::from(s.errors.min(3)),
                    exposure.max(chances / (chances + 4.0)),
                )
            }
            (_, TacticalDuty::Support) => ratio(s.passes, 0.78, 1.0),
        };
        (exposure > 0.0).then_some((grade, exposure))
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
        let weight = 0.10 / (1.0 + days / 20.0);
        let level = (96.0 + (session.grade - 10.0) * 5.5).clamp(1.0, 200.0);
        self.development_weight += weight;
        self.established.add(level, weight);
        self.recent.add(level, weight / (1.0 + days / 10.0));
        let relevant = match duty {
            TacticalDuty::Defend => matches!(
                session.session,
                TrainingType::Defending
                    | TrainingType::Positioning
                    | TrainingType::GoalkeeperTraining
            ),
            TacticalDuty::Support => matches!(
                session.session,
                TrainingType::Passing | TrainingType::BallControl | TrainingType::TeamShape
            ),
            TacticalDuty::Attack => matches!(
                session.session,
                TrainingType::Crossing | TrainingType::Shooting | TrainingType::TransitionPlay
            ),
        };
        if relevant {
            self.duty.add(level, weight);
        }
    }

    fn sample(&mut self, level: f32, weight: f32, days: f32) {
        self.established.add(level, weight);
        // Fixture age is a whole day. Most reads come from the same few hundred
        // ages across every player and duty in a simulation tick.
        static RECENCY: LazyLock<[f32; 731]> =
            LazyLock::new(|| from_fn(|day| (-(day as f32) / 28.0).exp()));
        let recency = RECENCY
            .get(days as usize)
            .copied()
            .unwrap_or_else(|| (-days / 28.0).exp());
        self.recent.add(level, weight * recency);
        if days <= 90.0 {
            self.later.add(level, weight)
        } else if days <= 720.0 {
            self.earlier.add(level, weight)
        }
    }

    fn trend(&self) -> Option<RoleReading> {
        let before = self.earlier.reading()?;
        let now = self.later.reading()?;
        (self.earlier.weight >= 1.0 && self.later.weight >= 1.0).then_some(RoleReading {
            level: now.level - before.level,
            confidence: now.confidence.min(before.confidence),
        })
    }
}
