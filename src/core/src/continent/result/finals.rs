use super::ContinentResult;
use crate::club::player::mind::{ActorRef, EpisodeKind};
use crate::club::team::reputation::{Achievement, AchievementType};
use crate::continent::{
    CompetitionTier, ContinentalArchive, ContinentalCompetitions, CupContribution,
};
use crate::world::SimulatorData;
use crate::{
    AwardReputationInput, AwardReputationKind, HappinessEventType, Player, TrophyEventContext,
    TrophyKind,
};
use chrono::NaiveDate;

impl ContinentResult {
    pub(super) fn settle_finals(&self, data: &mut SimulatorData) {
        let Some(continent) = data.continent_mut(self.get_continent_id()) else {
            return;
        };
        let finals = Self::due_finals(&mut continent.continental_competitions);
        for (tier, edition) in finals {
            let date = edition.final_date;
            if let Some(club) = data.club_mut(edition.champion) {
                club.board
                    .on_achievement(AchievementType::ContinentalTrophy);
                if let Some(team) = club.teams.main_mut() {
                    team.on_season_trophy(Achievement::new(
                        AchievementType::ContinentalTrophy,
                        date,
                        10,
                    ));
                    for &(id, manager) in &edition.contributions.managers {
                        if id == club.id
                            && let Some(coach) = team.staffs.find_mut(manager)
                        {
                            coach.job_satisfaction = (coach.job_satisfaction + 12.0).min(100.0);
                        }
                    }
                }
            }
            for (&(club, id), record) in &edition.contributions.players {
                if club != edition.champion && club != edition.runner_up {
                    continue;
                }
                if let Some(player) = data.player_mut(id) {
                    Self::final_reaction(
                        player,
                        &tier,
                        club,
                        club == edition.champion,
                        record,
                        date,
                    );
                }
            }
        }
    }

    fn due_finals(
        cups: &mut ContinentalCompetitions,
    ) -> Vec<(CompetitionTier, ContinentalArchive)> {
        let mut due = Vec::new();
        for (tier, history) in [
            (
                CompetitionTier::ChampionsLeague,
                &mut cups.champions_league.archive,
            ),
            (
                CompetitionTier::EuropaLeague,
                &mut cups.europa_league.archive,
            ),
            (
                CompetitionTier::ConferenceLeague,
                &mut cups.conference_league.archive,
            ),
            (
                CompetitionTier::CopaLibertadores,
                &mut cups.copa_libertadores.archive,
            ),
        ] {
            for edition in history.iter_mut().filter(|e| !e.settled) {
                edition.settled = true;
                due.push((tier.clone(), edition.clone()));
            }
        }
        due
    }

    fn final_reaction(
        player: &mut Player,
        tier: &CompetitionTier,
        club: u32,
        won: bool,
        record: &CupContribution,
        date: NaiveDate,
    ) {
        let (win, loss) = match tier {
            CompetitionTier::ChampionsLeague | CompetitionTier::CopaLibertadores => (1.5, 1.4),
            CompetitionTier::EuropaLeague => (1.3, 1.2),
            CompetitionTier::ConferenceLeague => (1.2, 1.0),
        };
        if !won {
            if record.played_final {
                player.on_team_season_event_with_prestige(
                    HappinessEventType::CupFinalDefeat,
                    0,
                    loss,
                    date,
                );
            }
            return;
        }
        let context = TrophyEventContext::new(TrophyKind::ContinentalCup)
            .with_competition_id(tier.league_id())
            .with_competition_slug(tier.slug().into())
            .with_winner_team_id(record.team_id)
            .with_apps(record.appearances)
            .with_starts(record.starts)
            .with_used_sub_apps(record.appearances.saturating_sub(record.starts))
            .with_goals(record.goals)
            .with_assists(record.assists)
            .with_final_appearance(record.played_final);
        player.on_trophy_won_with_context(
            HappinessEventType::TrophyWon,
            context,
            0,
            win,
            true,
            date,
        );
        let memory = player.mind_context(date, Some(club));
        player.mind.remember(
            EpisodeKind::WonContinentalTrophy,
            ActorRef::club(club),
            &memory,
        );
        player.apply_award_reputation_impact(
            AwardReputationKind::ContinentalCupWinner,
            AwardReputationInput::new()
                .with_league_id(tier.league_id())
                .with_matches_played(record.appearances),
            date,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::PlayerFieldPositionGroup;
    use crate::competitions::GlobalCompetitions;
    use crate::continent::{CompetitionStage, Continent, ContinentalMatch, KnockoutTie};
    use crate::r#match::engine::result::PlayerMatchEndStats;
    use crate::r#match::{CompetitionKind, FixtureContext, MatchResult, MatchResultRaw, Score};
    use crate::transfers::tests::kit::{TestClub, TestCountry, TestPlayer, TestTeam};

    #[test]
    fn may_winner_keeps_the_medal_after_a_transfer_and_august_redraw() {
        let day = NaiveDate::from_ymd_opt(2027, 5, 29).unwrap();
        let mut cups = ContinentalCompetitions::new();
        let league = &mut cups.champions_league;
        league.season_year = 2026;
        league.current_stage = CompetitionStage::Final;
        let final_game = ContinentalMatch {
            home_team: 10,
            away_team: 20,
            date: day,
            stage: CompetitionStage::Final,
            match_id: String::new(),
            result: None,
        };
        league.matches.push(final_game.clone());
        league.knockout_round.push(KnockoutTie::new(10, 20));
        let score = Score::new(101, 201);
        score.increment_home_goals();
        let mut raw = MatchResultRaw::with_match_time(90 * 60_000);
        let mut fixture = FixtureContext::new("final", day, CompetitionKind::Continental, true);
        fixture.managers = [Some(8), Some(9)];
        raw.fixture = Some(fixture);
        raw.left_team_players.team_id = 101;
        raw.left_team_players.main.push(1);
        raw.right_team_players.team_id = 201;
        raw.right_team_players.main.push(2);
        for id in [1, 2] {
            raw.player_stats.insert(
                id,
                PlayerMatchEndStats::neutral(PlayerFieldPositionGroup::Forward, 90, 7.0),
            );
        }
        let result = MatchResult {
            id: "final".into(),
            league_id: CompetitionTier::ChampionsLeague.league_id(),
            league_slug: "champions-league".into(),
            home_team_id: 101,
            away_team_id: 201,
            details: Some(raw),
            score,
            friendly: false,
        };
        league.record_matchday(vec![final_game], vec![result]);
        assert!(league.archive[0].contributions.managers.contains(&(10, 8)));
        let mut europe = Continent::new(
            1,
            "Europe".into(),
            vec![
                TestCountry::new(1)
                    .clubs(
                        [(10, 101, 3), (20, 201, 2), (30, 301, 1)]
                            .into_iter()
                            .map(|(club, team, id)| {
                                let player = TestPlayer::new(id).on(day).age(24).build();
                                let team = TestTeam::new(team)
                                    .club_id(club)
                                    .players(vec![player])
                                    .build();
                                TestClub::new(club).teams(vec![team]).build()
                            })
                            .collect(),
                    )
                    .build(),
            ],
            Vec::new(),
        );
        europe.continental_competitions = cups;
        let mut data = SimulatorData::new(
            day.and_hms_opt(0, 0, 0).unwrap(),
            vec![europe],
            GlobalCompetitions::new(vec![]),
        );
        let result = ContinentResult::new(1, Vec::new(), Vec::new());
        result.settle_finals(&mut data);
        data.continents[0]
            .continental_competitions
            .champions_league
            .start_qualifying(2027);
        result.settle_finals(&mut data);
        let winner = data.player_mut(1).unwrap();
        assert_eq!(winner.awards_count.continental_cup_winner, 1);
        assert!(
            winner
                .happiness
                .recent_events
                .iter()
                .any(|e| e.event_type == HappinessEventType::TrophyWon)
        );
        assert_eq!(
            data.player_mut(3)
                .unwrap()
                .awards_count
                .continental_cup_winner,
            0
        );
        assert!(
            data.player_mut(2)
                .unwrap()
                .happiness
                .recent_events
                .iter()
                .any(|e| e.event_type == HappinessEventType::CupFinalDefeat)
        );
    }
}
