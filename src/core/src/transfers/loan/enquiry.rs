//! A buyer can ask about one advertised player for one open job. It
//! cannot add a whole association to the seller's scouting network.
#[cfg(feature = "career-census")]
use super::observation::LoanLook;
use super::{LoanPipeline, LoanRefusal, PlacementRequest};
use crate::club::staff::perception::PerceptionNoise;
use crate::r#match::squad::selection::TacticalDuty;
use crate::transfers::pipeline::{ClubTransferPlan, TransferRequest, TransferRequestStatus};
use crate::transfers::scouting::visit::LoanVisit;
use crate::{PlayerPositionType, SimulatorData};
use chrono::{Duration, NaiveDate};
use rayon::prelude::*;
use rustc_hash::FxHashMap;
use std::cmp::Reverse;
use std::mem::take;

#[derive(Clone, Copy, Debug)]
pub(crate) struct LoanEnquiry {
    pub owner: u32,
    pub player: u32,
    pub borrower: u32,
    pub country: u32,
    pub request: Option<u32>,
    pub day: NaiveDate,
    pub through: NaiveDate,
    pub priority: u8,
    pub wage: u32,
    pub(super) position: PlayerPositionType,
    duty: TacticalDuty,
    interrupted: Option<SquadMove>,
}

#[derive(Clone, Copy, Debug)]
struct SquadMove {
    registration: u32,
    team: u32,
    until: NaiveDate,
}

pub(super) type Enquiries = FxHashMap<(u32, u32), Vec<LoanEnquiry>>;

impl LoanEnquiry {
    pub(crate) fn for_request(
        request: Option<&TransferRequest>,
        placement: PlacementRequest,
        origin: (u32, u32),
        destination: (u32, u32),
        day: NaiveDate,
        through: NaiveDate,
        priority: u8,
        wage: u32,
    ) -> Self {
        Self {
            owner: origin.0,
            player: origin.1,
            country: destination.0,
            borrower: destination.1,
            request: request.map(|r| r.id),
            day,
            through,
            priority,
            wage,
            position: request.map_or(placement.position, |r| r.position),
            duty: request.map_or(placement.duty, |r| r.duty),
            interrupted: None,
        }
    }

    /// Keep the borrower's question while the owner reconsiders the listing.
    /// No permission, assessment or diary slot follows a change of squad.
    pub(super) fn after_move(
        data: &mut SimulatorData,
        visit: &LoanVisit,
        market: u32,
        day: NaiveDate,
    ) -> Option<()> {
        let until = visit.interrupted_until(day)?;
        let parent = data.club(visit.owner)?;
        let team = parent.teams.find_team_with_player(visit.player)?;
        if team.id == visit.team {
            return None;
        }
        let p = team.players.find(visit.player)?;
        if p.registration != visit.registration
            || !p.placement_term_available(day)
            || p.release_decision(parent.id, day)
                .is_some_and(|r| !r.approved())
            || p.position() != visit.position
        {
            return None;
        }
        let country = data.country(market)?;
        let borrower = country.club(visit.borrower)?;
        if LoanRefusal::stands(borrower, p.id, visit.owner, day, Some(country))
            || country
                .transfer_market
                .has_active_negotiation_for(p.id, visit.borrower)
        {
            return None;
        }
        let question = Self {
            owner: visit.owner,
            player: visit.player,
            borrower: visit.borrower,
            country: market,
            request: None,
            day,
            through: LoanPipeline::season_end(country, visit.borrower, day),
            priority: 0,
            wage: visit.wage,
            position: visit.position,
            duty: visit.duty,
            interrupted: Some(SquadMove {
                registration: p.registration,
                team: team.id,
                until,
            }),
        };
        let plan = &mut data.club_mut(visit.borrower)?.transfer_plan;
        // A live question on another job still has its place.
        plan.recent_enquiries.retain(|q| !q.same_job(&question));
        plan.recent_enquiries.push(question);
        Some(())
    }

    pub(super) fn interrupted(&self) -> bool {
        self.interrupted.is_some()
    }

    pub(super) fn same_squad(&self, registration: u32, team: u32) -> bool {
        self.interrupted
            .is_none_or(|m| m.registration == registration && m.team == team)
    }

    /// Equally affordable, ungraded players should not appear in the same
    /// order on every scout's list. Keep the choice stable for the week,
    /// independent of iteration order and without consuming a simulation draw.
    pub(crate) fn preference(borrower: u32, player: u32, day: NaiveDate) -> (u16, u32) {
        (
            PerceptionNoise::draw(borrower, player, PerceptionNoise::week(day)),
            player,
        )
    }

    pub(super) fn rank(&self) -> (Reverse<u8>, u32, (u16, u32)) {
        (
            Reverse(self.priority),
            self.wage,
            Self::preference(self.borrower, self.player, self.day),
        )
    }

    fn same_job(&self, q: &Self) -> bool {
        q.player == self.player
            && q.owner == self.owner
            && q.duty == self.duty
            && q.through == self.through
            && q.position == self.position
    }

    /// The request and proactive slates share a week of answers. A
    /// changed offer or newly available minutes can reopen a comparison.
    pub(super) fn repeated(&self, plan: &ClubTransferPlan) -> bool {
        plan.recent_enquiries.iter().any(|q| {
            !q.interrupted()
                && self.day < q.day + Duration::days(7)
                && self.same_job(q)
                && self.wage >= q.wage
                && self.priority <= q.priority
        })
    }

    fn current(&self, plan: &ClubTransferPlan, day: NaiveDate) -> bool {
        self.interrupted.is_none_or(|m| day < m.until)
            && day <= self.day + Duration::days(28)
            && day < self.through
            && self.request.is_none_or(|id| {
                plan.transfer_requests.iter().any(|r| {
                    r.id == id
                        && r.position == self.position
                        && r.duty == self.duty
                        && matches!(
                            r.status,
                            TransferRequestStatus::Pending
                                | TransferRequestStatus::ScoutingActive
                                | TransferRequestStatus::Shortlisted
                        )
                })
            })
            && !plan
                .loan_visits
                .iter()
                .any(|v| v.player == self.player && v.live(day))
    }

    pub(super) fn fits(self, r: PlacementRequest) -> bool {
        (!self.interrupted() || self.position == r.position)
            && r.duty.fits_shirt(r.position, self.position)
            && self.duty == r.duty
    }

    /// The borrower asked for this player in this role. A stale brief,
    /// another owner or an increased wage needs a fresh comparison.
    pub(crate) fn matches_visit(&self, plan: &ClubTransferPlan, visit: &LoanVisit) -> bool {
        self.same_squad(visit.registration, visit.team)
            && self.owner == visit.owner
            && self.player == visit.player
            && self.borrower == visit.borrower
            && self.position == visit.position
            && self.duty == visit.duty
            && visit.wage <= self.wage
            && (0..7).contains(&(visit.invited - self.day).num_days())
            && self.current(plan, visit.invited)
    }

    pub(super) fn commit(self, plan: &mut ClubTransferPlan) {
        if !self.current(plan, self.day) || self.repeated(plan) {
            return;
        }
        if let Some(q) = plan
            .loan_enquiries
            .iter_mut()
            .find(|q| q.request == self.request)
        {
            if q.same_job(&self) && q.wage == self.wage && q.priority == self.priority {
                return;
            }
            *q = self;
        } else {
            plan.loan_enquiries.push(self);
        }
        self.trace(self.day, "asked");
    }

    pub(super) fn collect(data: &mut SimulatorData, day: NaiveDate) -> Enquiries {
        let current: Vec<_> = data
            .continents
            .par_iter_mut()
            .flat_map(|c| c.countries.par_iter_mut())
            .flat_map_iter(|country| {
                let market = country.id;
                country.clubs.iter_mut().flat_map(move |club| {
                    Self::refresh(&mut club.transfer_plan, market, club.id, day)
                        .iter()
                        .copied()
                })
            })
            .collect();
        let mut enquiries = Enquiries::default();
        for q in current {
            enquiries.entry((q.owner, q.player)).or_default().push(q);
        }
        enquiries
    }

    fn refresh(plan: &mut ClubTransferPlan, market: u32, borrower: u32, day: NaiveDate) -> &[Self] {
        // A willing club stays contactable while higher-priority domestic
        // work consumes today's screens. A visit closes this request.
        if !plan.loan_enquiries.is_empty() || !plan.recent_enquiries.is_empty() {
            let mut live = take(&mut plan.recent_enquiries);
            live.retain(|q| day < q.day + Duration::days(7) && q.current(plan, day));
            for q in take(&mut plan.loan_enquiries) {
                if q.current(plan, day) && q.country == market && q.borrower == borrower {
                    live.retain(|old| !q.same_job(old));
                    live.push(q);
                } else {
                    q.trace(day, "expired");
                }
            }
            plan.recent_enquiries = live;
        }
        &plan.recent_enquiries
    }

    pub(super) fn trace(&self, _day: NaiveDate, _state: &str) {
        #[cfg(feature = "career-census")]
        if !self.interrupted() {
            LoanLook::detail(format_args!(
                "enquiry {_day} {} {} {} Foreign {} {:?} {:?} {} {} {_state}",
                self.player,
                self.owner,
                self.borrower,
                self.request.unwrap_or_default(),
                self.position,
                self.duty,
                self.through,
                self.wage
            ));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transfers::tests::kit::TestDate;
    use rustc_hash::FxHashSet;

    #[test]
    fn clubs_disagree_only_when_the_same_work_and_price_leave_a_tie() {
        let day = TestDate::today();
        let question = LoanEnquiry {
            owner: 9,
            borrower: 1,
            country: 3,
            player: 10,
            request: None,
            day,
            through: day + Duration::days(120),
            priority: 60,
            wage: 0,
            position: PlayerPositionType::MidfielderRight,
            duty: TacticalDuty::Attack,
            interrupted: None,
        };
        let mut choices = FxHashSet::default();
        for borrower in 1..=24 {
            let a = LoanEnquiry {
                borrower,
                ..question
            };
            let b = LoanEnquiry { player: 11, ..a };
            let pick = |list: [LoanEnquiry; 2]| {
                list.into_iter()
                    .min_by_key(LoanEnquiry::rank)
                    .unwrap()
                    .player
            };
            let preferred = pick([a, b]);
            assert_eq!(preferred, pick([b, a]));
            choices.insert(preferred);
            assert_eq!(pick([a, LoanEnquiry { wage: 1, ..b }]), a.player);
            assert_eq!(pick([a, LoanEnquiry { priority: 61, ..b }]), b.player);
        }
        assert_eq!(choices.len(), 2);
    }
}
