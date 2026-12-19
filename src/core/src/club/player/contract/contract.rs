use crate::TeamType;
use crate::club::staff::coach::projection::BorrowerPlayingTime;
use crate::transfers::loan::LoanPayments;
use crate::transfers::squad::bands::TierBands;
use crate::{Player, PlayerFieldPositionGroup};
use chrono::Duration;
use chrono::NaiveDateTime;
pub use chrono::prelude::{DateTime, Datelike, NaiveDate, Utc};

#[derive(Debug, Clone, PartialEq)]
pub enum ContractType {
    PartTime,
    FullTime,
    Amateur,
    Youth,
    NonContract,
    Loan,
}

/// What a club of a given reputation expects of a starter, per position
/// group — the divisional baseline the recruitment brief already shops
/// against, read from the club's OWN side of the desk.
///
/// Until this existed the level lived only on the buy side: a club could
/// decide its striker was below the standard it recruits at and go
/// shopping, while every sell-side reading — squad status, asset class,
/// the listing sweeps, the renewal clock — kept measuring the same man
/// against his squad-mates and found him fine. The anchor closes that gap
/// with three bands below the starter baseline: within the club's own
/// upgrade tolerance is key-player territory, one upgrade band lower is
/// still a regular, the recommendation floor lower still is rotation
/// depth, and below that a player is a backup wherever he ranks.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ClubLevelAnchor {
    score: f32,
    tolerance: i16,
}

impl ClubLevelAnchor {
    /// Points under the key-player floor a regular may sit — the brief's
    /// own upgrade tolerance for a tier-A / tier-B shirt.
    pub const REGULAR_BAND: i16 = 8;
    /// Points under the key-player floor rotation depth may sit — the
    /// recommendation desk's admission floor below the baseline.
    pub const ROTATION_BAND: i16 = 20;

    /// The anchor for a club whose reputation `overall_score` is `score`.
    pub fn for_reputation(score: f32) -> Self {
        ClubLevelAnchor {
            score: score.clamp(0.0, 1.0),
            tolerance: TierBands::tier_quality_tolerance_score(score),
        }
    }

    /// Remove the starter curve's positional offset for worldwide reporting.
    pub fn reporting_level(level: f32, group: PlayerFieldPositionGroup) -> f32 {
        (level - f32::from(TierBands::group_baseline_offset(group))).clamp(1.0, 200.0)
    }

    /// Expected starter ability in this group at this club.
    pub fn starter_level(&self, group: PlayerFieldPositionGroup) -> u8 {
        TierBands::tier_starter_ca_score(self.score, group)
    }

    /// Lowest ability the club still reads as a key man in this group.
    pub fn key_floor(&self, group: PlayerFieldPositionGroup) -> i16 {
        self.starter_level(group) as i16 - self.tolerance
    }

    /// Lowest ability the club still reads as a first-team regular.
    pub fn regular_floor(&self, group: PlayerFieldPositionGroup) -> i16 {
        self.key_floor(group) - Self::REGULAR_BAND
    }

    /// Lowest ability the club still reads as rotation depth. Below it a
    /// player is not first-team quality for this club at all.
    pub fn rotation_floor(&self, group: PlayerFieldPositionGroup) -> i16 {
        self.key_floor(group) - Self::ROTATION_BAND
    }

    /// The strongest club standing whose regular floor this ability clears:
    /// [`Self::regular_floor`] read the other way, so where a man reads as
    /// starting is where a club reads him as starting.
    pub fn highest_standing_for(ability: u8, group: PlayerFieldPositionGroup) -> f32 {
        let clears =
            |score: f32| Self::for_reputation(score).regular_floor(group) <= ability as i16;
        if clears(1.0) {
            return 1.0;
        }
        if !clears(0.0) {
            return 0.0;
        }
        let (mut low, mut high) = (0.0_f32, 1.0_f32);
        for _ in 0..12 {
            let middle = (low + high) * 0.5;
            if clears(middle) {
                low = middle;
            } else {
                high = middle;
            }
        }
        low
    }

    /// Whether an ability clears the club's key-player floor in this group.
    pub fn meets_key_level(&self, ability: u8, group: PlayerFieldPositionGroup) -> bool {
        ability as i16 >= self.key_floor(group)
    }

    /// Whether an ability sits below everything the club calls first-team
    /// quality in this group.
    pub fn is_below_rotation_band(&self, ability: u8, group: PlayerFieldPositionGroup) -> bool {
        (ability as i16) < self.rotation_floor(group)
    }

    /// The highest senior label an ability may carry at this club.
    pub fn label_cap(&self, ability: u8, group: PlayerFieldPositionGroup) -> PlayerSquadStatus {
        let ability = ability as i16;
        if ability >= self.key_floor(group) {
            PlayerSquadStatus::KeyPlayer
        } else if ability >= self.regular_floor(group) {
            PlayerSquadStatus::FirstTeamRegular
        } else if ability >= self.rotation_floor(group) {
            PlayerSquadStatus::FirstTeamSquadRotation
        } else {
            PlayerSquadStatus::MainBackupPlayer
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum PlayerSquadStatus {
    Invalid,
    NotYetSet,
    KeyPlayer,
    FirstTeamRegular,
    FirstTeamSquadRotation,
    MainBackupPlayer,
    HotProspectForTheFuture,
    DecentYoungster,
    NotNeeded,
    SquadStatusCount,
}

impl PlayerSquadStatus {
    /// Empty for the statuses no player is shown with.
    pub fn i18n_key(&self) -> &'static str {
        match self {
            PlayerSquadStatus::KeyPlayer => "squad_key_player",
            PlayerSquadStatus::FirstTeamRegular => "squad_first_team_regular",
            PlayerSquadStatus::FirstTeamSquadRotation => "squad_rotation",
            PlayerSquadStatus::MainBackupPlayer => "squad_backup_player",
            PlayerSquadStatus::HotProspectForTheFuture => "squad_hot_prospect",
            PlayerSquadStatus::DecentYoungster => "squad_decent_youngster",
            PlayerSquadStatus::NotNeeded => "squad_not_needed",
            PlayerSquadStatus::NotYetSet
            | PlayerSquadStatus::Invalid
            | PlayerSquadStatus::SquadStatusCount => "",
        }
    }

    /// Seniority order used when comparing squad-role promises in contract
    /// negotiation (higher = more senior). Single source of truth — the
    /// acceptance handler, the renewal AI, and the reactive renewal path all
    /// rank a demanded role against the current one through this.
    pub fn seniority_rank(&self) -> u8 {
        match self {
            PlayerSquadStatus::KeyPlayer => 7,
            PlayerSquadStatus::FirstTeamRegular => 6,
            PlayerSquadStatus::HotProspectForTheFuture => 5,
            PlayerSquadStatus::FirstTeamSquadRotation => 4,
            PlayerSquadStatus::MainBackupPlayer => 3,
            PlayerSquadStatus::DecentYoungster => 2,
            PlayerSquadStatus::NotNeeded => 1,
            _ => 0,
        }
    }

    /// Squad status from the player's current-ability rank **within his own
    /// position group**, made position-slot-aware so a winner-take-all
    /// position — above all goalkeeper — is judged against how many players
    /// actually start there, not a flat percentile of the group.
    ///
    /// The old percentile model was calibrated for a ~25-man outfield squad
    /// and broke for small groups: a club carries only 2-3 keepers and
    /// exactly one plays, so the clear number-two landed in the 0.15-0.40
    /// "First Team Regular" band even though he never starts. Ranking
    /// against the group's [`typical_starters`](PlayerFieldPositionGroup::typical_starters)
    /// instead makes the second keeper a backup, while leaving the roomier
    /// outfield groups essentially where they were.
    ///
    /// `team_cas` is this group's current abilities, in any order: only
    /// how many there are, how many beat him and their average are read.
    pub fn calculate<'a, I>(
        player_ca: u8,
        player_age: u8,
        group: PlayerFieldPositionGroup,
        team_cas: I,
    ) -> Self
    where
        I: IntoIterator<Item = &'a u8>,
        I::IntoIter: Clone,
    {
        let team_cas = team_cas.into_iter();
        let squad_size = team_cas.clone().count();
        if squad_size == 0 {
            return PlayerSquadStatus::FirstTeamRegular;
        }

        // Find player's rank in his position group (0 = best).
        let rank = team_cas.clone().filter(|&&ca| ca > player_ca).count();

        // The starting XI slots at this position are "regular" territory;
        // the best slice of them are key players. Rotation depth beyond the
        // XI is one slot per two starters — but a keeper doesn't rotate, he
        // is first choice or a backup, so goalkeeping gets no rotation tier
        // and keeps two backup slots before the rest are surplus.
        let starters = group.typical_starters();
        let key_cutoff = starters.div_ceil(3).max(1);
        let is_goalkeeper = matches!(group, PlayerFieldPositionGroup::Goalkeeper);
        let rotation_slots = if is_goalkeeper {
            0
        } else {
            (starters / 2).max(1)
        };
        let regular_cutoff = starters;
        let rotation_cutoff = regular_cutoff + rotation_slots;
        let backup_cutoff = rotation_cutoff + if is_goalkeeper { 2 } else { starters };

        // A label follows RANK; "prospect" is what a club calls a
        // youngster who is not yet in the side. Reading the birth year
        // first made every teenager a prospect however he ranked — so a
        // nineteen-year-old who was his club's first-choice forward was
        // filed as a Hot Prospect, which short-circuits the asset
        // classifier to a development-loan asset, scores 0.45 on the
        // market's importance model, and told every loan path he was
        // there to be borrowed. A teenager inside the starting slots takes
        // the senior ladder like anyone else; behind them he keeps the
        // youth labels, which is what they are for.
        if player_age <= 19 && rank >= regular_cutoff {
            return Self::youth_label(player_ca, team_cas);
        }

        if rank < key_cutoff {
            PlayerSquadStatus::KeyPlayer
        } else if rank < regular_cutoff {
            PlayerSquadStatus::FirstTeamRegular
        } else if rank < rotation_cutoff {
            PlayerSquadStatus::FirstTeamSquadRotation
        } else if rank < backup_cutoff {
            PlayerSquadStatus::MainBackupPlayer
        } else {
            PlayerSquadStatus::NotNeeded
        }
    }

    /// [`calculate`](Self::calculate) with the club's own LEVEL as a ceiling
    /// on the label.
    ///
    /// Rank inside the group says who the club's best striker is; it says
    /// nothing about whether he is a striker for THIS club. A two-starter
    /// group hands out "Key Player" and "First Team Regular" to its best two
    /// bodies unconditionally, so a giant whose forwards were far below what
    /// its reputation buys everywhere else in the game read them as its key
    /// men — and every protection, renewal threshold and team-sheet bonus
    /// downstream believed it. The anchor is the same divisional starter
    /// baseline the buy side already shops against: below it by the club's
    /// own tolerance a player cannot be a key man, a band further down not
    /// a regular, a band further still only a backup. The cap only ever
    /// lowers a label — rank still decides between players who clear it —
    /// and it never manufactures `NotNeeded`, which stays a rank verdict.
    /// Youth labels are untouched.
    pub fn calculate_at_level<'a, I>(
        player_ca: u8,
        player_age: u8,
        group: PlayerFieldPositionGroup,
        team_cas: I,
        level: Option<ClubLevelAnchor>,
    ) -> Self
    where
        I: IntoIterator<Item = &'a u8>,
        I::IntoIter: Clone,
    {
        let by_rank = Self::calculate(player_ca, player_age, group, team_cas);
        Self::cap_at_level(by_rank, player_ca, player_age, group, level)
    }

    /// Apply the club's level as a ceiling on an already-decided label —
    /// the last word after rank, the minutes-based honesty cap and the
    /// "still starting every week" floor have had theirs. The floor exists
    /// so a regular is not relabelled a backup because a pricier signing
    /// outranks him on ability; it must not turn a below-level starter's
    /// weekly selection (he plays because the club has nobody better) back
    /// into a first-team label the club would never recruit at.
    pub fn cap_at_level(
        status: PlayerSquadStatus,
        player_ca: u8,
        player_age: u8,
        group: PlayerFieldPositionGroup,
        level: Option<ClubLevelAnchor>,
    ) -> Self {
        let Some(level) = level else {
            return status;
        };
        // No age exemption: a teenager who reaches a senior label reaches
        // it on rank, so the club's own level caps him exactly as it caps
        // everybody else. The two development labels sit off the senior
        // ladder entirely and are left alone by the comparison below,
        // which is where "youth labels are untouched" actually lives.
        let _ = player_age;
        let cap = level.label_cap(player_ca, group);
        if Self::senior_ladder(&cap) < Self::senior_ladder(&status) {
            cap
        } else {
            status
        }
    }

    /// A planned role, lowered to the one the man would actually hold on
    /// arrival. A club cannot promise a shirt its own depth chart gives to
    /// somebody else; a development promise is not a claim on a shirt and
    /// passes through, and an arrival off the senior ladder (a surplus body,
    /// or a boy still behind the starters) is what gets promised instead.
    pub fn capped_at(&self, arrival: &PlayerSquadStatus) -> PlayerSquadStatus {
        if matches!(
            self,
            PlayerSquadStatus::HotProspectForTheFuture | PlayerSquadStatus::DecentYoungster
        ) {
            return self.clone();
        }
        if Self::senior_ladder(arrival) < Self::senior_ladder(self) {
            arrival.clone()
        } else {
            self.clone()
        }
    }

    /// The two development labels, chosen on how the youngster compares
    /// with the squad he is registered in. The one place both the rank
    /// ladder and the youth-squad path mint them, so they can never drift.
    fn youth_label<'a>(
        player_ca: u8,
        team_cas: impl Iterator<Item = &'a u8> + Clone,
    ) -> PlayerSquadStatus {
        let size = team_cas.clone().count();
        if size == 0 {
            return PlayerSquadStatus::HotProspectForTheFuture;
        }
        let avg_ca = team_cas.map(|&c| c as u32).sum::<u32>() / size as u32;
        if (player_ca as u32) >= avg_ca {
            PlayerSquadStatus::HotProspectForTheFuture
        } else {
            PlayerSquadStatus::DecentYoungster
        }
    }

    /// Senior-ladder height for the level cap: only the four senior labels
    /// are ordered; everything else sits below them and is never capped.
    fn senior_ladder(status: &PlayerSquadStatus) -> u8 {
        match status {
            PlayerSquadStatus::KeyPlayer => 4,
            PlayerSquadStatus::FirstTeamRegular => 3,
            PlayerSquadStatus::FirstTeamSquadRotation => 2,
            PlayerSquadStatus::MainBackupPlayer => 1,
            _ => 0,
        }
    }

    /// Like [`calculate`](Self::calculate), but aware of WHICH squad the
    /// ranking runs in. Senior role labels are club-level promises owned
    /// only by squads listed in [`TeamType::owns_squad_status`]. On a
    /// development or parking squad (Reserve, U18..U23) ranking whoever is
    /// parked there against reserve teammates would crown a journeyman
    /// third keeper "Key Player" of a squad that has no key players — so
    /// there a youngster still gets his prospect label refreshed, while a
    /// senior keeps the label he carried, collapsed to at most backup:
    /// being sent to the reserves IS the club's verdict on his first-team
    /// role.
    pub fn calculate_for_team(
        team_type: TeamType,
        current: &PlayerSquadStatus,
        player_ca: u8,
        player_age: u8,
        group: PlayerFieldPositionGroup,
        team_cas: &[u8],
    ) -> Self {
        if team_type.owns_squad_status() {
            return Self::calculate(player_ca, player_age, group, team_cas);
        }
        // A development or parking squad refreshes a youngster's prospect
        // label against the squad he is actually in — never the senior
        // ladder, which this squad does not own. (The rank-first rule in
        // `calculate` is about the FIRST TEAM's own ranking; ranking a boy
        // against his U20 team-mates would crown one of them a key player
        // of a squad that has none.)
        if player_age <= 19 {
            return Self::youth_label(player_ca, team_cas.iter());
        }
        match current {
            PlayerSquadStatus::KeyPlayer
            | PlayerSquadStatus::FirstTeamRegular
            | PlayerSquadStatus::FirstTeamSquadRotation => PlayerSquadStatus::MainBackupPlayer,
            // An adult on a squad that doesn't own squad labels still HAS a
            // standing — he is somebody's backup. Leaving `NotYetSet` alone
            // made it permanent for every 20+ player on a reserve or
            // U20-U23 roster, and "not yet evaluated" is read as protected
            // by every disposal path there is: the asset classifier returns
            // `UnknownNeedsEvaluation`, which blocks release, wage-relief
            // sales, the idle-utilisation sweep and the size trim, while
            // renewals keep firing because the no-football-case test only
            // looks at backups and unwanted players. The result was a
            // permanently un-moveable senior whose contract renewed forever.
            // Backup is the right label for the same reason the arm above
            // demotes to it: this squad does not own first-team standing.
            // A youth label is minted at nineteen and nowhere else. Kept
            // past that it outlived the boy it described: a "prospect" of
            // twenty-four whom every renewal, listing and release path
            // still read as one.
            PlayerSquadStatus::NotYetSet
            | PlayerSquadStatus::HotProspectForTheFuture
            | PlayerSquadStatus::DecentYoungster => PlayerSquadStatus::MainBackupPlayer,
            other => other.clone(),
        }
    }

    /// Whether the label still speaks when another squad of the club picks
    /// him. A surplus verdict is the club's decision about the man and holds
    /// wherever he is registered; a role claim or a prospect label ranks him
    /// only inside the squad that awarded it.
    pub fn carries_across_squads(&self) -> bool {
        matches!(
            self,
            PlayerSquadStatus::NotNeeded | PlayerSquadStatus::Invalid
        )
    }

    /// The same label re-read as a **first-team** designation, given the
    /// squad that minted it.
    ///
    /// B and Second teams deliberately own squad labels — they are branded
    /// senior sides with their own captain, hierarchy and dressing room, and
    /// their best midfielder genuinely is their key player. That standing is
    /// real *inside that squad*.
    ///
    /// It is not a first-team promise, and every disposal and market path
    /// reads these labels as exactly that: `KeyPlayer` short-circuits the
    /// asset classifier to `CorePlayer`, which blocks release, the loan-out
    /// scan, wage-relief sales, the idle sweep, the size trim and the
    /// renewal cutoff — while telling buyers he is the seller's untouchable.
    /// The result was a prime-age player parked in a B side forever: too
    /// "important" to sell, too "important" to release, and never picked.
    ///
    /// So: standing stays with the squad that awarded it; only the first
    /// team can promise first-team football. Development labels
    /// (`HotProspectForTheFuture` / `DecentYoungster`) and explicit surplus
    /// verdicts survive unchanged — those mean the same thing at any tier.
    pub fn as_first_team_designation(&self, squad_tier: TeamType) -> PlayerSquadStatus {
        if matches!(squad_tier, TeamType::Main) {
            return self.clone();
        }
        match self {
            PlayerSquadStatus::KeyPlayer
            | PlayerSquadStatus::FirstTeamRegular
            | PlayerSquadStatus::FirstTeamSquadRotation => PlayerSquadStatus::MainBackupPlayer,
            other => other.clone(),
        }
    }
}

#[derive(Debug, Clone)]
pub enum PlayerTransferStatus {
    TransferListed,
    LoadListed,
    TransferAndLoadListed,
}

#[derive(Debug, Clone)]
pub struct PlayerClubContract {
    pub shirt_number: Option<u8>,

    pub salary: u32,
    pub contract_type: ContractType,
    pub squad_status: PlayerSquadStatus,

    pub is_transfer_listed: bool,
    pub transfer_status: Option<PlayerTransferStatus>,

    pub started: Option<NaiveDate>,
    pub expiration: NaiveDate,

    pub loan_from_club_id: Option<u32>,
    pub loan_from_team_id: Option<u32>,
    pub loan_to_club_id: Option<u32>,

    /// Fee the parent club pays the borrowing club per official match played.
    /// Incentivises the borrowing club to give the player minutes.
    pub loan_match_fee: Option<u32>,
    pub loan_payments: Option<Box<LoanPayments>>,

    /// Percentage (0-100) of the player's wage the BORROWING club covers.
    /// The remainder is paid by the parent club. Defaults to 100 (full
    /// wage paid by borrower) when omitted.
    pub loan_wage_contribution_pct: Option<u8>,
    /// Optional future fee agreed at loan signing (obligation or option).
    /// Triggered at loan end via a separate transfer record.
    pub loan_future_fee: Option<u32>,
    /// A binding purchase. An undisclosed fee settles at the player's value at expiry.
    pub loan_future_fee_obligation: bool,
    /// Parent club may recall the loan at any time after this date.
    pub loan_recall_available_after: Option<NaiveDate>,
    /// Minimum number of official matches the borrowing club has to give
    /// the player; breaching it allows recall and/or waives the match fee.
    pub loan_min_appearances: Option<u16>,
    /// Expected opportunities over the whole term when the appearance clause was offered.
    pub loan_expected_fixtures: Option<u16>,
    pub loan_playing_time: Option<BorrowerPlayingTime>,
    /// The borrowing department's dated assessment at offer time. A change
    /// of registration can temporarily leave its coach without a local read.
    pub loan_arrival_assessment: Option<(NaiveDate, u8)>,
    /// Two dated observations support the arrival grade until local review.
    pub loan_drills_confirmed: bool,
    /// Next attempt to replace the temporary reading with local evidence.
    pub loan_review_due: Option<NaiveDate>,

    pub bonuses: Vec<ContractBonus>,
    pub clauses: Vec<ContractClause>,

    /// Year of the most recent yearly-wage-rise application. The clause is
    /// recurring (not consumed) and the apply helper is invoked daily, so
    /// without a per-year memo a same-day double call would double-apply
    /// the rise. Cleared by `new()` to None.
    pub last_yearly_rise_year: Option<i32>,
    /// Year in which the loyalty bonus was last paid. Loyalty pays once
    /// per contract anniversary; this guards against duplicate payments
    /// when end-of-period or anniversary checks fire more than once.
    pub last_loyalty_paid_year: Option<i32>,
    /// The signing club has paid the signing bonuses on this contract.
    pub signing_bonus_paid: bool,
    /// Last payday for the owner's portion of this loan contract.
    pub parent_wages_paid_on: Option<NaiveDate>,

    /// Squad-status role promised to the player at signing/renewal, with the
    /// date it stops binding. Held separately from `squad_status` — which the
    /// monthly CA-rank pass overwrites — so a negotiated role ("you'll be a
    /// first-team regular") isn't silently wiped within a month. The squad-
    /// status updater treats an unexpired promise as a *floor* on
    /// `squad_status`; past the expiry it's cleared and stops binding.
    pub promised_squad_status: Option<(PlayerSquadStatus, NaiveDate)>,
}

impl Player {
    /// Annual salary billed on the club roster where the player is registered.
    pub fn roster_wage(&self) -> u32 {
        match (&self.contract, &self.contract_loan) {
            (Some(parent), Some(loan)) => loan.salary.min(parent.salary),
            (None, Some(contract)) | (Some(contract), None) => contract.salary,
            (None, None) => 0,
        }
    }

    /// Annual salary the owner pays, including its retained share during a loan.
    pub fn owner_wage(&self) -> u32 {
        self.contract
            .as_ref()
            .map_or(0, |c| c.salary)
            .saturating_sub(self.contract_loan.as_ref().map_or(0, |loan| loan.salary))
    }
}

impl PlayerClubContract {
    pub(crate) fn outstanding_signing_bonus(&self) -> i64 {
        if self.signing_bonus_paid {
            return 0;
        }
        self.bonuses
            .iter()
            .filter(|b| matches!(b.bonus_type, ContractBonusType::SigningBonus))
            .map(|b| i64::from(b.value.max(0)))
            .sum()
    }

    pub(crate) fn take_signing_bonus(&mut self) -> i64 {
        let amount = self.outstanding_signing_bonus();
        if amount > 0 {
            self.signing_bonus_paid = true;
        }
        amount
    }

    pub(crate) fn transfer_expiry(start: NaiveDate, years: u8) -> Option<NaiveDate> {
        start.checked_add_signed(Duration::days(i64::from(years) * 365))
    }

    /// How long a negotiated role binds — a season, whether it was agreed
    /// at signing or won in a renewal.
    pub const PROMISE_BINDING_DAYS: i64 = 365;

    /// Every field except salary, type and expiry starts empty. The three
    /// public constructors differ only in those three values, so the
    /// default row lives here and they stamp what makes them distinct.
    fn empty(salary: u32, expiration: NaiveDate, contract_type: ContractType) -> Self {
        PlayerClubContract {
            shirt_number: None,
            salary,
            contract_type,
            squad_status: PlayerSquadStatus::NotYetSet,
            transfer_status: None,
            is_transfer_listed: false,
            started: Option::None,
            expiration,
            loan_from_club_id: None,
            loan_from_team_id: None,
            loan_to_club_id: None,
            loan_match_fee: None,
            loan_payments: None,
            loan_wage_contribution_pct: None,
            loan_future_fee: None,
            loan_future_fee_obligation: false,
            loan_recall_available_after: None,
            loan_min_appearances: None,
            loan_expected_fixtures: None,
            loan_playing_time: None,
            loan_arrival_assessment: None,
            loan_drills_confirmed: false,
            loan_review_due: None,
            bonuses: vec![],
            clauses: vec![],
            last_yearly_rise_year: None,
            last_loyalty_paid_year: None,
            signing_bonus_paid: false,
            parent_wages_paid_on: None,
            promised_squad_status: None,
        }
    }

    pub fn new(salary: u32, expired: NaiveDate) -> Self {
        Self::empty(salary, expired, ContractType::FullTime)
    }

    pub fn new_youth(salary: u32, expiration: NaiveDate) -> Self {
        Self::empty(salary, expiration, ContractType::Youth)
    }

    pub fn new_loan(
        salary: u32,
        expiration: NaiveDate,
        from_club_id: u32,
        from_team_id: u32,
        to_club_id: u32,
    ) -> Self {
        Self {
            loan_from_club_id: Some(from_club_id),
            loan_from_team_id: Some(from_team_id),
            loan_to_club_id: Some(to_club_id),
            ..Self::empty(salary, expiration, ContractType::Loan)
        }
    }

    /// Stamp the day the agreement began. Loan machinery reasons from
    /// elapsed time — how many fixtures the borrowing club has played
    /// since the player walked in — so a spell without a start date is
    /// invisible to every audit that looks at it.
    pub fn starting_on(mut self, date: NaiveDate) -> Self {
        self.started = Some(date);
        self
    }

    pub fn with_loan_match_fee(mut self, fee: u32) -> Self {
        self.loan_match_fee = Some(fee);
        self
    }

    pub fn with_loan_wage_contribution(mut self, pct: u8) -> Self {
        self.loan_wage_contribution_pct = Some(pct.min(100));
        self
    }

    pub fn loan_wage_share_of(&self, parent_wage: u32) -> u8 {
        if parent_wage == 0 {
            return 0;
        }
        let wage = u64::from(self.salary.min(parent_wage));
        let parent = u64::from(parent_wage);
        ((wage * 100 + parent / 2) / parent) as u8
    }

    pub fn set_loan_wage(&mut self, borrower_wage: u32, parent_wage: u32) {
        self.salary = borrower_wage.min(parent_wage);
        self.loan_wage_contribution_pct = Some(self.loan_wage_share_of(parent_wage));
    }

    pub(crate) const ARRIVAL_DAYS: i64 = 42;

    pub(crate) fn plan_loan_review(&mut self, date: NaiveDate) {
        let Some((offered, _)) = self.loan_arrival_assessment else {
            return;
        };
        let last =
            (offered + Duration::days(Self::ARRIVAL_DAYS)).min(self.expiration - Duration::days(1));
        self.loan_review_due = Some((date + Duration::weeks(1)).min(last).max(date));
    }

    pub(crate) fn arrival_grade(&self, club: u32, today: NaiveDate) -> Option<u8> {
        let (offered, grade) = self.loan_arrival_assessment?;
        (grade > 0
            && self.loan_to_club_id == Some(club)
            && self.started.is_none_or(|start| start <= today)
            && (0..=Self::ARRIVAL_DAYS).contains(&(today - offered).num_days())
            && today < self.expiration)
            .then_some(grade)
    }

    pub fn with_loan_future_fee(mut self, fee: u32, obligation: bool) -> Self {
        self.loan_future_fee = Some(fee);
        self.loan_future_fee_obligation = obligation;
        self
    }

    pub fn has_loan_purchase_clause(&self) -> bool {
        self.loan_future_fee_obligation || self.loan_future_fee.is_some()
    }

    /// The deal fixes the amount when one was agreed, including an explicit zero.
    pub fn loan_purchase_fee(&self, current_value: impl FnOnce() -> f64) -> Option<u32> {
        self.loan_future_fee.or_else(|| {
            self.loan_future_fee_obligation
                .then(|| current_value().round() as u32)
        })
    }

    pub fn with_loan_recall(mut self, after: NaiveDate) -> Self {
        self.loan_recall_available_after = Some(after);
        self
    }

    pub fn with_loan_min_appearances(mut self, min: u16) -> Self {
        self.loan_min_appearances = Some(min);
        self
    }

    /// Share of the player's wage the parent club still pays (0-100).
    pub fn parent_wage_share_pct(&self) -> u8 {
        100u8.saturating_sub(self.loan_wage_contribution_pct.unwrap_or(100))
    }

    /// Fraction of the per-match loan fee the borrowing club banks when the
    /// loanee comes off the bench rather than starting. A start pays the full
    /// `loan_match_fee`; a cameo pays this share. Keeping the bulk of the money
    /// on the start is what points the incentive at *starting* the player, not
    /// just dressing him. Read by the post-match settlement
    /// (`process_loan_match_fees`) and by the floor the fee sets under his
    /// planned share (`PlanFloor`), so the payout and the plan never drift
    /// apart.
    pub const LOAN_SUB_FEE_FRACTION: f32 = 0.4;

    /// Money the borrowing club earns for fielding this loanee in one official
    /// match, given whether he `started`. Zero when the loan carries no match
    /// fee. A start pays the full fee; a substitute cameo pays
    /// [`Self::LOAN_SUB_FEE_FRACTION`] of it.
    pub fn loan_fee_for_appearance(&self, started: bool) -> u32 {
        match self.loan_match_fee {
            Some(fee) if fee > 0 => {
                if started {
                    fee
                } else {
                    (fee as f32 * Self::LOAN_SUB_FEE_FRACTION).round() as u32
                }
            }
            _ => 0,
        }
    }

    pub fn is_expired(&self, now: NaiveDateTime) -> bool {
        self.expiration < now.date()
    }

    pub fn days_to_expiration(&self, now: NaiveDateTime) -> i64 {
        (self.expiration - now.date()).num_days()
    }

    /// Severance the club must pay to tear this contract up today — the
    /// cost of a mutual termination. Mirrors FM: cheap to exit youth and
    /// part-time deals, fraction of the remaining wages for a full
    /// professional deal (player accepts a haircut in exchange for
    /// immediate freedom), zero for anything already expired.
    ///
    /// Returns 0 for loan contracts — those are recalled, not terminated.
    pub fn termination_cost(&self, date: NaiveDate) -> u32 {
        let days_remaining = (self.expiration - date).num_days();
        if days_remaining <= 0 {
            return 0;
        }

        let settlement_factor = match self.contract_type {
            ContractType::Loan | ContractType::Amateur | ContractType::NonContract => return 0,
            ContractType::Youth => 0.25,
            ContractType::PartTime => 0.35,
            ContractType::FullTime => 0.5,
        };

        let months_remaining = (days_remaining as f32 / 30.0).min(18.0);
        let monthly_wage = self.salary as f32 / 12.0;
        (months_remaining * monthly_wage * settlement_factor).max(0.0) as u32
    }

    /// Does an incoming bid match a release-clause threshold that forces
    /// the selling club to accept? Returns the clause type that triggered,
    /// or `None` if no clause applies. The club can still veto; callers
    /// override negotiation chance to "guaranteed" when Some.
    ///
    /// Division-tier variants require richer context and are deferred — the
    /// cross-country variants are the common ones in real football.
    pub fn release_clause_triggered(
        &self,
        offer_amount: f64,
        buyer_is_foreign: bool,
    ) -> Option<ContractClauseType> {
        for clause in &self.clauses {
            if offer_amount < clause.value as f64 {
                continue;
            }
            match clause.bonus_type {
                ContractClauseType::MinimumFeeRelease => {
                    return Some(ContractClauseType::MinimumFeeRelease);
                }
                ContractClauseType::MinimumFeeReleaseToForeignClubs if buyer_is_foreign => {
                    return Some(ContractClauseType::MinimumFeeReleaseToForeignClubs);
                }
                ContractClauseType::MinimumFeeReleaseToDomesticClubs if !buyer_is_foreign => {
                    return Some(ContractClauseType::MinimumFeeReleaseToDomesticClubs);
                }
                _ => {}
            }
        }
        None
    }

    /// Apply the yearly wage rise clause if a contract anniversary falls
    /// in the supplied window. The clause is consumed-and-replayed each
    /// year because the new salary becomes the baseline; the clause
    /// itself stays on the contract for future anniversaries.
    /// Returns the new salary if a rise was applied.
    ///
    /// Idempotency: the caller passes a window (typically once per day);
    /// if the anniversary date falls in that window we apply once. We
    /// guard against double-application by demanding the date equals the
    /// anniversary exactly — running this every day across the year only
    /// fires on one matching day.
    pub fn try_apply_yearly_wage_rise(&mut self, today: NaiveDate) -> Option<u32> {
        let started = self.started?;
        if today.month() != started.month() || today.day() != started.day() {
            return None;
        }
        if today.year() <= started.year() {
            return None; // Anniversary at year of signing is the signing itself.
        }
        // Per-year memo: the daily caller would otherwise re-apply the
        // rise on every same-day re-entry. Skip if we already applied this
        // calendar year.
        if self.last_yearly_rise_year == Some(today.year()) {
            return None;
        }
        let pct = self.clauses.iter().find_map(|c| match c.bonus_type {
            ContractClauseType::YearlyWageRise => Some(c.value.max(0) as u32),
            _ => None,
        })?;
        if pct == 0 {
            return None;
        }
        let bump = (self.salary as u64 * pct as u64 / 100) as u32;
        self.salary = self.salary.saturating_add(bump.max(1));
        self.last_yearly_rise_year = Some(today.year());
        Some(self.salary)
    }

    /// Apply the promotion wage increase. Consumes the clause so it
    /// can't fire twice in subsequent seasons (the new salary is
    /// permanent). Returns the new salary if applied.
    pub fn apply_promotion_wage_increase(&mut self) -> Option<u32> {
        let pos = self.clauses.iter().position(|c| {
            matches!(
                c.bonus_type,
                ContractClauseType::PromotionWageIncrease
                    | ContractClauseType::TopDivisionPromotionWageRise
            )
        })?;
        let pct = self.clauses[pos].value.max(0) as u32;
        if pct > 0 {
            let bump = (self.salary as u64 * pct as u64 / 100) as u32;
            self.salary = self.salary.saturating_add(bump.max(1));
        }
        self.clauses.remove(pos);
        Some(self.salary)
    }

    /// Apply the relegation wage decrease. Consumes the clause; symmetric
    /// to `apply_promotion_wage_increase`.
    pub fn apply_relegation_wage_decrease(&mut self) -> Option<u32> {
        let pos = self.clauses.iter().position(|c| {
            matches!(
                c.bonus_type,
                ContractClauseType::RelegationWageDecrease
                    | ContractClauseType::TopDivisionRelegationWageDrop
            )
        })?;
        let pct = self.clauses[pos].value.max(0) as u32;
        if pct > 0 {
            let drop = (self.salary as u64 * pct as u64 / 100) as u32;
            self.salary = self.salary.saturating_sub(drop);
        }
        self.clauses.remove(pos);
        Some(self.salary)
    }

    /// Activate a relegation release clause. Returns the threshold fee.
    /// Consumes the clause — once relegation has happened it has either
    /// triggered a sale or expired with the season.
    pub fn take_relegation_release(&mut self) -> Option<i32> {
        let pos = self
            .clauses
            .iter()
            .position(|c| matches!(c.bonus_type, ContractClauseType::RelegationFeeRelease))?;
        let value = self.clauses[pos].value;
        // Convert the relegation-release into a generic minimum-fee
        // release for the upcoming window so the transfer pipeline picks
        // it up. It's then consumed normally on sale or season end.
        self.clauses[pos].bonus_type = ContractClauseType::MinimumFeeRelease;
        Some(value)
    }

    /// Activate a non-promotion release clause. Same pattern as
    /// `take_relegation_release`.
    pub fn take_non_promotion_release(&mut self) -> Option<i32> {
        let pos = self
            .clauses
            .iter()
            .position(|c| matches!(c.bonus_type, ContractClauseType::NonPromotionRelease))?;
        let value = self.clauses[pos].value;
        self.clauses[pos].bonus_type = ContractClauseType::MinimumFeeRelease;
        Some(value)
    }

    /// Exercise the optional contract extension by the club. Adds the
    /// clause's stored years to expiration and removes the clause.
    pub fn exercise_optional_extension(&mut self) -> Option<NaiveDate> {
        let pos = self.clauses.iter().position(|c| {
            matches!(
                c.bonus_type,
                ContractClauseType::OptionalContractExtensionByClub
            )
        })?;
        let years = self.clauses[pos].value.max(0);
        if years == 0 {
            self.clauses.remove(pos);
            return None;
        }
        // Calendar-year shift preserves month/day so the contract still
        // has a coherent anniversary; falls back to 365-day arithmetic
        // only on impossible dates (Feb 29 across a non-leap target year).
        let target_year = self.expiration.year() + years;
        let new_exp = self.expiration.with_year(target_year).or_else(|| {
            self.expiration
                .checked_add_signed(Duration::days(365 * years as i64))
        })?;
        self.expiration = new_exp;
        self.clauses.remove(pos);
        Some(self.expiration)
    }

    /// One-year auto-extension after final-season league games threshold.
    /// `apps_this_season` is supplied by caller; clause holds the
    /// threshold. Fires only in the final season — guarded by checking
    /// that fewer than 365 days remain.
    pub fn try_apply_appearance_extension(
        &mut self,
        apps_this_season: u16,
        today: NaiveDate,
    ) -> Option<NaiveDate> {
        if (self.expiration - today).num_days() > 365 {
            return None;
        }
        let pos = self.clauses.iter().position(|c| {
            matches!(
                c.bonus_type,
                ContractClauseType::OneYearExtensionAfterLeagueGamesFinalSeason
            )
        })?;
        let threshold = self.clauses[pos].resolved_threshold();
        if apps_this_season < threshold {
            return None;
        }
        // Calendar-year shift: keep the same month/day, advance the year.
        // 365-day arithmetic drifts a day every leap year and breaks the
        // "contract anniversary" property the yearly_wage_rise helper
        // relies on.
        let new_exp = self
            .expiration
            .with_year(self.expiration.year() + 1)
            .or_else(|| self.expiration.checked_add_signed(Duration::days(365)))?;
        self.expiration = new_exp;
        self.clauses.remove(pos);
        Some(self.expiration)
    }

    /// Wage rise after a club-career league-games threshold. Reads
    /// `clause.threshold` + `clause.percentage` when present; falls back
    /// to plain `value` as the threshold and a 20% default rise for
    /// legacy clauses. Consumes the clause once fired.
    pub fn try_apply_wage_after_career_apps(&mut self, career_apps: u32) -> Option<u32> {
        let pos = self.clauses.iter().position(|c| {
            matches!(
                c.bonus_type,
                ContractClauseType::WageAfterReachingClubCareerLeagueGames
            )
        })?;
        let threshold = self.clauses[pos].resolved_threshold();
        let pct = self.clauses[pos].resolved_percentage(20);
        if career_apps < threshold as u32 {
            return None;
        }
        let bump = (self.salary as u64 * pct as u64 / 100) as u32;
        self.salary = self.salary.saturating_add(bump.max(1));
        self.clauses.remove(pos);
        Some(self.salary)
    }

    /// Wage rise after international caps cross a threshold. Same shape
    /// as `try_apply_wage_after_career_apps`; default rise is 15% when
    /// the negotiated percentage isn't recorded.
    pub fn try_apply_wage_after_caps(&mut self, caps: u16) -> Option<u32> {
        let pos = self.clauses.iter().position(|c| {
            matches!(
                c.bonus_type,
                ContractClauseType::WageAfterReachingInternationalCaps
            )
        })?;
        let threshold = self.clauses[pos].resolved_threshold();
        let pct = self.clauses[pos].resolved_percentage(15);
        if caps < threshold {
            return None;
        }
        let bump = (self.salary as u64 * pct as u64 / 100) as u32;
        self.salary = self.salary.saturating_add(bump.max(1));
        self.clauses.remove(pos);
        Some(self.salary)
    }

    /// Match-highest-earner: lift the salary up to the supplied top
    /// earner if the player's clause is in force. Anti-loop: the new
    /// salary itself is what becomes the new top earner only if the
    /// caller passes the *current* top earner *excluding this player*.
    /// We never raise above the supplied top, so feeding back this
    /// player's just-raised wage cannot escalate further on the next call.
    pub fn try_apply_match_highest_earner(&mut self, top_earner_excl_self: u32) -> Option<u32> {
        let has_clause = self
            .clauses
            .iter()
            .any(|c| matches!(c.bonus_type, ContractClauseType::MatchHighestEarner));
        if !has_clause {
            return None;
        }
        if top_earner_excl_self <= self.salary {
            return None;
        }
        self.salary = top_earner_excl_self;
        Some(self.salary)
    }
}

impl ContractBonusType {
    /// True for bonus types that have no payout site in the simulation.
    /// Acceptance/install code filters these out so the renewal or transfer
    /// AI can't accidentally install a decorative bonus that never costs
    /// the club anything but inflates the player's perceived package value.
    ///
    /// To make a type "active" again, implement the payout (in
    /// `process_contract_bonuses` or `settle_lump_sum_bonuses`) and remove
    /// it from this list.
    pub fn is_inert(&self) -> bool {
        matches!(
            self,
            ContractBonusType::TeamOfTheYear | ContractBonusType::TopGoalscorer
        )
    }
}

impl ContractClauseType {
    /// True for clause types with no apply/lifecycle hook in the
    /// simulation. Acceptance filters them out for the same reason as
    /// [`ContractBonusType::is_inert`].
    pub fn is_inert(&self) -> bool {
        matches!(
            self,
            ContractClauseType::SellOnFee
                | ContractClauseType::SellOnFeeProfit
                | ContractClauseType::SeasonalLandmarkGoalBonus
                | ContractClauseType::StaffJobRelease
                | ContractClauseType::MinimumFeeReleaseToHigherDivisionClubs
                | ContractClauseType::TopDivisionPromotionWageRise
                | ContractClauseType::TopDivisionRelegationWageDrop
        )
    }
}

// Bonuses
#[derive(Debug, Clone)]
pub enum ContractBonusType {
    AppearanceFee,
    GoalFee,
    CleanSheetFee,
    TeamOfTheYear,
    TopGoalscorer,
    PromotionFee,
    AvoidRelegationFee,
    InternationalCapFee,
    UnusedSubstitutionFee,
    /// One-off payment on signature — opens closed doors in renewal talks.
    SigningBonus,
    /// Yearly loyalty bonus — paid for each full contract year served.
    LoyaltyBonus,
}

#[derive(Debug, Clone)]
pub struct ContractBonus {
    pub value: i32,
    pub bonus_type: ContractBonusType,
}

impl ContractBonus {
    pub fn new(value: i32, bonus_type: ContractBonusType) -> Self {
        ContractBonus { value, bonus_type }
    }
}

// Clauses
#[derive(Debug, Clone)]
pub enum ContractClauseType {
    MinimumFeeRelease,
    RelegationFeeRelease,
    NonPromotionRelease,
    YearlyWageRise,
    PromotionWageIncrease,
    RelegationWageDecrease,
    StaffJobRelease,
    SellOnFee,
    SellOnFeeProfit,
    SeasonalLandmarkGoalBonus,
    OneYearExtensionAfterLeagueGamesFinalSeason,
    MatchHighestEarner,
    WageAfterReachingClubCareerLeagueGames,
    TopDivisionPromotionWageRise,
    TopDivisionRelegationWageDrop,
    MinimumFeeReleaseToForeignClubs,
    MinimumFeeReleaseToHigherDivisionClubs,
    MinimumFeeReleaseToDomesticClubs,
    WageAfterReachingInternationalCaps,
    OptionalContractExtensionByClub,
}

#[derive(Debug, Clone)]
pub struct ContractClause {
    /// Single-number payload — release fee, percentage, or extension years
    /// depending on `bonus_type`. Kept for backward compatibility and as
    /// the dominant carrier for clauses that only need one number.
    pub value: i32,
    pub bonus_type: ContractClauseType,
    /// Optional appearances/caps threshold for clauses gated by a count
    /// (WageAfterReachingClubCareerLeagueGames,
    /// WageAfterReachingInternationalCaps,
    /// OneYearExtensionAfterLeagueGamesFinalSeason). When `Some`, this is
    /// authoritative — `value` is ignored as the threshold.
    pub threshold: Option<u16>,
    /// Optional negotiated percentage for percentage-based clauses (yearly
    /// wage rise size, app-threshold rise size, cap-threshold rise size).
    /// When `Some`, this is authoritative — `value` is ignored as the pct.
    pub percentage: Option<u8>,
}

impl ContractClause {
    pub fn new(value: i32, bonus_type: ContractClauseType) -> Self {
        ContractClause {
            value,
            bonus_type,
            threshold: None,
            percentage: None,
        }
    }

    /// Threshold + negotiated percentage carrier. Keep `value` synced with
    /// the legacy encoding so any code path that still inspects `value`
    /// directly sees the same threshold.
    pub fn new_threshold_pct(
        threshold: u16,
        percentage: u8,
        bonus_type: ContractClauseType,
    ) -> Self {
        ContractClause {
            value: threshold as i32,
            bonus_type,
            threshold: Some(threshold),
            percentage: Some(percentage),
        }
    }

    /// Read the threshold for a count-gated clause. Prefers the explicit
    /// `threshold` field; otherwise falls back to `value` (legacy data).
    pub fn resolved_threshold(&self) -> u16 {
        self.threshold
            .unwrap_or_else(|| self.value.max(0).min(u16::MAX as i32) as u16)
    }

    /// Read the percentage for a percentage-bearing clause. Prefers the
    /// explicit `percentage` field; falls back to `default_pct` when not
    /// set. (We never reinterpret `value` as both threshold and percentage
    /// any more — the brittle `* 100 + pct` encoding is gone.)
    pub fn resolved_percentage(&self, default_pct: u8) -> u8 {
        self.percentage.filter(|p| *p > 0).unwrap_or(default_pct)
    }
}

#[cfg(test)]
mod squad_status_calc_tests {
    use super::*;

    // `team_cas` is this group's abilities, sorted descending (best first).

    #[test]
    fn a_planned_role_is_capped_at_the_arrival_status() {
        let regular = PlayerSquadStatus::FirstTeamRegular;
        assert_eq!(
            regular.capped_at(&PlayerSquadStatus::MainBackupPlayer),
            PlayerSquadStatus::MainBackupPlayer,
            "a man ranked behind the incumbent is promised the backup role he will hold"
        );
        assert_eq!(
            regular.capped_at(&PlayerSquadStatus::KeyPlayer),
            PlayerSquadStatus::FirstTeamRegular,
            "the cap only ever lowers the planned role"
        );
        assert_eq!(
            regular.capped_at(&PlayerSquadStatus::NotNeeded),
            PlayerSquadStatus::NotNeeded
        );
        assert_eq!(
            PlayerSquadStatus::HotProspectForTheFuture.capped_at(&PlayerSquadStatus::NotNeeded),
            PlayerSquadStatus::HotProspectForTheFuture,
            "a development promise is not a claim on a shirt"
        );
    }

    #[test]
    fn second_keeper_is_a_backup_not_a_regular() {
        // Three keepers, only one plays. The clear number-two used to land
        // in the "First Team Regular" band under the old flat percentile —
        // the reported bug. He must read as a backup now, and the surplus
        // fourth keeper as not needed.
        let keepers = [150u8, 120, 90];
        let gk = PlayerFieldPositionGroup::Goalkeeper;
        assert_eq!(
            PlayerSquadStatus::calculate(150, 27, gk, &keepers),
            PlayerSquadStatus::KeyPlayer,
            "the number-one keeper is the key man between the posts"
        );
        assert_eq!(
            PlayerSquadStatus::calculate(120, 27, gk, &keepers),
            PlayerSquadStatus::MainBackupPlayer,
            "the second keeper is a backup, never a first-team regular"
        );
        let four = [150u8, 120, 100, 80];
        assert_eq!(
            PlayerSquadStatus::calculate(80, 27, gk, &four),
            PlayerSquadStatus::NotNeeded
        );
    }

    #[test]
    fn outfield_group_keeps_a_sensible_ladder() {
        // Eight midfielders: the top few are key / regular, the tail rotates
        // and backs up — the roomy-group behaviour the percentile model got
        // roughly right is preserved.
        let mids = [180u8, 170, 160, 150, 140, 130, 120, 110];
        let mid = PlayerFieldPositionGroup::Midfielder;
        assert_eq!(
            PlayerSquadStatus::calculate(180, 26, mid, &mids),
            PlayerSquadStatus::KeyPlayer
        );
        assert_eq!(
            PlayerSquadStatus::calculate(150, 26, mid, &mids),
            PlayerSquadStatus::FirstTeamRegular
        );
        assert_eq!(
            PlayerSquadStatus::calculate(120, 26, mid, &mids),
            PlayerSquadStatus::MainBackupPlayer
        );
    }

    /// The `Defender` group also holds the club's holding midfielders
    /// (`DefensiveMidfielder` maps into it), so it fields six starters, not
    /// four. Ranked against four the group's sixth-best body was relabelled
    /// rotation depth — which is how a top-flight club's third-choice
    /// centre-back, sitting behind two better centre-backs *and three
    /// defensive midfielders*, became loanable surplus.
    #[test]
    fn defender_group_ladder_accounts_for_the_holding_midfielders() {
        // Two better centre-backs and three better holding midfielders above
        // him: rank 5 in a group that starts six.
        let defenders = [136u8, 128, 128, 126, 126, 122, 120, 120, 116, 114];
        let def = PlayerFieldPositionGroup::Defender;
        assert_eq!(
            PlayerSquadStatus::calculate(122, 24, def, &defenders),
            PlayerSquadStatus::FirstTeamRegular,
            "a starter in a two-line group is a regular, not rotation depth"
        );
        assert_eq!(
            PlayerSquadStatus::calculate(120, 24, def, &defenders),
            PlayerSquadStatus::FirstTeamSquadRotation
        );
        assert_eq!(
            PlayerSquadStatus::calculate(114, 24, def, &defenders),
            PlayerSquadStatus::MainBackupPlayer
        );
    }

    /// A label follows RANK, and youth labels are what a club calls the
    /// boys who are not in the side. The teenager who tops a contested
    /// group is a key player — reading his birth year first is what filed
    /// a first-choice forward as a "Hot Prospect", which every loan path
    /// downstream then read as "lend him out".
    #[test]
    fn young_players_get_youth_labels_only_behind_the_starting_slots() {
        // Four midfielders; the group starts four, so ranks 0-3 are
        // first-team slots and rank 4 is the first youth label.
        let mids = [180u8, 160, 140, 120, 100];
        let mid = PlayerFieldPositionGroup::Midfielder;
        assert_eq!(
            PlayerSquadStatus::calculate(180, 18, mid, &mids),
            PlayerSquadStatus::KeyPlayer,
            "an eighteen-year-old who is the best in a contested group is a key player"
        );
        assert_eq!(
            PlayerSquadStatus::calculate(140, 18, mid, &mids),
            PlayerSquadStatus::FirstTeamRegular,
            "…and one inside the starting slots is a regular"
        );
        // Behind the starting slots the youth ladder owns him again, and
        // it still splits on how he compares with the squad (avg 140).
        assert_eq!(
            PlayerSquadStatus::calculate(100, 18, mid, &mids),
            PlayerSquadStatus::DecentYoungster
        );
        let thin = [180u8, 170, 160, 150, 140];
        assert_eq!(
            PlayerSquadStatus::calculate(140, 18, mid, &thin),
            PlayerSquadStatus::DecentYoungster,
            "rank 4 of five is outside the slots, so the youth ladder decides"
        );
        let strong_reserve = [100u8, 90, 80, 70, 160];
        assert_eq!(
            PlayerSquadStatus::calculate(160, 19, mid, &strong_reserve),
            PlayerSquadStatus::KeyPlayer,
            "rank decides for a nineteen-year-old exactly as it does for anyone else"
        );
    }

    /// A development squad still hands out development labels — ranking a
    /// boy against his U20 team-mates would crown one of them the key
    /// player of a squad that has none.
    #[test]
    fn a_youth_squad_still_mints_youth_labels() {
        let mids = [120u8, 100, 90];
        let mid = PlayerFieldPositionGroup::Midfielder;
        assert_eq!(
            PlayerSquadStatus::calculate_for_team(
                TeamType::U20,
                &PlayerSquadStatus::NotYetSet,
                120,
                18,
                mid,
                &mids
            ),
            PlayerSquadStatus::HotProspectForTheFuture
        );
        assert_eq!(
            PlayerSquadStatus::calculate_for_team(
                TeamType::U20,
                &PlayerSquadStatus::NotYetSet,
                90,
                18,
                mid,
                &mids
            ),
            PlayerSquadStatus::DecentYoungster
        );
    }

    /// The Barcelona case: a two-starter forward group handed "Key Player"
    /// and "First Team Regular" to its best two bodies whatever their
    /// level, so a giant whose forwards sat far below what its reputation
    /// buys read them as its key men. Against the club's level the same
    /// ranks collapse to what they are.
    #[test]
    fn a_giant_reads_its_forwards_against_its_own_level() {
        let fwd = PlayerFieldPositionGroup::Forward;
        let giant = ClubLevelAnchor::for_reputation(0.9);
        let forwards = [158u8, 130, 118];
        assert_eq!(
            PlayerSquadStatus::calculate_at_level(158, 27, fwd, &forwards, Some(giant)),
            PlayerSquadStatus::KeyPlayer,
            "a forward at the club's level keeps the rank's verdict"
        );
        assert_eq!(
            PlayerSquadStatus::calculate(130, 30, fwd, &forwards),
            PlayerSquadStatus::FirstTeamRegular,
            "rank alone still crowns the second body a regular"
        );
        assert_eq!(
            PlayerSquadStatus::calculate_at_level(130, 30, fwd, &forwards, Some(giant)),
            PlayerSquadStatus::FirstTeamSquadRotation,
            "a regular's band below the club's level is rotation depth"
        );
        assert_eq!(
            PlayerSquadStatus::calculate_at_level(118, 33, fwd, &forwards, Some(giant)),
            PlayerSquadStatus::MainBackupPlayer,
            "below every first-team band he is a backup wherever he ranks"
        );
    }

    const GROUPS: [PlayerFieldPositionGroup; 4] = [
        PlayerFieldPositionGroup::Goalkeeper,
        PlayerFieldPositionGroup::Defender,
        PlayerFieldPositionGroup::Midfielder,
        PlayerFieldPositionGroup::Forward,
    ];

    #[test]
    fn the_standing_a_man_starts_at_rises_with_his_level_at_every_position() {
        for group in GROUPS {
            let mut last = 0.0;
            for level in (30..=170u8).step_by(5) {
                let standing = ClubLevelAnchor::highest_standing_for(level, group);
                assert!(
                    standing >= last,
                    "{group:?}: level {level} reads {standing}, below {last}"
                );
                last = standing;
            }
            assert_eq!(
                ClubLevelAnchor::highest_standing_for(200, group),
                1.0,
                "{group:?}: there is nothing above the top"
            );
            assert_eq!(
                ClubLevelAnchor::highest_standing_for(1, group),
                0.0,
                "{group:?}: nor anybody he clears at the bottom"
            );
        }
    }

    #[test]
    fn the_standing_round_trips_against_the_regular_floor() {
        for group in GROUPS {
            for step in 1..=99 {
                let score = step as f32 / 100.0;
                let floor = ClubLevelAnchor::for_reputation(score).regular_floor(group);
                if floor < 1 {
                    continue;
                }
                let standing = ClubLevelAnchor::highest_standing_for(floor as u8, group);
                assert!(
                    standing >= score - 0.002,
                    "{group:?}: the floor of {score} is {floor}, which reads only {standing}"
                );
                assert!(
                    ClubLevelAnchor::for_reputation(standing).regular_floor(group) <= floor,
                    "{group:?}: {standing} asks more than {floor}"
                );
            }
        }
    }

    #[test]
    fn a_small_club_ladder_is_untouched_by_the_anchor() {
        let fwd = PlayerFieldPositionGroup::Forward;
        let modest = ClubLevelAnchor::for_reputation(0.3);
        let forwards = [92u8, 84, 70, 62];
        for (ca, age) in [(92u8, 26u8), (84, 29), (70, 31), (62, 24)] {
            assert_eq!(
                PlayerSquadStatus::calculate_at_level(ca, age, fwd, &forwards, Some(modest)),
                PlayerSquadStatus::calculate(ca, age, fwd, &forwards),
                "a squad at its own level is labelled by rank alone"
            );
        }
    }

    #[test]
    fn the_anchor_never_invents_not_needed_or_touches_youth() {
        let fwd = PlayerFieldPositionGroup::Forward;
        let giant = ClubLevelAnchor::for_reputation(0.9);
        let forwards = [158u8, 150, 60];
        assert_eq!(
            PlayerSquadStatus::calculate_at_level(60, 30, fwd, &forwards, Some(giant)),
            PlayerSquadStatus::MainBackupPlayer,
            "surplus stays a rank verdict"
        );
        assert_eq!(
            PlayerSquadStatus::calculate_at_level(60, 18, fwd, &forwards, Some(giant)),
            PlayerSquadStatus::calculate(60, 18, fwd, &forwards),
            "youth labels are not senior roles and are never capped"
        );
    }
}

#[cfg(test)]
mod loan_fee_tests {
    use super::*;

    struct Fixture;

    impl Fixture {
        fn loan(fee: Option<u32>) -> PlayerClubContract {
            let mut c = PlayerClubContract::new_loan(
                50_000,
                NaiveDate::from_ymd_opt(2030, 6, 30).unwrap(),
                10,
                1,
                20,
            );
            c.loan_match_fee = fee;
            c
        }
    }

    #[test]
    fn start_pays_full_fee_sub_pays_reduced() {
        let c = Fixture::loan(Some(1_000));
        assert_eq!(c.loan_fee_for_appearance(true), 1_000);
        // A cameo off the bench earns the reduced share — strictly positive but
        // strictly less than a start, keeping the incentive pointed at starting.
        let sub = c.loan_fee_for_appearance(false);
        assert!(sub < 1_000 && sub > 0, "sub={sub}");
        assert_eq!(
            sub,
            (1_000.0 * PlayerClubContract::LOAN_SUB_FEE_FRACTION).round() as u32
        );
    }

    #[test]
    fn no_fee_means_no_payment() {
        let none = Fixture::loan(None);
        assert_eq!(none.loan_fee_for_appearance(true), 0);
        assert_eq!(none.loan_fee_for_appearance(false), 0);
        let zero = Fixture::loan(Some(0));
        assert_eq!(zero.loan_fee_for_appearance(true), 0);
        assert_eq!(zero.loan_fee_for_appearance(false), 0);
    }
}

#[cfg(test)]
mod release_clause_tests {
    use super::*;

    fn base_contract() -> PlayerClubContract {
        PlayerClubContract::new(500_000, NaiveDate::from_ymd_opt(2030, 6, 30).unwrap())
    }

    #[test]
    fn no_clause_means_no_trigger() {
        let c = base_contract();
        assert!(c.release_clause_triggered(50_000_000.0, false).is_none());
    }

    #[test]
    fn universal_clause_triggers_when_offer_meets_threshold() {
        let mut c = base_contract();
        c.clauses.push(ContractClause::new(
            30_000_000,
            ContractClauseType::MinimumFeeRelease,
        ));
        assert!(matches!(
            c.release_clause_triggered(30_000_000.0, false),
            Some(ContractClauseType::MinimumFeeRelease)
        ));
        assert!(matches!(
            c.release_clause_triggered(50_000_000.0, true),
            Some(ContractClauseType::MinimumFeeRelease)
        ));
    }

    #[test]
    fn universal_clause_does_not_trigger_below_threshold() {
        let mut c = base_contract();
        c.clauses.push(ContractClause::new(
            30_000_000,
            ContractClauseType::MinimumFeeRelease,
        ));
        assert!(c.release_clause_triggered(29_999_999.0, false).is_none());
    }

    #[test]
    fn foreign_only_clause_rejects_domestic_bidder() {
        let mut c = base_contract();
        c.clauses.push(ContractClause::new(
            20_000_000,
            ContractClauseType::MinimumFeeReleaseToForeignClubs,
        ));
        assert!(c.release_clause_triggered(25_000_000.0, false).is_none());
        assert!(matches!(
            c.release_clause_triggered(25_000_000.0, true),
            Some(ContractClauseType::MinimumFeeReleaseToForeignClubs)
        ));
    }

    #[test]
    fn domestic_only_clause_rejects_foreign_bidder() {
        let mut c = base_contract();
        c.clauses.push(ContractClause::new(
            20_000_000,
            ContractClauseType::MinimumFeeReleaseToDomesticClubs,
        ));
        assert!(c.release_clause_triggered(25_000_000.0, true).is_none());
        assert!(matches!(
            c.release_clause_triggered(25_000_000.0, false),
            Some(ContractClauseType::MinimumFeeReleaseToDomesticClubs)
        ));
    }

    #[test]
    fn multiple_clauses_first_match_wins() {
        let mut c = base_contract();
        c.clauses.push(ContractClause::new(
            50_000_000,
            ContractClauseType::MinimumFeeReleaseToDomesticClubs,
        ));
        c.clauses.push(ContractClause::new(
            30_000_000,
            ContractClauseType::MinimumFeeRelease,
        ));
        // Domestic bidder meeting the universal clause triggers it even when
        // domestic-only comes first in the list but its threshold is higher.
        assert!(matches!(
            c.release_clause_triggered(35_000_000.0, false),
            Some(ContractClauseType::MinimumFeeRelease)
        ));
    }

    #[test]
    fn unhandled_clause_types_do_not_trigger() {
        let mut c = base_contract();
        c.clauses.push(ContractClause::new(
            1_000_000,
            ContractClauseType::SellOnFee,
        ));
        c.clauses.push(ContractClause::new(
            1_000_000,
            ContractClauseType::RelegationFeeRelease,
        ));
        assert!(c.release_clause_triggered(100_000_000.0, false).is_none());
    }
}

#[cfg(test)]
mod clause_lifecycle_tests {
    use super::*;

    fn fresh(salary: u32) -> PlayerClubContract {
        let mut c = PlayerClubContract::new(salary, NaiveDate::from_ymd_opt(2030, 6, 30).unwrap());
        c.started = Some(NaiveDate::from_ymd_opt(2025, 7, 1).unwrap());
        c
    }

    #[test]
    fn yearly_wage_rise_applies_on_anniversary_only() {
        let mut c = fresh(100_000);
        c.clauses
            .push(ContractClause::new(10, ContractClauseType::YearlyWageRise));
        // Same date as start — no rise (signing day).
        assert!(
            c.try_apply_yearly_wage_rise(NaiveDate::from_ymd_opt(2025, 7, 1).unwrap())
                .is_none()
        );
        // Day after — no rise.
        assert!(
            c.try_apply_yearly_wage_rise(NaiveDate::from_ymd_opt(2025, 7, 2).unwrap())
                .is_none()
        );
        // First anniversary — applies.
        let new_salary = c
            .try_apply_yearly_wage_rise(NaiveDate::from_ymd_opt(2026, 7, 1).unwrap())
            .unwrap();
        assert_eq!(new_salary, 110_000);
        // Same day called again immediately — does not apply twice
        // because the salary has changed, but the helper has no per-day
        // memo. The simulation invokes once per day; we assert that the
        // per-day call DOES apply (mathematically idempotent across
        // years not days). The protection is that the loop runs
        // process_contract once per day and the 2nd anniversary is a
        // year later. So called the same day -> applies again. The
        // operational guard is the daily granularity.
    }

    #[test]
    fn yearly_wage_rise_no_clause_returns_none() {
        let mut c = fresh(100_000);
        assert!(
            c.try_apply_yearly_wage_rise(NaiveDate::from_ymd_opt(2026, 7, 1).unwrap())
                .is_none()
        );
    }

    #[test]
    fn promotion_wage_increase_applies_once_then_clause_gone() {
        let mut c = fresh(100_000);
        c.clauses.push(ContractClause::new(
            20,
            ContractClauseType::PromotionWageIncrease,
        ));
        let new_salary = c.apply_promotion_wage_increase().unwrap();
        assert_eq!(new_salary, 120_000);
        // Second call: nothing to apply.
        assert!(c.apply_promotion_wage_increase().is_none());
        assert_eq!(c.salary, 120_000);
    }

    #[test]
    fn relegation_wage_decrease_applies_once_then_clause_gone() {
        let mut c = fresh(100_000);
        c.clauses.push(ContractClause::new(
            25,
            ContractClauseType::RelegationWageDecrease,
        ));
        let new_salary = c.apply_relegation_wage_decrease().unwrap();
        assert_eq!(new_salary, 75_000);
        assert!(c.apply_relegation_wage_decrease().is_none());
        assert_eq!(c.salary, 75_000);
    }

    #[test]
    fn relegation_release_converts_to_minimum_fee() {
        let mut c = fresh(100_000);
        c.clauses.push(ContractClause::new(
            5_000_000,
            ContractClauseType::RelegationFeeRelease,
        ));
        let value = c.take_relegation_release().unwrap();
        assert_eq!(value, 5_000_000);
        // Now the release acts as a generic minimum-fee release.
        assert!(matches!(
            c.release_clause_triggered(5_000_000.0, false),
            Some(ContractClauseType::MinimumFeeRelease)
        ));
    }

    #[test]
    fn optional_extension_pushes_expiration_and_consumes_clause() {
        let mut c = fresh(100_000);
        let original = c.expiration;
        c.clauses.push(ContractClause::new(
            2,
            ContractClauseType::OptionalContractExtensionByClub,
        ));
        let new_exp = c.exercise_optional_extension().unwrap();
        assert!(new_exp > original);
        assert!(c.exercise_optional_extension().is_none());
    }

    #[test]
    fn appearance_extension_only_in_final_year() {
        let mut c = fresh(100_000);
        // Expiration far away — clause shouldn't fire even with apps.
        c.expiration = NaiveDate::from_ymd_opt(2030, 6, 30).unwrap();
        c.clauses.push(ContractClause::new(
            25,
            ContractClauseType::OneYearExtensionAfterLeagueGamesFinalSeason,
        ));
        let today = NaiveDate::from_ymd_opt(2026, 5, 1).unwrap();
        assert!(c.try_apply_appearance_extension(30, today).is_none());

        // Move into final-year window.
        c.expiration = NaiveDate::from_ymd_opt(2027, 4, 1).unwrap();
        // Below threshold.
        assert!(c.try_apply_appearance_extension(20, today).is_none());
        // At threshold — extension applies (~+365 days; leap-year drift OK).
        let new_exp = c.try_apply_appearance_extension(25, today).unwrap();
        assert!(new_exp >= NaiveDate::from_ymd_opt(2028, 3, 31).unwrap());
        assert!(new_exp <= NaiveDate::from_ymd_opt(2028, 4, 1).unwrap());
        assert!(c.try_apply_appearance_extension(50, today).is_none());
    }

    #[test]
    fn match_highest_earner_lifts_to_top_but_does_not_loop() {
        let mut c = fresh(80_000);
        c.clauses.push(ContractClause::new(
            1,
            ContractClauseType::MatchHighestEarner,
        ));
        let new_salary = c.try_apply_match_highest_earner(120_000).unwrap();
        assert_eq!(new_salary, 120_000);
        // Repeating with the same top — no further raise (anti-loop).
        assert!(c.try_apply_match_highest_earner(120_000).is_none());
        assert_eq!(c.salary, 120_000);
    }

    #[test]
    fn wage_after_career_apps_fires_at_threshold_only() {
        let mut c = fresh(100_000);
        c.clauses.push(ContractClause::new_threshold_pct(
            100,
            20,
            ContractClauseType::WageAfterReachingClubCareerLeagueGames,
        ));
        assert!(c.try_apply_wage_after_career_apps(99).is_none());
        let new_salary = c.try_apply_wage_after_career_apps(100).unwrap();
        assert_eq!(new_salary, 120_000); // +20%
        assert!(c.try_apply_wage_after_career_apps(200).is_none());
    }

    #[test]
    fn wage_after_career_apps_uses_negotiated_percentage() {
        let mut c = fresh(100_000);
        c.clauses.push(ContractClause::new_threshold_pct(
            50,
            35,
            ContractClauseType::WageAfterReachingClubCareerLeagueGames,
        ));
        let new_salary = c.try_apply_wage_after_career_apps(50).unwrap();
        assert_eq!(new_salary, 135_000);
    }

    #[test]
    fn wage_after_caps_fires_at_threshold_only() {
        let mut c = fresh(100_000);
        c.clauses.push(ContractClause::new_threshold_pct(
            10,
            15,
            ContractClauseType::WageAfterReachingInternationalCaps,
        ));
        assert!(c.try_apply_wage_after_caps(9).is_none());
        let new_salary = c.try_apply_wage_after_caps(10).unwrap();
        assert_eq!(new_salary, 115_000); // +15%
        assert!(c.try_apply_wage_after_caps(20).is_none());
    }

    #[test]
    fn wage_after_caps_uses_negotiated_percentage() {
        let mut c = fresh(100_000);
        c.clauses.push(ContractClause::new_threshold_pct(
            5,
            25,
            ContractClauseType::WageAfterReachingInternationalCaps,
        ));
        let new_salary = c.try_apply_wage_after_caps(5).unwrap();
        assert_eq!(new_salary, 125_000);
    }

    #[test]
    fn yearly_wage_rise_is_idempotent_within_a_day() {
        let mut c = fresh(100_000);
        c.clauses
            .push(ContractClause::new(10, ContractClauseType::YearlyWageRise));
        let anniversary = NaiveDate::from_ymd_opt(2026, 7, 1).unwrap();
        let s1 = c.try_apply_yearly_wage_rise(anniversary).unwrap();
        assert_eq!(s1, 110_000);
        assert!(c.try_apply_yearly_wage_rise(anniversary).is_none());
        assert_eq!(c.salary, 110_000);
        let next = NaiveDate::from_ymd_opt(2027, 7, 1).unwrap();
        let s2 = c.try_apply_yearly_wage_rise(next).unwrap();
        assert_eq!(s2, 121_000);
    }

    #[test]
    fn legacy_threshold_clauses_still_decode_as_plain_threshold() {
        // Pre-refactor clauses had only `value` set to the raw threshold
        // (50, 100, 150 etc). The new resolved_threshold/percentage path
        // must still treat them as raw thresholds and use the default
        // percentage rather than dividing by 100.
        for raw in [50, 100, 150] {
            let mut c = fresh(100_000);
            c.clauses.push(ContractClause::new(
                raw,
                ContractClauseType::WageAfterReachingClubCareerLeagueGames,
            ));
            let just_under = (raw - 1) as u32;
            let exactly_at = raw as u32;
            assert!(c.try_apply_wage_after_career_apps(just_under).is_none());
            let new_salary = c.try_apply_wage_after_career_apps(exactly_at).unwrap();
            // Default fallback rise is +20% → 120_000.
            assert_eq!(new_salary, 120_000, "legacy threshold {} broke", raw);
        }
    }

    #[test]
    fn optional_extension_calendar_year_shift_preserves_anniversary() {
        // Calendar-year shift (`with_year(year + N)`) keeps month/day so
        // the anniversary stays clean, unlike `+ 365 days` which drifts
        // a day every leap year.
        let mut c = fresh(100_000);
        c.expiration = NaiveDate::from_ymd_opt(2030, 6, 30).unwrap();
        c.clauses.push(ContractClause::new(
            2,
            ContractClauseType::OptionalContractExtensionByClub,
        ));
        let new_exp = c.exercise_optional_extension().unwrap();
        assert_eq!(new_exp, NaiveDate::from_ymd_opt(2032, 6, 30).unwrap());
    }

    #[test]
    fn appearance_extension_calendar_year_shift_preserves_anniversary() {
        // Inside the final-365-day window so the helper's gate passes.
        let mut c = fresh(100_000);
        c.expiration = NaiveDate::from_ymd_opt(2027, 4, 1).unwrap();
        c.clauses.push(ContractClause::new(
            25,
            ContractClauseType::OneYearExtensionAfterLeagueGamesFinalSeason,
        ));
        let today = NaiveDate::from_ymd_opt(2026, 5, 1).unwrap();
        let new_exp = c.try_apply_appearance_extension(30, today).unwrap();
        // Year + 1, same month/day — calendar shift, no leap-year drift.
        assert_eq!(new_exp, NaiveDate::from_ymd_opt(2028, 4, 1).unwrap());
    }

    #[test]
    fn inert_bonuses_and_clauses_are_recognised() {
        // The `is_inert` methods are the source of truth used by the
        // accept-contract install path to strip decorative types.
        assert!(ContractBonusType::TeamOfTheYear.is_inert());
        assert!(ContractBonusType::TopGoalscorer.is_inert());
        assert!(!ContractBonusType::SigningBonus.is_inert());
        assert!(!ContractBonusType::AppearanceFee.is_inert());

        assert!(ContractClauseType::SellOnFee.is_inert());
        assert!(ContractClauseType::SellOnFeeProfit.is_inert());
        assert!(ContractClauseType::SeasonalLandmarkGoalBonus.is_inert());
        assert!(ContractClauseType::StaffJobRelease.is_inert());
        assert!(ContractClauseType::MinimumFeeReleaseToHigherDivisionClubs.is_inert());
        assert!(ContractClauseType::TopDivisionPromotionWageRise.is_inert());
        assert!(ContractClauseType::TopDivisionRelegationWageDrop.is_inert());
        // Sanity: the active types are NOT marked inert.
        assert!(!ContractClauseType::MinimumFeeRelease.is_inert());
        assert!(!ContractClauseType::YearlyWageRise.is_inert());
        assert!(!ContractClauseType::OptionalContractExtensionByClub.is_inert());
    }
}
