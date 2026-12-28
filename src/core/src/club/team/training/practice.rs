use crate::club::player::development::SkillKey;
use crate::club::player::mind::observation::CareerComparison;
use crate::club::player::mind::professional::PracticeExample;
use crate::club::player::statistics::FootballRecord;
use crate::club::player::training::result::PlayerTrainingResult;
use crate::{Player, Team, TrainingSession, TrainingType};
use chrono::NaiveDate;

/// An observed demonstration of the common drill. A player's individual work
/// on the side does not become a demonstration for the whole training group.
struct Demonstration<'a> {
    performer: &'a Player,
    skill: SkillKey,
    standard: f32,
}

impl<'a> Demonstration<'a> {
    fn observed(
        player: &'a Player,
        result: &PlayerTrainingResult,
        key: SkillKey,
        today: NaiveDate,
    ) -> Option<Self> {
        if result.effects.work.reps(key) <= 0.0 {
            return None;
        }
        let technique = player.skill_level(key);
        if technique < 15.0 {
            return None;
        }
        let delivery = result.outcome.as_ref()?;
        let executed = (technique + delivery.randomness_score * 0.45).clamp(0.0, 20.0);
        let drill = delivery.execution_score;
        if drill < 10.0 || executed < 15.0 {
            return None;
        }
        let exceptional = executed >= 18.0 && drill >= 12.0;
        if !exceptional {
            let senior = FootballRecord::of(player, today);
            if senior.appearances < 12.0
                || senior.rating_edge(player.position().position_group()) < 0.35
            {
                return None;
            }
        }
        let standard = (executed * 0.8 + drill * 0.2).clamp(0.0, 20.0);
        Some(Self {
            performer: player,
            skill: key,
            standard,
        })
    }

    fn impression(
        &self,
        learner: &Player,
        team: &Team,
        today: NaiveDate,
    ) -> Option<PracticeExample> {
        if self.performer.id == learner.id
            || self.performer.position().is_goalkeeper() != learner.position().is_goalkeeper()
        {
            return None;
        }
        let gap = self.standard - learner.skill_level(self.skill);
        if gap < 3.0 {
            return None;
        }
        let helped = learner
            .decision_history
            .last_mentoring_session
            .filter(|&(day, id, healthy)| {
                healthy && id == self.performer.id && (0..=14).contains(&(today - day).num_days())
            })
            .map(|(day, _, _)| day);
        let unit =
            learner.position().position_group() == self.performer.position().position_group();
        let same_skill = learner.practice_target(today) == Some(self.skill);
        let overlap = if unit || same_skill { 1.0 } else { 0.70 };
        let strength =
            (0.32 + (gap / 25.0).min(0.40) + if helped.is_some() { 0.15 } else { 0.0 }) * overlap;
        Some(PracticeExample {
            teammate: self.performer.id,
            club: team.club_id,
            team: team.id,
            observed: today,
            first_seen: today,
            skill: self.skill,
            standard: self.standard.round() as u8,
            salience: (strength * 100.0).round() as u8,
            contacts: 1,
            help: u8::from(helped.is_some()),
            helped,
            breakthrough: None,
        })
    }
}

pub(super) struct SharedPractice;
impl SharedPractice {
    fn group_coach(result: &PlayerTrainingResult) -> Option<u32> {
        if result
            .agreed_coaching
            .is_some_and(|(_, delivered)| delivered)
        {
            return None;
        }
        Some(result.report.as_ref()?.coach)
    }

    pub(super) fn observe(
        team: &Team,
        session: &TrainingSession,
        day: NaiveDate,
        participants: &[&Player],
        results: &mut [PlayerTrainingResult],
    ) {
        if !CareerComparison::enabled() || participants.len() < 2 || session.duration_minutes < 20 {
            return;
        }
        let Some(craft) = session.session_type.demonstration() else {
            return;
        };
        let examples: Vec<_> = participants
            .iter()
            .zip(results.iter())
            .filter_map(|(p, r)| {
                let coach = Self::group_coach(r)?;
                Some((coach, Demonstration::observed(p, r, craft, day)?))
            })
            .collect();
        if examples.is_empty() {
            return;
        }
        for (learner, result) in participants.iter().zip(results) {
            let Some(coach) = Self::group_coach(result) else {
                continue;
            };
            result.example = examples
                .iter()
                .filter(|(other, _)| *other == coach)
                .filter_map(|(_, e)| e.impression(learner, team, day))
                .max_by(|a, b| {
                    (a.help, a.salience, a.standard)
                        .cmp(&(b.help, b.salience, b.standard))
                        .then_with(|| b.teammate.cmp(&a.teammate))
                });
        }
    }
}

impl TrainingType {
    pub(crate) fn demonstration(&self) -> Option<SkillKey> {
        Some(match self {
            Self::BallControl => SkillKey::FirstTouch,
            Self::Crossing | Self::SetPieces => SkillKey::Crossing,
            Self::Shooting => SkillKey::Finishing,
            Self::Passing | Self::TransitionPlay => SkillKey::Passing,
            Self::Defending => SkillKey::Tackling,
            Self::DecisionMaking => SkillKey::Decisions,
            Self::TeamShape | Self::Positioning => SkillKey::Positioning,
            Self::SetPiecesDefensive => SkillKey::Heading,
            Self::GoalkeeperTraining => SkillKey::GkKicking,
            Self::PressingDrills => SkillKey::WorkRate,
            _ => return None,
        })
    }
}
use crate::{TeamCollection, TeamType};
use rustc_hash::FxHashMap;

impl TeamCollection {
    /// A teammate can see a first-team run even after the two move to different
    /// squads. The observation does not renew the date of their last session.
    pub(crate) fn notice_peer_progress(&mut self, club: u32, day: NaiveDate) {
        if !CareerComparison::enabled() {
            return;
        }
        let mut route = FxHashMap::default();
        for (_, player) in self.players_by_side() {
            for example in player.mind.professional.examples.iter().flatten() {
                if example.club == club && example.breakthrough.is_none() {
                    route.insert(example.teammate, None);
                }
            }
        }
        if route.is_empty() {
            return;
        }
        for (_, peer) in self.players_by_side() {
            let Some(proof) = route.get_mut(&peer.id) else {
                continue;
            };
            let mut starts = Vec::new();
            for row in peer.public_appearances(day) {
                if row.context.club_id == Some(club)
                    && row.context.team_type == Some(TeamType::Main)
                    && row.starts.is_some_and(|s| s > 0)
                    && row.minutes.is_some_and(|m| m >= 45)
                    && let Some(date) = row.context.date
                {
                    starts.push(date);
                }
            }
            starts.sort_unstable();
            starts.dedup();
            if starts.len() >= 3 && (starts[2] - starts[0]).num_days() <= 60 {
                *proof = Some((starts[0], starts[2], peer.position().position_group()));
            }
        }
        for p in self.players_mut() {
            let group = p.position().position_group();
            for example in p.mind.professional.examples.iter_mut().flatten() {
                if example.club == club
                    && example.breakthrough.is_none()
                    && let Some(Some((first, earned, role))) = route.get(&example.teammate)
                    && *first > example.first_seen
                    && *role == group
                {
                    example.breakthrough = Some(*earned);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests;
