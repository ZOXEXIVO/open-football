use super::offer::PersonalTermsOffer;
use crate::TeamType;
use crate::club::player::model::usage::PlayerUsage;
use crate::club::staff::coach::projection::ArrivalCandidate;
use crate::transfers::squad::arrival::ArrivalProjection;
use crate::{
    IndividualTrainingPlan, Person, Player, PlayerPositionType, SkillType, Staff, Team,
    TrainingFocus,
};
use chrono::{Duration, NaiveDate};

/// Extra, attended individual work covered by the manager's invitation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CoachingBlock {
    pub focus: SkillType,
    pub specialist: u32,
    pub days: u16,
    pub starts_on: NaiveDate,
    pub review_on: NaiveDate,
}

impl CoachingBlock {
    pub(crate) fn offer(
        team: &Team,
        source: Option<&Player>,
        terms: &PersonalTermsOffer,
        starts_on: NaiveDate,
        until: NaiveDate,
    ) -> Option<Self> {
        let candidate = terms.arrival_assessment?;
        if terms.loan_back.is_some()
            || terms.possible_placement.is_some_and(|d| {
                terms
                    .home_share
                    .is_some_and(|s| s < 0.50 && d.projected_share >= (s + 0.20).max(0.50))
            })
            || candidate.age > 26
            || until < starts_on + Duration::days(10)
        {
            return None;
        }
        let end = terms
            .loan_end
            .unwrap_or(until)
            .min(until)
            .min(starts_on + Duration::days(42));
        let position = candidate.position;
        let focus = Self::focus(position, source)?;
        let specialist = team
            .staffs
            .iter()
            .filter(|s| Self::can_coach(s, focus) && Self::has_capacity(team, s, starts_on, end))
            .max_by_key(|s| s.staff_attributes.coaching.working_with_youngsters)?;
        (end >= starts_on + Duration::days(10)).then_some(Self {
            focus,
            specialist: specialist.id,
            days: 4,
            starts_on,
            review_on: end,
        })
    }

    pub(crate) fn has_capacity(
        team: &Team,
        specialist: &Staff,
        start: NaiveDate,
        end: NaiveDate,
    ) -> bool {
        if !specialist
            .contract
            .as_ref()
            .is_some_and(|c| c.expired >= end)
        {
            return false;
        }
        let booked = team
            .players
            .iter()
            .filter(|p| {
                p.has_coaching_slot(specialist.id, start, end)
                    || p.decision_history.recruitment_pledges.iter().any(|a| {
                        a.pitch.coaching.is_some_and(|b| {
                            b.specialist == specialist.id
                                && b.review_on >= start
                                && b.starts_on <= end
                        }) && a.coaching_review.is_none()
                    })
            })
            .count();
        booked
            < (usize::from(specialist.staff_attributes.coaching.working_with_youngsters) / 4).max(1)
    }

    pub(crate) fn available(&self, team: &Team, date: NaiveDate) -> bool {
        date <= self.review_on
            && team.staffs.iter().any(|s| {
                s.id == self.specialist
                    && Self::can_coach(s, self.focus)
                    && Self::has_capacity(team, s, self.starts_on.max(date), self.review_on)
            })
    }

    pub(crate) fn remaining_at(
        &self,
        team: &Team,
        player: u32,
        done: u16,
        date: NaiveDate,
    ) -> Option<Self> {
        let days = self.days.checked_sub(done).filter(|n| *n > 0)?;
        if (self.review_on - date).num_days() < i64::from(days) {
            return None;
        }
        let specialist = team
            .staffs
            .iter()
            .filter(|s| Self::can_coach(s, self.focus))
            .filter(|s| {
                s.contract
                    .as_ref()
                    .is_some_and(|c| c.expired >= self.review_on)
                    && (s.id == self.specialist
                        || Self::has_capacity(team, s, date, self.review_on))
            })
            .max_by_key(|s| {
                (
                    s.id == self.specialist,
                    s.staff_attributes.coaching.working_with_youngsters,
                )
            })?;
        team.players.find(player)?;
        Some(Self {
            specialist: specialist.id,
            starts_on: date,
            days,
            ..*self
        })
    }

    fn focus(position: PlayerPositionType, player: Option<&Player>) -> Option<SkillType> {
        use PlayerPositionType::*;
        let (focus, rating) = match position {
            Goalkeeper => return None,
            WingbackLeft
            | WingbackRight
            | DefenderLeft
            | DefenderRight
            | MidfielderLeft
            | MidfielderRight
            | AttackingMidfielderLeft
            | AttackingMidfielderRight
            | ForwardLeft
            | ForwardRight => (
                SkillType::Crossing,
                player.map(|p| p.skills.technical.crossing),
            ),
            Sweeper | DefenderCenter | DefenderCenterLeft | DefenderCenterRight
            | DefensiveMidfielder => (
                SkillType::Tackling,
                player.map(|p| p.skills.technical.tackling),
            ),
            Striker | ForwardCenter => (
                SkillType::Heading,
                player.map(|p| p.skills.technical.heading),
            ),
            _ => (
                SkillType::Dribbling,
                player.map(|p| p.skills.technical.dribbling),
            ),
        };
        rating.is_none_or(|v| v < 18.0).then_some(focus)
    }

    pub(crate) fn can_coach(staff: &Staff, focus: SkillType) -> bool {
        staff.id != 0
            && staff
                .contract
                .as_ref()
                .is_some_and(|c| c.position.is_coaching())
            && (if focus == SkillType::Tackling {
                staff.staff_attributes.coaching.defending
            } else {
                staff.staff_attributes.coaching.technical
            }) >= 10
    }

    pub(crate) fn assign(self, player: &mut Player, day: NaiveDate) {
        let plan = player
            .individual_training
            .get_or_insert_with(|| IndividualTrainingPlan {
                player_id: player.id,
                focus_areas: vec![],
                intensity_modifier: 1.0,
                special_instructions: vec![],
                started: Some(day),
            });
        if !plan
            .focus_areas
            .iter()
            .any(|f| matches!(f, TrainingFocus::SpecificSkill(s) if *s == self.focus))
        {
            plan.focus_areas
                .push(TrainingFocus::SpecificSkill(self.focus));
        }
    }
}

impl super::pitch::RecruitmentPitch {
    pub(crate) fn private_development(
        country: &crate::Country,
        training_team: &Team,
        player: &Player,
        date: NaiveDate,
    ) -> Option<super::pitch::PitchReply> {
        use super::pitch::{PitchClaim, PitchGround, PitchReply, PitchResponse};
        if !player.wants_development_talk(date) {
            return None;
        }
        let club = country
            .clubs
            .iter()
            .find(|c| c.id == training_team.club_id)?;
        let first = club.teams.main()?;
        let manager = club.teams.recruitment_manager()?;
        let share = ArrivalProjection::home_share(country, club.id, player, date);
        let until = date + Duration::days(42);
        let position = player.position();
        let terms = PersonalTermsOffer {
            arrival_assessment: Some(ArrivalCandidate::observed(player, date)),
            ..Default::default()
        };
        let coaching = CoachingBlock::offer(training_team, Some(player), &terms, date, until);
        let claim = if share >= 0.55 {
            PitchClaim::Start {
                position,
                share,
                injured_player: None,
            }
        } else {
            PitchClaim::Compete(position)
        };
        let trust = (f32::from(player.rapport.score(manager.id)) / 100.0).clamp(-1.0, 1.0);
        let ambition = (player.attributes.ambition / 20.0).clamp(0.0, 1.0);
        let acceptable = share + 0.3 * trust + if coaching.is_some() { 0.35 } else { 0.0 }
            >= 0.12 + ambition * 0.40;
        Some(PitchReply {
            date,
            response: if acceptable {
                PitchResponse::Accepted
            } else {
                PitchResponse::Declined
            },
            pitch: Self {
                coaching,
                manager_id: manager.id,
                club_id: club.id,
                team_id: first.id,
                player_id: player.id,
                opening_id: 0,
                proposed_on: date,
                until,
                ground: PitchGround::PrivateDevelopment,
                claim,
                importance: ambition,
                credibility: manager.manager_standing(),
                affinity: manager.affinity_for(player.id, date),
            },
        })
    }
}

impl Player {
    pub(crate) fn wants_development_talk(&self, date: NaiveDate) -> bool {
        use crate::club::player::interaction::InteractionTopic;
        if self.age(date) > 24
            || self.player_attributes.is_injured
            || self.player_attributes.is_in_recovery()
            || self
                .interactions
                .topic_on_cooldown(InteractionTopic::TacticalRole, date)
            || self.attributes.ambition < 8.0
        {
            return false;
        }
        let use_so_far = PlayerUsage::of(self);
        if !use_so_far.tracked || use_so_far.eligible < use_so_far.appearances.saturating_add(2) {
            return false;
        }
        let previous = self
            .decision_history
            .development_talks
            .last()
            .map(|r| r.date);
        self.career_appearance_evidence()
            .filter(|a| a.context.team_type == Some(TeamType::Main))
            .any(|a| {
                a.context.date.is_some_and(|d| {
                    d < date && (date - d).num_days() <= 60 && previous.is_none_or(|last| d > last)
                })
            })
            && use_so_far.starts < 4
    }

    pub(crate) fn answer_development_talk(&mut self, reply: super::pitch::PitchReply) {
        use super::pitch::PitchResponse;
        use crate::club::player::interaction::{
            InteractionOutcome, InteractionTone, InteractionTopic, ManagerInteraction,
        };
        if !self.wants_development_talk(reply.date) {
            return;
        }
        self.decision_history.development_talks.push(reply);
        if reply.response == PitchResponse::Accepted {
            self.accept_recruitment_pitch(reply.pitch, reply.date, false);
            if let Some(entry) = self.interactions.entries.last_mut() {
                entry.cooldown_until = reply.date
                    + Duration::days(InteractionTopic::TacticalRole.default_cooldown_days());
            }
        } else {
            self.interactions.push(ManagerInteraction {
                staff_id: reply.pitch.manager_id,
                date: reply.date,
                topic: InteractionTopic::TacticalRole,
                tone: InteractionTone::Honest,
                outcome: InteractionOutcome::Neutral,
                player_mood_before: self.happiness.morale,
                promise_created: false,
                relationship_delta: 0.0,
                morale_delta: 0.0,
                cooldown_until: reply.date
                    + Duration::days(InteractionTopic::TacticalRole.default_cooldown_days()),
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::pitch::{PitchClaim, PitchResponse, RecruitmentPitch};
    use super::*;
    use crate::club::player::model::pledge::PledgeOutcome;
    use crate::league::result::appearances::Madrid;
    use crate::transfers::tests::kit::{TestClub, TestCountry, TestDate, TestPlayer};
    use crate::{
        PlayerTraining, StaffClubContract, StaffCollection, StaffPosition, StaffStatus, StaffStub,
        TrainingIntensity, TrainingSession, TrainingType,
    };

    struct TrainingGround;

    impl TrainingGround {
        fn manager(date: NaiveDate) -> Staff {
            let mut coach = StaffStub::build();
            coach.id = 31;
            coach.contract = Some(StaffClubContract::new(
                30_000,
                date + Duration::days(800),
                StaffPosition::Manager,
                StaffStatus::Active,
            ));
            coach.staff_attributes.coaching.technical = 17;
            coach.staff_attributes.coaching.working_with_youngsters = 17;
            coach
        }

        fn train(player: &mut Player, coach: &Staff, day: NaiveDate, kind: TrainingType) {
            let session = TrainingSession {
                session_type: kind,
                intensity: TrainingIntensity::Light,
                duration_minutes: 45,
                focus_positions: vec![],
                participants: vec![player.id],
            };
            let mut result = PlayerTraining::train(
                player,
                coach,
                &session,
                day.and_hms_opt(9, 0, 0).unwrap(),
                0.8,
            );
            // These pledges assume the player is available for every
            // scheduled session. An injury would cancel the next one.
            result.effects.injury_risk = 0.0;
            result.apply_to_player(player, day);
        }
    }

    #[test]
    fn successor_offers_only_remaining_work_and_can_be_refused_without_losing_the_original_terms() {
        use crate::transfers::deal::pitch::PitchGround;
        let date = TestDate::on(2027, 4, 15);
        let original = TrainingGround::manager(date);
        let mut successor = original.clone();
        successor.id = 32;
        let block = CoachingBlock {
            focus: SkillType::Crossing,
            specialist: original.id,
            days: 4,
            starts_on: date,
            review_on: date + Duration::days(12),
        };
        for (owed_starts, employed, accepts) in [
            (false, true, true),
            (true, true, false),
            (false, false, false),
        ] {
            let mut player = TestPlayer::new(77)
                .position(PlayerPositionType::MidfielderRight)
                .build();
            let pos = player.position();
            let mut club = TestClub::new(100).build();
            let team = club.teams.main_mut().unwrap();
            let pitch = RecruitmentPitch {
                manager_id: original.id,
                club_id: 100,
                team_id: team.id,
                player_id: 77,
                opening_id: 1,
                coaching: Some(block),
                proposed_on: date,
                until: block.review_on,
                ground: PitchGround::PrivateDevelopment,
                claim: if owed_starts {
                    PitchClaim::Start {
                        position: pos,
                        share: 0.5,
                        injured_player: None,
                    }
                } else {
                    PitchClaim::Compete(pos)
                },
                credibility: 0.75,
                affinity: 0.0,
                importance: 0.8,
            };
            player.accept_recruitment_pitch(pitch, date, owed_starts);
            TrainingGround::train(&mut player, &original, date, TrainingType::Crossing);
            team.players.add(player);
            let mut new_coach = successor.clone();
            if !employed {
                new_coach.contract.as_mut().unwrap().expired = date;
            }
            team.staffs = StaffCollection::new(vec![new_coach.clone()]);
            let tomorrow = date + Duration::days(1);
            club.teams.review_recruitment_roles(tomorrow);
            club.teams.review_recruitment_roles(tomorrow);
            let p = club.teams.main_mut().unwrap().players.find_mut(77).unwrap();
            let original_row = p.decision_history.recruitment_pledges[0];
            assert_eq!(original_row.pitch.manager_id, 31);
            assert_eq!(original_row.coaching_days, 1);
            assert_eq!(
                original_row.coaching_succession,
                Some((tomorrow, 32, accepts))
            );
            if accepts {
                assert_eq!(p.decision_history.recruitment_pledges.len(), 2);
                assert_eq!(
                    original_row.coaching_review,
                    Some((tomorrow, PledgeOutcome::Renegotiated))
                );
                let revised = p.decision_history.recruitment_pledges[1]
                    .pitch
                    .coaching
                    .unwrap();
                assert_eq!((revised.specialist, revised.days), (32, 3));
                for day in 1..=3 {
                    TrainingGround::train(
                        p,
                        &new_coach,
                        date + Duration::days(day),
                        TrainingType::Crossing,
                    );
                }
                p.review_recruitment_role(100, 32, block.review_on, &[]);
                assert_eq!(
                    p.decision_history.recruitment_pledges[1].coaching_review,
                    Some((block.review_on, PledgeOutcome::Kept))
                );
            } else {
                assert_eq!(p.decision_history.recruitment_pledges.len(), 1);
                assert_eq!(original_row.coaching_review, None);
                if owed_starts {
                    for day in 1..=4 {
                        p.observe_pledge_fixture(
                            pitch.team_id,
                            date + Duration::days(day),
                            true,
                            Some(pos),
                        );
                        p.attend_coaching(date + Duration::days(day), block, false);
                    }
                }
                let review = block.review_on + Duration::days(1);
                p.review_recruitment_role(100, 32, review, &[]);
                let old = p.decision_history.recruitment_pledges[0];
                assert_eq!(
                    old.coaching_review,
                    Some((
                        review,
                        if owed_starts {
                            PledgeOutcome::Missed
                        } else {
                            PledgeOutcome::Unobservable
                        }
                    ))
                );
                if owed_starts {
                    assert_eq!(old.outcome, Some(PledgeOutcome::Kept));
                }
                let score = p.rapport.score(31);
                p.review_recruitment_role(100, 32, review, &[]);
                assert_eq!(p.rapport.score(31), score);
            }
        }
    }

    #[test]
    fn private_breakthrough_talk_credits_four_attended_days_without_a_promised_shirt() {
        let date = TestDate::on(2027, 4, 15);
        let coach = TrainingGround::manager(date);
        let mut winger = Madrid::recruitment_player(None, &[8, 3], false);
        winger.positions = TestPlayer::new(1000)
            .position(PlayerPositionType::MidfielderRight)
            .build()
            .positions;
        winger.attributes.ambition = 10.0;
        winger.happiness.eligible_official_matches_since_join = 5;
        winger.happiness.starts_since_join = 0;
        winger.happiness.sub_apps_since_join = 2;
        winger.rapport.on_positive(coach.id, date, 40);
        let experienced = (120..128)
            .map(|id| {
                TestPlayer::new(id)
                    .position(winger.position())
                    .ability(170)
                    .skills_match_ability()
                    .build()
            })
            .collect();
        let mut club = TestClub::new(100).players(experienced).build();
        club.teams.main_mut().unwrap().staffs = StaffCollection::new(vec![coach.clone()]);
        let country = TestCountry::new(1).clubs(vec![club]).build();
        let team = country.clubs[0].teams.main().unwrap();
        let reply = RecruitmentPitch::private_development(&country, team, &winger, date).unwrap();
        assert_eq!(reply.response, PitchResponse::Accepted);
        assert!(matches!(reply.pitch.claim, PitchClaim::Compete(_)));
        assert_eq!(reply.pitch.coaching.unwrap().focus, SkillType::Crossing);
        winger.answer_development_talk(reply);
        winger.answer_development_talk(reply);
        assert_eq!(winger.decision_history.development_talks.len(), 1);
        assert_eq!(winger.decision_history.recruitment_pledges.len(), 1);
        assert!(winger.promises.is_empty());
        assert_eq!(
            winger.decision_history.recruitment_pledges[0].coaching_days,
            0
        );
        let crossing = winger.skills.technical.crossing;
        TrainingGround::train(&mut winger, &coach, date, TrainingType::Recovery);
        for d in [1, 1, 2, 3, 4] {
            TrainingGround::train(
                &mut winger,
                &coach,
                date + Duration::days(d),
                TrainingType::Crossing,
            );
        }
        let review = date + Duration::days(5);
        winger.review_recruitment_role(100, 31, review, &[]);
        let pledge = winger.decision_history.recruitment_pledges[0];
        assert_eq!(pledge.eligible_coaching_days, 4);
        assert_eq!(pledge.coaching_days, 4);
        assert_eq!(pledge.coaching_review, Some((review, PledgeOutcome::Kept)));
        assert_eq!(winger.skills.technical.crossing, crossing);
        let trust = winger.rapport.score(31);
        winger.review_recruitment_role(100, 31, review, &[]);
        assert_eq!(winger.rapport.score(31), trust);
    }
}
