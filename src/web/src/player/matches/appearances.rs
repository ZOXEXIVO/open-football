use super::PlayerMatchItem;
use chrono::NaiveDate;
use core::club::player::statistics::AppearanceEvidence;
use core::r#match::{MatchResult, MatchStatisticType};
use core::{MatchHistoryItem, Player};
use std::collections::HashMap;

type FixtureKey<'a> = (&'a str, u32, NaiveDate);

/// Team history outlives the match store. Only evidence for a single
/// fixture on the side that fielded the player can fill a gap in it.
pub(super) struct ClubAppearances<'a> {
    pub player_id: u32,
    records: HashMap<FixtureKey<'a>, Vec<&'a AppearanceEvidence>>,
}

impl<'a> ClubAppearances<'a> {
    pub fn new(player: &'a Player, today: NaiveDate) -> Self {
        let mut records = HashMap::new();
        for row in player.public_appearances(today) {
            let context = &row.context;
            let (Some(id), Some(team), Some(date)) =
                (context.fixture_id.as_deref(), context.team_id, context.date)
            else {
                continue;
            };
            if !id.is_empty() && row.appearances == 1 && context.national_side.is_none() {
                records
                    .entry((id, team, date))
                    .or_insert_with(Vec::new)
                    .push(row);
            }
        }
        Self {
            player_id: player.id,
            records,
        }
    }

    pub fn recover(
        &self,
        item: &mut PlayerMatchItem,
        team: u32,
        played: &MatchHistoryItem,
        competition: Option<&str>,
        result: Option<&MatchResult>,
    ) {
        let key = (played.match_id.as_ref(), team, played.date.date());
        let competition = competition.or_else(|| result.map(|r| r.league_slug.as_str()));
        let rows = self.records.get(&key).into_iter().flatten().filter(|row| {
            let ctx = &row.context;
            ctx.opponent_team_id
                .is_none_or(|id| id == played.rival_team_id)
                && competition.is_none_or(|slug| {
                    slug.is_empty()
                        || ctx.competition_slug.is_empty()
                        || ctx.competition_slug == slug
                })
        });
        item.minutes = Self::agreed(rows.clone().filter_map(|row| row.minutes));
        item.goals = Self::agreed(rows.filter_map(|row| row.performance.as_ref().map(|p| p.goals)));

        let Some(result) = result else { return };
        let details = result.details.as_ref();
        if item.minutes.is_none()
            && let Some(sheet) = details
        {
            let started = played
                .starting_eleven
                .iter()
                .any(|(id, _)| *id == self.player_id);
            item.minutes = sheet
                .minutes_from_sheet(team, self.player_id, started)
                .map(u32::from);
        }
        if item.goals.is_none() {
            let score = details
                .and_then(|d| d.score.as_ref())
                .filter(|score| !score.details.is_empty())
                .unwrap_or(&result.score);
            let goals = score
                .detail()
                .iter()
                .filter(|event| {
                    event.player_id == self.player_id
                        && event.stat_type == MatchStatisticType::Goal
                        && !event.is_auto_goal
                })
                .count();
            // An empty or partial event list cannot establish a measured zero.
            if goals > 0 {
                item.goals = u16::try_from(goals).ok();
            }
        }
    }

    /// Copies of a fixture can corroborate each other, never add together.
    fn agreed<T: Eq>(mut values: impl Iterator<Item = T>) -> Option<T> {
        let first = values.next()?;
        values.all(|value| value == first).then_some(first)
    }
}
