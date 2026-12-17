use super::{DecisionRender, PlayerEventDto};
use crate::EventI18n;
use chrono::NaiveDate;
use core::club::player::model::pledge::{PledgeOutcome, RecruitmentPledge};
use core::transfers::deal::coaching::CoachingBlock;
use core::transfers::deal::pitch::{PitchClaim, PitchReply, PitchResponse, RecruitmentPitch};
use core::{Player, PlayerDecision, SimulatorData, SkillType};

pub(super) enum PledgeFeed<'a> {
    Agreed(&'a RecruitmentPledge),
    Football(&'a RecruitmentPledge, NaiveDate, PledgeOutcome),
    Coaching(
        &'a RecruitmentPledge,
        CoachingBlock,
        NaiveDate,
        PledgeOutcome,
    ),
    Talk(&'a PitchReply),
}

impl<'a> PledgeFeed<'a> {
    pub(super) fn dated(player: &'a Player) -> impl Iterator<Item = Self> {
        let terms = player
            .decision_history
            .recruitment_pledges
            .iter()
            .flat_map(|p| {
                let football = p
                    .reviewed_on
                    .zip(p.outcome)
                    .map(|(day, result)| Self::Football(p, day, result));
                let coaching = p
                    .pitch
                    .coaching
                    .zip(p.coaching_review)
                    .map(|(block, (date, outcome))| Self::Coaching(p, block, date, outcome));
                [Some(Self::Agreed(p)), football, coaching]
                    .into_iter()
                    .flatten()
            });
        terms.chain(
            player
                .decision_history
                .development_talks
                .iter()
                .filter(|reply| reply.response != PitchResponse::Accepted)
                .map(Self::Talk),
        )
    }

    pub(super) fn render(
        self,
        data: &SimulatorData,
        tr: &EventI18n,
        today: NaiveDate,
    ) -> PlayerEventDto {
        let (pitch, date, key, details) = match self {
            Self::Agreed(p) => {
                let mut facts = vec![
                    Self::claim(p.pitch, data, tr),
                    p.pitch.until.format("%d.%m.%Y").to_string(),
                ];
                if let Some(b) = p.pitch.coaching {
                    facts.push(
                        tr.t("pledge_coaching_target")
                            .replace("{skill}", tr.t(Self::skill(b.focus)))
                            .replace("{days}", &b.days.to_string())
                            .replace("{date}", &b.review_on.format("%d.%m.%Y").to_string()),
                    );
                    facts.push(Self::speaker(b.specialist, data, tr));
                }
                (p.pitch, p.signed_on, "pledge_agreed", facts)
            }
            Self::Football(p, day, verdict) => {
                let mut facts = vec![
                    Self::claim(p.pitch, data, tr),
                    tr.t(Self::outcome(verdict)).to_owned(),
                ];
                if matches!(
                    p.pitch.claim,
                    PitchClaim::Start { .. } | PitchClaim::PlayPosition(_) | PitchClaim::Compete(_)
                ) {
                    facts.push(
                        tr.t("pledge_match_delivery")
                            .replace("{starts}", &p.starts.to_string())
                            .replace("{eligible}", &p.eligible.to_string()),
                    );
                }
                (p.pitch, day, "pledge_football_review", facts)
            }
            Self::Coaching(p, block, day, verdict) => {
                let work = tr
                    .t("pledge_coaching_delivery")
                    .replace("{skill}", tr.t(Self::skill(block.focus)))
                    .replace("{done}", &p.coaching_days.to_string())
                    .replace("{days}", &block.days.to_string())
                    .replace("{eligible}", &p.eligible_coaching_days.to_string());
                (
                    p.pitch,
                    day,
                    "pledge_coaching_review",
                    vec![
                        tr.t(Self::outcome(verdict)).to_owned(),
                        work,
                        Self::speaker(block.specialist, data, tr),
                    ],
                )
            }
            Self::Talk(reply) => (
                reply.pitch,
                reply.date,
                "pledge_private_declined",
                vec![Self::claim(reply.pitch, data, tr)],
            ),
        };
        let row = PlayerDecision {
            loan_registration: None,
            date,
            movement: String::new(),
            decision: key.into(),
            decided_by: Self::speaker(pitch.manager_id, data, tr),
        };
        let mut event = DecisionRender::to_event(&row, tr, today);
        let mut details = details;
        if let Some(club) = data.club(pitch.club_id) {
            details.insert(0, club.name.clone());
        }
        event.detail = Some(details.join(" · "));
        event
    }

    fn speaker(id: u32, data: &SimulatorData, tr: &EventI18n) -> String {
        data.staff_with_team(id)
            .map(|(staff, _)| staff.full_name.to_string())
            .unwrap_or_else(|| format!("{} #{}", tr.t("manager"), id))
    }

    fn claim(pitch: RecruitmentPitch, data: &SimulatorData, tr: &EventI18n) -> String {
        match pitch.claim {
            PitchClaim::Start {
                position, share, ..
            } => tr
                .t("pledge_starts_target")
                .replace("{position}", tr.t(position.as_i18n_key()))
                .replace("{share}", &(100.0 * share).round().to_string()),
            PitchClaim::Compete(pos) => tr
                .t("pledge_compete")
                .replace("{position}", tr.t(pos.as_i18n_key())),
            PitchClaim::PlayPosition(pos) => tr.t(pos.as_i18n_key()).to_owned(),
            PitchClaim::Challenge { league_id, season } => {
                Self::title("pledge_title_challenge", league_id, season, data, tr)
            }
            PitchClaim::WinTitle { league_id, season } => {
                Self::title("pledge_title", league_id, season, data, tr)
            }
        }
    }

    fn title(
        key: &'static str,
        league_id: u32,
        season: u16,
        data: &SimulatorData,
        tr: &EventI18n,
    ) -> String {
        tr.t(key)
            .replace(
                "{league}",
                data.league(league_id)
                    .map_or(tr.t("league"), |l| l.name.as_str()),
            )
            .replace("{season}", &season.to_string())
    }

    fn skill(focus: SkillType) -> &'static str {
        match focus {
            SkillType::Crossing => "crossing",
            SkillType::Tackling => "tackling",
            SkillType::Heading => "heading",
            SkillType::Dribbling => "dribbling",
            SkillType::FreeKicks => "free_kick_taking",
            SkillType::LongShots => "long_shots",
            SkillType::Penalties => "penalty_taking",
        }
    }

    fn outcome(result: PledgeOutcome) -> &'static str {
        match result {
            PledgeOutcome::Kept => "event_promise_kept",
            PledgeOutcome::Missed => "event_promise_broken",
            PledgeOutcome::Unobservable => "pledge_inconclusive",
            PledgeOutcome::Withdrawn => "pledge_withdrawn",
            PledgeOutcome::Renegotiated => "pledge_revised",
        }
    }
}
