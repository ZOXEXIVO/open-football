use crate::club::staff::perception::AbilityEstimator;
use crate::country::CountryRegulations;
use crate::transfers::pipeline::RecruitmentHorizon;
use crate::{Club, Person, PlayerFieldPositionGroup, TeamType};
use chrono::NaiveDate;

/// The registration rules a buying club is bound by, in the shape the buy
/// side needs them: what the league allows and whose passport is domestic.
///
/// Carried as its own small struct rather than a `&Country` because the
/// snapshot is built inside per-club loops that already hold the country by
/// shared reference and would otherwise have to re-borrow it per group.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct SquadRegistrationLimits {
    pub club_country_id: u32,
    /// Registered foreigners the league permits, `None` where it runs no
    /// quota. Mirrors [`CountryRegulations::foreign_player_limit`].
    pub foreign_player_limit: Option<u8>,
}

impl SquadRegistrationLimits {
    pub fn new(club_country_id: u32, regulations: &CountryRegulations) -> Self {
        SquadRegistrationLimits {
            club_country_id,
            foreign_player_limit: regulations.foreign_player_limit,
        }
    }

    /// This club's quota position, counted once.
    pub fn count(&self, club: &Club) -> ForeignSlotCount {
        ForeignSlotCount {
            free: self.foreign_player_limit.map(|limit| {
                let foreigners = club
                    .teams
                    .iter()
                    .find(|t| t.team_type == TeamType::Main)
                    .map(|team| {
                        team.players
                            .iter()
                            .filter(|p| !p.is_on_loan() && p.country_id != self.club_country_id)
                            .count()
                    })
                    .unwrap_or(0);
                limit as i32 - foreigners as i32
            }),
            club_country_id: self.club_country_id,
        }
    }
}

/// How much room a club has left under its league's foreigner quota.
///
/// Split out of [`SquadFitSnapshot`] because the quota is a SQUAD fact and
/// the fit snapshot is a per-position-group one: the free-agent paths ask
/// the registration question without ever building a fit snapshot, and
/// building four of them per club per tick to answer it would be waste.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct ForeignSlotCount {
    /// Registered-foreigner slots still free in the main squad, or `None`
    /// where the country runs no quota.
    free: Option<i32>,
    club_country_id: u32,
}

impl ForeignSlotCount {
    /// Slots left, or `None` where there is no quota. Diagnostics and the
    /// snapshot builder; gates should ask [`Self::would_block`].
    pub fn free(&self) -> Option<i32> {
        self.free
    }

    /// Would signing a player with this passport leave the squad
    /// unregistrable? True only when the club is ALREADY at or over its
    /// quota and the candidate would take another slot — a club with one
    /// slot left may spend it, and a domestic signing is always free.
    pub fn would_block(&self, candidate_country_id: u32) -> bool {
        if candidate_country_id == 0 || candidate_country_id == self.club_country_id {
            return false;
        }
        matches!(self.free, Some(free) if free <= 0)
    }
}

/// Buy-side mirror of the club's own surplus machinery.
///
/// The country listing sweep sells players who sit "well below squad
/// average" ([`crate::ReputationLevel::surplus_quality_gap`]) and the
/// weekly rebalance demotes/loan-lists players ranked beyond the
/// main-team depth cap ([`PlayerFieldPositionGroup::main_depth_cap`]).
/// A buying decision that ignores those two rules produces the churn
/// this snapshot exists to stop: the club signs a player, the signing
/// plan's patience runs out, and the very same maths lists him for
/// sale. Recruitment therefore projects the candidate into the squad
/// FIRST — with the scout's assessed numbers, never the hidden CA —
/// and walks away from anyone who would land as surplus on arrival.
///
/// Precomputed per (club, position group); `Copy` so the pure
/// recruitment evaluators can carry it in their context structs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct SquadFitSnapshot {
    /// Main-squad average current ability — the listing sweep's yardstick.
    pub squad_avg_ability: u8,
    /// Wealth-scaled surplus gap under that average (see
    /// [`crate::ReputationLevel::surplus_quality_gap`]).
    pub quality_gap: i16,
    /// Main-team headcount at the candidate's position group.
    pub group_size: usize,
    /// Weekly-rebalance depth cap for the group.
    pub group_cap: usize,
    /// Ability of the cap-th best player in the group (0 when the group
    /// is smaller than the cap). A candidate strictly below this bar in
    /// a full group would rank outside the cap and be demoted within
    /// weeks of arriving.
    pub group_cap_bar: u8,
    /// The club already holds its fill of development-band prospects at
    /// this position group (counted across EVERY team, not just the
    /// main roster). When true, the promising-youth exemption below no
    /// longer applies: a high-ceiling teenager still lands as surplus
    /// when the club's prospect desk at his position is full. Keepers
    /// bind first (one plays; two groomed young keepers is already a
    /// generous succession pool) — this is what stops the elite-club
    /// loop of re-buying a teenage keeper every window while the last
    /// three sit in a league-less U20.
    pub prospect_desk_full: bool,
    /// Registered-foreigner slots still free in the main squad, or `None`
    /// where the country runs no quota.
    ///
    /// Real clubs count their foreigner slots BEFORE they bid. The
    /// simulation did not: it bought the fifteenth foreigner into a
    /// fourteen-slot league, the registration pass omitted him, and the
    /// surplus machinery then listed a marquee signing four months after he
    /// arrived. The fix is not to loosen the registration rule — it is to
    /// not make the signing.
    pub foreign_slots_free: Option<i32>,
    /// The buying club's own country. A candidate carrying this passport
    /// never consumes a foreign slot.
    pub club_country_id: u32,
}

impl SquadFitSnapshot {
    /// Development-band age ceiling — mirrors the DevelopmentSigning
    /// request band (16, 21).
    const PROSPECT_BAND_AGE_MAX: u8 = 21;

    /// How many development-band prospects a club plausibly grooms per
    /// group before one more is warehouse stock, not a pipeline. Outfield
    /// numbers are deliberately roomy (big clubs really do hold six-plus
    /// young defenders); the keeper number is the binding one.
    fn prospect_stock_allowance(group: PlayerFieldPositionGroup) -> usize {
        match group {
            PlayerFieldPositionGroup::Goalkeeper => 2,
            PlayerFieldPositionGroup::Defender => 6,
            PlayerFieldPositionGroup::Midfielder => 6,
            PlayerFieldPositionGroup::Forward => 4,
        }
    }

    pub fn build(
        club: &Club,
        group: PlayerFieldPositionGroup,
        date: NaiveDate,
        registration: SquadRegistrationLimits,
    ) -> Self {
        Self::by_group(club, date, registration)[group.index()]
    }

    /// The club average and foreign quota apply across the formation.
    /// Read each senior's ability once. Committed departures still count
    /// towards today's average, but leave a place in their line.
    pub(crate) fn by_group(
        club: &Club,
        date: NaiveDate,
        registration: SquadRegistrationLimits,
    ) -> [Self; PlayerFieldPositionGroup::COUNT] {
        let mut levels: [Vec<u8>; PlayerFieldPositionGroup::COUNT] = Default::default();
        let main = club.teams.iter().find(|t| t.team_type == TeamType::Main);
        let quality_gap = main.map_or(0, |t| t.reputation.level().surplus_quality_gap());
        let squad_avg_ability = AbilityEstimator::average_level(
            main.into_iter()
                .flat_map(|team| team.players.iter())
                .map(|p| {
                    let level = AbilityEstimator::level_on(p, date);
                    if p.committed_departure().is_none_or(|end| end > date) {
                        levels[p.position().position_group().index()].push(level);
                    }
                    level
                }),
        );
        let mut prospects = [0usize; PlayerFieldPositionGroup::COUNT];
        for p in club.teams.iter().flat_map(|t| t.players.iter()) {
            if !p.is_on_loan()
                && p.committed_departure().is_none_or(|end| end > date)
                && p.age(date) <= Self::PROSPECT_BAND_AGE_MAX
            {
                prospects[p.position().position_group().index()] += 1;
            }
        }
        let foreign_slots_free = registration.count(club).free();
        PlayerFieldPositionGroup::ALL.map(|group| {
            let group_cap = group.main_depth_cap();
            let abilities = &mut levels[group.index()];
            let group_size = abilities.len();
            let group_cap_bar = if group_size >= group_cap {
                abilities.sort_unstable_by(|a, b| b.cmp(a));
                abilities[group_cap - 1]
            } else {
                0
            };
            Self {
                squad_avg_ability,
                quality_gap,
                group_size,
                group_cap,
                group_cap_bar,
                prospect_desk_full: prospects[group.index()]
                    >= Self::prospect_stock_allowance(group),
                foreign_slots_free,
                club_country_id: registration.club_country_id,
            }
        })
    }

    /// Neutral snapshot for tests of other gates.
    #[cfg(test)]
    pub fn disabled() -> Self {
        SquadFitSnapshot {
            squad_avg_ability: 0,
            quality_gap: 0,
            group_size: 0,
            group_cap: usize::MAX,
            group_cap_bar: 0,
            prospect_desk_full: false,
            foreign_slots_free: None,
            club_country_id: 0,
        }
    }

    /// Would this candidate — at his scout-ASSESSED ability/potential —
    /// classify as surplus the day he arrives?
    ///
    /// Mirrors the two automatic surplus rules exactly:
    /// - the listing sweep's "well below squad average" trigger (with the
    ///   same promising-youth exemption: `age <= 23 && pa > ca + 10`);
    /// - the weekly rebalance's depth-cap demotion — a full group where
    ///   the candidate would rank strictly outside the cap. Displacing an
    ///   incumbent (equal or better rank) is normal squad upgrading and
    ///   stays allowed; the incumbent becomes the surplus body instead.
    ///
    /// The squad is short enough at this position that the club takes who
    /// it can get.
    ///
    /// The one thing that overrides a manager refusing to work with a man:
    /// a side that cannot be fielded is a problem that outranks a grudge.
    pub fn is_emergency(&self) -> bool {
        self.group_size + 1 < self.group_cap
    }

    pub fn would_be_surplus(&self, ability: u8, ceiling: u8, _age: u8) -> bool {
        self.surplus_for(RecruitmentHorizon::Development, ability, ceiling, 0.5)
    }

    /// A development brief can use observed headroom only while a placement is available.
    pub fn surplus_for(
        &self,
        horizon: RecruitmentHorizon,
        ability: u8,
        ceiling: u8,
        confidence: f32,
    ) -> bool {
        let level = if self.prospect_desk_full {
            f32::from(ability)
        } else {
            horizon.expected_level(ability, ceiling, confidence)
        };
        let below_average = self.squad_avg_ability > 15
            && level < f32::from(i16::from(self.squad_avg_ability) - self.quality_gap);
        let outside_depth =
            self.group_size >= self.group_cap && level < f32::from(self.group_cap_bar);
        below_average || outside_depth
    }

    /// Would signing this player leave the squad unregistrable?
    ///
    /// True only when the club is ALREADY at or over its foreigner quota
    /// and the candidate would take another slot. A club with one slot left
    /// may spend it; a club with none may not, and a domestic signing is
    /// always free.
    ///
    /// This is the buy-side half of a rule the engine already enforced at
    /// registration. Enforcing it only there produced the shape a football
    /// person cannot believe: a champion signs a marquee foreigner it
    /// cannot register, the registration pass omits him, the omission reads
    /// as a player getting no football, and the surplus machinery lists him
    /// in January.
    pub fn would_be_unregistrable(&self, candidate_country_id: u32) -> bool {
        if candidate_country_id == 0 || candidate_country_id == self.club_country_id {
            return false;
        }
        matches!(self.foreign_slots_free, Some(free) if free <= 0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grouped_fit_preserves_individual_depth_quota_and_the_full_squad_average() {
        use crate::club::player::statistics::TestDisplay;
        use crate::transfers::tests::kit::{TestClub, TestDate, TestPlayer};
        use crate::{PlayerClubContract, PlayerPositionType};
        let day = TestDate::on(2030, 7, 1);
        let mut players: Vec<_> = (1..=5)
            .map(|id| {
                let slot = if id == 5 {
                    PlayerPositionType::Striker
                } else {
                    PlayerPositionType::Goalkeeper
                };
                let mut p = TestPlayer::new(id).age(19).position(slot).on(day).build();
                TestDisplay::at_level(&mut p, day, 60 + id as u8 * 12);
                p
            })
            .collect();
        players[3].contract_loan = Some(PlayerClubContract::new_loan(8_000, day, 1, 10, 7));
        let club = TestClub::new(1).players(players).build();
        let registration = SquadRegistrationLimits {
            club_country_id: 1,
            foreign_player_limit: Some(3),
        };
        let groups = SquadFitSnapshot::by_group(&club, day, registration);
        let team = club.teams.main().unwrap();
        let average = AbilityEstimator::squad_level(&team.players, day);
        let mut keepers = team
            .players
            .iter()
            .filter(|p| p.position().is_goalkeeper() && !p.is_on_loan())
            .map(|p| AbilityEstimator::level_on(p, day))
            .collect::<Vec<_>>();
        keepers.sort_unstable();
        assert_eq!(keepers.len(), 3);
        for group in PlayerFieldPositionGroup::ALL {
            let fit = groups[group.index()];
            assert_eq!(fit.squad_avg_ability, average);
            assert_eq!(fit.foreign_slots_free, registration.count(&club).free());
            assert_eq!(fit.group_cap, group.main_depth_cap());
            if group == PlayerFieldPositionGroup::Goalkeeper {
                assert_eq!(fit.group_size, 3);
                assert_eq!(fit.group_cap_bar, keepers[0]);
                assert!(fit.prospect_desk_full);
            } else {
                assert_eq!(
                    fit.group_size,
                    usize::from(group == PlayerFieldPositionGroup::Forward)
                );
                assert_eq!(fit.group_cap_bar, 0);
                assert!(!fit.prospect_desk_full);
            }
        }
    }

    fn snapshot(avg: u8, gap: i16, size: usize, cap: usize, bar: u8) -> SquadFitSnapshot {
        SquadFitSnapshot {
            squad_avg_ability: avg,
            quality_gap: gap,
            group_size: size,
            group_cap: cap,
            group_cap_bar: bar,
            prospect_desk_full: false,
            foreign_slots_free: None,
            club_country_id: 0,
        }
    }

    #[test]
    fn well_below_average_candidate_is_surplus_on_arrival() {
        let fit = snapshot(120, 15, 5, 9, 0);
        assert!(fit.would_be_surplus(100, 105, 27));
        assert!(!fit.would_be_surplus(110, 112, 27));
    }

    #[test]
    fn observed_growth_can_justify_a_development_placement_across_birthdays() {
        let fit = snapshot(120, 15, 5, 9, 0);
        assert!(!fit.would_be_surplus(100, 130, 20));
        assert!(!fit.would_be_surplus(100, 130, 24));
        assert!(!fit.would_be_surplus(100, 130, 28));
        assert!(fit.surplus_for(RecruitmentHorizon::Immediate, 100, 130, 1.0));
    }

    #[test]
    fn full_prospect_desk_ends_the_promising_youth_exemption() {
        let mut fit = snapshot(120, 15, 5, 9, 0);
        fit.prospect_desk_full = true;
        // Identical promising-youth profile as above, but the club already
        // grooms its fill at this position → surplus on arrival after all.
        assert!(fit.would_be_surplus(100, 130, 20));
        // A youngster who clears the squad bars on his own numbers is
        // still fine — the desk gate only removes the exemption, it never
        // vetoes on its own.
        assert!(!fit.would_be_surplus(118, 140, 19));
    }

    #[test]
    fn full_group_rejects_candidates_ranked_outside_the_cap() {
        // Group already at cap; the cap-th best sits at 118.
        let fit = snapshot(110, 15, 9, 9, 118);
        // Below the bar → the weekly rebalance would demote him.
        assert!(fit.would_be_surplus(112, 115, 27));
        // At/above the bar → he displaces an incumbent instead.
        assert!(!fit.would_be_surplus(118, 120, 27));
    }

    /// The ageing back-up keeper a big club is offered off another big
    /// club's transfer list. Both surplus rules catch him independently,
    /// which is the point: whichever way the buying club's squad happens
    /// to be shaped, its own maths already says he would not last — so
    /// recruitment must not sign him and then discover that a week later.
    #[test]
    fn a_veteran_reserve_keeper_reads_as_surplus_at_a_stronger_club() {
        // Keeper line already at its cap of three, third-choice on 118.
        let full_line = snapshot(135, 15, 3, 3, 118);
        assert!(full_line.would_be_surplus(115, 115, 36));

        // Same club a keeper short: the depth rule can't fire, but he is
        // still well below what this squad fields.
        let short_line = snapshot(135, 15, 2, 3, 0);
        assert!(short_line.would_be_surplus(115, 115, 36));

        // A keeper who would actually be first choice there is a normal
        // signing — the gate rejects churn, not business.
        assert!(!short_line.would_be_surplus(138, 138, 29));
    }

    #[test]
    fn short_group_never_trips_the_depth_rule() {
        let fit = snapshot(110, 15, 4, 9, 0);
        assert!(!fit.would_be_surplus(104, 106, 27));
    }

    #[test]
    fn disabled_snapshot_never_fires() {
        let fit = SquadFitSnapshot::disabled();
        assert!(!fit.would_be_surplus(1, 1, 35));
    }

    /// The quota rule, on the value the free-agent doors read.
    #[test]
    fn a_full_foreigner_quota_blocks_only_foreigners() {
        let full = ForeignSlotCount {
            free: Some(0),
            club_country_id: 7,
        };
        assert!(full.would_block(9), "a foreigner needs a slot");
        assert!(!full.would_block(7), "a domestic signing is always free");
        assert!(!full.would_block(0), "an unknown passport never blocks");
    }

    #[test]
    fn a_league_with_no_quota_never_blocks_and_one_slot_may_be_spent() {
        let unlimited = ForeignSlotCount::default();
        assert!(!unlimited.would_block(9));
        let one_left = ForeignSlotCount {
            free: Some(1),
            club_country_id: 7,
        };
        assert!(!one_left.would_block(9), "a club with a slot may use it");
        let over = ForeignSlotCount {
            free: Some(-2),
            club_country_id: 7,
        };
        assert!(over.would_block(9), "and one already over may not");
    }
}
