//! A campaign hold needs the same opening the coach and the assignment
//! pass can actually use. The sheet remains the coach's decision.
use crate::club::player::events::discipline::CompetitionFamily;
use crate::club::player::mind::access::RoleTrial;
use crate::club::player::mind::objective::Action;
use crate::club::staff::perception::{DevelopmentFormEvidence, SeniorRole};
use crate::club::team::UpcomingFixture;
use crate::r#match::squad::selection::{SquadSelector, TacticalDuty};
use crate::{Club, ClubLevelAnchor, Person, Player, PlayerPositionType, Team};
use chrono::{Duration, NaiveDate};
use rustc_hash::FxHashSet;

impl Player {
    /// Formations split central positions into left and right slots.
    /// Require a familiar underlying position and the same tactical duty.
    /// Selection will assess the player in the actual slot.
    pub fn can_trial_at(&self, shirt: PlayerPositionType) -> bool {
        self.positions.has_position(shirt)
            || self.positions.positions.iter().any(|held| {
                held.level >= 14
                    && TacticalDuty::for_shirt(held.position, None).fits_shirt(held.position, shirt)
            })
    }

    fn earned_trial(&self, main: &Team, shirt: PlayerPositionType, day: NaiveDate) -> bool {
        let owner = main.club_id;
        let same_role =
            |position| TacticalDuty::for_shirt(position, None).fits_shirt(position, shirt);
        let history = &self.mind.career.history;
        // A recent debut already justifies comparing this duty. A youth
        // performance can open that comparison independently. The coach
        // still has to support the actual shirt and fixture.
        if history.owner == owner
            && (history.follow_up.is_some_and(|r| {
                r.shirt.is_some_and(same_role) && (0..=42).contains(&(day - r.first).num_days())
            }) || self
                .unreviewed_goals(day)
                .is_some_and(|r| r.position.is_some_and(same_role)))
            || same_role(self.position())
                && DevelopmentFormEvidence::senior_trial(self, owner, day) > 0.0
        {
            return true;
        }
        let sessions = self
            .training_history
            .session_reports()
            .rev()
            .filter(|r| {
                r.registration == self.registration
                    && r.place.club == Some(owner)
                    && same_role(r.position)
                    && (0..=28).contains(&(day - r.date).num_days())
            })
            .take(6);
        let (n, grades) = sessions.fold((0, 0.0), |(n, sum), r| (n + 1, sum + r.grade));
        if n >= 4 && grades >= 13.0 * n as f32 {
            return true;
        }

        // Repeated training or games in the role can also establish that
        // a player already meets the first team's regular standard.
        let recent = self
            .public_appearances(day)
            .filter(|a| {
                a.context.club_id == Some(main.club_id)
                    && a.context.national_side.is_none()
                    && a.position.is_some_and(same_role)
                    && a.context
                        .date
                        .is_some_and(|d| (1..=42).contains(&(day - d).num_days()))
                    && a.minutes.is_some_and(|n| n >= 45)
            })
            .take(4)
            .count();
        let involved = n >= 4
            || recent >= 4
            || main.players.contains(self.id) && self.mind.career.history.home.eligible >= 6;
        if !involved {
            return false;
        }
        let role = SeniorRole::read(self, shirt, main, day);
        let floor = ClubLevelAnchor::for_reputation(main.reputation.overall_score())
            .regular_floor(shirt.position_group());
        role.reading
            .is_some_and(|r| r.confidence >= 0.20 && r.level >= f32::from(floor))
    }

    fn trial_available(&self, owner: u32, day: NaiveDate) -> bool {
        !self.is_on_loan()
            && !self.move_is_agreed()
            && !self.is_force_match_selection
            && self.age(day) >= 17
            && self.mind.career.history.home.available
            && !self.held_for_campaign(day)
            && !self.insists_on_sale(owner, day)
            && self.pending_pre_contract().is_none()
            && self
                .contract
                .as_ref()
                .is_some_and(|c| c.expiration > day + Duration::days(90))
            && !self.mind.career.objective.is_some_and(|a| {
                a.review >= day
                    && (matches!(
                        a.action,
                        Action::Settle | Action::Retire | Action::FinishCampaign
                    ) || a.action == Action::Move && !a.accepts_placement())
            })
    }
}

impl Club {
    /// A weekly review must leave time for another decision before registration closes.
    pub(crate) fn placement_deadline(&self, day: NaiveDate) -> Option<NaiveDate> {
        self.transfer_plan.placement_close.filter(|&d| d >= day)
    }

    fn trial_games<'a>(
        &self,
        main: &'a Team,
        side: &Team,
        p: &Player,
        reserved: &FxHashSet<NaiveDate>,
        day: NaiveDate,
        until: NaiveDate,
    ) -> Vec<(&'a UpcomingFixture, CompetitionFamily)> {
        let w = &main.fixture_window;
        let fixtures = || w.domestic.upcoming.iter().chain(&w.continental.upcoming);
        let h = &p.mind.career.history;
        let active = h.home.trial.filter(|t| t.fixture.is_some());
        let mut games = fixtures()
            .filter_map(|f| {
                if f.date <= day
                    || f.date > until
                    || reserved.contains(&f.date)
                    || h.reviewed_fixture.is_some_and(|last| f.date <= last)
                    || side.id != main.id && side.fixture_window.plays_on(f.date)
                    || active.is_some_and(|t| {
                        t.fixture != Some(f.date) && t.last_fixture != Some(f.date)
                    })
                {
                    return None;
                }
                let family = w.competes_on(f.date)?;
                if family == CompetitionFamily::Continental
                    && !self.continental_squads.admits_on(p, f.date)
                {
                    return None;
                }
                Some((f, family))
            })
            .collect::<Vec<_>>();
        games.sort_by_key(|(f, _)| f.date);
        games
    }

    fn trial_shirts(
        &self,
        main: &Team,
        p: &Player,
        agreed: Option<PlayerPositionType>,
        day: NaiveDate,
    ) -> Vec<PlayerPositionType> {
        let tactics = main.tactics();
        let mut shirts = tactics
            .positions()
            .iter()
            .copied()
            .filter(|&shirt| {
                p.can_trial_at(shirt)
                    && agreed.is_none_or(|s| {
                        shirt == s
                            || !tactics.positions().contains(&s)
                                && TacticalDuty::for_shirt(s, None).fits_shirt(s, shirt)
                    })
                    && (agreed.is_some() || p.earned_trial(main, shirt, day))
            })
            .collect::<Vec<_>>();
        shirts.sort_by_key(|&shirt| {
            main.players
                .iter()
                .filter(|q| {
                    q.id != p.id && q.can_trial_at(shirt) && !q.player_attributes.is_injured
                })
                .count()
        });
        shirts.dedup();
        shirts
    }

    /// A manager can offer a particular shirt outside a campaign review.
    /// Keep that booking in the same calendar and end it on the same facts.
    pub(super) fn review_manager_trials(&mut self, day: NaiveDate) -> FxHashSet<NaiveDate> {
        let mut booked = FxHashSet::default();
        for index in 0..self.teams.teams.len() {
            let team = &self.teams.teams[index];
            let mut reviews = Vec::new();
            for p in team.players.iter() {
                let h = &p.mind.career.history;
                if h.owner != self.id
                    || h.home.trial.is_none_or(|t| t.fixture.is_none())
                    || h.campaign.is_some_and(|c| c.needs_games() && day > c.last)
                {
                    continue;
                }
                let offer = self.trial_opportunity(team, p, day, &booked);
                if let Some(t) = offer {
                    booked.extend(t.fixture);
                    booked.extend(t.last_fixture);
                }
                reviews.push((p.id, offer));
            }
            for (id, offer) in reviews {
                let p = self.teams.teams[index].players.find_mut(id).unwrap();
                p.update_trial(day, offer);
            }
        }
        booked
    }

    pub(crate) fn manager_trial(&self, p: &Player, date: NaiveDate) -> Option<RoleTrial> {
        let main = self
            .teams
            .main()
            .filter(|team| team.players.contains(p.id))?;
        let entry = main.staffs.head_coach().squad_plan.entry(p.id)?;
        if entry.share < 0.35 || entry.unmet_floor.is_some() || entry.shirt.is_none() {
            return None;
        }
        let taken = self
            .teams
            .iter()
            .flat_map(|t| t.players.iter())
            .filter(|q| q.id != p.id)
            .filter_map(|q| q.mind.career.history.home.trial)
            .flat_map(|t| [t.fixture, t.last_fixture])
            .flatten()
            .collect();
        self.trial_opportunity(main, p, date, &taken)
    }

    pub(super) fn trial_opportunity(
        &self,
        side: &Team,
        p: &Player,
        day: NaiveDate,
        reserved: &FxHashSet<NaiveDate>,
    ) -> Option<RoleTrial> {
        let main = self.teams.main()?;
        let h = &p.mind.career.history;
        let current = h.home.trial;
        if !p.trial_available(self.id, day)
            || self.placement_committed(p)
            || current.is_some_and(RoleTrial::delivered)
            || self
                .placement_deadline(day)
                .is_some_and(|close| close <= day + Duration::days(7))
        {
            return None;
        }
        let planned = main
            .staffs
            .head_coach()
            .squad_plan
            .entry(p.id)
            .filter(|r| r.share >= 0.35 && r.unmet_floor.is_none())
            .and_then(|r| r.shirt);
        let agreed = current.map(|t| t.position).or(planned);
        if agreed.is_none() {
            let attempted = h.follow_up.is_some()
                || p.unreviewed_goals(day).is_some()
                || h.failed_windows > 0
                || h.outreach.is_some_and(|r| r.attempts >= 3)
                || h.campaign.is_some_and(|c| {
                    self.transfer_plan
                        .placement_searches
                        .get(&p.id)
                        .is_some_and(|s| s.explored_without_contact(c.last))
                });
            if !attempted || h.missed_trial.is_some_and(|d| day - d < Duration::days(42)) {
                return None;
            }
        }
        let until = current.map_or(day + Duration::days(42), |t| t.until);
        let horizon = self
            .placement_deadline(day)
            .map_or(until, |d| until.min(d - Duration::days(7)));
        let games = self.trial_games(main, side, p, reserved, day, horizon);
        if games.is_empty() {
            return None;
        }
        let shirts = self.trial_shirts(main, p, agreed, day);
        if shirts.is_empty() {
            return None;
        }
        for shirt in shirts {
            let mut dates = games
                .iter()
                .filter(|(game, family)| {
                    if shirt.is_goalkeeper()
                        && self
                            .keeper_selection_brief(game.date)
                            .is_none_or(|b| b.nominated.or(b.number_one) != Some(p.id))
                    {
                        return false;
                    }
                    SquadSelector::supports_trial(
                        main,
                        p,
                        shirt,
                        day,
                        game,
                        *family,
                        self.philosophy,
                    )
                })
                .map(|(f, _)| f.date);
            let Some(first) = dates.next() else { continue };
            let mut trial = current.unwrap_or_else(|| {
                RoleTrial::new(
                    shirt,
                    until,
                    p.happiness.eligible_official_matches_since_join,
                )
            });
            if trial.started.is_none() {
                trial.started = Some(day);
                trial.starts = 0;
                trial.minutes = 0;
            }
            trial.position = shirt;
            trial.senior_team = Some(main.id);
            trial.fixture = Some(first);
            trial.last_fixture = Some(dates.next().unwrap_or(first));
            return Some(trial);
        }
        None
    }
}
