use super::{AppearanceCompetition, AppearanceEvidence, AppearanceTotal, RecruitmentObservation};
use crate::Player;
use crate::club::staff::perception::RoleAssessment;
use crate::r#match::squad::selection::TacticalDuty;
use chrono::NaiveDate;
use std::sync::Arc;

#[derive(Clone, Debug)]
pub struct YouthCampaign {
    pub latest: NaiveDate,
    pub standout: Option<RecruitmentObservation>,
    pub freshness: f32,
    pub duties: [RoleAssessment; 3],
    pub total: AppearanceTotal,
    pub goals: u16,
    pub assists: u16,
    pub graded: u16,
    pub average_rating: Option<f32>,
    pub observations: Vec<RecruitmentObservation>,
}

impl AppearanceEvidence {
    pub(crate) fn exceptional_youth_game(&self, as_of: NaiveDate) -> bool {
        let c = &self.context;
        c.date
            .is_some_and(|d| (0..28).contains(&(as_of - d).num_days()))
            && self.performance.is_some_and(|p| {
                p.credited_goals >= 3
                    && p.score
                        .is_some_and(|(scored, _)| u16::from(scored) >= p.credited_goals)
            })
            && c.opponent_team_id.is_some()
            && c.club_id.is_some()
            && self.position.is_some()
            && self.minutes.is_some_and(|n| n > 0)
            && self.competitive_youth()
    }

    pub(crate) fn competitive_youth(&self) -> bool {
        let c = &self.context;
        self.appearances == 1
            && self.minutes != Some(0)
            && c.date.is_some()
            && c.national_side.is_none()
            && c.team_id.is_some()
            && c.fixture_id.as_ref().is_some_and(|id| !id.is_empty())
            && c.team_type.is_some_and(|t| t.is_youth())
            && (c.youth_league(&c.competition_slug)
                || matches!(c.competition, Some(kind) if kind != AppearanceCompetition::Friendly))
    }
}

impl YouthCampaign {
    /// Public slices can overlap at rollover. Prefer the live copy of a fixture.
    pub(crate) fn read(player: &Player, date: NaiveDate) -> Option<Arc<Self>> {
        let mut rows: Vec<&AppearanceEvidence> = Vec::new();
        let mut season = 0;
        for row in player
            .public_appearances(date)
            .filter(|r| r.competitive_youth())
        {
            let c = &row.context;
            if c.season > season {
                rows.clear();
                season = c.season;
            }
            if c.season == season
                && !rows.iter().any(|r| {
                    r.context.fixture_id == c.fixture_id
                        && r.context.team_id == c.team_id
                        && r.context.competition_slug == c.competition_slug
                })
            {
                rows.push(row);
            }
        }
        let latest = rows.iter().filter_map(|r| r.context.date).max()?;
        if (date - latest).num_days() > 180 {
            return None;
        }
        let duties = [
            TacticalDuty::Defend,
            TacticalDuty::Support,
            TacticalDuty::Attack,
        ]
        .map(|duty| RoleAssessment::campaign(player, &rows, player.position(), duty, date));
        let mut campaign = Self {
            freshness: 1.0 / (1.0 + (date - latest).num_days() as f32 / 180.0),
            duties,
            latest,
            standout: rows
                .iter()
                .copied()
                .filter(|r| r.exceptional_youth_game(date))
                .max_by_key(|r| r.context.date)
                .map(|r| RecruitmentObservation {
                    example: r.clone(),
                    side_total: AppearanceTotal::from_evidence(r),
                }),
            total: AppearanceTotal {
                appearances: 0,
                starts: Some(0),
                minutes: Some(0),
            },
            goals: 0,
            assists: 0,
            graded: 0,
            average_rating: None,
            observations: Vec::new(),
        };
        let mut grades = 0.0;
        for row in rows {
            campaign.total.add(row);
            campaign.observe(row);
            if let Some(line) = row.performance {
                campaign.goals = campaign.goals.saturating_add(line.goals);
                campaign.assists = campaign.assists.saturating_add(line.assists);
                if let Some(rating) = line.rating {
                    grades += rating;
                    campaign.graded += 1;
                }
            }
        }
        if campaign.graded > 0 {
            campaign.average_rating = Some(grades / f32::from(campaign.graded));
        }
        Some(Arc::new(campaign))
    }

    fn observe(&mut self, row: &AppearanceEvidence) {
        let c = &row.context;
        if let Some(observation) = self.observations.iter_mut().find(|o| {
            o.example.context.team_id == c.team_id
                && o.example.context.competition_slug == c.competition_slug
        }) {
            observation.side_total.add(row);
            if c.date > observation.example.context.date {
                observation.example = row.clone();
            }
        } else {
            self.observations.push(RecruitmentObservation {
                example: row.clone(),
                side_total: AppearanceTotal::from_evidence(row),
            });
        }
    }

    pub fn sample(&self) -> Option<&RecruitmentObservation> {
        self.observations
            .iter()
            .max_by_key(|o| o.example.context.date)
    }
}

#[cfg(test)]
pub(crate) mod tests;
