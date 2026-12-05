use super::model::OpponentSelectionProfile;
use crate::Team;
use crate::club::player::statistics::AppearanceEvidence;
use chrono::NaiveDate;

#[derive(Default)]
struct ThreatSample {
    total: f32,
    exposure: f32,
}

impl ThreatSample {
    fn add(&mut self, value: f32, opportunities: f32, recency: f32) {
        self.total += value * recency;
        self.exposure += opportunities * recency;
    }

    fn estimate(&self, neutral: f32, prior: f32) -> f32 {
        ((self.total + neutral * prior) / (self.exposure + prior)).clamp(0.0, 1.0)
    }
}

#[derive(Default)]
struct OpponentPerformances {
    aerial: ThreatSample,
    pressing: ThreatSample,
    pace: ThreatSample,
    block: ThreatSample,
    set_pieces: ThreatSample,
    central: ThreatSample,
    wide: [ThreatSample; 2],
    delivery: ThreatSample,
}

impl OpponentPerformances {
    fn observe(&mut self, row: &AppearanceEvidence, date: NaiveDate) {
        let (Some(line), Some(played), Some(minutes)) =
            (row.performance, row.context.date, row.minutes)
        else {
            return;
        };
        let days = (date - played).num_days();
        if !(0..=365).contains(&days) || minutes == 0 {
            return;
        }
        let recency = (-days as f32 / 65.0).exp();
        let nineties = minutes as f32 / 90.0;
        if let Some(duels) = line.aerial_duels {
            self.aerial
                .add(f32::from(duels.wins), f32::from(duels.attempts), recency);
        }
        self.delivery.add(
            f32::from(line.crosses[0]),
            f32::from(line.crosses[1]),
            recency,
        );
        self.pressing.add(
            f32::from(line.pressures[0]),
            f32::from(line.pressures[1]),
            recency,
        );
        self.set_pieces
            .add(f32::from(line.set_piece_goals) * 18.0, nineties, recency);
        let Some(slot) = row.position else { return };
        if slot.is_forward() || slot.is_midfielder() {
            self.pace
                .add(f32::from(line.progressive_carries) / 4.0, nineties, recency);
            self.central
                .add(f32::from(line.central_box_passes) / 3.0, nineties, recency);
        }
        if slot.is_defender() {
            self.block.add(
                f32::from(line.box_defences),
                f32::from(line.blocks) + f32::from(line.recoveries),
                recency,
            );
        }
        for (index, threat) in self.wide.iter_mut().enumerate() {
            // The opponent's right winger attacks our left.
            if OpponentSelectionProfile::is_wide_attacker(slot, index == 1) {
                let chances = f32::from(line.crosses[0]) + f32::from(line.chances_created);
                threat.add(chances / 4.0, nineties, recency);
            }
        }
    }
}

impl OpponentSelectionProfile {
    pub fn from_opponent_team(opponent: &Team, own_reputation: u16) -> Self {
        let latest = opponent
            .players
            .iter()
            .flat_map(|p| p.public_appearances(NaiveDate::MAX))
            .filter_map(|row| row.context.date)
            .max();
        Self::on(opponent, own_reputation, latest.unwrap_or(NaiveDate::MIN))
    }

    pub(super) fn on(opponent: &Team, own_reputation: u16, date: NaiveDate) -> Self {
        let mut profile = Self::neutral();
        if opponent.players.iter().next().is_none() {
            return profile;
        }
        let mut games = OpponentPerformances::default();
        for player in opponent.players.iter() {
            for row in player
                .public_appearances(date)
                .filter(|r| r.context.team_id == Some(opponent.id))
            {
                games.observe(row, date);
            }
        }
        profile.expected_tactic = opponent.tactics.as_ref().map(|t| t.tactic_type);
        profile.strength_ratio = (f32::from(own_reputation.max(1))
            / f32::from(opponent.reputation.market_value_score().max(1)))
        .clamp(0.25, 4.0);
        let shape = profile.expected_tactic;
        let prior = |neutral, read| {
            if shape.is_some() {
                neutral * 0.8 + read * 0.2
            } else {
                neutral
            }
        };
        profile.pace_threat = games.pace.estimate(0.4, 12.0);
        let wins = games.aerial.estimate(0.5, 15.0) - 0.5;
        let delivery = games.delivery.estimate(0.26, 20.0) - 0.26;
        profile.aerial_threat = (0.4 + wins * (0.9 + delivery)).clamp(0.0, 1.0);
        profile.pressing_intensity = games
            .pressing
            .estimate(prior(0.4, Self::tactic_pressing_prior(shape)), 30.0);
        profile.low_block_likelihood = games
            .block
            .estimate(prior(0.3, Self::tactic_defensiveness_prior(shape)), 20.0);
        profile.central_overload = games
            .central
            .estimate(prior(0.3, Self::tactic_central_prior(shape)), 14.0);
        profile.set_piece_threat = games.set_pieces.estimate(0.4, 40.0);
        profile.wide_threat_left = games.wide[0].estimate(0.4, 8.0);
        profile.wide_threat_right = games.wide[1].estimate(0.4, 8.0);
        profile
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::club::player::statistics::TestDisplay;
    use crate::club::staff::perception::{FootballObserver, RoleAssessment};
    use crate::r#match::PlayerMatchEndStats;
    use crate::r#match::engine::result::player_stats::AerialDuels;
    use crate::r#match::squad::selection::{TacticalDuty, role_duty::OpponentMatchupScorer};
    use crate::transfers::tests::kit::{TestDate, TestPlayer, TestTeam};
    use crate::{PlayerPositionType, PlayerSkills};

    #[test]
    fn dates_coverage_and_real_aerial_wins_change_the_matchup() {
        let date = TestDate::on(2026, 8, 24);
        let pos = PlayerPositionType::DefenderCenter;
        let player = TestPlayer::new(44).position(pos).build();
        let mut team = TestTeam::new(21).players(vec![player]).build();
        let mut line = PlayerMatchEndStats::neutral(pos.position_group(), 90, 7.0);
        line.clearances = 12;
        line.crosses_completed = 4;
        line.crosses_attempted = 7;
        for days in 5..10 {
            TestDisplay::record_line(
                &mut team.players.players[0],
                date - chrono::Duration::days(days),
                pos,
                &line,
            );
        }
        let neutral = OpponentSelectionProfile::on(&team, 3000, date);
        assert_eq!(neutral.aerial_threat, 0.4);
        line.aerial_duels = Some(AerialDuels {
            wins: 9,
            attempts: 12,
        });
        for days in 1..5 {
            TestDisplay::record_line(
                &mut team.players.players[0],
                date - chrono::Duration::days(days),
                pos,
                &line,
            );
        }
        let strong = OpponentSelectionProfile::on(&team, 3000, date);
        assert!(strong.aerial_threat > 0.53, "{}", strong.aerial_threat);
        let reading = RoleAssessment::read(
            &team.players.players[0],
            pos,
            TacticalDuty::Defend,
            FootballObserver::Public,
            date,
        );
        assert!(reading.aerial.is_some());
        let cover = |opposition| {
            OpponentMatchupScorer::from_reads(
                Default::default(),
                reading,
                Default::default(),
                pos,
                opposition,
            )
        };
        assert!(cover(&strong) > cover(&neutral));
        team.players.players[0].skills = PlayerSkills::flat_for_ability(1);
        assert_eq!(
            OpponentSelectionProfile::on(&team, 3000, date).aerial_threat,
            strong.aerial_threat
        );
        assert_eq!(
            OpponentSelectionProfile::on(&team, 3000, date - chrono::Duration::days(5))
                .aerial_threat,
            0.4
        );
        assert_eq!(
            OpponentSelectionProfile::on(&team, 3000, date + chrono::Duration::days(370))
                .aerial_threat,
            0.4
        );
    }

    #[test]
    fn older_and_simplified_results_have_no_aerial_coverage() {
        let line = PlayerMatchEndStats::neutral(crate::PlayerFieldPositionGroup::Defender, 90, 7.0);
        assert!(line.aerial_duels.is_none());
        let mut old = serde_json::to_value(&line).unwrap();
        old.as_object_mut().unwrap().remove("aerial_duels");
        let imported: PlayerMatchEndStats = serde_json::from_value(old).unwrap();
        assert!(imported.aerial_duels.is_none());
    }
}
