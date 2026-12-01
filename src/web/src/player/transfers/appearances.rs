use crate::I18n;
use chrono::NaiveDate;
use core::SimulatorData;
use core::club::player::statistics::{
    AppearanceCompetition, AppearanceEvidence, AppearanceTotal, RecruitmentObservation,
};
use core::continent::competitions::{
    CHAMPIONS_LEAGUE_SLUG, CONFERENCE_LEAGUE_SLUG, COPA_LIBERTADORES_SLUG, EUROPA_LEAGUE_SLUG,
};
use core::transfers::pipeline::InterestStage;

pub struct AppearanceDecision {
    pub date: NaiveDate,
    pub club: String,
    pub stage: &'static str,
    pub fielded: String,
    pub competition: String,
    pub involvement: String,
}

impl AppearanceDecision {
    pub(super) fn for_player(data: &SimulatorData, player: u32, i18n: &I18n) -> Vec<Self> {
        let mut rows = Vec::new();
        for club in data
            .continents
            .iter()
            .flat_map(|c| &c.countries)
            .flat_map(|c| &c.clubs)
        {
            let Some(history) = club.transfer_plan.appearance_interest.get(&player) else {
                continue;
            };
            for row in history {
                let evidence = &row.evidence;
                let stage = match row.stage {
                    InterestStage::Watch => "watched",
                    InterestStage::Enquiry => "player_status_enquiry",
                    InterestStage::Offer => "offer",
                };
                rows.push(Self {
                    date: row.decided_on,
                    club: club.name.clone(),
                    stage,
                    fielded: evidence.example.context.side.name.clone(),
                    competition: Self::competition(data, i18n, &evidence.example),
                    involvement: Self::involvement(i18n, evidence),
                });
            }
        }
        rows.sort_by(|a, b| b.date.cmp(&a.date).then_with(|| a.club.cmp(&b.club)));
        rows
    }

    fn competition(data: &SimulatorData, i18n: &I18n, evidence: &AppearanceEvidence) -> String {
        let context = &evidence.context;
        let slug = context.competition_slug.as_str();
        let name = match slug {
            CHAMPIONS_LEAGUE_SLUG => i18n.t("champions_league"),
            EUROPA_LEAGUE_SLUG => i18n.t("europa_league"),
            CONFERENCE_LEAGUE_SLUG => i18n.t("conference_league"),
            COPA_LIBERTADORES_SLUG => i18n.t("copa_libertadores"),
            _ if !slug.is_empty() && slug == context.side.league_slug => {
                context.side.league_name.as_str()
            }
            _ => data
                .indexes
                .as_ref()
                .and_then(|i| i.slug_indexes.get_league_by_slug(slug))
                .and_then(|id| data.league(id))
                .map_or_else(
                    || match context.competition {
                        _ if !slug.is_empty() => slug,
                        Some(AppearanceCompetition::League) => i18n.t("league"),
                        Some(_) => i18n.t("cup"),
                        None => "",
                    },
                    |league| league.name.as_str(),
                ),
        };
        let mut details = vec![name.to_owned()];
        if let Some(round) = context.round {
            details.push(i18n.t(round.as_i18n_key()).to_owned());
        }
        details.retain(|d| !d.is_empty());
        details.join(" · ")
    }

    fn involvement(i18n: &I18n, reading: &RecruitmentObservation) -> String {
        let example = AppearanceTotal::from_evidence(&reading.example);
        let mut details = Self::counts(i18n, example);
        if reading.side_total != example {
            let season = i18n
                .t("appearance_side_season")
                .replace("{season}", &reading.example.context.season.to_string());
            details.push(format!(
                "{season} ({})",
                Self::counts(i18n, reading.side_total).join(" · ")
            ));
        }
        details.join(" · ")
    }

    fn counts(i18n: &I18n, evidence: AppearanceTotal) -> Vec<String> {
        let number = |key, n: u32| i18n.t(key).replace("{n}", &n.to_string());
        let mut facts = vec![number("appearance_count", evidence.appearances)];
        if let Some(starts) = evidence.starts {
            if starts > 0 {
                facts.push(number("appearance_starts", starts));
            }
            if let Some(subs) = evidence.appearances.checked_sub(starts).filter(|n| *n > 0) {
                facts.push(number("appearance_substitutes", subs));
            }
        }
        if let Some(minutes) = evidence.minutes {
            facts.push(number("appearance_minutes", minutes));
        }
        facts
    }
}
