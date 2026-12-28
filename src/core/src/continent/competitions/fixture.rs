use super::registration::Review;
use super::{
    CHAMPIONS_LEAGUE_ID, CHAMPIONS_LEAGUE_SLUG, CONFERENCE_LEAGUE_ID, CONFERENCE_LEAGUE_SLUG,
    COPA_LIBERTADORES_ID, COPA_LIBERTADORES_SLUG, CompetitionStage, CompetitionTier,
    ContinentalCompetitions, ContinentalMatch, EUROPA_LEAGUE_ID, EUROPA_LEAGUE_SLUG, GroupTable,
    KnockoutTie,
};
use crate::club::finance::RevenueModel;
use crate::club::team::{FixtureRun, NearestFixtures};
use crate::competitions::{AssociationId, CompetitionId, EditionId, FixtureId, RoundId, TeamLevel};
use crate::continent::ContinentalRegulations;
use crate::league::simulation::context::MatchdaySide;
use crate::league::simulation::matchday::{MatchdayCommitments, MatchdayPool};
use crate::league::{KnockoutStakes, KnockoutTieReading, TableLine, TableStakes, TableStanding};
use crate::r#match::{CompetitionKind, FixtureContext, Match, MatchTie, SelectionCompetition};
use crate::{Club, Team};
use chrono::NaiveDate;
use log::error;
use rustc_hash::FxHashMap;

impl CompetitionTier {
    pub fn league_id(&self) -> u32 {
        match self {
            CompetitionTier::ChampionsLeague => CHAMPIONS_LEAGUE_ID,
            CompetitionTier::EuropaLeague => EUROPA_LEAGUE_ID,
            CompetitionTier::ConferenceLeague => CONFERENCE_LEAGUE_ID,
            CompetitionTier::CopaLibertadores => COPA_LIBERTADORES_ID,
        }
    }

    /// What finishing inside this competition's places is worth against a
    /// title, as a line of a league table.
    pub fn table_weight(&self) -> f32 {
        match self {
            CompetitionTier::ChampionsLeague | CompetitionTier::CopaLibertadores => 0.95,
            CompetitionTier::EuropaLeague => 0.85,
            CompetitionTier::ConferenceLeague => 0.8,
        }
    }

    pub fn slug(&self) -> &'static str {
        match self {
            CompetitionTier::ChampionsLeague => CHAMPIONS_LEAGUE_SLUG,
            CompetitionTier::EuropaLeague => EUROPA_LEAGUE_SLUG,
            CompetitionTier::ConferenceLeague => CONFERENCE_LEAGUE_SLUG,
            CompetitionTier::CopaLibertadores => COPA_LIBERTADORES_SLUG,
        }
    }

    fn match_prefix(&self) -> &'static str {
        match self {
            CompetitionTier::ChampionsLeague => "cl",
            CompetitionTier::EuropaLeague => "el",
            CompetitionTier::ConferenceLeague => "conf",
            CompetitionTier::CopaLibertadores => "lib",
        }
    }

    fn continent(&self) -> u32 {
        match self {
            CompetitionTier::CopaLibertadores => FixtureContext::SOUTH_AMERICA,
            _ => FixtureContext::EUROPE,
        }
    }
}

impl CompetitionStage {
    /// Where the stage sits in the competition, the group stage first.
    fn round(&self) -> u8 {
        match self {
            CompetitionStage::NotStarted
            | CompetitionStage::Qualifying
            | CompetitionStage::GroupStage => 1,
            CompetitionStage::RoundOf32 => 2,
            CompetitionStage::RoundOf16 => 3,
            CompetitionStage::QuarterFinals => 4,
            CompetitionStage::SemiFinals => 5,
            CompetitionStage::Final => 6,
        }
    }

    /// Level after ninety minutes, the tie goes on to extra time and
    /// penalties.
    fn is_decided_on_the_night(&self) -> bool {
        matches!(
            self,
            CompetitionStage::Qualifying
                | CompetitionStage::RoundOf32
                | CompetitionStage::RoundOf16
                | CompetitionStage::QuarterFinals
                | CompetitionStage::SemiFinals
                | CompetitionStage::Final
        )
    }
}

/// One continental tie and the state of its competition: what the tie is
/// worth to each side, and the match built from it the way a domestic
/// fixture is built.
pub(crate) struct ContinentalFixture<'a> {
    pub tier: CompetitionTier,
    pub tie: &'a ContinentalMatch,
    pub groups: &'a [GroupTable],
    pub knockout: &'a [KnockoutTie],
}

impl ContinentalFixture<'_> {
    /// Matches each side plays in its group, and the places that go through.
    const GROUP_MATCHES: u16 = 6;
    const QUALIFYING_PLACES: usize = 2;

    /// What the tie is worth to the home side and to the away side.
    pub(crate) fn stakes(&self, home: &Team, away: &Team) -> (f32, f32) {
        let tie = self.tie;
        if !self.tie.stage.is_decided_on_the_night() && tie.stage.round() == 1 {
            return self.group_stakes();
        }
        let home_lead = self.first_leg_lead();
        let home_strength = f32::from(home.reputation.market_value_score().max(1));
        let away_strength = f32::from(away.reputation.market_value_score().max(1));
        let reading = |opponent_ratio: f32, aggregate_lead: Option<i16>| {
            KnockoutStakes::of(KnockoutTieReading {
                round: tie.stage.round(),
                total_rounds: CompetitionStage::Final.round(),
                opponent_ratio,
                aggregate_lead,
            })
        };
        (
            reading(away_strength / home_strength, home_lead),
            reading(home_strength / away_strength, home_lead.map(|lead| -lead)),
        )
    }

    pub(super) fn group_stakes(&self) -> (f32, f32) {
        let tie = self.tie;
        let Some(group) = self.groups.iter().find(|group| {
            group.rows.iter().any(|r| r.team_id == tie.home_team)
                && group.rows.iter().any(|r| r.team_id == tie.away_team)
        }) else {
            return (TableStakes::ROUTINE, TableStakes::ROUTINE);
        };
        let standings: Vec<TableStanding> = group
            .rows
            .iter()
            .map(|row| TableStanding {
                team_id: row.team_id,
                points: i32::from(row.points),
            })
            .collect();
        let league = group.rows.len() == 36;
        let lines = if league {
            vec![
                TableLine::below(8, TableLine::PROMOTION),
                TableLine::below(24, TableLine::PROMOTION),
            ]
        } else {
            vec![TableLine::below(
                Self::QUALIFYING_PLACES,
                TableLine::PROMOTION,
            )]
        };
        let games = if league && self.tier != CompetitionTier::ConferenceLeague {
            8
        } else {
            Self::GROUP_MATCHES
        };
        let of = |club_id: u32| {
            let played = group
                .rows
                .iter()
                .find(|row| row.team_id == club_id)
                .map(|row| u16::from(row.played))
                .unwrap_or(0);
            TableStakes::of(
                &standings,
                club_id,
                played,
                games.saturating_sub(played),
                &lines,
            )
        };
        (of(tie.home_team), of(tie.away_team))
    }

    fn first_leg_lead(&self) -> Option<i16> {
        let tie = self.tie;
        self.knockout
            .iter()
            .find(|first| {
                first.home_team == tie.away_team
                    && first.away_team == tie.home_team
                    && first.leg2_score.is_none()
            })
            .and_then(|first| first.leg1_score)
            .map(|(home, away)| i16::from(away) - i16::from(home))
    }

    pub(crate) fn build(
        &self,
        clubs: &FxHashMap<u32, &Club>,
        date: NaiveDate,
        commitments: &MatchdayCommitments,
        start_year: u16,
        matches: &[ContinentalMatch],
    ) -> Option<Match> {
        let tie = self.tie;
        let home_club = clubs.get(&tie.home_team)?;
        let away_club = clubs.get(&tie.away_team)?;
        let home_team = home_club.teams.main()?;
        let away_team = away_club.teams.main()?;

        let is_derby = home_club.is_rival(away_club.id) || away_club.is_rival(home_club.id);
        let (home_stakes, away_stakes) = self.stakes(home_team, away_team);
        let side = |team, club, opponent, home: bool, stakes: f32| MatchdaySide {
            competition_id: Some(CompetitionId::Continental(self.tier.league_id())),
            team,
            club: Some(club),
            opponent,
            home,
            stakes: if is_derby {
                TableStakes::with_rivalry(stakes)
            } else {
                stakes
            },
            competition: SelectionCompetition::ContinentalCup,
            derby: is_derby,
            friendly: false,
            date,
            season_matches_played: None,
            cup_slug: Some((self.tier.slug(), {
                club.continental_squads
                    .for_match(self.tier.slug(), date)
                    .map(|s| s.edition())
            })),
            bench_size: ContinentalRegulations::BENCH_SIZE,
        };
        let home_side = side(home_team, *home_club, away_team, true, home_stakes);
        let away_side = side(away_team, *away_club, home_team, false, away_stakes);

        let home_squad = MatchdayPool::competitive_squad(&home_side, commitments);
        let away_squad = MatchdayPool::competitive_squad(&away_side, commitments);

        let identity = self.identity(start_year, matches, home_team, away_team);
        self.validate_squad(home_club, home_squad.main_squad.len(), identity, date)?;
        self.validate_squad(away_club, away_squad.main_squad.len(), identity, date)?;

        let match_id = format!(
            "{}_{}_{}_{}",
            self.tier.match_prefix(),
            date.format("%Y%m%d"),
            tie.home_team,
            tie.away_team
        );
        let mut fixture = FixtureContext::new(
            &match_id,
            date,
            CompetitionKind::Continental,
            tie.stage.is_decided_on_the_night(),
        )
        .with_importance((home_side.stakes + away_side.stakes) * 0.5)
        .on_continent(self.tier.continent())
        .with_gate(RevenueModel::utilisation(
            home_team.reputation.overall_score(),
            1.0,
            1.0,
        ))
        .with_rivalry(if is_derby { 1.0 } else { 0.0 });
        fixture.continental_round = Some(tie.stage);
        fixture.managers = [home_team, away_team].map(|team| {
            let id = team.staffs.head_coach().id;
            (id != 0).then_some(id)
        });
        fixture.identity = Some(identity);
        fixture.cup_edition = home_side.cup_slug.and_then(|(_, edition)| edition);
        let fixture = self.apply_leg(fixture, home_team, away_team)?;
        Some(Match::make(
            match_id,
            self.tier.league_id(),
            self.tier.slug(),
            home_squad,
            away_squad,
            fixture,
        ))
    }

    fn apply_leg(
        &self,
        mut fixture: FixtureContext,
        home_team: &Team,
        away_team: &Team,
    ) -> Option<FixtureContext> {
        let tie = self.tie;
        fixture.first_leg_lead = self.first_leg_lead();
        if tie.stage == CompetitionStage::Final {
            fixture.neutral = true;
            fixture = fixture.with_tie(MatchTie::Single { extra_time: true });
        } else if tie.stage == CompetitionStage::Qualifying {
            fixture = fixture.with_tie(MatchTie::Single { extra_time: true });
        } else if tie.stage.is_decided_on_the_night() {
            let series = self.knockout.iter().find(|series| {
                (series.home_team, series.away_team) == (tie.home_team, tie.away_team)
                    || (series.home_team, series.away_team) == (tie.away_team, tie.home_team)
            })?;
            let leg = if series.home_team == tie.home_team {
                MatchTie::FirstLeg
            } else {
                MatchTie::ReturnLeg {
                    first_home: away_team.id,
                    first_away: home_team.id,
                    goals: series.leg1_score?,
                    extra_time: true,
                }
            };
            fixture = fixture.with_tie(leg);
        }
        Some(fixture)
    }

    fn validate_squad(
        &self,
        club: &Club,
        named: usize,
        identity: FixtureId,
        date: NaiveDate,
    ) -> Option<()> {
        let list = club.continental_squads.for_match(self.tier.slug(), date);
        if list.is_some_and(|s| !s.valid()) || named < 7 {
            error!(
                "Cannot play {identity:?} on {date}: club {} has {named} eligible starters, goalkeeper minimum met: {:?}",
                club.id,
                list.map(|s| s.valid())
            );
            return None;
        }
        Some(())
    }

    fn identity(
        &self,
        start_year: u16,
        matches: &[ContinentalMatch],
        home: &Team,
        away: &Team,
    ) -> FixtureId {
        let tie = self.tie;
        let round = if matches!(
            tie.stage,
            CompetitionStage::GroupStage | CompetitionStage::Qualifying
        ) {
            let earlier = matches
                .iter()
                .filter(|m| {
                    m.stage == tie.stage
                        && m.date < tie.date
                        && (m.home_team == tie.home_team || m.away_team == tie.home_team)
                })
                .count();
            let matchday = 1 + earlier as u8;
            if tie.stage == CompetitionStage::Qualifying {
                RoundId::Qualifying {
                    zone: AssociationId::Confederation(self.tier.continent()),
                    matchday,
                }
            } else if self.groups.len() == 1 && self.groups[0].rows.len() == 36 {
                RoundId::League {
                    split: None,
                    matchday,
                }
            } else {
                RoundId::Group(matchday)
            }
        } else {
            RoundId::Knockout(tie.stage.round())
        };
        FixtureId {
            edition: EditionId {
                competition: CompetitionId::Continental(self.tier.league_id()),
                association: AssociationId::Confederation(self.tier.continent()),
                level: TeamLevel::Senior,
                start_year,
                profile_version: 1 + u16::from(
                    start_year >= 2024 && self.tier != CompetitionTier::CopaLibertadores,
                ),
            },
            round,
            leg: 1 + u8::from(self.first_leg_lead().is_some()),
            home: home.into(),
            away: away.into(),
        }
    }
}

impl ContinentalCompetitions {
    /// Every club's nearest continental fixtures either side of `today`,
    /// each upcoming one with what it is worth to the club as things stand.
    pub(crate) fn fixture_runs(
        &self,
        today: NaiveDate,
        clubs: &FxHashMap<u32, &Club>,
    ) -> FxHashMap<u32, (FixtureRun, Option<Review>)> {
        let competitions = [
            (
                CompetitionTier::ChampionsLeague,
                self.champions_league.season_year,
                &self.champions_league.matches,
                &self.champions_league.groups,
                &self.champions_league.knockout_round,
            ),
            (
                CompetitionTier::EuropaLeague,
                self.europa_league.season_year,
                &self.europa_league.matches,
                &self.europa_league.groups,
                &self.europa_league.knockout_round,
            ),
            (
                CompetitionTier::ConferenceLeague,
                self.conference_league.season_year,
                &self.conference_league.matches,
                &self.conference_league.groups,
                &self.conference_league.knockout_round,
            ),
            (
                CompetitionTier::CopaLibertadores,
                self.copa_libertadores.season_year,
                &self.copa_libertadores.matches,
                &self.copa_libertadores.groups,
                &self.copa_libertadores.knockout_round,
            ),
        ];
        let mut nearest: FxHashMap<u32, NearestFixtures> = FxHashMap::default();
        let mut next = FxHashMap::default();
        for (tier, edition, matches, groups, knockout) in competitions {
            for tie in matches {
                if tie.result.is_some() && tie.date <= today {
                    nearest
                        .entry(tie.home_team)
                        .or_default()
                        .offer_recent(tie.date);
                    nearest
                        .entry(tie.away_team)
                        .or_default()
                        .offer_recent(tie.date);
                    continue;
                }
                if tie.result.is_some() || tie.date <= today {
                    continue;
                }
                let teams = clubs
                    .get(&tie.home_team)
                    .and_then(|club| club.teams.main())
                    .zip(clubs.get(&tie.away_team).and_then(|club| club.teams.main()));
                let Some((home, away)) = teams else {
                    continue;
                };
                for id in [tie.home_team, tie.away_team] {
                    if next.get(&id).is_none_or(|(date, _)| tie.date < *date) {
                        next.insert(id, (tie.date, Review::new(&tier, edition, tie.stage)));
                    }
                }
                let (home_stakes, away_stakes) = ContinentalFixture {
                    tier: tier.clone(),
                    tie,
                    groups,
                    knockout,
                }
                .stakes(home, away);
                nearest
                    .entry(tie.home_team)
                    .or_default()
                    .offer_upcoming(tie.date, home_stakes);
                nearest
                    .entry(tie.away_team)
                    .or_default()
                    .offer_upcoming(tie.date, away_stakes);
            }
        }
        nearest
            .into_iter()
            .map(|(club_id, fixtures)| {
                (
                    club_id,
                    (
                        fixtures.into_run(),
                        next.remove(&club_id).map(|(_, review)| review),
                    ),
                )
            })
            .collect()
    }
}
