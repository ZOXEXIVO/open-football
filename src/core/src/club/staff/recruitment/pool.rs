//! Global free-agent staff pool.
//!
//! Coaches who exit a club seat — sacked, contract expired, resigned —
//! are moved here rather than parked on their old club's roster. The
//! manager-market pipeline (`board::manager_market`) shortlists from
//! this pool when a club's seat opens up, mirroring the way the player
//! transfer pipeline reads from `SimulatorData.free_agents`.
//!
//! All entries are bare `Staff` values — same type as a contracted
//! coach. The fact that `contract` is `None` is what marks them as a
//! free agent. Aging, retirement, and reputation decay run via
//! `tick_free_agent_staff_pool`.

use crate::Relations;
use crate::SimulatorData;
use crate::Staff;
use crate::club::staff::StaffPosition;
use crate::utils::DateUtils;
use chrono::NaiveDate;
use log::debug;
use rayon::prelude::*;

/// Hard ceiling on age — coaches retire if they're still unsigned past
/// this birthday. Real-world managers occasionally work into their 70s
/// (Capello, Trapattoni) so we set it generously rather than at 65.
const COACH_RETIREMENT_AGE: u8 = 72;

/// Soft retirement: an unsigned coach over 65 who's been out of a job
/// for this many years gives up and retires. Picks up the post-career
/// fade-out without forcing it on coaches who are actively in demand.
const SOFT_RETIREMENT_YEARS_UNSIGNED: i64 = 3;

/// Per-day decay applied to `job_satisfaction` for unsigned coaches.
/// Long unemployment slowly erodes their negotiating leverage —
/// shortlist scoring reads `job_satisfaction` as a soft proxy for
/// "still wants top jobs", so a decayed coach is more willing to
/// accept lesser appointments.
const JOB_SATISFACTION_DAILY_DECAY: f32 = 0.02;
/// The pool of staff between jobs, and its weekly clock.
///
/// A sacked or expired coach lands here and is drawn from here; the
/// tick ages the pool and harvests anyone who has waited long enough
/// to retire out of it.
pub struct StaffPool;

impl StaffPool {
    /// Date the staff member entered the pool, recorded on first sight.
    /// We don't have a dedicated field on `Staff` for this — instead we
    /// piggyback on the existing `recent_performance.last_evaluation_date`,
    /// which is otherwise unused for unsigned coaches and is already
    /// `Option<NaiveDate>`. Avoids growing the `Staff` struct just for
    /// pool bookkeeping.
    pub(super) fn entry_date(staff: &Staff) -> Option<NaiveDate> {
        staff.recent_performance.last_evaluation_date
    }

    pub(super) fn set_entry_date(staff: &mut Staff, date: NaiveDate) {
        staff.recent_performance.last_evaluation_date = Some(date);
    }

    /// Move a staff member into the pool. Clears their contract and resets
    /// their player-relationship map so the dangling references to their
    /// former squad don't accumulate. Caller is responsible for already
    /// having removed them from their previous team's `StaffCollection`.
    pub fn admit(pool: &mut Vec<Staff>, staff: Staff, today: NaiveDate) {
        pool.push(Self::released(staff, today));
    }

    fn released(mut staff: Staff, today: NaiveDate) -> Staff {
        staff.contract = None;
        // Wipe relations — they refer to the previous squad's player ids
        // which the pool member no longer has any line of sight to.
        staff.relations = Relations::new();
        // Drop fatigue accrued from the last job; a free agent is "rested".
        staff.fatigue = 0.0;
        // Job satisfaction stays — a happy departing coach is more selective
        // than a bitterly-sacked one, which the shortlist scorer reads later.
        Self::set_entry_date(&mut staff, today);
        debug!(
            "Free-agent pool: admitted staff id {} (age {}, satisfaction {:.0})",
            staff.id,
            DateUtils::age(staff.birth_date, today),
            staff.job_satisfaction
        );
        staff
    }

    /// A season boundary releases entire coaching teams. Review large
    /// pools in parallel and preserve pool order for tied manager searches.
    pub fn tick(pool: &mut Vec<Staff>, today: NaiveDate) -> Vec<Staff> {
        if pool.len() < 2048 {
            return pool
                .extract_if(.., |staff| Self::review(staff, today))
                .collect();
        }
        let retiring: Vec<_> = pool
            .par_iter_mut()
            .with_min_len(512)
            .map(|staff| Self::review(staff, today))
            .collect();
        if !retiring.contains(&true) {
            return Vec::new();
        }
        let mut decisions = retiring.into_iter();
        pool.extract_if(.., |_| decisions.next().expect("one review per pool entry"))
            .collect()
    }

    fn review(staff: &mut Staff, today: NaiveDate) -> bool {
        let age = DateUtils::age(staff.birth_date, today);

        if age >= COACH_RETIREMENT_AGE {
            debug!(
                "Free-agent pool: retired staff id {} at age {}",
                staff.id, age
            );
            return true;
        }

        if age >= 65 {
            let years_unsigned = Self::entry_date(staff)
                .map(|d| (today - d).num_days() / 365)
                .unwrap_or(0);
            if years_unsigned >= SOFT_RETIREMENT_YEARS_UNSIGNED {
                debug!(
                    "Free-agent pool: soft-retired staff id {} (age {}, {}y unsigned)",
                    staff.id, age, years_unsigned
                );
                return true;
            }
        }

        staff.job_satisfaction = (staff.job_satisfaction - JOB_SATISFACTION_DAILY_DECAY).max(0.0);

        false
    }

    /// Sweep every team's `StaffCollection` and move fully-expired
    /// non-manager contracts into the pool. The Manager and CaretakerManager
    /// seats are excluded — those flow through the board's sacking /
    /// confirmation pipeline so we don't double-handle them.
    ///
    /// Returns the number of staff moved this tick. Cheap when nothing
    /// expires (the common case): just a contract-date comparison per
    /// staff member, every country walking its own clubs, and the pool
    /// admitting them in world order.
    pub fn harvest_expired(data: &mut SimulatorData, today: NaiveDate) -> usize {
        let harvested: Vec<Staff> = data
            .continents
            .par_iter_mut()
            .flat_map(|continent| continent.countries.par_iter_mut())
            .flat_map_iter(|country| {
                let mut harvested: Vec<Staff> = Vec::new();
                for club in &mut country.clubs {
                    for team in club.teams.iter_mut() {
                        // Snapshot of expiring ids — can't mutate while iterating.
                        let expired_ids: Vec<u32> = team
                            .staffs
                            .iter()
                            .filter(|s| {
                                let Some(c) = &s.contract else {
                                    return false;
                                };
                                // Skip manager-seat handling — the board owns it.
                                if matches!(
                                    c.position,
                                    StaffPosition::Manager | StaffPosition::CaretakerManager
                                ) {
                                    return false;
                                }
                                c.expired < today
                            })
                            .map(|s| s.id)
                            .collect();

                        for id in expired_ids {
                            if let Some(staff) = team.staffs.take_by_id(id) {
                                harvested.push(Self::released(staff, today));
                            }
                        }
                    }
                }
                harvested
            })
            .collect();

        let n = harvested.len();
        data.free_agent_staff.extend(harvested);
        n
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::club::StaffStub;
    use crate::club::staff::{StaffClubContract, StaffStatus};
    use chrono::{Datelike, NaiveDate};

    fn make_staff(id: u32, age: u8, today: NaiveDate) -> Staff {
        let mut staff = StaffStub::build();
        staff.id = id;
        staff.birth_date = NaiveDate::from_ymd_opt(today.year() - age as i32, 1, 1).unwrap();
        staff
    }

    #[test]
    fn admit_clears_contract_and_relations() {
        let today = NaiveDate::from_ymd_opt(2030, 6, 1).unwrap();
        let mut staff = make_staff(1, 50, today);
        staff.contract = Some(StaffClubContract::new(
            100_000,
            today,
            StaffPosition::Manager,
            StaffStatus::Active,
        ));
        staff.fatigue = 70.0;

        let mut pool = Vec::new();
        StaffPool::admit(&mut pool, staff, today);

        assert_eq!(pool.len(), 1);
        assert!(pool[0].contract.is_none());
        assert_eq!(pool[0].fatigue, 0.0);
        assert_eq!(StaffPool::entry_date(&pool[0]), Some(today));
    }

    #[test]
    fn a_large_pool_keeps_the_same_retirement_and_shortlist_order() {
        let today = NaiveDate::from_ymd_opt(2030, 6, 1).unwrap();
        let mut pool: Vec<_> = (0..4096)
            .map(|id| make_staff(id, if id % 511 == 0 { 74 } else { 51 }, today))
            .collect();
        let mut expected = pool.clone();
        let retirees: Vec<_> = expected
            .extract_if(.., |s| StaffPool::review(s, today))
            .collect();
        let actual = StaffPool::tick(&mut pool, today);
        let snapshot = |staff: &[Staff]| {
            staff
                .iter()
                .map(|s| (s.id, s.job_satisfaction))
                .collect::<Vec<_>>()
        };
        assert_eq!(snapshot(&pool), snapshot(&expected));
        assert_eq!(snapshot(&actual), snapshot(&retirees));
        assert!(StaffPool::tick(&mut pool, today).is_empty());
    }

    #[test]
    fn pool_tick_retires_old_coaches() {
        let today = NaiveDate::from_ymd_opt(2030, 6, 1).unwrap();
        let young = make_staff(1, 50, today);
        let old = make_staff(2, 75, today);
        let mut pool = vec![young, old];

        StaffPool::tick(&mut pool, today);

        assert_eq!(pool.len(), 1);
        assert_eq!(pool[0].id, 1);
    }

    #[test]
    fn pool_tick_soft_retires_unemployed_seniors() {
        let today = NaiveDate::from_ymd_opt(2030, 6, 1).unwrap();
        let admit_day = NaiveDate::from_ymd_opt(2026, 6, 1).unwrap(); // 4y ago
        let mut senior = make_staff(1, 67, today);
        StaffPool::set_entry_date(&mut senior, admit_day);
        let mut pool = vec![senior];

        StaffPool::tick(&mut pool, today);

        assert!(pool.is_empty());
    }

    #[test]
    fn pool_tick_decays_job_satisfaction() {
        let today = NaiveDate::from_ymd_opt(2030, 6, 1).unwrap();
        let mut staff = make_staff(1, 45, today);
        staff.job_satisfaction = 50.0;
        let mut pool = vec![staff];

        StaffPool::tick(&mut pool, today);

        assert!(pool[0].job_satisfaction < 50.0);
        assert!(pool[0].job_satisfaction > 49.9);
    }
}
