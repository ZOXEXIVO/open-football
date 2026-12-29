//! Football available before the loan ends, judged on published fixtures.
use crate::club::player::events::discipline::CompetitionFamily;
use crate::club::player::happiness::{LoanReturnReason, MinutesReview};
use crate::club::player::model::placement::HomeRole;
use crate::club::player::model::registration::LoanSpellId;
use crate::club::staff::perception::AbilityEstimator;
use crate::club::team::tactics::coverage::ShirtAssignments;
use crate::competitions::CompetitionId;
use crate::continent::competitions::CompetitionTier;
use crate::league::League;
use crate::r#match::squad::selection::model::{
    EligibilityDecision, EligibilityEvaluator, FixtureEligibility,
};
use crate::transfers::loan::LoanPipeline;
use crate::transfers::squad::arrival::ArrivalProjection;
use crate::transfers::squad::development::DevelopmentCapacity;
use crate::{Club, Player, PlayerPositionType, RoleFamiliarity, SimulatorData, Team};
use chrono::NaiveDate;

pub(crate) struct ReturnPlan;

struct Fixture {
    date: NaiveDate,
    rules: FixtureEligibility,
}

impl Fixture {
    fn schedule(
        data: &SimulatorData,
        club: &Club,
        day: NaiveDate,
        end: NaiveDate,
    ) -> Option<Vec<Self>> {
        let team = club.teams.main()?;
        let country = data.country_by_club(club.id)?;
        let mut fixtures = Vec::new();
        let mut offer = |league: &League, cup: bool, edition: Option<u16>| {
            for game in league.schedule.tours.iter().flat_map(|t| &t.items) {
                let date = game.date.date();
                if date <= day || date >= end || game.result.is_some() {
                    continue;
                }
                let other = if game.home_team_id == team.id {
                    game.away_team_id
                } else if game.away_team_id == team.id {
                    game.home_team_id
                } else {
                    continue;
                };
                fixtures.push(Self {
                    date,
                    rules: FixtureEligibility {
                        competition: Some(if cup {
                            CompetitionId::DomesticCup(league.id)
                        } else {
                            CompetitionId::DomesticLeague(league.id)
                        }),
                        team_id: team.id,
                        team_slug: team.slug.clone(),
                        club_id: Some(club.id),
                        domestic: club
                            .domestic_squad
                            .clone()
                            .filter(|_| !cup && club.teams.main_team_id() == Some(team.id)),
                        opponent_club_id: country.team(other).map(|t| t.club_id),
                        cup_slug: cup.then(|| league.slug.clone()),
                        cup_edition: edition,
                        ..Default::default()
                    },
                });
            }
        };
        for league in country.leagues.leagues.iter().filter(|l| !l.friendly) {
            offer(league, false, None);
        }
        if let Some(cup) = &country.domestic_cup {
            offer(&cup.league, true, u16::try_from(cup.season_start_year).ok());
        }
        for playoff in &country.playoffs {
            offer(&playoff.league, false, None);
        }
        Self::continental(data, team, club, day, end, &mut fixtures);
        fixtures.sort_by_key(|game| game.date);
        Some(fixtures)
    }

    fn continental(
        data: &SimulatorData,
        team: &Team,
        club: &Club,
        day: NaiveDate,
        end: NaiveDate,
        out: &mut Vec<Self>,
    ) {
        let Some((index, ..)) = data.find_club_main_team(club.id) else {
            return;
        };
        let cups = &data.continents[index].continental_competitions;
        use CompetitionTier::*;
        for (tier, year, matches) in [
            (
                ChampionsLeague,
                cups.champions_league.season_year,
                &cups.champions_league.matches,
            ),
            (
                EuropaLeague,
                cups.europa_league.season_year,
                &cups.europa_league.matches,
            ),
            (
                ConferenceLeague,
                cups.conference_league.season_year,
                &cups.conference_league.matches,
            ),
            (
                CopaLibertadores,
                cups.copa_libertadores.season_year,
                &cups.copa_libertadores.matches,
            ),
        ] {
            for tie in matches {
                if tie.date <= day || tie.date >= end || tie.result.is_some() {
                    continue;
                }
                let other = if tie.home_team == club.id {
                    tie.away_team
                } else if tie.away_team == club.id {
                    tie.home_team
                } else {
                    continue;
                };
                out.push(Self {
                    date: tie.date,
                    rules: FixtureEligibility {
                        team_id: team.id,
                        team_slug: team.slug.clone(),
                        club_id: Some(club.id),
                        opponent_club_id: Some(other),
                        family: CompetitionFamily::Continental,
                        competition: Some(CompetitionId::Continental(tier.league_id())),
                        domestic: None,
                        continental: club
                            .continental_squads
                            .for_match(tier.slug(), tie.date)
                            .cloned(),
                        cup_slug: Some(tier.slug().to_owned()),
                        cup_edition: Some(year),
                        ..Default::default()
                    },
                });
            }
        }
    }

    fn eligible(&self, player: &Player) -> bool {
        (self.rules.family != CompetitionFamily::Continental || self.rules.continental.is_some())
            && player
                .contract
                .as_ref()
                .is_none_or(|c| c.expiration >= self.date)
            && !player
                .future_purchase
                .is_some_and(|p| p.arrival <= self.date)
            && matches!(
                EligibilityEvaluator::evaluate(player, &self.rules, self.date, false),
                EligibilityDecision::Eligible | EligibilityDecision::SoftLimited { .. }
            )
    }
}

impl ReturnPlan {
    /// A lead for the owner to check again once the registration is free.
    /// This read creates no listing, terms, reservation or contact.
    pub(crate) fn alternative(
        data: &SimulatorData,
        p: &Player,
        id: LoanSpellId,
        day: NaiveDate,
    ) -> Option<u32> {
        let owner = data.club(id.owner?)?;
        let country = data.country_by_club(owner.id)?;
        let level = AbilityEstimator::level_on(p, day);
        if level == 0
            || p.move_is_agreed()
            || p.wants_loan_made_permanent()
            || p.contract
                .as_ref()
                .is_none_or(|c| c.expiration <= id.expires)
        {
            return None;
        }
        let market =
            DevelopmentCapacity::in_country(owner, country, Some(p.id), day).for_placement(p, day);
        let value = LoanPipeline::listing_value(country, owner, p, day);
        market
            .ranked_destinations(
                p.position().position_group(),
                level,
                p.country_id,
                p.owner_wage(),
                value.amount,
                &[],
            )
            .into_iter()
            .find(|d| {
                d.club != id.borrower
                    && !owner.is_rival(d.club)
                    && d.projected_share >= 0.25
                    && data
                        .club(d.club)
                        .and_then(|b| b.teams.main())
                        .is_some_and(|t| t.tactics().positions().contains(&p.position()))
            })
            .map(|d| d.club)
    }

    #[cfg(test)]
    pub(crate) fn lost_starter(data: &mut SimulatorData, owner: u32, player: u32, day: NaiveDate) {
        use crate::league::{ScheduleItem, ScheduleTour};
        use crate::transfers::tests::kit::TestPlayer;
        use crate::{MatchTacticType, Tactics};
        use chrono::Duration;
        let (p, other) = data.player_with_team(player).unwrap();
        let other_id = other.id;
        let mut absent = TestPlayer::new(70001)
            .position(p.position())
            .contract_until(30_000, day + Duration::days(365))
            .fit()
            .build();
        absent.player_attributes.is_injured = true;
        absent.player_attributes.injury_days_remaining = 10;
        let home = data.club_mut(owner).unwrap().teams.main_mut().unwrap();
        home.tactics = Some(Tactics::new(MatchTacticType::T451));
        home.players.add(absent);
        let id = home.id;
        let league = &mut data.continents[0].countries[0].leagues.leagues[0];
        let item = ScheduleItem::new(
            league.id,
            league.slug.clone(),
            id,
            other_id,
            (day + Duration::days(3)).and_hms_opt(15, 0, 0).unwrap(),
            None,
        );
        league.schedule.tours.push(ScheduleTour {
            num: 1,
            items: vec![item],
        });
        data.reconcile_indexes();
    }

    fn until(p: &Player, id: LoanSpellId) -> Option<NaiveDate> {
        let end = id.expires.min(p.contract.as_ref()?.expiration);
        Some(p.future_purchase.map_or(end, |c| c.arrival.min(end)))
    }

    pub(crate) fn compare(
        data: &SimulatorData,
        p: &Player,
        id: LoanSpellId,
        day: NaiveDate,
    ) -> Option<HomeRole> {
        let owner = id.owner?;
        let home = data.club(owner)?;
        let away = data.club(id.borrower)?;
        let end = Self::until(p, id)?;
        let mut returned = p.clone();
        returned.contract_loan = None;
        let fixture = Fixture::schedule(data, home, day, end)?
            .into_iter()
            .find(|f| f.eligible(&returned))?;
        let role = ArrivalProjection::remaining_role(
            data.country_by_club(owner)?,
            owner,
            &returned,
            day,
            end,
        )?;
        if !Self::fits(p, role.position) {
            return None;
        }
        let away_share = if Fixture::schedule(data, away, day, end)?
            .iter()
            .any(|f| EligibilityEvaluator::loan_opportunity(p, &f.rules, f.date, false))
        {
            ArrivalProjection::remaining_role(
                data.country_by_club(id.borrower)?,
                id.borrower,
                p,
                day,
                end,
            )
            .map_or(0.0, |role| role.share)
        } else {
            0.0
        };
        Some(HomeRole {
            position: role.position,
            slot: role.position_slot,
            share: role.share,
            fixture: fixture.date,
            away_share,
        })
    }

    pub(crate) fn minutes(
        data: &SimulatorData,
        p: &Player,
        id: LoanSpellId,
        day: NaiveDate,
        release: bool,
    ) -> Option<LoanReturnReason> {
        let loan = p.placement()?;
        let discussion = loan.parent.usage_review?;
        let follow = loan.parent.follow_up?;
        let accepted = follow.accepted?;
        if loan.id != id
            || !loan.excluded()
            || !follow.willing
            || !p.willing_to_return()
            || follow.date > day
            || follow.date <= discussion.date
            || (release && !follow.release)
            || (!release && !p.recall_after_review())
        {
            return None;
        }
        // A signed role must still agree with the live first-team ledger.
        if let Some(share) = loan.promised_share
            && p.loan_involvement(day)?.delivery? != loan.opportunities.delivery(Some(share))?
        {
            return None;
        }
        let role = Self::compare(data, p, id, day)?;
        if role.position != accepted.position
            || role.slot != accepted.slot
            || !loan.better_role(role)
            || (release && !loan.cannot_restore(role))
        {
            return None;
        }
        let review = MinutesReview {
            role,
            discussed: discussion.date,
            reviewed: follow.date,
            total: loan.opportunities,
            subsequent: loan.opportunities.since(discussion.baseline),
        };
        Some(if release {
            LoanReturnReason::Release(review)
        } else {
            LoanReturnReason::Recall(review)
        })
    }

    /// The receiving roster includes players returned from other countries in
    /// earlier passes today. The emergency limit also spans different shirts.
    pub(crate) fn available(
        data: &SimulatorData,
        owner: u32,
        day: NaiveDate,
        proposed: LoanReturnReason,
    ) -> bool {
        let Some(job) = proposed.job() else {
            return true;
        };
        let Some(club) = data.club(owner) else {
            return false;
        };
        !club.teams.iter().flat_map(|t| t.players.iter()).any(|p| {
            let Some(previous) = p
                .statistics_history
                .completed_loans
                .last()
                .filter(|s| s.parent_club_id == owner && s.ended == day)
                .and_then(|s| s.returned)
            else {
                return false;
            };
            let Some(filled) = previous.job() else {
                return false;
            };
            (filled.position == job.position && filled.slot == job.slot)
                || (matches!(previous, LoanReturnReason::Emergency { .. })
                    && matches!(proposed, LoanReturnReason::Emergency { .. })
                    && filled.position.position_group() == job.position.position_group())
        })
    }

    fn fits(p: &Player, position: PlayerPositionType) -> bool {
        p.position().is_goalkeeper() == position.is_goalkeeper()
            && RoleFamiliarity::level_for_slot(&p.positions, position) >= 14.0
    }

    pub(crate) fn emergency(
        data: &SimulatorData,
        player: &Player,
        id: LoanSpellId,
        day: NaiveDate,
    ) -> Option<(HomeRole, u32)> {
        let club = data.club(id.owner?)?;
        let team = club.teams.main()?;
        let game = Fixture::schedule(data, club, day, Self::until(player, id)?)?
            .into_iter()
            .next()?;
        let mut returned = player.clone();
        returned.contract_loan = None;
        if !game.eligible(&returned) {
            return None;
        }
        Self::vacancy(club, team, &game, player, day)
    }

    fn vacancy(
        club: &Club,
        team: &Team,
        game: &Fixture,
        player: &Player,
        day: NaiveDate,
    ) -> Option<(HomeRole, u32)> {
        let recovered = |p: &Player| {
            p.player_attributes.is_injured
                && p.player_attributes.injury_days_remaining > 0
                && i64::from(p.player_attributes.injury_days_remaining)
                    <= (game.date - day).num_days()
        };
        let available: Vec<_> = club
            .teams
            .iter()
            .flat_map(|t| t.players.iter())
            .filter(|p| p.contract.is_some() && (game.eligible(p) || recovered(p)))
            .collect();
        let formation = team.tactics();
        let positions = formation.positions();
        let mut assigned = ShirtAssignments::new(available.len());
        for (slot, &position) in positions.iter().enumerate() {
            if assigned.fill(slot, |s, i| Self::fits(available[i], positions[s]))
                || !Self::fits(player, position)
            {
                continue;
            }
            if let Some(absent) = team.players.iter().find(|p| {
                p.contract.is_some()
                    && Self::fits(p, position)
                    && !recovered(p)
                    && (p.player_attributes.is_injured
                        || p.is_suspended_in(game.rules.family)
                        || p.statuses.is_on_international_duty())
            }) {
                let slot = positions[..slot].iter().filter(|&&s| s == position).count();
                return Some((
                    HomeRole {
                        position,
                        slot,
                        fixture: game.date,
                        share: 0.0,
                        away_share: 0.0,
                    },
                    absent.id,
                ));
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::club::player::statistics::TestDisplay;
    use crate::r#match::PlayerMatchEndStats;
    use crate::transfers::tests::kit::{TestDate, TestPlayer};
    use crate::{PlayerStatusType, TeamType};
    use chrono::Duration;
    use std::mem::take;

    #[test]
    fn a_cup_tie_or_a_conflicting_registration_is_not_an_opening() {
        let day = TestDate::on(2026, 10, 28);
        let mut p = TestPlayer::new(10)
            .fit()
            .contract_until(30_000, TestDate::on(2028, 1, 1))
            .build();
        let mut game = Fixture {
            date: day + Duration::days(4),
            rules: FixtureEligibility {
                club_id: Some(100),
                team_slug: "parent".into(),
                ..Default::default()
            },
        };
        assert!(game.eligible(&p));
        game.rules.family = CompetitionFamily::Continental;
        assert!(!game.eligible(&p));
        game.rules.family = CompetitionFamily::Domestic;
        let position = p.position();
        let stats = PlayerMatchEndStats::neutral(position.position_group(), 90, 6.8);
        TestDisplay::record_for_team(&mut p, day, position, &stats, TeamType::Main);
        let record = take(&mut p.statistics);
        *p.cup_competition_statistics_mut("cup") = record;
        game.rules.cup_slug = Some("cup".into());
        assert!(!game.eligible(&p));
        game.rules.cup_slug = None;
        p.statuses.add(day, PlayerStatusType::Trn);
        assert!(!game.eligible(&p));
    }
}
