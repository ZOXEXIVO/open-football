use super::{AcademyCallUpMode, ClubAcademy};
use crate::club::player::calculators::FreeAgentReleaseReason;
use crate::club::staff::perception::PotentialEstimator;
use crate::{Player, PlayerClubContract, PlayerStatusType};
use chrono::{Datelike, NaiveDate};
use log::debug;
use std::cmp::Reverse;

impl ClubAcademy {
    /// Graduate up to `count` academy players into the youth-team
    /// pathway. Selection is over the *eligible* pool only — old enough,
    /// healthy, not exhausted (see [`ClubAcademy::is_graduation_eligible`])
    /// — and readiness merely ranks who goes first when capacity is
    /// limited. There is deliberately no quality cut-off: a fit, age-eligible
    /// prospect graduates even at low current ability, because "ready for
    /// youth football" is about the pathway, not first-team quality.
    pub fn graduate_to_youth(&mut self, date: NaiveDate, count: usize) -> Vec<Player> {
        self.call_up(date, count, AcademyCallUpMode::Scheduled, |_| true)
    }

    /// Shared body behind every academy → youth-team move. `mode` picks
    /// the age floor and the ranking scale; everything downstream of the
    /// selection — the youth contract, the graduate counter, the
    /// last-graduation stamp — is identical, because from the club's
    /// side an emergency call-up *is* a graduation, just an early one.
    fn call_up(
        &mut self,
        date: NaiveDate,
        count: usize,
        mode: AcademyCallUpMode,
        fits: impl Fn(&Player) -> bool,
    ) -> Vec<Player> {
        if count == 0 {
            return Vec::new();
        }

        let mut candidates: Vec<_> = self
            .players
            .players
            .iter()
            .filter(|p| fits(p) && self.is_call_up_eligible(p, date, mode))
            .map(|p| {
                (
                    p.id,
                    self.readiness_for(p, date, mode),
                    date.years_since(p.birth_date).unwrap_or_default(),
                    // Assessed ceiling — the staff's belief breaks the
                    // tie, never the hidden biological PA.
                    PotentialEstimator::observable_ceiling(p, date),
                    p.player_attributes.current_ability,
                )
            })
            .collect();

        // Rank: readiness desc, then age desc, then assessed potential
        // desc, then CA desc. Elite prospects naturally sort to the top
        // (high readiness + believed ceiling) without excluding
        // ordinary, ready teenagers below them.
        candidates.sort_by(|a, b| {
            b.1.cmp(&a.1)
                .then(b.2.cmp(&a.2))
                .then(b.3.cmp(&a.3))
                .then(b.4.cmp(&a.4))
        });
        candidates.truncate(count);

        let mut graduated = Vec::new();
        for (player_id, _, age, _, _) in candidates {
            if let Some(mut player) = self.players.take_player(&player_id) {
                let expiration =
                    NaiveDate::from_ymd_opt(date.year() + 3, date.month(), date.day().min(28))
                        .unwrap_or(date);
                let salary = GraduationSalary::for_ca(player.player_attributes.current_ability);
                player.contract = Some(PlayerClubContract::new_youth(salary, expiration));

                debug!(
                    "academy {} -> youth: {} (CA={}, age={})",
                    match mode {
                        AcademyCallUpMode::Scheduled => "graduation",
                        AcademyCallUpMode::Emergency => "emergency call-up",
                    },
                    player.full_name,
                    player.player_attributes.current_ability,
                    age
                );
                graduated.push(player);
            }
        }

        self.graduates_produced += graduated.len() as u16;
        if !graduated.is_empty() {
            self.last_graduation_year = Some(date.year());
        }
        graduated
    }

    /// Graduate academy players at or above `min_age` into the youth
    /// pathway, bypassing the normal readiness-ranked, throughput-capped
    /// selection. These prospects are within a year of the academy's
    /// 18-year-old age-out release (`release_aged_out_players`); a 17-year-
    /// old belongs in the senior youth setup, not the kids' academy. Moving
    /// them to a youth team gives them a real development window — youth
    /// minutes or a development loan — instead of being released unused.
    ///
    /// Bounded by `max_count` — the caller passes the room left under the
    /// youth soft-max. This net used to be uncapped and ran AFTER the
    /// capped normal round, so a full youth team still absorbed the whole
    /// 17-year-old cohort every July and the soft-max meant nothing. The
    /// overdue prospects who don't fit stay in the academy and are
    /// released at 18 — the ordinary fate of most real academy players —
    /// with readiness ranking deciding who gets the remaining slots.
    pub fn graduate_age_overdue(
        &mut self,
        date: NaiveDate,
        min_age: u8,
        max_count: usize,
    ) -> Vec<Player> {
        if max_count == 0 {
            return Vec::new();
        }
        let mut overdue: Vec<(u32, i16)> = self
            .players
            .players
            .iter()
            .filter(|p| {
                date.years_since(p.birth_date)
                    .is_some_and(|age| age >= u32::from(min_age))
            })
            .map(|p| (p.id, self.pathway_readiness_score(p, date)))
            .collect();
        overdue.sort_by_key(|o| Reverse(o.1));
        overdue.truncate(max_count);
        let ids: Vec<u32> = overdue.into_iter().map(|(id, _)| id).collect();

        let mut graduated = Vec::with_capacity(ids.len());
        for id in ids {
            if let Some(mut player) = self.players.take_player(&id) {
                let expiration =
                    NaiveDate::from_ymd_opt(date.year() + 3, date.month(), date.day().min(28))
                        .unwrap_or(date);
                let salary = GraduationSalary::for_ca(player.player_attributes.current_ability);
                player.contract = Some(PlayerClubContract::new_youth(salary, expiration));
                graduated.push(player);
            }
        }

        self.graduates_produced += graduated.len() as u16;
        if !graduated.is_empty() {
            self.last_graduation_year = Some(date.year());
        }
        graduated
    }

    /// Below eleven registered players a youth squad can also call up outfielders.
    pub const EMERGENCY_YOUTH_SIZE: usize = 11;

    /// What the emergency tops a short squad back up to: the eleven plus
    /// three substitutes. Deliberately not a full squad — the rescue
    /// exists to get a team on the pitch, and growing that eleven into a
    /// real age group is the seasonal graduation round's job.
    pub const EMERGENCY_YOUTH_TARGET: usize = 14;

    /// Youngest age the academy will hand up when the youth squad
    /// cannot field a team. Fifteen is the ordinary floor; a club short
    /// of bodies plays its under-15s, as clubs actually do, rather than
    /// forfeiting for a year while a full academy trains next door.
    pub const EMERGENCY_CALL_UP_AGE: u8 = 14;

    /// How many prospects the academy can hand over today without
    /// emptying itself.
    ///
    /// The bound is not a taste judgement: [`ClubAcademy::
    /// ensure_minimum_players`] bootstraps a whole replacement year
    /// group in a single day once the roster falls under half its target
    /// floor. Draining past that point turns every emergency into a
    /// player-minting pump — the academy hands up fourteen, invents
    /// fourteen more overnight, and the world's population climbs with
    /// each short squad. Stopping at the bootstrap line means the losses
    /// come back through the two-a-month trialist trickle instead, which
    /// is a recruitment rhythm rather than a source.
    pub fn call_up_capacity(&self) -> usize {
        let floor = self.settings.players_count_range.start as usize;
        // `ensure_minimum_players` bootstraps while `current * 2 < floor`,
        // so the last safe roster size is `ceil(floor / 2)`.
        let bootstrap_line = floor.div_ceil(2);
        self.players.players.len().saturating_sub(bootstrap_line)
    }

    /// The academy's emergency budget for `date` — how many prospects it
    /// will release into short youth squads this month, across all of
    /// them. Zero once it has already answered an emergency this month:
    /// the check runs weekly, and without the stamp four consecutive
    /// Mondays would drain the same academy four times.
    pub fn emergency_allowance(&self, date: NaiveDate) -> usize {
        let answered_this_month = self
            .last_emergency_call_up
            .is_some_and(|d| d.year() == date.year() && d.month() == date.month());
        if answered_this_month {
            return 0;
        }
        self.call_up_capacity()
    }

    /// Hand up to `count` prospects from the academy into a youth squad
    /// that cannot field a team, over the age-14 emergency floor and
    /// ranked by the same readiness score the seasonal round uses. Never
    /// takes more than [`ClubAcademy::call_up_capacity`] regardless of
    /// what the caller asks for.
    pub fn emergency_call_up(&mut self, date: NaiveDate, count: usize) -> Vec<Player> {
        let count = count.min(self.call_up_capacity());
        self.call_up(date, count, AcademyCallUpMode::Emergency, |_| true)
    }

    pub(crate) fn emergency_goalkeeper(&mut self, date: NaiveDate) -> Option<Player> {
        let count = self.call_up_capacity().min(1);
        self.call_up(date, count, AcademyCallUpMode::Emergency, |p| {
            p.positions.is_goalkeeper()
        })
        .pop()
    }

    /// Record that the academy answered an emergency today, closing the
    /// budget until next month.
    pub fn record_emergency_call_up(&mut self, date: NaiveDate) {
        self.last_emergency_call_up = Some(date);
    }

    /// Prospects the academy could hand up under the emergency floor
    /// right now, paired with their readiness score. Mirrors
    /// [`ClubAcademy::graduation_candidates`] for the emergency mode so
    /// the UI and tests can read the pool without running the call-up.
    pub fn emergency_candidates(&self, date: NaiveDate) -> Vec<(u32, i16)> {
        self.players
            .players
            .iter()
            .filter(|p| self.is_call_up_eligible(p, date, AcademyCallUpMode::Emergency))
            .map(|p| {
                (
                    p.id,
                    self.readiness_for(p, date, AcademyCallUpMode::Emergency),
                )
            })
            .collect()
    }

    /// Number of additional "elite overshoot" graduates the academy is
    /// willing to push into the U18 even after the normal target has
    /// been filled. Returns 0 if no elite prospect exists.
    pub fn elite_overshoot_count(&self, date: NaiveDate) -> usize {
        let threshold = self.pathway_policy.readiness_threshold + 8;
        let elite_pa = self.tuning.elite_pa_threshold;
        self.players
            .players
            .iter()
            .filter(|p| {
                self.is_graduation_eligible(p, date)
                    && PotentialEstimator::observable_ceiling(p, date) >= elite_pa
                    && self.pathway_readiness_score(p, date) >= threshold
            })
            .count()
            .min(2)
    }

    /// Youth-team soft maximum every graduation path must respect — the
    /// readiness-ranked normal round, the elite overshoot AND the
    /// age-overdue safety net. One constant so no path can quietly
    /// bypass the cap again.
    pub const SOFT_MAX_YOUTH_SIZE: usize = 30;

    /// Recommended normal graduation count for the resident youth team.
    ///
    /// Sized against demographic replacement, not raw throughput: a
    /// senior game that retires ~2-3 players per club per season only
    /// absorbs a handful of new professionals per club per season. The
    /// previous 5/8/12 ladder shipped 3-4× that and — combined with the
    /// age-overdue net below and prospect release protection — grew the
    /// world's roster population ~65% in ten years. Prospects who miss
    /// the cut still get their chance via the age-overdue net while
    /// room exists; the rest are released by the academy at 18 into the
    /// free-agent pool, which is exactly what happens to the large
    /// majority of real academy intakes.
    ///   * minimum   3  (graduate all eligible if fewer than 3 exist)
    ///   * preferred 5
    ///   * maximum   8
    ///
    /// always capped by the room left under the youth soft-max of 30.
    pub fn recommended_graduates(&self, youth_count: usize, eligible_count: usize) -> usize {
        const MIN: usize = 3;
        const PREFERRED: usize = 5;
        const MAX: usize = 8;

        let room = Self::SOFT_MAX_YOUTH_SIZE.saturating_sub(youth_count);
        eligible_count
            .min(PREFERRED)
            .max(eligible_count.min(MIN))
            .min(MAX)
            .min(room)
    }

    /// Hard ceiling on graduates this round when there are elite
    /// prospects on the books. Caps total team size at the soft max
    /// (30).
    pub fn graduation_ceiling(
        &self,
        youth_count: usize,
        normal_graduates: usize,
        elite_overshoot: usize,
    ) -> usize {
        let proposed = normal_graduates + elite_overshoot;
        let max_room = Self::SOFT_MAX_YOUTH_SIZE.saturating_sub(youth_count);
        proposed.min(max_room)
    }

    /// Players whose 18th birthday means they're no longer eligible for
    /// the academy. Returns the removed players (already detached from
    /// the academy) so the caller can route them through the free-agent
    /// pipeline. Previously these players were silently dropped — we
    /// now surface them so an aged-out 18-year-old can still find a
    /// senior club instead of disappearing from the simulation.
    pub fn release_aged_out_players(&mut self, date: NaiveDate) -> Vec<Player> {
        let to_release: Vec<u32> = self
            .players
            .players
            .iter()
            .filter(|p| date.years_since(p.birth_date).is_some_and(|age| age >= 18))
            .map(|p| p.id)
            .collect();

        let mut released = Vec::with_capacity(to_release.len());
        for id in to_release {
            if let Some(mut player) = self.players.take_player(&id) {
                // Stamp release state so the global free-agent pool
                // treats the player like any other contract-cleared,
                // Frt-flagged senior. Without this the player would
                // simply vanish from the world. The explicit reason keeps
                // an aged-out academy exit distinct from a senior mutual
                // termination in any history line that reads it.
                player.contract = None;
                player.statuses.add(date, PlayerStatusType::Frt);
                player.set_release_reason(FreeAgentReleaseReason::AcademyAgedOut);
                released.push(player);
            }
        }
        released
    }

    /// Backwards-compatible wrapper that returns the count rather than
    /// the released players. Existing callers that don't yet know what
    /// to do with the released roster keep working; the new
    /// `release_aged_out_players` should be preferred.
    pub fn release_aged_out(&mut self, date: NaiveDate) -> usize {
        self.release_aged_out_players(date).len()
    }
}

/// Salary band for a freshly-graduated academy player. The ladder is a
/// CA → annual-wage lookup, wrapped in a struct so the rest of the
/// graduation pipeline always goes through one named entry point
/// rather than a free helper.
pub struct GraduationSalary;

impl GraduationSalary {
    pub fn for_ca(current_ability: u8) -> u32 {
        match current_ability {
            0..=60 => 2_000,
            61..=80 => 5_000,
            81..=100 => 10_000,
            101..=120 => 20_000,
            121..=150 => 40_000,
            _ => 60_000,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Person;

    /// Build a graduation-test prospect with explicit CA/PA, attitude and
    /// condition so the readiness outcome is deterministic. Mirrors the
    /// `academy_prospect` helper in `academy.rs`'s tests.
    fn prospect(
        age: u8,
        ca: u8,
        pa: u8,
        personality: f32,
        condition: i16,
        today: NaiveDate,
    ) -> Player {
        use crate::{PeopleNameGeneratorData, PlayerGenerator, PlayerPositionType};
        let names = PeopleNameGeneratorData {
            first_names: vec!["Test".into()],
            last_names: vec!["Prospect".into()],
            nicknames: vec![],
        };
        let mut player =
            PlayerGenerator::generate(1, today, PlayerPositionType::MidfielderCenter, 10, &names);
        player.player_attributes.current_ability = ca;
        player.player_attributes.potential_ability = pa;
        player.attributes.professionalism = personality;
        player.attributes.ambition = personality;
        player.skills.mental.determination = personality;
        player.skills.mental.work_rate = personality;
        player.player_attributes.condition = condition;
        player.player_attributes.jadedness = 0;
        player.player_attributes.injury_proneness = 5;
        player.birth_date = NaiveDate::from_ymd_opt(today.year() - age as i32, 6, 15).unwrap();
        player
    }

    #[test]
    fn graduation_preserves_development_shares() {
        let date = NaiveDate::from_ymd_opt(2025, 7, 15).unwrap();
        let mut academy = ClubAcademy::new(8);
        let mut player = prospect(17, 64, 170, 12., 8200, date);
        player.begin_development(date);
        let balance = player.development.remaining().unwrap();
        academy.players.add(player);
        let mut graduate = academy.graduate_to_youth(date, 1).pop().unwrap();
        graduate.seed_development(date.succ_opt().unwrap());
        assert_eq!(graduate.development.remaining(), Some(balance));
    }

    #[test]
    fn graduation_produces_preferred_count_when_candidates_exist() {
        let date = NaiveDate::from_ymd_opt(2025, 7, 15).unwrap();
        let mut academy = ClubAcademy::new(8);
        // Seven fit, age-eligible teenagers of mostly modest ability.
        for (age, ca, pa) in [
            (15u8, 48u8, 60u8),
            (15, 52, 70),
            (16, 55, 75),
            (16, 60, 90),
            (17, 50, 58),
            (17, 64, 110),
            (16, 47, 62),
        ] {
            academy.players.add(prospect(age, ca, pa, 9.0, 8200, date));
        }
        let eligible = academy.graduation_candidates(date).len();
        assert_eq!(eligible, 7, "all seven teens are eligible");
        // Youth team nearly empty → ample room; preferred throughput is 5.
        let count = academy.recommended_graduates(10, eligible);
        assert_eq!(count, 5, "preferred seasonal throughput is 5, got {count}");
        let graduated = academy.graduate_to_youth(date, count);
        assert_eq!(
            graduated.len(),
            5,
            "five academy players graduate: {}",
            graduated.len()
        );
    }

    #[test]
    fn graduation_does_not_require_high_ca() {
        let date = NaiveDate::from_ymd_opt(2025, 7, 15).unwrap();
        let mut academy = ClubAcademy::new(8);
        // Deliberately low CA, but fit and old enough.
        academy.players.add(prospect(16, 45, 55, 8.0, 8000, date));
        academy.players.add(prospect(17, 48, 52, 7.0, 8200, date));
        academy.players.add(prospect(15, 50, 60, 9.0, 8100, date));

        let graduated = academy.graduate_to_youth(date, 5);
        assert_eq!(graduated.len(), 3, "low-CA but eligible teens all graduate");
        assert!(
            graduated
                .iter()
                .all(|p| p.player_attributes.current_ability < 60),
            "graduates are genuinely low-CA"
        );
    }

    #[test]
    fn graduation_respects_youth_soft_max() {
        let academy = ClubAcademy::new(8);
        // 8 eligible candidates but the youth team is nearly full (28/30):
        // only 2 slots of room, so recommended + ceiling both cap at 2.
        let normal = academy.recommended_graduates(28, 8);
        assert_eq!(normal, 2, "room under the soft-max caps the normal count");
        let capped = academy.graduation_ceiling(28, normal, 2);
        assert_eq!(capped, 2, "ceiling never exceeds the youth soft-max room");
        // A full youth team → zero graduates regardless of the pool.
        assert_eq!(academy.recommended_graduates(30, 8), 0);
    }

    #[test]
    fn graduate_to_youth_prioritizes_elite_but_includes_normal_players() {
        let date = NaiveDate::from_ymd_opt(2025, 7, 15).unwrap();
        let mut academy = ClubAcademy::new(8);
        let elite = prospect(17, 88, 170, 17.0, 9000, date);
        let elite_id = elite.id;
        academy.players.add(elite);
        // A handful of ordinary, fit, age-eligible teens.
        let mut normal_ids = Vec::new();
        for (age, ca, pa) in [(16u8, 52u8, 64u8), (15, 48, 58), (16, 55, 72)] {
            let p = prospect(age, ca, pa, 8.0, 8200, date);
            normal_ids.push(p.id);
            academy.players.add(p);
        }

        let graduated = academy.graduate_to_youth(date, 3);
        assert_eq!(graduated.len(), 3);
        assert_eq!(graduated[0].id, elite_id, "elite prospect ranks first");
        assert!(
            graduated.iter().any(|p| normal_ids.contains(&p.id)),
            "ordinary teens are still included, not excluded by the elite"
        );
    }

    #[test]
    fn recommended_graduates_targets_seasonal_throughput() {
        let academy = ClubAcademy::new(8);
        // Plenty eligible, empty youth → preferred 5.
        assert_eq!(academy.recommended_graduates(0, 20), 5);
        // Fewer than the floor eligible → graduate all of them.
        assert_eq!(academy.recommended_graduates(0, 2), 2);
        // More than preferred eligible still caps at preferred.
        assert_eq!(academy.recommended_graduates(0, 6), 5);
        // Room under the soft-max caps the count.
        assert_eq!(academy.recommended_graduates(27, 20), 3);
    }

    #[test]
    fn graduation_ceiling_respects_soft_max() {
        let academy = ClubAcademy::new(8);
        // soft_max = 30; current = 28; normal = 8, elite = 2 → caps at 2.
        assert_eq!(academy.graduation_ceiling(28, 8, 2), 2);
        // Plenty of room: clean pass-through.
        assert_eq!(academy.graduation_ceiling(10, 5, 1), 6);
    }

    #[test]
    fn age_overdue_prospects_graduate_before_aging_out() {
        // A loan-ready-age (17) prospect who never made the readiness-ranked
        // cut must still leave the academy for the youth setup, where the
        // squad-utilization surplus pass can send him out on a development
        // loan — instead of waiting in the academy to be released at 18
        // without ever having played senior football. A younger prospect
        // still belongs in the academy and stays.
        let date = NaiveDate::from_ymd_opt(2025, 7, 15).unwrap();
        let mut academy = ClubAcademy::new(8);
        let overdue = prospect(17, 60, 110, 9.0, 8500, date);
        let overdue_id = overdue.id;
        academy.players.add(overdue);
        let young = prospect(15, 60, 110, 9.0, 8500, date);
        let young_id = young.id;
        academy.players.add(young);

        let graduated = academy.graduate_age_overdue(date, 17, usize::MAX);

        assert_eq!(graduated.len(), 1, "only the 17-year-old is pulled up");
        assert_eq!(graduated[0].id, overdue_id);
        assert!(
            graduated[0].contract.is_some(),
            "the age-overdue prospect graduates on a youth contract"
        );
        assert!(
            academy.players.players.iter().any(|p| p.id == young_id),
            "the younger prospect stays in the academy"
        );
        assert!(
            !academy.players.players.iter().any(|p| p.id == overdue_id),
            "the age-overdue prospect has left the academy"
        );
    }

    #[test]
    fn age_overdue_net_respects_room_and_ranks_by_readiness() {
        // Two overdue 17-year-olds but room for only one: the readier
        // prospect takes the slot; the other stays in the academy for the
        // 18-year-old age-out release — a full youth squad no longer
        // absorbs the whole overdue cohort.
        let date = NaiveDate::from_ymd_opt(2025, 7, 15).unwrap();
        let mut academy = ClubAcademy::new(8);
        let strong = prospect(17, 70, 130, 16.0, 9000, date);
        let strong_id = strong.id;
        academy.players.add(strong);
        let weak = prospect(17, 45, 50, 6.0, 7600, date);
        let weak_id = weak.id;
        academy.players.add(weak);

        let graduated = academy.graduate_age_overdue(date, 17, 1);
        assert_eq!(graduated.len(), 1, "room bounds the overdue net");
        assert_eq!(graduated[0].id, strong_id, "readiness ranks the slot");
        assert!(
            academy.players.players.iter().any(|p| p.id == weak_id),
            "the prospect who missed the cut stays for the age-out release"
        );

        // No room at all → nobody is pulled up.
        assert!(academy.graduate_age_overdue(date, 17, 0).is_empty());
    }

    #[test]
    fn emergency_call_up_reaches_fourteen_year_olds() {
        // A 14-year-old is invisible to the seasonal round (the tier-4
        // policy graduates at 15) but is exactly who a club promotes
        // when its U18 cannot field a team.
        let date = NaiveDate::from_ymd_opt(2025, 9, 1).unwrap();
        let mut academy = ClubAcademy::new(8); // tier 4 → min_graduation_age 15
        assert_eq!(
            academy.pathway_policy.min_graduation_age, 15,
            "test premise"
        );
        for _ in 0..30 {
            academy.players.add(prospect(14, 55, 90, 10.0, 8500, date));
        }

        assert!(
            academy.graduation_candidates(date).is_empty(),
            "the seasonal round must still not see a 14-year-old"
        );
        assert_eq!(
            academy.emergency_candidates(date).len(),
            30,
            "the emergency floor reaches the whole year group"
        );
        let called = academy.emergency_call_up(date, 6);
        assert_eq!(called.len(), 6);
        assert!(
            called.iter().all(|p| p.contract.is_some()),
            "an emergency call-up still signs a youth contract"
        );
    }

    #[test]
    fn emergency_call_up_never_drains_past_the_bootstrap_line() {
        // The academy backfill mints a whole replacement year group in a
        // day once the roster falls under half its floor. The call-up
        // must stop above that line or every emergency becomes a pump.
        let date = NaiveDate::from_ymd_opt(2025, 9, 1).unwrap();
        let mut academy = ClubAcademy::new(8);
        let floor = academy.settings.players_count_range.start as usize;
        for _ in 0..20 {
            academy.players.add(prospect(15, 55, 90, 10.0, 8500, date));
        }

        let capacity = academy.call_up_capacity();
        assert_eq!(capacity, 20 - floor.div_ceil(2));
        let called = academy.emergency_call_up(date, 99);
        assert_eq!(called.len(), capacity, "capacity bounds an unbounded ask");
        assert!(
            academy.players.players.len() * 2 >= floor,
            "roster must stay above the backfill's bootstrap line"
        );
        assert_eq!(
            academy.call_up_capacity(),
            0,
            "a drained academy offers nothing further"
        );
    }

    #[test]
    fn emergency_allowance_is_once_a_month() {
        // The club checks weekly; the academy answers monthly.
        let date = NaiveDate::from_ymd_opt(2025, 9, 1).unwrap();
        let mut academy = ClubAcademy::new(8);
        for _ in 0..40 {
            academy.players.add(prospect(15, 55, 90, 10.0, 8500, date));
        }

        assert!(academy.emergency_allowance(date) > 0);
        academy.record_emergency_call_up(date);
        assert_eq!(academy.emergency_allowance(date), 0, "same day");
        let next_monday = NaiveDate::from_ymd_opt(2025, 9, 8).unwrap();
        assert_eq!(
            academy.emergency_allowance(next_monday),
            0,
            "still the same month"
        );
        let next_month = NaiveDate::from_ymd_opt(2025, 10, 6).unwrap();
        assert!(
            academy.emergency_allowance(next_month) > 0,
            "the budget reopens the following month"
        );
    }

    #[test]
    fn emergency_call_up_respects_welfare_but_not_age() {
        // Only the age floor moves: an injured or exhausted boy is no
        // more available in an emergency than he was in July.
        let date = NaiveDate::from_ymd_opt(2025, 9, 1).unwrap();
        let mut academy = ClubAcademy::new(8);

        let mut injured = prospect(14, 60, 100, 10.0, 8500, date);
        injured.player_attributes.is_injured = true;
        academy.players.add(injured);

        let mut exhausted = prospect(14, 60, 100, 10.0, 8500, date);
        exhausted.player_attributes.jadedness = 8000;
        academy.players.add(exhausted);

        let mut too_young = prospect(13, 60, 100, 10.0, 8500, date);
        too_young.player_attributes.jadedness = 0;
        academy.players.add(too_young);

        let fit = prospect(14, 60, 100, 10.0, 8500, date);
        let fit_id = fit.id;
        academy.players.add(fit);

        let candidates = academy.emergency_candidates(date);
        assert_eq!(candidates.len(), 1, "only the fit 14-year-old is available");
        assert_eq!(candidates[0].0, fit_id);
        assert!(
            candidates[0].1 > 0,
            "an emergency ranks 14-year-olds instead of hard-zeroing them: {}",
            candidates[0].1
        );
    }

    #[test]
    fn emergency_call_up_ranks_the_readiest_first() {
        // The rescue is early, not arbitrary — the readiest of the year
        // group still goes up first.
        let date = NaiveDate::from_ymd_opt(2025, 9, 1).unwrap();
        let mut academy = ClubAcademy::new(8);
        let ready = prospect(15, 75, 140, 16.0, 9200, date);
        let ready_id = ready.id;
        academy.players.add(ready);
        for _ in 0..20 {
            academy.players.add(prospect(14, 45, 55, 6.0, 7200, date));
        }

        let called = academy.emergency_call_up(date, 3);
        assert_eq!(called.len(), 3);
        assert_eq!(called[0].id, ready_id, "readiness still ranks the call-up");
    }

    #[test]
    fn aged_out_release_clears_contract_and_stamps_frt() {
        use crate::{PeopleNameGeneratorData, PlayerGenerator, PlayerPositionType};
        let names = PeopleNameGeneratorData {
            first_names: vec!["Old".into()],
            last_names: vec!["Prospect".into()],
            nicknames: vec![],
        };
        let date = NaiveDate::from_ymd_opt(2026, 7, 1).unwrap();
        let mut player =
            PlayerGenerator::generate(1, date, PlayerPositionType::MidfielderCenter, 10, &names);
        // Force the player to be 18 today so the age filter fires.
        player.birth_date = NaiveDate::from_ymd_opt(2008, 6, 1).unwrap();
        assert!(player.age(date) >= 18, "test setup: player must be 18+");
        // Pre-condition: player has a youth contract from the generator.
        assert!(player.contract.is_some(), "test setup expects a contract");

        let mut academy = ClubAcademy::new(8);
        academy.players.add(player);

        let released = academy.release_aged_out_players(date);
        assert_eq!(released.len(), 1, "aged-out player must be released");
        let p = &released[0];
        assert!(
            p.contract.is_none(),
            "released player must have no contract"
        );
        assert!(
            p.statuses.has(PlayerStatusType::Frt),
            "released player must carry Frt status for free-agent discovery"
        );
        // The exit must be tagged as an academy age-out — never collapsed
        // into a generic mutual termination — so the transfer-history line
        // reads as a youth release.
        assert_eq!(
            p.release_reason(),
            Some(FreeAgentReleaseReason::AcademyAgedOut),
            "aged-out academy player must carry the AcademyAgedOut reason"
        );
        assert_eq!(
            FreeAgentReleaseReason::AcademyAgedOut.history_reason(),
            "dec_reason_released_academy"
        );
        // And they're no longer in the academy.
        assert!(
            academy.players.players.is_empty(),
            "academy must drop the released player"
        );
    }
}
