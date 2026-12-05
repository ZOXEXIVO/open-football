//! Central squad-asset protection policy.
//!
//! Every automatic squad-disposal path (loan-out identification, the
//! free-transfer release sweep, the transfer-listing pass) used to make
//! its own ad-hoc judgement about whether a player was surplus. Early in
//! a simulation — before the monthly [`crate::PlayerSquadStatus`] pass has
//! run, while the season sample is still tiny, with key players away on
//! international duty — those independent judgements disagreed and useful
//! senior players were loaned out or walked for free.
//!
//! This module is the single source of truth for "what is this player to
//! his club?". [`SquadAssetProtection::classify`] (and the batch
//! [`SquadAssetContext`]) turn observable, data-driven signals into one
//! [`SquadAssetClass`], and the disposal paths gate on that class instead
//! of re-deriving the answer.
//!
//! The club ranks the dated football its staff can assess. A missing reading
//! leaves the player protected. Recorded involvement and explicit first-team
//! commitments also carry across a season boundary.

use rustc_hash::FxHashMap;

use chrono::NaiveDate;

use crate::club::player::statistics::StuckCareerScan;
use crate::club::staff::CoachProfile;
use crate::club::staff::perception::{
    AbilityEstimator, FootballObserver, PotentialEstimator, RoleAssessment,
};
use crate::league::Season;
use crate::r#match::squad::selection::TacticalDuty;
use crate::{
    Club, ClubLevelAnchor, Person, Player, PlayerCollection, PlayerFieldPositionGroup,
    PlayerSquadStatus, PlayerStatusType, TeamType,
};

/// What a player is to his club, derived from observable signals. Ordered
/// loosely from most to least protected. The disposal paths read the
/// `is_*` predicates rather than matching variants directly so the policy
/// stays in one place.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SquadAssetClass {
    /// A key player — the de-facto best in his position group, a recognised
    /// name at the club, or an explicit `KeyPlayer`. Never auto-loaned,
    /// never auto-listed, never auto-released.
    CorePlayer,
    /// A first-team-useful player: an explicit `FirstTeamRegular`, a
    /// top-of-group starter, a recent regular, or a recognised squad name.
    /// Protected from loan and free transfer just like a core player.
    FirstTeamUseful,
    /// Genuine rotation depth — near the squad/group level. Not loan- or
    /// list-protected (he can be loaned for development or sold if surplus),
    /// but conservative enough that he is never simply released for free.
    RotationUseful,
    /// A young player below the group level with believed upside — the
    /// development-loan profile. Eligible for a development loan; never the
    /// free-transfer scrapheap.
    ProspectDevelopment,
    /// Clearly below team level with no upside (or an undistinguished
    /// declining veteran): the only class that may be auto-released for
    /// free, listed, or loaned as pure surplus.
    TrueSurplus,
    /// Not enough signal to place him — and crucially this is **not**
    /// surplus. Protected from free transfer; the club must evaluate him
    /// (let the monthly squad-status pass run) before moving him on.
    UnknownNeedsEvaluation,
}

impl SquadAssetClass {
    /// First-team core: never auto-loaned out and never auto-transfer-listed
    /// by a numeric squad-management sweep. The player can still be sold if
    /// he himself asks out / is listed / is unhappy — those explicit paths
    /// are evaluated before any protection.
    pub fn is_first_team_protected(self) -> bool {
        matches!(
            self,
            SquadAssetClass::CorePlayer
                | SquadAssetClass::FirstTeamUseful
                | SquadAssetClass::UnknownNeedsEvaluation
        )
    }

    /// Free transfer is the most conservative action a club can take, so
    /// only a genuinely surplus player may be auto-released. Everything
    /// else — including the deliberately conservative
    /// [`SquadAssetClass::UnknownNeedsEvaluation`] — is kept or, at most,
    /// transfer-listed.
    pub fn is_free_transfer_protected(self) -> bool {
        !matches!(self, SquadAssetClass::TrueSurplus)
    }

    /// Stable label for debug output / decision diagnostics.
    pub fn label(self) -> &'static str {
        match self {
            SquadAssetClass::CorePlayer => "core_player",
            SquadAssetClass::FirstTeamUseful => "first_team_useful",
            SquadAssetClass::RotationUseful => "rotation_useful",
            SquadAssetClass::ProspectDevelopment => "prospect_development",
            SquadAssetClass::TrueSurplus => "true_surplus",
            SquadAssetClass::UnknownNeedsEvaluation => "unknown_needs_evaluation",
        }
    }
}

/// How much evidence the current season has produced about a club's
/// players. Built from the squad's actual appearance record — no season
/// calendar required — so "early season" means "the club's most-used
/// player has barely featured", which is exactly the low-sample regime
/// the disposal paths must not over-read.
#[derive(Debug, Clone, Copy)]
pub struct SquadEvidenceContext {
    /// Maximum official appearances (league + cups) across the senior
    /// squad — a proxy for how many official matches the club has played
    /// this season.
    club_matches_proxy: u16,
}

impl SquadEvidenceContext {
    /// Below this many club matches the season hasn't produced a
    /// meaningful sample: a player's current minutes say little about
    /// whether the club wants him. Mirrors the brief's "fewer than 8-10
    /// official club matches" guidance.
    pub const LOW_EVIDENCE_MATCHES: u16 = 8;

    /// Build the season-sample context from the club's main squad. `date`
    /// is accepted for signature stability and future season-boundary use;
    /// the appearance proxy is calendar-independent and the load-bearing
    /// signal.
    pub fn current_season_sample(date: NaiveDate, club: &Club) -> Self {
        let _ = date;
        club.teams
            .main()
            .or_else(|| club.teams.teams.first())
            .map(|team| Self::from_squad(&team.players))
            .unwrap_or(SquadEvidenceContext {
                club_matches_proxy: 0,
            })
    }

    /// Build the season-sample context directly from one squad's roster —
    /// the team the classifying coach actually manages. The match-count
    /// proxy is the busiest non-loanee's official appearances, the same
    /// signal `current_season_sample` reads off the main team.
    pub fn from_squad(players: &PlayerCollection) -> Self {
        let club_matches_proxy = players
            .iter()
            .filter(|p| !p.is_on_loan())
            .map(Self::official_appearances)
            .max()
            .unwrap_or(0);
        SquadEvidenceContext { club_matches_proxy }
    }

    /// Official (league + cup) appearances for one player this season.
    fn official_appearances(player: &Player) -> u16 {
        player.official_appearances()
    }

    /// The match-count proxy underlying the early-season judgement.
    pub fn club_matches_proxy(self) -> u16 {
        self.club_matches_proxy
    }

    /// True while the season is too young to read a player's current
    /// minutes as evidence of his standing at the club.
    pub fn is_early_season(self) -> bool {
        self.club_matches_proxy < Self::LOW_EVIDENCE_MATCHES
    }
}

/// Precomputed squad context that classifies every player against the same
/// snapshot. Built once per club per pass (mirrors the chemistry /
/// adaptation "build context once, share across players" pattern) so the
/// classifier never re-walks the roster per call.
pub struct SquadAssetContext {
    /// Observable-level values ([`AbilityEstimator::observable_level`]) per
    /// position group on the senior squad. Used for rank ("how many at my
    /// position are strictly better in the coach's eyes") and the group
    /// average. Never the hidden CA. Order within a group is irrelevant.
    group_levels: FxHashMap<PlayerFieldPositionGroup, Vec<u8>>,
    /// Mean observable level of the senior squad — the "team level" the
    /// classifier measures a player's assessed level against.
    squad_avg_level: u8,
    /// Dated readings of the players the club is evaluating, including its other squads.
    readings: FxHashMap<u32, RoleAssessment>,
    /// Reputation value (max of current / home) at the squad's top-quartile
    /// boundary. A player strictly above it is a recognised name. `i16::MAX`
    /// for an empty squad so nobody is ever falsely flagged.
    top_quartile_reputation: i16,
    /// Season-sample evidence, carried so callers can suppress
    /// appearance-driven decisions while the sample is small.
    evidence: SquadEvidenceContext,
    /// What this club expects of a starter, per group — `None` when the
    /// context was built from a bare roster with no reputation to read.
    /// The rank ladder below measures a player against his squad-mates;
    /// this is the one reading that measures him against the CLUB.
    club_level: Option<ClubLevelAnchor>,
    /// Observable levels of players registered in the club's YOUTH squads
    /// (U18..U23), per group.
    ///
    /// Counted only when ranking — never in the group average, the squad
    /// average or the reputation quartile, which are readings of the FIRST
    /// TEAM and must not be dragged down by an academy roster. Rank is a
    /// different question: a boy registered in the U20 who is one of the
    /// two best forwards at the club is one of the two best forwards at
    /// the club, and a classifier that ranked him only against seniors he
    /// is not filed with read him as nobody.
    youth_group_levels: FxHashMap<PlayerFieldPositionGroup, Vec<u8>>,
}

impl SquadAssetContext {
    /// A player counts as "top of his group" if at most this many group
    /// peers are strictly better (rank 0-2 = a top-three option).
    const TOP_GROUP_RANK: usize = 2;
    /// Minimum real position group size before the top-three rule applies —
    /// in a two-man group only the rank-0 starter is protected by rank.
    const MIN_GROUP_FOR_TOP_RANK: usize = 3;
    /// A top-group player at most this far below the group average still
    /// counts as "at his group's level".
    const NEAR_GROUP_GAP: i16 = 10;
    /// Oldest age still treated as a development prospect for the
    /// inferred-class ladder.
    const PROSPECT_MAX_AGE: u8 = 23;
    /// Believed-ceiling gap over current ability marking a genuine prospect.
    const CEILING_GAP: u8 = 8;
    /// Through this age a raw youngster is protected on nothing more than
    /// being clearly below his group ("room to grow"). Older prospects
    /// must show a believed ceiling.
    const PROSPECT_DOUBT_AGE: u8 = 19;
    /// Extra believed-ceiling margin demanded per year of age past
    /// [`Self::PROSPECT_DOUBT_AGE`] — the older the prospect, the more
    /// convincing the upside has to be before it blocks disposal.
    const CEILING_MARGIN_PER_YEAR: u8 = 4;
    /// A player within this much of the group/squad level is useful
    /// rotation depth rather than surplus.
    const ROTATION_GAP: i16 = 15;
    /// A player this far below the squad average has no squad role — the
    /// only quality gap that admits an automatic exit. Kept equal to the
    /// release gate's quality gap so the two agree.
    const SURPLUS_GAP: i16 = 25;
    /// Softer surplus gap for an old, clearly-declining player.
    const VETERAN_AGE: u8 = 35;
    const VETERAN_SURPLUS_GAP: i16 = 15;
    /// Age from which a back-up keeper reads as the experienced #2/#3
    /// profile rather than a development case that should circulate.
    const VETERAN_KEEPER_AGE: u8 = 30;
    /// Character bar (professionalism OR club loyalty, 0-20) for the
    /// veteran-keeper rescue — the club keeps the model professional /
    /// club servant who sets standards, not any warm body.
    const VETERAN_KEEPER_CHARACTER_FLOOR: f32 = 10.0;
    /// Ambition ceiling (0-20) for the same rescue. Above it the player
    /// has not made peace with deputising and should be allowed to leave
    /// rather than be protected into a decade on the bench.
    const VETERAN_KEEPER_AMBITION_CEILING: f32 = 12.0;
    /// Official games in the most-recent completed season at or above which
    /// the player was a genuine regular and is first-team useful regardless
    /// of his current sample.
    const REGULAR_LAST_SEASON: u16 = 12;
    /// Official appearances at or below which — in a season that has
    /// already produced a readable sample — the coach is plainly not using
    /// the player, whatever his position in the depth chart.
    const UNUSED_APPEARANCE_BAR: u16 = 3;

    /// Build the classifier context from a club's senior (main) squad,
    /// with the club's youth registrations folded into the RANK view only.
    pub fn build(club: &Club, date: NaiveDate) -> Self {
        let Some(main) = club.teams.main().or_else(|| club.teams.teams.first()) else {
            return Self::for_squad(&PlayerCollection::new(Vec::new()));
        };
        let profile = CoachProfile::from_staff(main.staffs.head_coach());
        let observer = if profile.coach_seed == 0 {
            FootballObserver::Public
        } else {
            FootballObserver::Staff {
                profile: &profile,
                club: Some(club.id),
                team: None,
            }
        };
        let anchor = ClubLevelAnchor::for_reputation(main.reputation.overall_score());
        let mut context = Self::assess_squad(&main.players, Some(anchor), observer, date);
        for team in club.teams.iter().filter(|t| t.id != main.id) {
            for player in team.players.iter().filter(|p| !p.is_on_loan()) {
                let read = Self::reading(player, observer, date);
                if team.team_type.is_youth()
                    && let Some(level) = read.for_shirt()
                {
                    context
                        .youth_group_levels
                        .entry(player.position().position_group())
                        .or_default()
                        .push(level.level.round() as u8);
                }
                context.readings.insert(player.id, read);
            }
        }
        context
    }

    /// The club's own level, when the context knows it.
    pub fn club_level(&self) -> Option<ClubLevelAnchor> {
        self.club_level
    }

    /// Build the classifier context from a single squad's roster — the
    /// team the classifying coach manages. `build` calls this on the club's
    /// main team; the head-coach contract-cleanup pass calls it directly
    /// with the team it is iterating, since it has no `Club` handle. The
    /// "team level" is then that squad's average, which is exactly the bar
    /// a reserve / youth coach measures his own deadwood against.
    pub fn for_squad(players: &PlayerCollection) -> Self {
        Self::for_squad_at_level(players, None)
    }

    /// [`Self::for_squad`] with the club's level attached, so the ladder
    /// can tell a de-facto starter from a starter for THIS club.
    pub fn for_squad_at_level(
        players: &PlayerCollection,
        club_level: Option<ClubLevelAnchor>,
    ) -> Self {
        let date = players
            .iter()
            .filter_map(AbilityEstimator::latest)
            .max()
            .unwrap_or(NaiveDate::MIN);
        Self::assess_squad(players, club_level, FootballObserver::Public, date)
    }

    fn reading(player: &Player, observer: FootballObserver<'_>, date: NaiveDate) -> RoleAssessment {
        match observer {
            FootballObserver::Public => AbilityEstimator::on(player, date),
            _ => RoleAssessment::read(
                player,
                player.position(),
                TacticalDuty::Support,
                observer,
                date,
            ),
        }
    }

    pub(crate) fn assess_squad(
        players: &PlayerCollection,
        club_level: Option<ClubLevelAnchor>,
        observer: FootballObserver<'_>,
        date: NaiveDate,
    ) -> Self {
        let mut group_levels: FxHashMap<PlayerFieldPositionGroup, Vec<u8>> = FxHashMap::default();
        let mut readings = FxHashMap::default();
        let mut reputations: Vec<i16> = Vec::new();
        let mut level_sum: u32 = 0;
        let mut count: u32 = 0;

        for player in players.iter() {
            // Loanees belong to their parent club — they are not this
            // club's assets and must not skew the level / rank picture.
            if player.is_on_loan() {
                continue;
            }
            let group = player.position().position_group();
            let reading = Self::reading(player, observer, date);
            readings.insert(player.id, reading);
            reputations.push(Self::display_reputation(player));
            if let Some(level) = reading.for_shirt() {
                let level = level.level.round() as u8;
                group_levels.entry(group).or_default().push(level);
                level_sum += u32::from(level);
                count += 1;
            }
        }

        let squad_avg_level = level_sum
            .checked_div(count)
            .map(|avg| avg as u8)
            .unwrap_or(0);
        let top_quartile_reputation = Self::top_quartile(&mut reputations);
        let evidence = SquadEvidenceContext::from_squad(players);

        SquadAssetContext {
            group_levels,
            squad_avg_level,
            readings,
            top_quartile_reputation,
            evidence,
            club_level,
            youth_group_levels: FxHashMap::default(),
        }
    }

    pub(crate) fn observed_level(&self, player: &Player) -> Option<u8> {
        self.readings
            .get(&player.id)?
            .for_shirt()
            .map(|r| r.level.round() as u8)
    }

    /// Mean assessed level among senior players with a reading.
    pub fn squad_avg_level(&self) -> u8 {
        self.squad_avg_level
    }

    /// Season-sample view — lets a caller suppress appearance-driven
    /// disposal while the current sample is too small to trust.
    pub fn evidence(&self) -> SquadEvidenceContext {
        self.evidence
    }

    /// Convenience: is the season too young to read current minutes?
    pub fn is_early_season(&self) -> bool {
        self.evidence.is_early_season()
    }

    /// Classify one player against this squad snapshot, assuming his label
    /// was minted by the club's first team. Use
    /// [`Self::classify_in_squad`] when walking squads below it.
    pub fn classify(&self, player: &Player, date: NaiveDate) -> SquadAssetClass {
        self.classify_in_squad(player, date, TeamType::Main)
    }

    /// Classify one player whose registration sits with `squad_tier`.
    ///
    /// A squad label only carries a first-team promise when the squad IS
    /// the first team — see
    /// [`PlayerSquadStatus::as_first_team_designation`]. Below it the label
    /// is dressing-room standing, so the classification falls through to
    /// inference instead of short-circuiting to a protected class.
    pub fn classify_in_squad(
        &self,
        player: &Player,
        date: NaiveDate,
        squad_tier: TeamType,
    ) -> SquadAssetClass {
        let Some(contract) = player.contract.as_ref() else {
            // A clubless player on the roster is a free agent, not a squad
            // asset — leave him for the dedicated free-agent flow.
            return SquadAssetClass::UnknownNeedsEvaluation;
        };

        let designation = contract.squad_status.as_first_team_designation(squad_tier);
        let assessment = self
            .readings
            .get(&player.id)
            .copied()
            .unwrap_or_else(|| AbilityEstimator::on(player, date));
        if assessment.for_shirt().is_none_or(|r| r.confidence < 0.18) {
            return match designation {
                PlayerSquadStatus::KeyPlayer => SquadAssetClass::CorePlayer,
                PlayerSquadStatus::FirstTeamRegular => SquadAssetClass::FirstTeamUseful,
                _ if self.is_proven_regular(player, date) => SquadAssetClass::FirstTeamUseful,
                _ => SquadAssetClass::UnknownNeedsEvaluation,
            };
        }

        // Explicit club designations win — the club has already decided.
        match designation {
            PlayerSquadStatus::KeyPlayer => return SquadAssetClass::CorePlayer,
            PlayerSquadStatus::FirstTeamRegular => return SquadAssetClass::FirstTeamUseful,
            // A rotation label is the monthly CA-rank pass's verdict, not a
            // considered decision — and it is recomputed against the whole
            // position group, so a starter can be relabelled the moment a
            // pricier squad-mate is ranked above him. Until the new season
            // has produced a sample that actually contradicts it, last
            // season's record outranks the label: a player who was a genuine
            // regular is still a first-team asset, not loanable depth. Once
            // real evidence exists (see [`SquadEvidenceContext`]) the label
            // stands on its own and he can be moved on.
            PlayerSquadStatus::FirstTeamSquadRotation => {
                return if self.is_proven_regular(player, date) {
                    SquadAssetClass::FirstTeamUseful
                } else {
                    SquadAssetClass::RotationUseful
                };
            }
            // A development label is a claim about STANDING, not about age,
            // and it only holds while the standing does. Returning
            // `ProspectDevelopment` for it unconditionally is what made
            // every teenager a loan asset: the class is not
            // `is_first_team_protected`, so the unsolicited-loan
            // classifier, the board utilisation audit and the unhappy
            // listing branch all read "lend him out" off a birth year.
            // He is a prospect while he is below what this club calls
            // first-team quality, or while enough better players stand in
            // front of him that he is not in the side; otherwise the
            // ordinary inference decides, and for a contested group's best
            // man that is `CorePlayer`.
            PlayerSquadStatus::HotProspectForTheFuture | PlayerSquadStatus::DecentYoungster => {
                let group = player.position().position_group();
                let level = assessment.for_shirt().map_or(0, |r| r.level.round() as u8);
                let below_club_level = self
                    .club_level
                    .is_some_and(|anchor| anchor.is_below_rotation_band(level, group));
                let higher_in_group = self.higher_level_in_group(group, level);
                if below_club_level || higher_in_group >= group.typical_starters() {
                    return SquadAssetClass::ProspectDevelopment;
                }
            }
            // NotNeeded / Invalid are explicit "surplus / cleanup" decisions —
            // but a young player with genuine upside who is merely buried on
            // the depth chart is a development-loan asset, not free-transfer
            // scrapheap. Rescue that profile before honoring the surplus label
            // (otherwise a monthly CA-rank pass that stamps NotNeeded on a
            // deep-squad prospect makes him free-release-eligible).
            PlayerSquadStatus::NotNeeded | PlayerSquadStatus::Invalid => {
                // Explicit surplus — but a young player who merely projects as
                // a development prospect (buried, below his group's level, with
                // room to grow) is a loan asset, not free-transfer scrapheap.
                // Rescue exactly that inference; every other profile honors the
                // surplus label.
                if matches!(
                    self.infer(player, date, assessment),
                    SquadAssetClass::ProspectDevelopment
                ) {
                    return SquadAssetClass::ProspectDevelopment;
                }
                return SquadAssetClass::TrueSurplus;
            }
            // Backup and not-yet-evaluated fall through to inference: a
            // backup can be a useful #2 or genuine surplus, and `NotYetSet`
            // must be inferred — never treated as surplus by default.
            PlayerSquadStatus::MainBackupPlayer
            | PlayerSquadStatus::NotYetSet
            | PlayerSquadStatus::SquadStatusCount => {}
        }

        self.infer(player, date, assessment)
    }

    /// Infer the class from observable signals when there is no decisive
    /// formal status. Ranks by the coach-observable level (visible skill +
    /// results + training), reputation, age, potential and prior-season
    /// minutes — never the hidden CA, and never the current (possibly tiny)
    /// appearance count, so it is robust to early-season / international-duty
    /// gaps.
    fn infer(
        &self,
        player: &Player,
        date: NaiveDate,
        assessment: RoleAssessment,
    ) -> SquadAssetClass {
        let group = player.position().position_group();
        let level = assessment.for_shirt().map_or(0, |r| r.level.round() as u8);
        let age = player.age(date);

        let group_size = self.group_size(group);
        let higher_in_group = self.higher_level_in_group(group, level);
        let group_avg = self.group_avg(group).unwrap_or(level) as i16;
        let squad_avg = self.squad_avg_level as i16;

        // Standing at this club is worth nothing below the club's level.
        // The three branches that follow protect a player for WHERE he
        // ranks — best of his group, a recognised name, top three — and
        // rank is relative to whoever happens to be here: a giant whose
        // forwards all sat far below what its reputation buys read every
        // one of them as a first-team asset. A man the club would not
        // recruit at this level is at most rotation depth, whatever his
        // rank; the evidence branches (last season's minutes) still speak.
        let below_club_level = self
            .club_level
            .is_some_and(|anchor| anchor.is_below_rotation_band(level, group));

        // De-facto starter — best in a genuinely contested position group.
        if group_size >= 2 && higher_in_group == 0 && !below_club_level {
            return SquadAssetClass::CorePlayer;
        }

        // A recognised name at this club (top reputation tier) is a
        // first-team asset even with a thin current sample — the Zobnin
        // case: form may have dipped but standing has not. A full season
        // of not being picked is not a thin sample, though: a famous name
        // the coach has stopped using is a name, not an asset.
        if self.is_high_reputation_for_club(player)
            && !below_club_level
            && !self.unused_despite_rank(player)
        {
            return SquadAssetClass::FirstTeamUseful;
        }

        // Was a genuine regular last completed season → first-team useful
        // regardless of how few games this (new) season has produced.
        if Self::was_recent_regular(player, date) {
            return SquadAssetClass::FirstTeamUseful;
        }

        // Top two-three of a real position group, at his group's level —
        // unless his career here has stalled.
        //
        // Rank alone is not evidence of usefulness. In a group sitting at
        // its depth cap EVERY member is "top three" (ranks 0, 1 and 2 in
        // a three-man group), and the group average he is measured
        // against is his own two peers, so "at his group's level" is
        // nearly tautological. That combination protected all three
        // keepers at every big club permanently. A player who has spent
        // seasons here without first-team football holds his rank because
        // the club never signed anyone better, not because the coach
        // wants him — so the rank protection lapses and he falls to the
        // ladder below, where his actual level decides.
        //
        // Two further conditions close the same tautology from the other
        // side. Being "top three" only means something in a group where
        // that is a real distinction, so the rank must also sit in the top
        // HALF — in a three-man keeper corps that leaves the #1, not all
        // three. And rank is a claim about standing that a full season of
        // team selection can refute: once the sample is big enough to read,
        // a fit player the coach simply never picks is not first-team
        // useful whatever the depth chart says. Both drop him one rung to
        // the level ladder below, where he lands on `RotationUseful` if he
        // is genuinely near his group — listable, but still never released
        // for free.
        let ranks_in_top_half = higher_in_group * 2 < group_size;
        if group_size >= Self::MIN_GROUP_FOR_TOP_RANK
            && higher_in_group <= Self::TOP_GROUP_RANK
            && ranks_in_top_half
            && !below_club_level
            && (level as i16) >= group_avg - Self::NEAR_GROUP_GAP
            && !Self::career_stalled_at_club(player, date)
            && !self.unused_despite_rank(player)
        {
            return SquadAssetClass::FirstTeamUseful;
        }

        // Young and below his group's level — the development-loan profile.
        // The protection decays with age: a teenager gets the full benefit
        // of the doubt (a believed ceiling OR simply being raw both read as
        // room to grow), but past 19 only a believed ceiling protects, and
        // the margin the staff must believe in grows every year. A 22-year-
        // old still clearly below his group with an ordinary ceiling is not
        // a prospect — he is a stalled development case, and classifying
        // him ProspectDevelopment forever made every academy graduate
        // structurally un-releasable until 24, one of the two pumps behind
        // unbounded squad growth.
        let ceiling = PotentialEstimator::estimate(assessment).estimated_potential;
        let clearly_below_group = (level as i16) <= group_avg - Self::NEAR_GROUP_GAP;
        if age <= Self::PROSPECT_MAX_AGE && (level as i16) < group_avg {
            let extra_margin =
                age.saturating_sub(Self::PROSPECT_DOUBT_AGE) * Self::CEILING_MARGIN_PER_YEAR;
            let believed_upside = ceiling
                > level
                    .saturating_add(Self::CEILING_GAP)
                    .saturating_add(extra_margin);
            let raw_benefit_of_doubt = age <= Self::PROSPECT_DOUBT_AGE && clearly_below_group;
            if believed_upside || raw_benefit_of_doubt {
                return SquadAssetClass::ProspectDevelopment;
            }
        }

        // The development pathway has been exhausted — sell, don't keep.
        // The loan machinery stops lending a player out after his second
        // spell on the stated grounds that he "should be sold, not loaned
        // again", but nothing ever sold him: he simply dropped out of the
        // one pathway he had and sat here. This is that missing half. It
        // is deliberately narrow — a prime-age squad filler the club has
        // both stopped picking and stopped lending out.
        if Self::loan_pathway_exhausted(player, date) {
            return SquadAssetClass::TrueSurplus;
        }

        // Near the group or squad level → useful rotation depth.
        if (level as i16) >= group_avg - Self::ROTATION_GAP
            || (level as i16) >= squad_avg - Self::ROTATION_GAP
        {
            return SquadAssetClass::RotationUseful;
        }

        // Veteran back-up keeper filling the club's normal complement — the
        // Pinsoglio profile. His level is inevitably far below an outfield-
        // dominated squad average (and below two better keepers), but the
        // club carries him on purpose: he accepts the role and mentors the
        // young keepers. Rescue him from the raw surplus gaps below; he is
        // rotation depth, never the first name on a disposal list.
        if self.is_veteran_backup_keeper(player, group, age) {
            return SquadAssetClass::RotationUseful;
        }

        // Clearly below team level with no upside, or an undistinguished
        // declining veteran → genuine surplus. Mirrors the release gate's
        // quality gaps (in observable-level units) so the two agree.
        let clearly_below = (level as i16) <= squad_avg - Self::SURPLUS_GAP;
        let veteran_done =
            age >= Self::VETERAN_AGE && (level as i16) <= squad_avg - Self::VETERAN_SURPLUS_GAP;
        if clearly_below || veteran_done {
            return SquadAssetClass::TrueSurplus;
        }

        // Genuinely ambiguous — and, by design, NOT surplus.
        SquadAssetClass::UnknownNeedsEvaluation
    }

    /// The coach has had a real season's worth of team selections and has
    /// barely used this player. Deliberately narrow: it only reads once
    /// the club's sample is large enough to mean something
    /// ([`SquadEvidenceContext::is_early_season`]), and it excuses players
    /// who were unavailable rather than unwanted — an injured or suspended
    /// first-choice must not be reclassified as surplus for missing games
    /// he could not play.
    fn unused_despite_rank(&self, player: &Player) -> bool {
        if self.evidence.is_early_season() {
            return false;
        }
        if player.player_attributes.is_injured
            || player.player_attributes.is_banned
            || player.player_attributes.is_in_recovery()
        {
            return false;
        }
        SquadEvidenceContext::official_appearances(player) <= Self::UNUSED_APPEARANCE_BAR
    }

    fn group_size(&self, group: PlayerFieldPositionGroup) -> usize {
        self.group_levels.get(&group).map(|v| v.len()).unwrap_or(0)
    }

    /// Number of senior squad-mates in the same position group with a
    /// strictly higher observable level — the player's depth rank in the
    /// coach's eyes (0 = the best option at his position).
    fn higher_level_in_group(&self, group: PlayerFieldPositionGroup, level: u8) -> usize {
        let count = |levels: Option<&Vec<u8>>| {
            levels
                .map(|v| v.iter().filter(|&&l| l > level).count())
                .unwrap_or(0)
        };
        count(self.group_levels.get(&group)) + count(self.youth_group_levels.get(&group))
    }

    fn group_avg(&self, group: PlayerFieldPositionGroup) -> Option<u8> {
        let levels = self.group_levels.get(&group)?;
        if levels.is_empty() {
            return None;
        }
        let sum: u32 = levels.iter().map(|&l| l as u32).sum();
        Some((sum / levels.len() as u32) as u8)
    }

    /// The experienced back-up keeper the club keeps on purpose: within the
    /// normal keeper complement ([`PlayerFieldPositionGroup::main_depth_cap`]
    /// — a glut's extras are real surplus), settled in the role (no `Unh` /
    /// `Req` agitation), and the professional or club-loyal character that
    /// makes him worth a locker. Goalkeeper-only: an outfield veteran has no
    /// equivalent never-plays-but-completes-the-unit role.
    fn is_veteran_backup_keeper(
        &self,
        player: &Player,
        group: PlayerFieldPositionGroup,
        age: u8,
    ) -> bool {
        if group != PlayerFieldPositionGroup::Goalkeeper || age < Self::VETERAN_KEEPER_AGE {
            return false;
        }
        if self.group_size(group) > group.main_depth_cap() {
            return false;
        }
        if player.statuses.has(PlayerStatusType::Unh) || player.statuses.has(PlayerStatusType::Req)
        {
            return false;
        }
        // …and the temperament to accept the role. The profile this
        // rescue exists for is the contented career deputy who sets
        // standards and mentors the young keepers. An ambitious keeper is
        // not that man: he is the one who still wants a number-one shirt
        // somewhere, and shielding him from every disposal path only
        // traps him on a bench for the rest of his career. Let him go and
        // let the club carry a deputy who wants the job.
        if player.attributes.ambition > Self::VETERAN_KEEPER_AMBITION_CEILING {
            return false;
        }
        player
            .attributes
            .professionalism
            .max(player.attributes.loyalty)
            >= Self::VETERAN_KEEPER_CHARACTER_FLOOR
    }

    /// Seasons at this club without first-team football, past the age at
    /// which the development pathway owns the story. Used to withdraw
    /// rank-based protection from a player whose standing in the depth
    /// chart is nominal — see the top-group rule in [`Self::infer`].
    fn career_stalled_at_club(player: &Player, date: NaiveDate) -> bool {
        Self::stalled_scan(player, date).is_some()
    }

    /// The stuck-career read, but only for players old enough that being
    /// unplayed is a verdict rather than a stage. Under-24s below their
    /// group are prospects, and the ladder in [`Self::infer`] already
    /// routes them to development rather than disposal.
    fn stalled_scan(player: &Player, date: NaiveDate) -> Option<StuckCareerScan> {
        if player.age(date) <= Self::PROSPECT_MAX_AGE {
            return None;
        }
        StuckCareerScan::of(player, date).filter(|scan| scan.stuck_years >= 2)
    }

    /// A prime-age squad filler the club has stopped picking AND stopped
    /// lending out. Both halves are required: a player still going out on
    /// loan has a live pathway, and a first-team player having a quiet
    /// season is not in question.
    fn loan_pathway_exhausted(player: &Player, date: NaiveDate) -> bool {
        /// Below this age the loan pathway is still open to him.
        const MIN_AGE: u8 = 25;

        if player.age(date) < MIN_AGE || player.is_force_match_selection {
            return false;
        }
        let is_squad_filler = player.contract.as_ref().is_some_and(|c| {
            matches!(
                c.squad_status,
                PlayerSquadStatus::MainBackupPlayer | PlayerSquadStatus::NotNeeded
            )
        });
        if !is_squad_filler {
            return false;
        }
        Self::stalled_scan(player, date).is_some_and(|scan| scan.serial_loanee)
    }

    /// True when the player's reputation sits in the squad's top quartile —
    /// a recognised name at this club. Scale-independent (intra-squad), so
    /// it works regardless of how player and club reputations are scaled.
    fn is_high_reputation_for_club(&self, player: &Player) -> bool {
        Self::display_reputation(player) > self.top_quartile_reputation
    }

    /// The reputation value used for the squad percentile — the higher of
    /// current and home reputation, so a declining-but-famous player keeps
    /// his standing.
    fn display_reputation(player: &Player) -> i16 {
        player
            .player_attributes
            .current_reputation
            .max(player.player_attributes.home_reputation)
    }

    /// Top-quartile reputation boundary from a list of squad reputations.
    /// Sorts descending and returns the value at the 25% index; a player
    /// strictly above it is in the top quartile. `i16::MAX` for an empty
    /// squad so the high-rep test never fires spuriously.
    fn top_quartile(reputations: &mut [i16]) -> i16 {
        if reputations.is_empty() {
            return i16::MAX;
        }
        reputations.sort_unstable_by(|a, b| b.cmp(a));
        let idx = (reputations.len() / 4).min(reputations.len() - 1);
        reputations[idx]
    }

    /// Objective recent evidence that outranks a freshly-recomputed label:
    /// a genuine regular last season, with nothing this season yet to say
    /// otherwise. Deliberately bounded by the season sample — once the club
    /// has played a real number of matches, how much he is actually playing
    /// is the better evidence and the label speaks for itself.
    fn is_proven_regular(&self, player: &Player, date: NaiveDate) -> bool {
        self.evidence.is_early_season() && Self::was_recent_regular(player, date)
    }

    /// True when the player logged a regular's worth of official games in
    /// his most-recent **completed** season (parent + loan spells summed).
    ///
    /// The completed-season filter is load-bearing: the season rollover
    /// opens a carried-forward row for the new season, so reading the
    /// highest season in the history would read the *in-progress* one — a
    /// 30-game ever-present looked like a 1-game bit-part player from the
    /// first matchday, and every protection keyed on this silently lapsed
    /// exactly when the summer disposal sweeps run.
    fn was_recent_regular(player: &Player, date: NaiveDate) -> bool {
        let current_season = Season::from_date(date).start_year;
        let latest = player
            .statistics_history
            .items
            .iter()
            .map(|h| h.season.start_year)
            .filter(|&year| year < current_season)
            .max();
        let Some(year) = latest else {
            return false;
        };
        let games: u16 = player
            .statistics_history
            .items
            .iter()
            .filter(|h| h.season.start_year == year)
            .map(|h| h.statistics.total_games())
            .sum();
        games >= Self::REGULAR_LAST_SEASON
    }
}

/// One-shot facade for callers that classify a single player and don't
/// already hold a [`SquadAssetContext`]. Builds the context internally;
/// batch callers (the loan-out sweep) should build the context once and
/// reuse it.
pub struct SquadAssetProtection;

impl SquadAssetProtection {
    /// Classify `player` against `club`'s senior squad on `date`.
    pub fn classify(player: &Player, club: &Club, date: NaiveDate) -> SquadAssetClass {
        SquadAssetContext::build(club, date).classify(player, date)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::academy::ClubAcademy;
    use crate::club::player::model::builder::PlayerBuilder;
    use crate::league::Season;
    use crate::shared::Location;
    use crate::shared::fullname::FullName;
    use crate::{
        ClubColors, ClubFacilities, ClubFinances, ClubStatus, PersonAttributes, PlayerAttributes,
        PlayerClubContract, PlayerCollection, PlayerPosition, PlayerPositionType, PlayerPositions,
        PlayerSkills, PlayerStatistics, PlayerStatisticsHistoryItem, StaffCollection, TeamBuilder,
        TeamCollection, TeamReputation, TeamType, TrainingSchedule,
    };
    use chrono::{Datelike, NaiveDate, NaiveTime};

    /// Fixtures for the asset-protection classifier. Wrapped in a unit
    /// struct per the project's no-free-helpers convention.
    struct Fx;

    impl Fx {
        fn date() -> NaiveDate {
            NaiveDate::from_ymd_opt(2026, 9, 5).unwrap()
        }

        /// Flat skills tuned so the position-weighted visible ability lands
        /// on `target`. The classifier now ranks by observable level (skills +
        /// results + training), never the hidden CA digit, so fixtures must
        /// express quality through skills. Inverts `skill_to_ability`.
        fn skills_for(target: u8) -> PlayerSkills {
            PlayerSkills::flat_for_ability(target)
        }

        /// A contracted player whose *visible* ability (via skills) is `ca`;
        /// `current_ability` is also stamped to `ca` but is deliberately not
        /// read by the classifier. `rep` sets BOTH current and home
        /// reputation so the squad-percentile test is deterministic; `status`
        /// is the formal squad status (use `NotYetSet` to exercise inference).
        fn player(
            id: u32,
            position: PlayerPositionType,
            ca: u8,
            age: u8,
            rep: i16,
            status: PlayerSquadStatus,
        ) -> Player {
            let attrs = PlayerAttributes {
                current_ability: ca,
                potential_ability: ca,
                current_reputation: rep,
                home_reputation: rep,
                ..Default::default()
            };
            let birth_year = Self::date().year() - age as i32;
            let mut contract =
                PlayerClubContract::new(50_000, NaiveDate::from_ymd_opt(2030, 6, 30).unwrap());
            contract.squad_status = status;
            let mut player = PlayerBuilder::new()
                .id(id)
                .full_name(FullName::new("Test".to_string(), format!("P{id}")))
                .birth_date(NaiveDate::from_ymd_opt(birth_year, 1, 1).unwrap())
                .country_id(1)
                .attributes(PersonAttributes::default())
                .skills(Fx::skills_for(ca))
                .positions(PlayerPositions {
                    positions: vec![PlayerPosition {
                        position,
                        level: 18,
                    }],
                })
                .player_attributes(attrs)
                .contract(Some(contract))
                .build()
                .unwrap();
            crate::club::player::statistics::TestDisplay::at_level(&mut player, Self::date(), ca);
            player
        }

        /// A young prospect with believed upside. The upside is expressed
        /// through *person* attributes (professionalism / ambition), which
        /// the observable-ceiling estimate reads but which do NOT feed the
        /// visible skill ability — so the prospect stays clearly below his
        /// group's level (a development profile) rather than being lifted out
        /// of it by his own mentals.
        fn prospect(id: u32, position: PlayerPositionType, ca: u8, age: u8) -> Player {
            let mut p = Self::player(id, position, ca, age, 200, PlayerSquadStatus::NotYetSet);
            p.player_attributes.potential_ability = ca.saturating_add(40);
            p.attributes.professionalism = 18.0;
            p.attributes.ambition = 18.0;
            crate::club::player::statistics::TestDisplay::at_level(
                &mut p,
                Self::date() - chrono::Duration::days(145),
                ca.saturating_sub(38),
            );
            p
        }

        /// Give a player a current-season league record at a fixed average
        /// rating, driving the weighted ledger so the observable level's
        /// results channel reads a real sample.
        fn with_form(mut p: Player, games: u16, rating: f32) -> Player {
            p.statistics.played = games;
            p.statistics.rating_points = rating * games as f32;
            p.statistics.rating_weight = games as f32;
            p.statistics.average_rating = rating;
            let position = p.position();
            for game in 0..games {
                crate::club::player::statistics::TestDisplay::record(
                    &mut p,
                    Self::date() - chrono::Duration::days(2 * i64::from(game)),
                    position,
                    rating,
                );
            }
            p
        }

        /// A canonical-ledger league season, the source the stuck-career
        /// scan reads (distinct from the legacy `season_row` items).
        fn league_season(year: u16, starts: u16, is_loan: bool) -> crate::PlayerStatLedgerEntry {
            crate::PlayerStatLedgerEntry {
                seq_id: 0,
                season_start_year: year,
                team_slug: "t".into(),
                team_name: "T".into(),
                team_reputation: 8_000,
                league_slug: "l".into(),
                league_name: "L".into(),
                competition_kind: crate::PlayerStatCompetitionKind::League,
                competition_slug: "l".into(),
                is_loan,
                transfer_fee: None,
                coverage_days: None,
                spell_end: None,
                statistics: PlayerStatistics {
                    played: starts,
                    ..Default::default()
                },
            }
        }

        fn season_row(year: u16, games: u16) -> PlayerStatisticsHistoryItem {
            let stats = PlayerStatistics {
                played: games,
                ..Default::default()
            };
            PlayerStatisticsHistoryItem {
                season: Season::new(year),
                team_name: "T".to_string(),
                team_slug: "t".to_string(),
                team_reputation: 0,
                league_name: "L".to_string(),
                league_slug: "l".to_string(),
                is_loan: false,
                transfer_fee: None,
                statistics: stats,
                seq_id: year as u32,
            }
        }

        fn club(players: Vec<Player>) -> Club {
            let team = TeamBuilder::new()
                .id(10)
                .league_id(Some(1))
                .club_id(100)
                .name("Main".to_string())
                .slug("main".to_string())
                .team_type(TeamType::Main)
                .players(PlayerCollection::new(players))
                .staffs(StaffCollection::new(Vec::new()))
                .reputation(TeamReputation::new(6000, 6000, 6000))
                .training_schedule(TrainingSchedule::new(
                    NaiveTime::from_hms_opt(9, 0, 0).unwrap(),
                    NaiveTime::from_hms_opt(15, 0, 0).unwrap(),
                ))
                .build()
                .unwrap();
            Club::new(
                100,
                "Club".to_string(),
                Location::new(1),
                ClubFinances::new(10_000_000, Vec::new()),
                ClubAcademy::new(3),
                ClubStatus::Professional,
                ClubColors::default(),
                TeamCollection::new(vec![team]),
                ClubFacilities::default(),
            )
        }

        /// A midfield-heavy squad with a spread of abilities and a couple
        /// of recognised (high-reputation) names. Ids 1-3 are the better
        /// midfielders; id 1 the best. Default reputations are low (1000),
        /// so a high-rep test player stands out in the percentile.
        fn squad_with(extra: Vec<Player>) -> Vec<Player> {
            let mut players = vec![
                Fx::player(
                    1,
                    PlayerPositionType::MidfielderCenter,
                    130,
                    27,
                    1000,
                    PlayerSquadStatus::NotYetSet,
                ),
                Fx::player(
                    2,
                    PlayerPositionType::MidfielderCenter,
                    122,
                    26,
                    1000,
                    PlayerSquadStatus::NotYetSet,
                ),
                Fx::player(
                    3,
                    PlayerPositionType::MidfielderCenter,
                    118,
                    28,
                    1000,
                    PlayerSquadStatus::NotYetSet,
                ),
                Fx::player(
                    4,
                    PlayerPositionType::MidfielderCenter,
                    105,
                    24,
                    1000,
                    PlayerSquadStatus::NotYetSet,
                ),
                Fx::player(
                    5,
                    PlayerPositionType::Goalkeeper,
                    120,
                    29,
                    1000,
                    PlayerSquadStatus::NotYetSet,
                ),
            ];
            players.extend(extra);
            players
        }
    }

    // ── formal-status mapping ───────────────────────────────────────────

    #[test]
    fn a_prospect_with_one_short_appearance_is_protected_while_the_club_assesses_him() {
        let date = Fx::date();
        let slot = PlayerPositionType::Striker;
        let mut prospect = Fx::player(92, slot, 60, 18, 30, PlayerSquadStatus::NotNeeded);
        prospect.statistics = PlayerStatistics::default();
        let line = crate::r#match::PlayerMatchEndStats::neutral(slot.position_group(), 7, 5.2);
        crate::club::player::statistics::TestDisplay::record_line(&mut prospect, date, slot, &line);
        let club = Fx::club(Fx::squad_with(vec![prospect]));
        let context = SquadAssetContext::build(&club, date);
        let prospect = club.teams.main().unwrap().players.find(92).unwrap();
        let class = context.classify(prospect, date);
        assert_eq!(class, SquadAssetClass::UnknownNeedsEvaluation);
        assert!(class.is_free_transfer_protected());
    }

    #[test]
    fn formal_statuses_map_directly() {
        let club = Fx::club(Fx::squad_with(vec![]));
        let ctx = SquadAssetContext::build(&club, Fx::date());

        let key = Fx::player(
            90,
            PlayerPositionType::Striker,
            120,
            27,
            1000,
            PlayerSquadStatus::KeyPlayer,
        );
        assert_eq!(ctx.classify(&key, Fx::date()), SquadAssetClass::CorePlayer);

        let regular = Fx::player(
            91,
            PlayerPositionType::Striker,
            120,
            27,
            1000,
            PlayerSquadStatus::FirstTeamRegular,
        );
        assert_eq!(
            ctx.classify(&regular, Fx::date()),
            SquadAssetClass::FirstTeamUseful
        );

        let not_needed = Fx::player(
            92,
            PlayerPositionType::Striker,
            120,
            27,
            1000,
            PlayerSquadStatus::NotNeeded,
        );
        assert_eq!(
            ctx.classify(&not_needed, Fx::date()),
            SquadAssetClass::TrueSurplus
        );
    }

    // ── NotYetSet inference (the headline cases) ────────────────────────

    #[test]
    fn notyetset_de_facto_starter_is_core() {
        // Id 1 is the best midfielder; with NotYetSet he must still be read
        // as the de-facto starter, not surplus.
        let club = Fx::club(Fx::squad_with(vec![]));
        let ctx = SquadAssetContext::build(&club, Fx::date());
        let best = &club.teams.teams[0].players.players[0];
        assert_eq!(best.id, 1);
        assert_eq!(ctx.classify(best, Fx::date()), SquadAssetClass::CorePlayer);
    }

    #[test]
    fn notyetset_high_reputation_senior_is_first_team_useful() {
        // The Zobnin case: CA below the de-facto starters and NotYetSet,
        // but a recognised name (top-quartile reputation) — must be a
        // protected first-team asset, never surplus.
        let star = Fx::player(
            50,
            PlayerPositionType::MidfielderCenter,
            111,
            31,
            9000,
            PlayerSquadStatus::NotYetSet,
        );
        let club = Fx::club(Fx::squad_with(vec![star]));
        let ctx = SquadAssetContext::build(&club, Fx::date());
        let star_ref = club.teams.teams[0]
            .players
            .players
            .iter()
            .find(|p| p.id == 50)
            .unwrap();
        let class = ctx.classify(star_ref, Fx::date());
        assert_eq!(class, SquadAssetClass::FirstTeamUseful);
        assert!(class.is_first_team_protected());
        assert!(class.is_free_transfer_protected());
    }

    #[test]
    fn notyetset_recent_regular_is_first_team_useful() {
        // No reputation edge, mid CA, NotYetSet — but a full regular season
        // behind him. Prior-season minutes carry the classification.
        let mut regular = Fx::player(
            60,
            PlayerPositionType::MidfielderCenter,
            112,
            26,
            1000,
            PlayerSquadStatus::NotYetSet,
        );
        regular
            .statistics_history
            .items
            .push(Fx::season_row(2025, 30));
        let club = Fx::club(Fx::squad_with(vec![regular]));
        let ctx = SquadAssetContext::build(&club, Fx::date());
        let r = club.teams.teams[0]
            .players
            .players
            .iter()
            .find(|p| p.id == 60)
            .unwrap();
        assert_eq!(
            ctx.classify(r, Fx::date()),
            SquadAssetClass::FirstTeamUseful
        );
    }

    #[test]
    fn notyetset_blocked_young_prospect_is_development() {
        // Young, below the group level, with believed upside, buried behind
        // better midfielders → development profile (loanable, not surplus).
        let prospect = Fx::prospect(70, PlayerPositionType::MidfielderCenter, 100, 19);
        let club = Fx::club(Fx::squad_with(vec![prospect]));
        let ctx = SquadAssetContext::build(&club, Fx::date());
        let p = club.teams.teams[0]
            .players
            .players
            .iter()
            .find(|p| p.id == 70)
            .unwrap();
        let class = ctx.classify(p, Fx::date());
        assert_eq!(class, SquadAssetClass::ProspectDevelopment);
        // A prospect is loanable for development, but never free-transferred.
        assert!(!class.is_first_team_protected());
        assert!(class.is_free_transfer_protected());
    }

    #[test]
    fn notneeded_young_prospect_is_rescued_for_development() {
        // Explicit NotNeeded on a young player with real upside must NOT go
        // straight to free-transfer scrapheap — the guard keeps him a
        // development-loan asset (otherwise a CA-rank pass stamping NotNeeded
        // on a buried prospect makes him free-release-eligible).
        let mut prospect = Fx::prospect(71, PlayerPositionType::MidfielderCenter, 100, 19);
        prospect.contract.as_mut().unwrap().squad_status = PlayerSquadStatus::NotNeeded;
        let club = Fx::club(Fx::squad_with(vec![prospect]));
        let ctx = SquadAssetContext::build(&club, Fx::date());
        let p = club.teams.teams[0]
            .players
            .players
            .iter()
            .find(|p| p.id == 71)
            .unwrap();
        let class = ctx.classify(p, Fx::date());
        assert_eq!(class, SquadAssetClass::ProspectDevelopment);
        assert!(class.is_free_transfer_protected());
    }

    #[test]
    fn notneeded_ageing_player_is_still_true_surplus() {
        // An ageing NotNeeded player with no ceiling headroom stays genuine
        // surplus — the rescue is only for young players with upside.
        let mut vet = Fx::player(
            72,
            PlayerPositionType::MidfielderCenter,
            90,
            33,
            500,
            PlayerSquadStatus::NotNeeded,
        );
        vet.player_attributes.potential_ability = 90;
        let club = Fx::club(Fx::squad_with(vec![vet]));
        let ctx = SquadAssetContext::build(&club, Fx::date());
        let v = club.teams.teams[0]
            .players
            .players
            .iter()
            .find(|p| p.id == 72)
            .unwrap();
        assert_eq!(ctx.classify(v, Fx::date()), SquadAssetClass::TrueSurplus);
    }

    #[test]
    fn notyetset_clearly_below_low_rep_is_true_surplus() {
        // Old, well below the squad average, no reputation, no upside,
        // NotYetSet → genuine surplus that the disposal paths may move on.
        let fringe = Fx::player(
            80,
            PlayerPositionType::MidfielderCenter,
            85,
            33,
            500,
            PlayerSquadStatus::NotYetSet,
        );
        let club = Fx::club(Fx::squad_with(vec![fringe]));
        let ctx = SquadAssetContext::build(&club, Fx::date());
        let f = club.teams.teams[0]
            .players
            .players
            .iter()
            .find(|p| p.id == 80)
            .unwrap();
        let class = ctx.classify(f, Fx::date());
        assert_eq!(class, SquadAssetClass::TrueSurplus);
        assert!(!class.is_free_transfer_protected());
    }

    // ── veteran back-up keeper (the Pinsoglio profile) ──────────────────

    /// A 36-year-old third keeper in a normal three-man complement:
    /// far below the outfield-dominated squad average (and both better
    /// keepers), but content in the role and a model professional. He is
    /// the club's deliberate #3 — rotation depth, never `TrueSurplus`,
    /// so the size-trim / free-transfer sweeps leave him alone.
    #[test]
    fn content_veteran_third_keeper_is_rotation_not_surplus() {
        let second_gk = Fx::player(
            95,
            PlayerPositionType::Goalkeeper,
            112,
            27,
            1000,
            PlayerSquadStatus::NotYetSet,
        );
        let mut veteran = Fx::player(
            96,
            PlayerPositionType::Goalkeeper,
            85,
            36,
            1000,
            PlayerSquadStatus::MainBackupPlayer,
        );
        veteran.attributes.professionalism = 14.0;
        let club = Fx::club(Fx::squad_with(vec![second_gk, veteran]));
        let ctx = SquadAssetContext::build(&club, Fx::date());
        let v = club.teams.teams[0]
            .players
            .players
            .iter()
            .find(|p| p.id == 96)
            .unwrap();
        let class = ctx.classify(v, Fx::date());
        assert_eq!(class, SquadAssetClass::RotationUseful);
        assert!(class.is_free_transfer_protected());
    }

    /// The rescue is for a keeper who accepts the role — one agitating for
    /// a move (or unhappy) is disposed of normally.
    #[test]
    fn unsettled_veteran_third_keeper_is_not_rescued() {
        let second_gk = Fx::player(
            95,
            PlayerPositionType::Goalkeeper,
            112,
            27,
            1000,
            PlayerSquadStatus::NotYetSet,
        );
        let mut veteran = Fx::player(
            96,
            PlayerPositionType::Goalkeeper,
            85,
            36,
            1000,
            PlayerSquadStatus::MainBackupPlayer,
        );
        veteran.attributes.professionalism = 14.0;
        veteran.statuses.add(Fx::date(), PlayerStatusType::Unh);
        let club = Fx::club(Fx::squad_with(vec![second_gk, veteran]));
        let ctx = SquadAssetContext::build(&club, Fx::date());
        let v = club.teams.teams[0]
            .players
            .players
            .iter()
            .find(|p| p.id == 96)
            .unwrap();
        assert_eq!(ctx.classify(v, Fx::date()), SquadAssetClass::TrueSurplus);
    }

    /// The rescue is for the contented career deputy. An ambitious keeper
    /// still chasing a number-one shirt is not that man, and protecting
    /// him from every disposal path only parks him on a bench for good.
    #[test]
    fn ambitious_veteran_third_keeper_is_not_rescued() {
        let second_gk = Fx::player(
            95,
            PlayerPositionType::Goalkeeper,
            112,
            27,
            1000,
            PlayerSquadStatus::NotYetSet,
        );
        let mut veteran = Fx::player(
            96,
            PlayerPositionType::Goalkeeper,
            85,
            36,
            1000,
            PlayerSquadStatus::MainBackupPlayer,
        );
        veteran.attributes.professionalism = 14.0;
        veteran.attributes.ambition = 17.0;
        let club = Fx::club(Fx::squad_with(vec![second_gk, veteran]));
        let ctx = SquadAssetContext::build(&club, Fx::date());
        let v = club.teams.teams[0]
            .players
            .players
            .iter()
            .find(|p| p.id == 96)
            .unwrap();
        assert_eq!(ctx.classify(v, Fx::date()), SquadAssetClass::TrueSurplus);
    }

    /// Rank is not evidence of usefulness. In a three-man group every
    /// member is "top three" and the average he is measured against is his
    /// own two peers, so the rule protected all three keepers at every big
    /// club forever. Seasons without first-team football withdraw it.
    #[test]
    fn stalled_squad_player_loses_rank_protection() {
        let mut squad = Vec::new();
        for (id, ca) in [(90u32, 120u8), (91, 118), (92, 116)] {
            squad.push(Fx::player(
                id,
                PlayerPositionType::Goalkeeper,
                ca,
                28,
                1000,
                PlayerSquadStatus::MainBackupPlayer,
            ));
        }
        // The middle keeper: four seasons here, one league start each.
        for year in 2022..=2025 {
            squad[1]
                .statistics_history
                .season_ledger
                .push(Fx::league_season(year, 1, false));
        }
        let club = Fx::club(Fx::squad_with(squad));
        let ctx = SquadAssetContext::build(&club, Fx::date());
        let stalled = club.teams.teams[0]
            .players
            .players
            .iter()
            .find(|p| p.id == 91)
            .unwrap();
        assert_ne!(
            ctx.classify(stalled, Fx::date()),
            SquadAssetClass::FirstTeamUseful,
            "a nominal depth rank held for years without playing is not first-team usefulness"
        );
    }

    /// The loan machinery stops lending a player out after his second
    /// spell because he "should be sold, not loaned again" — but nothing
    /// ever sold him. This is that missing half.
    #[test]
    fn exhausted_loan_pathway_reads_as_surplus() {
        let mut squad = vec![
            Fx::player(
                90,
                PlayerPositionType::MidfielderCenter,
                125,
                27,
                1000,
                PlayerSquadStatus::FirstTeamRegular,
            ),
            Fx::player(
                91,
                PlayerPositionType::MidfielderCenter,
                122,
                26,
                1000,
                PlayerSquadStatus::FirstTeamRegular,
            ),
            Fx::player(
                92,
                PlayerPositionType::MidfielderCenter,
                120,
                26,
                1000,
                PlayerSquadStatus::MainBackupPlayer,
            ),
        ];
        // Two of the last four seasons out on loan, none of them played here.
        squad[2]
            .statistics_history
            .season_ledger
            .push(Fx::league_season(2022, 0, false));
        squad[2]
            .statistics_history
            .season_ledger
            .push(Fx::league_season(2023, 30, true));
        squad[2]
            .statistics_history
            .season_ledger
            .push(Fx::league_season(2024, 28, true));
        squad[2]
            .statistics_history
            .season_ledger
            .push(Fx::league_season(2025, 1, false));
        let club = Fx::club(Fx::squad_with(squad));
        let ctx = SquadAssetContext::build(&club, Fx::date());
        let stalled = club.teams.teams[0]
            .players
            .players
            .iter()
            .find(|p| p.id == 92)
            .unwrap();
        assert_eq!(
            ctx.classify(stalled, Fx::date()),
            SquadAssetClass::TrueSurplus,
            "a prime-age squad filler the club has stopped picking AND stopped lending out is surplus"
        );
    }

    /// With a genuine keeper glut (more than the normal complement) the
    /// rescue stands down — the extras really are surplus.
    #[test]
    fn veteran_keeper_in_a_glut_stays_surplus() {
        let second_gk = Fx::player(
            95,
            PlayerPositionType::Goalkeeper,
            112,
            27,
            1000,
            PlayerSquadStatus::NotYetSet,
        );
        let third_gk = Fx::player(
            97,
            PlayerPositionType::Goalkeeper,
            100,
            31,
            1000,
            PlayerSquadStatus::NotYetSet,
        );
        let mut veteran = Fx::player(
            96,
            PlayerPositionType::Goalkeeper,
            85,
            36,
            1000,
            PlayerSquadStatus::MainBackupPlayer,
        );
        veteran.attributes.professionalism = 14.0;
        let club = Fx::club(Fx::squad_with(vec![second_gk, third_gk, veteran]));
        let ctx = SquadAssetContext::build(&club, Fx::date());
        let v = club.teams.teams[0]
            .players
            .players
            .iter()
            .find(|p| p.id == 96)
            .unwrap();
        assert_eq!(ctx.classify(v, Fx::date()), SquadAssetClass::TrueSurplus);
    }

    #[test]
    fn notyetset_mid_player_is_rotation_not_surplus() {
        // Squad-average-ish, unremarkable reputation, no prior season — not
        // a starter, but clearly NOT surplus. Must land on a protected,
        // non-disposable class.
        let rotation = Fx::player(
            81,
            PlayerPositionType::MidfielderCenter,
            114,
            27,
            1000,
            PlayerSquadStatus::NotYetSet,
        );
        let club = Fx::club(Fx::squad_with(vec![rotation]));
        let ctx = SquadAssetContext::build(&club, Fx::date());
        let r = club.teams.teams[0]
            .players
            .players
            .iter()
            .find(|p| p.id == 81)
            .unwrap();
        let class = ctx.classify(r, Fx::date());
        assert_ne!(class, SquadAssetClass::TrueSurplus);
        assert!(class.is_free_transfer_protected());
    }

    // ── a proven regular outranks a fresh label ─────────────────────────

    /// The Litvinov case. A player who started 22 league games last season
    /// is relabelled `FirstTeamSquadRotation` by the monthly CA-rank pass —
    /// which ranks him against a position group that includes his club's
    /// holding midfielders. Three weeks into the new season the club has no
    /// evidence he has fallen out of favour, so the record has to outrank
    /// the label: he stays first-team protected and the automatic loan /
    /// listing sweeps leave him alone.
    #[test]
    fn rotation_label_does_not_erase_last_seasons_regular() {
        let mut regular = Fx::player(
            61,
            PlayerPositionType::MidfielderCenter,
            112,
            24,
            1000,
            PlayerSquadStatus::FirstTeamSquadRotation,
        );
        regular
            .statistics_history
            .items
            .push(Fx::season_row(2025, 22));
        let club = Fx::club(Fx::squad_with(vec![regular]));
        let ctx = SquadAssetContext::build(&club, Fx::date());
        let r = club.teams.teams[0]
            .players
            .players
            .iter()
            .find(|p| p.id == 61)
            .unwrap();
        let class = ctx.classify(r, Fx::date());
        assert_eq!(class, SquadAssetClass::FirstTeamUseful);
        assert!(
            class.is_first_team_protected(),
            "last season's regular must not be loanable depth on day one of the new season"
        );
    }

    /// The protection is evidence-bounded, not a permanent shield. Once the
    /// season has produced a real sample the label speaks for itself and the
    /// club may move him on.
    #[test]
    fn rotation_label_stands_once_the_season_has_a_real_sample() {
        let mut regular = Fx::player(
            62,
            PlayerPositionType::MidfielderCenter,
            112,
            24,
            1000,
            PlayerSquadStatus::FirstTeamSquadRotation,
        );
        regular
            .statistics_history
            .items
            .push(Fx::season_row(2025, 22));
        let mut players = Fx::squad_with(vec![regular]);
        // The club is deep into the season now.
        players[0].statistics.played = 20;
        let club = Fx::club(players);
        let ctx = SquadAssetContext::build(&club, Fx::date());
        let r = club.teams.teams[0]
            .players
            .players
            .iter()
            .find(|p| p.id == 62)
            .unwrap();
        assert_eq!(
            ctx.classify(r, Fx::date()),
            SquadAssetClass::RotationUseful,
            "with a real sample behind it the label is the club's live verdict"
        );
    }

    /// Regression: the season rollover opens a carried-forward row for the
    /// new season, so reading the highest season in the history read the
    /// *in-progress* one — and an ever-present looked like a 1-game bit-part
    /// player from the first matchday, exactly when the summer sweeps run.
    #[test]
    fn current_season_row_does_not_hide_last_seasons_record() {
        let mut regular = Fx::player(
            63,
            PlayerPositionType::MidfielderCenter,
            112,
            26,
            1000,
            PlayerSquadStatus::NotYetSet,
        );
        regular
            .statistics_history
            .items
            .push(Fx::season_row(2025, 30));
        // The new season has opened its row with one appearance in it.
        regular
            .statistics_history
            .items
            .push(Fx::season_row(2026, 1));
        let club = Fx::club(Fx::squad_with(vec![regular]));
        let ctx = SquadAssetContext::build(&club, Fx::date());
        let r = club.teams.teams[0]
            .players
            .players
            .iter()
            .find(|p| p.id == 63)
            .unwrap();
        assert_eq!(
            ctx.classify(r, Fx::date()),
            SquadAssetClass::FirstTeamUseful,
            "a 30-game season must not be hidden by the new season's own row"
        );
    }

    /// A deliberate `NotNeeded` decision still overrides the record — the
    /// club can always choose to move a regular on.
    #[test]
    fn not_needed_still_overrides_a_proven_regular() {
        let mut regular = Fx::player(
            64,
            PlayerPositionType::MidfielderCenter,
            112,
            29,
            1000,
            PlayerSquadStatus::NotNeeded,
        );
        regular
            .statistics_history
            .items
            .push(Fx::season_row(2025, 25));
        let club = Fx::club(Fx::squad_with(vec![regular]));
        let ctx = SquadAssetContext::build(&club, Fx::date());
        let r = club.teams.teams[0]
            .players
            .players
            .iter()
            .find(|p| p.id == 64)
            .unwrap();
        assert_eq!(ctx.classify(r, Fx::date()), SquadAssetClass::TrueSurplus);
    }

    // ── observable level, not the CA digit ──────────────────────────────

    #[test]
    fn high_ca_digit_with_poor_observable_level_is_surplus() {
        // The headline case. This player's hidden CA is stamped at 130 — the
        // top of the squad — but on the pitch he looks like an 85 (low
        // visible skill, no form). The coach never sees the digit, only the
        // level, so he is genuine surplus, NOT the de-facto starter his CA
        // would have made him under a CA-ranked classifier.
        let mut impostor = Fx::player(
            60,
            PlayerPositionType::MidfielderCenter,
            85,
            30,
            500,
            PlayerSquadStatus::NotYetSet,
        );
        impostor.player_attributes.current_ability = 130;
        let club = Fx::club(Fx::squad_with(vec![impostor]));
        let ctx = SquadAssetContext::build(&club, Fx::date());
        let p = club.teams.teams[0]
            .players
            .players
            .iter()
            .find(|p| p.id == 60)
            .unwrap();
        assert_eq!(ctx.classify(p, Fx::date()), SquadAssetClass::TrueSurplus);
    }

    #[test]
    fn strong_form_rescues_a_fringe_player_from_surplus() {
        // Same visible skill (a borderline-surplus 88), same everything —
        // except one has torn the league up all season. His results lift his
        // assessed level out of the surplus band (he is kept / evaluated,
        // never walked), while his no-form twin is genuine surplus. Results
        // drive the judgement, not the identical underlying skill.
        let make = |form: Option<(u16, f32)>| {
            let mut p = Fx::player(
                60,
                PlayerPositionType::MidfielderCenter,
                88,
                27,
                1000,
                PlayerSquadStatus::NotYetSet,
            );
            if let Some((games, rating)) = form {
                p = Fx::with_form(p, games, rating);
            }
            Fx::club(Fx::squad_with(vec![p]))
        };

        let no_form = make(None);
        let ctx = SquadAssetContext::build(&no_form, Fx::date());
        let p = no_form.teams.teams[0]
            .players
            .players
            .iter()
            .find(|p| p.id == 60)
            .unwrap();
        assert_eq!(
            ctx.classify(p, Fx::date()),
            SquadAssetClass::TrueSurplus,
            "no-form fringe player is surplus"
        );

        let in_form = make(Some((30, 7.8)));
        let ctx = SquadAssetContext::build(&in_form, Fx::date());
        let p = in_form.teams.teams[0]
            .players
            .players
            .iter()
            .find(|p| p.id == 60)
            .unwrap();
        let class = ctx.classify(p, Fx::date());
        assert_ne!(
            class,
            SquadAssetClass::TrueSurplus,
            "a strong performer must not be surplus"
        );
        assert!(class.is_free_transfer_protected());
    }

    #[test]
    fn training_performance_shifts_the_surplus_judgement() {
        // Two identical fringe players with no match minutes; the only fresh
        // signal is training. The diligent one is assessed strictly more
        // favourably than the slacker — training is the coach's read on the
        // players the surplus judgement most concerns, the ones who never get
        // on. `protection_rank` orders the classes most-protected first.
        let protection_rank = |c: SquadAssetClass| -> u8 {
            match c {
                SquadAssetClass::CorePlayer => 5,
                SquadAssetClass::FirstTeamUseful => 4,
                SquadAssetClass::RotationUseful => 3,
                SquadAssetClass::UnknownNeedsEvaluation => 2,
                SquadAssetClass::ProspectDevelopment => 1,
                SquadAssetClass::TrueSurplus => 0,
            }
        };
        let classify_with_training = |train: f32| {
            let mut p = Fx::player(
                60,
                PlayerPositionType::MidfielderCenter,
                95,
                27,
                1000,
                PlayerSquadStatus::NotYetSet,
            );
            for day in 1..=16 {
                use crate::club::player::training::{
                    SessionReport, observation::TrainingPlace, result::PlayerTrainingResult,
                };
                let at = Fx::date() - chrono::Duration::days(day);
                let mut session = PlayerTrainingResult::empty(p.id);
                session.report = Some(SessionReport {
                    date: at,
                    place: TrainingPlace {
                        club: Some(100),
                        team: None,
                    },
                    coach: 12,
                    position: p.position(),
                    session: crate::TrainingType::Passing,
                    ordinal: 0,
                    grade: train,
                });
                session.apply_to_player(&mut p, at);
            }
            let mut club = Fx::club(Fx::squad_with(vec![p]));
            let mut coach = crate::StaffStub::build();
            coach.id = 12;
            coach.contract = Some(crate::StaffClubContract::new(
                30_000,
                Fx::date() + chrono::Duration::days(365),
                crate::StaffPosition::Manager,
                crate::StaffStatus::Active,
            ));
            club.teams.teams[0].staffs.staffs.push(coach);
            let ctx = SquadAssetContext::build(&club, Fx::date());
            ctx.classify(club.teams.teams[0].players.find(60).unwrap(), Fx::date())
        };

        let slacker = classify_with_training(2.0);
        let grafter = classify_with_training(18.0);
        assert!(
            protection_rank(grafter) > protection_rank(slacker),
            "the hard trainer ({grafter:?}) must be assessed above the slacker ({slacker:?})",
        );
    }

    // ── evidence context ────────────────────────────────────────────────

    #[test]
    fn early_season_detected_from_thin_appearance_sample() {
        // A squad whose busiest player has only a handful of official games
        // is in the low-evidence regime.
        let club = Fx::club(Fx::squad_with(vec![]));
        let evidence = SquadEvidenceContext::current_season_sample(Fx::date(), &club);
        assert!(evidence.is_early_season());
        assert!(evidence.club_matches_proxy() < SquadEvidenceContext::LOW_EVIDENCE_MATCHES);
    }

    #[test]
    fn established_season_detected_once_matches_accumulate() {
        let mut players = Fx::squad_with(vec![]);
        // Give the busiest player a full league sample.
        players[0].statistics.played = 20;
        let club = Fx::club(players);
        let evidence = SquadEvidenceContext::current_season_sample(Fx::date(), &club);
        assert!(!evidence.is_early_season());
    }

    // ── class predicate semantics ───────────────────────────────────────

    #[test]
    fn predicate_semantics() {
        assert!(SquadAssetClass::CorePlayer.is_first_team_protected());
        assert!(SquadAssetClass::FirstTeamUseful.is_first_team_protected());
        assert!(!SquadAssetClass::RotationUseful.is_first_team_protected());
        assert!(!SquadAssetClass::ProspectDevelopment.is_first_team_protected());

        // Everything except genuine surplus is free-transfer protected.
        assert!(SquadAssetClass::UnknownNeedsEvaluation.is_free_transfer_protected());
        assert!(SquadAssetClass::RotationUseful.is_free_transfer_protected());
        assert!(!SquadAssetClass::TrueSurplus.is_free_transfer_protected());
    }

    #[test]
    fn facade_matches_context() {
        let club = Fx::club(Fx::squad_with(vec![]));
        let best = &club.teams.teams[0].players.players[0];
        assert_eq!(
            SquadAssetProtection::classify(best, &club, Fx::date()),
            SquadAssetContext::build(&club, Fx::date()).classify(best, Fx::date())
        );
    }

    /// WI-3: the development LABEL is a claim about standing, and the
    /// class only follows it while the standing does.
    ///
    /// `HotProspectForTheFuture` short-circuited straight to
    /// `ProspectDevelopment` — a class that is not first-team protected —
    /// with no ability, rank or level check at all. Since a teenager gets
    /// that label from his birth year, the club's own best forward read as
    /// a loan asset to every path downstream.
    #[test]
    fn a_prospect_label_on_the_best_man_in_a_contested_group_is_not_a_loan_asset() {
        let club = Fx::club(vec![
            Fx::player(
                1,
                PlayerPositionType::Striker,
                150,
                19,
                200,
                PlayerSquadStatus::HotProspectForTheFuture,
            ),
            Fx::player(
                2,
                PlayerPositionType::Striker,
                140,
                27,
                200,
                PlayerSquadStatus::FirstTeamRegular,
            ),
            Fx::player(
                3,
                PlayerPositionType::Striker,
                135,
                25,
                200,
                PlayerSquadStatus::FirstTeamRegular,
            ),
        ]);
        let ctx = SquadAssetContext::build(&club, Fx::date());
        let best = club.teams.teams[0].players.players.first().unwrap();
        assert_eq!(
            ctx.classify(best, Fx::date()),
            SquadAssetClass::CorePlayer,
            "the best man in a contested group is a core player at any age"
        );
        assert!(ctx.classify(best, Fx::date()).is_first_team_protected());
    }

    /// …and the same label on a boy behind the starting slots still means
    /// what it says. The forward group starts two, so rank 4 of five is
    /// squarely a development case.
    #[test]
    fn a_prospect_label_behind_the_starting_slots_is_still_a_loan_asset() {
        let mut players = vec![Fx::player(
            1,
            PlayerPositionType::Striker,
            90,
            19,
            200,
            PlayerSquadStatus::HotProspectForTheFuture,
        )];
        for (id, ca) in [(2u32, 150u8), (3, 145), (4, 140), (5, 135)] {
            players.push(Fx::player(
                id,
                PlayerPositionType::Striker,
                ca,
                27,
                200,
                PlayerSquadStatus::FirstTeamRegular,
            ));
        }
        let club = Fx::club(players);
        let ctx = SquadAssetContext::build(&club, Fx::date());
        let buried = club.teams.teams[0].players.players.first().unwrap();
        assert_eq!(
            ctx.classify(buried, Fx::date()),
            SquadAssetClass::ProspectDevelopment
        );
    }

    /// Rank is read across the FIRST TEAM's own depth chart, which
    /// includes the squads it registers its youngsters in. A boy filed in
    /// the U20 who is one of the club's two best forwards ranks where his
    /// ability puts him, not behind everybody by default.
    #[test]
    fn a_youth_registration_still_ranks_inside_the_first_teams_depth_chart() {
        let mut club = Fx::club(vec![
            Fx::player(
                2,
                PlayerPositionType::Striker,
                140,
                27,
                200,
                PlayerSquadStatus::FirstTeamRegular,
            ),
            Fx::player(
                3,
                PlayerPositionType::Striker,
                90,
                24,
                200,
                PlayerSquadStatus::MainBackupPlayer,
            ),
        ]);
        let youngster = Fx::player(
            1,
            PlayerPositionType::Striker,
            150,
            19,
            200,
            PlayerSquadStatus::HotProspectForTheFuture,
        );
        let u20 = TeamBuilder::new()
            .id(20)
            .league_id(None)
            .club_id(100)
            .name("U20".to_string())
            .slug("u20".to_string())
            .team_type(TeamType::U20)
            .players(PlayerCollection::new(vec![youngster]))
            .staffs(StaffCollection::new(Vec::new()))
            .reputation(TeamReputation::new(3000, 3000, 3000))
            .training_schedule(TrainingSchedule::new(
                NaiveTime::from_hms_opt(9, 0, 0).unwrap(),
                NaiveTime::from_hms_opt(15, 0, 0).unwrap(),
            ))
            .build()
            .unwrap();
        club.teams.teams.push(u20);

        let ctx = SquadAssetContext::build(&club, Fx::date());
        let senior = club.teams.teams[0].players.players.first().unwrap();
        assert_eq!(
            ctx.classify(senior, Fx::date()),
            SquadAssetClass::FirstTeamUseful,
            "the senior is no longer the de-facto best: the boy in the U20 is above him"
        );
    }
}
