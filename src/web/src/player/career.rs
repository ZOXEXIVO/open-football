use crate::I18n;
use chrono::NaiveDate;
use core::club::player::development::SkillKey;
use core::club::player::mind::objective::{Action, Measure, Objective};
use core::club::player::model::coaching::{Advice, CoachingPlan, Reply};
use core::{Player, SimulatorData};
use std::cmp::Reverse;

pub(super) struct CareerNotes {
    pub day: NaiveDate,
    pub title: String,
    pub details: String,
    pub speaker: Option<String>,
}
impl CareerNotes {
    pub fn date(&self, tr: &I18n) -> String {
        tr.format_date(self.day)
    }
    fn skill(s: SkillKey) -> &'static str {
        match s {
            SkillKey::Corners => "corners",
            SkillKey::Crossing => "crossing",
            SkillKey::Dribbling => "dribbling",
            SkillKey::Finishing => "finishing",
            SkillKey::FirstTouch => "first_touch",
            SkillKey::FreeKicks => "free_kick_taking",
            SkillKey::Heading => "heading",
            SkillKey::LongShots => "long_shots",
            SkillKey::LongThrows => "long_throws",
            SkillKey::Marking => "marking",
            SkillKey::Passing => "passing",
            SkillKey::PenaltyTaking => "penalty_taking",
            SkillKey::Tackling => "tackling",
            SkillKey::Technique => "technique",
            SkillKey::Aggression => "aggression",
            SkillKey::Anticipation => "anticipation",
            SkillKey::Bravery => "bravery",
            SkillKey::Composure => "composure",
            SkillKey::Concentration => "concentration",
            SkillKey::Decisions => "decisions",
            SkillKey::Determination => "determination",
            SkillKey::Flair => "flair",
            SkillKey::Leadership => "leadership",
            SkillKey::OffTheBall => "off_the_ball",
            SkillKey::Positioning => "positioning",
            SkillKey::Teamwork => "teamwork",
            SkillKey::Vision => "vision",
            SkillKey::WorkRate => "work_rate",
            SkillKey::Acceleration => "acceleration",
            SkillKey::Agility => "agility",
            SkillKey::Balance => "career_balance",
            SkillKey::Jumping => "jumping_reach",
            SkillKey::NaturalFitness => "natural_fitness",
            SkillKey::Pace => "pace",
            SkillKey::Stamina => "stamina",
            SkillKey::Strength => "strength",
            SkillKey::MatchReadiness => "career_readiness",
            SkillKey::GkAerialReach => "gk_aerial_reach",
            SkillKey::GkCommandOfArea => "gk_command_of_area",
            SkillKey::GkCommunication => "gk_communication",
            SkillKey::GkEccentricity => "gk_eccentricity",
            SkillKey::GkFirstTouch => "first_touch",
            SkillKey::GkHandling => "gk_handling",
            SkillKey::GkKicking => "gk_kicking",
            SkillKey::GkOneOnOnes => "gk_one_on_ones",
            SkillKey::GkPassing => "passing",
            SkillKey::GkPunching => "gk_punching",
            SkillKey::GkReflexes => "gk_reflexes",
            SkillKey::GkRushingOut => "gk_rushing_out",
            SkillKey::GkThrowing => "gk_throwing",
        }
    }
    fn aim(aim: Objective, tr: &I18n) -> String {
        let key = match aim.action {
            Action::SeekAssessment => "career_assessment",
            Action::Compete => "career_compete",
            Action::PlayForSelection(_) => "career_selection",
            Action::TryRole(_) => "career_trial",
            Action::Practise(_) => "career_practise",
            Action::SeekPlacement => "career_placement",
            Action::DiscussRole => "career_role",
            Action::DiscussRegistration => "career_registration",
            Action::DiscussLeadership => "career_lead",
            Action::Settle => "career_settle",
            Action::ReturnHome => "mind_goal_go_home",
            Action::FinishCampaign => "career_campaign",
            Action::LeadRecovery => "career_recovery",
            Action::EarnHonour => "mind_goal_win_trophy",
            Action::SeekSupport => "career_support",
            Action::Renew => "career_renew",
            Action::Move => "mind_goal_leave_club",
            Action::Mentor => "career_mentor",
            Action::Retire => "mind_goal_retire_from_the_game",
        };
        let mut words = vec![tr.t(key)];
        match aim.action {
            Action::TryRole(role) | Action::PlayForSelection(Some(role)) => {
                words.push(tr.t(role.as_i18n_key()))
            }
            Action::Practise(skill) => words.push(tr.t(Self::skill(skill))),
            _ => {}
        }
        let reason = tr.t(aim.reason.as_i18n_key());
        if !words.contains(&reason) && reason != "—" {
            words.push(reason);
        }
        words.join(" · ")
    }
    fn progress(aim: Objective, tr: &I18n) -> String {
        let metric = match aim.measure {
            Measure::Minutes => "career_minutes",
            Measure::Starts(_) => "career_starts",
            Measure::Work(_) => "career_sessions",
            Measure::CallUp | Measure::Caps => "mind_goal_national_squad",
            Measure::Registration => "career_registration",
            Measure::Captaincies => "mind_goal_captaincy",
            Measure::Mentoring => "career_mentor",
            Measure::Contacts => "career_contacts",
            _ => "career_progress",
        };
        let review = tr
            .t("career_review")
            .replace("{date}", &tr.format_date(aim.review));
        format!(
            "{} {}/{} · {}",
            tr.t(metric),
            aim.progress,
            aim.target,
            review
        )
    }
    pub fn aims(player: &Player, data: &SimulatorData, tr: &I18n) -> Vec<String> {
        if player.is_retired() {
            return Vec::new();
        }
        let mut rows = Vec::new();
        if let Some(aim) = player.mind.career.objective {
            rows.push(Self::aim(aim, tr));
            rows.push(Self::progress(aim, tr));
        }
        if let Some(arrival) = player.happiness.arrival.as_deref()
            && arrival.wants_to_repay(data.date.date())
            && let Some(club) = data.club(arrival.club)
        {
            rows.push(tr.t("career_repay").replace("{club}", &club.name));
        }
        for example in player.mind.professional.examples.iter().flatten() {
            if let Some(partner) = data.player(example.teammate)
                && let Some(club) = data.club(example.club)
                && !partner.full_name.to_string().trim().is_empty()
            {
                rows.push(
                    tr.t("career_shared")
                        .replace("{player}", &partner.full_name.to_string())
                        .replace("{club}", &club.name)
                        .replace("{skill}", tr.t(Self::skill(example.skill))),
                );
            }
        }
        rows
    }
    fn verdict(advice: Advice) -> &'static str {
        match advice {
            Advice::Practise => "career_practise",
            Advice::Compete => "career_compete",
            Advice::ProtectConfidence => "career_confidence",
            Advice::ChallengePreparation => "career_preparation",
            Advice::CorrectTechnique => "career_technique",
            Advice::ContinueTrial => "career_continue",
            Advice::EndTrial => "career_end_trial",
            Advice::ExplainCover => "career_cover",
            Advice::ExplainOmission => "career_omitted",
            Advice::SeekPlacement => "career_placement",
            Advice::MissedReview => "career_missed",
            Advice::Interrupted => "career_interrupted",
        }
    }
    fn name(data: &SimulatorData, staff: Option<u32>) -> Option<String> {
        data.staff_with_team(staff?)
            .map(|(person, _)| person.full_name.to_string())
            .filter(|s| !s.trim().is_empty())
    }
    fn details(plan: &CoachingPlan, data: &SimulatorData, tr: &I18n, review: bool) -> String {
        let mut facts = Vec::new();
        if let Some(club) = plan.id.club.and_then(|id| data.club(id)) {
            facts.push(club.name.clone());
        }
        if let Some(pos) = plan.position {
            facts.push(tr.t(pos.as_i18n_key()).to_owned());
        }
        if plan.target > 0 {
            facts.push(tr.t(Self::skill(plan.focus)).to_owned());
            if review {
                facts.push(format!(
                    "{} {}/{}",
                    tr.t("career_sessions"),
                    plan.work.delivered,
                    plan.target
                ));
                facts.push(format!(
                    "{} {}",
                    tr.t("career_evidence"),
                    plan.work.performances
                ));
            } else if matches!(plan.reply, Reply::Accept | Reply::JointTrial) {
                facts.push(format!("{} {}", tr.t("career_sessions"), plan.target));
                facts.push(
                    tr.t("career_review")
                        .replace("{date}", &tr.format_date(plan.review)),
                );
            }
        }
        facts.join(" · ")
    }
    pub fn count(p: &Player) -> usize {
        p.decision_history
            .coaching_plans
            .iter()
            .map(|a| {
                usize::from(a.target > 0 || a.feedback.is_none())
                    + usize::from(a.feedback.is_some())
            })
            .sum()
    }
    pub fn discussions(p: &Player, data: &SimulatorData, tr: &I18n) -> Vec<Self> {
        let mut rows = Vec::with_capacity(Self::count(p));
        for plan in &p.decision_history.coaching_plans {
            if plan.target > 0 || plan.feedback.is_none() {
                let key = match plan.reply {
                    Reply::Accept => "career_agreed",
                    Reply::JointTrial => "career_joint",
                    Reply::Decline => "career_declined",
                    Reply::Defer => "career_deferred",
                };
                rows.push(Self {
                    day: plan.id.made_on,
                    title: tr.t(key).to_owned(),
                    details: Self::details(plan, data, tr, false),
                    speaker: Self::name(data, plan.id.speaker),
                });
            }
            if let Some(review) = plan.feedback {
                rows.push(Self {
                    day: review.day,
                    title: tr.t(Self::verdict(review.advice)).to_owned(),
                    details: Self::details(plan, data, tr, true),
                    speaker: Self::name(data, review.reviewer),
                });
            }
        }
        rows.sort_by_key(|r| Reverse(r.day));
        rows
    }
}
