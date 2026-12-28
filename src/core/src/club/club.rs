use crate::club::ClubFinances;
use crate::club::academy::{AcademyDevelopmentIdentity, ClubAcademy};
use crate::club::board::ClubBoard;
use crate::club::board::vision::VisionYouthFocus;
use crate::club::facilities::ClubFacilities;
use crate::club::news::{ClubAffair, ClubAffairLog};
use crate::club::player::events::discipline::TeamDiscipline;
use crate::club::status::ClubStatus;
use crate::club::tick::squad::KeyDeparture;
use crate::continent::competitions::ContinentalSquads;
use crate::country::rules::registration::DomesticSheet;
use crate::shared::Location;
use crate::transfers::market::knowledge::{ClubMarketLedger, LoanPlacementLedger};
use crate::transfers::pipeline::ClubTransferPlan;
use crate::{Team, TeamCollection};
use chrono::NaiveDate;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClubPhilosophy {
    /// Develop youth and sell for profit (Ajax, Benfica, Dortmund)
    DevelopAndSell,
    /// Sign established players, compete now (PSG, Chelsea, Man City)
    SignToCompete,
    /// Loan-heavy strategy, minimal spending (smaller clubs)
    LoanFocused,
    /// Balanced approach (most clubs)
    Balanced,
}

impl ClubPhilosophy {
    /// How far the club exists to bring players through, 0..1.
    pub fn development_lean(self) -> f32 {
        match self {
            ClubPhilosophy::DevelopAndSell => 1.0,
            ClubPhilosophy::LoanFocused => 0.5,
            ClubPhilosophy::Balanced => 0.3,
            ClubPhilosophy::SignToCompete => 0.0,
        }
    }

    /// What the club is FOR, derived from the brief its board actually
    /// wrote and the academy it actually runs.
    ///
    /// Reputation alone mapped three of the four onto a ladder and never
    /// produced the fourth at all, so no club in the world traded players
    /// as a policy. Youth focus, academy standard and the academy's own
    /// identity are the signals that separate a Benfica from a Chelsea at
    /// the same reputation.
    pub fn derive(
        youth_focus: VisionYouthFocus,
        academy_tier: u8,
        identity: AcademyDevelopmentIdentity,
    ) -> Self {
        /// Academy standard at which a club can actually supply its own
        /// first team, and therefore has something to sell.
        const TRADING_ACADEMY_TIER: u8 = 6;

        // What the board wants, against whether the academy can supply
        // it. Standing says nothing on its own: a small club with a real
        // academy sells players, and a big one without still has to buy
        // or borrow them.
        let supplies_itself = academy_tier >= TRADING_ACADEMY_TIER;
        if matches!(identity, AcademyDevelopmentIdentity::PlayerTrading)
            || (matches!(youth_focus, VisionYouthFocus::DevelopYouth) && supplies_itself)
        {
            return ClubPhilosophy::DevelopAndSell;
        }
        match youth_focus {
            VisionYouthFocus::SignExperienced => ClubPhilosophy::SignToCompete,
            // It wants young players and cannot produce them, so it
            // borrows them.
            VisionYouthFocus::DevelopYouth => ClubPhilosophy::LoanFocused,
            VisionYouthFocus::Balanced => ClubPhilosophy::Balanced,
        }
    }
}

#[derive(Debug, Clone)]
pub struct ClubColors {
    pub background: String,
    pub foreground: String,
}

impl Default for ClubColors {
    fn default() -> Self {
        ClubColors {
            background: "#1e272d".to_string(),
            foreground: "#ffffff".to_string(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct Club {
    pub id: u32,
    pub name: String,

    pub location: Location,

    pub board: ClubBoard,

    pub finance: ClubFinances,

    pub status: ClubStatus,

    pub academy: ClubAcademy,

    pub colors: ClubColors,

    pub teams: TeamCollection,
    pub(crate) continental_squads: ContinentalSquads,
    pub(crate) domestic_squad: Option<DomesticSheet>,
    pub(crate) disciplinary_matches: TeamDiscipline,

    pub transfer_plan: ClubTransferPlan,

    pub philosophy: ClubPhilosophy,
    /// One monthly review has said the club is no longer a trading one.
    /// A second has to agree before it stops being one: an academy that
    /// hovers on the line would otherwise flip the club's whole identity
    /// every month.
    pub philosophy_under_review: bool,

    pub facilities: ClubFacilities,

    pub rivals: Vec<u32>,

    /// Which foreign markets this club has actually done business in, and
    /// when. Half of what the club KNOWS of a market (the other half being
    /// its scouts) and the half that survives a scout leaving — see
    /// [`ClubMarketKnowledge`]. Bootstrapped at world load from the squad's
    /// own foreign nationalities, so the shipped world is its own evidence.
    pub market_ledger: ClubMarketLedger,
    /// Sales the dressing room has not judged yet.
    pub key_departures: Vec<KeyDeparture>,

    /// Where this club has SENT its loanees, and how each destination
    /// served them. The lending half of the same relationship — see
    /// [`LoanPlacementKnowledge`]. Bootstrapped at world load from the
    /// men it already has out on loan abroad.
    pub loan_placements: LoanPlacementLedger,

    /// The club's own diary: dated boardroom and dugout happenings the
    /// press cannot recompute from state. Written where each thing
    /// actually occurs — see [`ClubAffairLog`].
    pub affairs: ClubAffairLog,
}

impl Club {
    pub fn new(
        id: u32,
        name: String,
        location: Location,
        finance: ClubFinances,
        academy: ClubAcademy,
        status: ClubStatus,
        colors: ClubColors,
        teams: TeamCollection,
        facilities: ClubFacilities,
    ) -> Self {
        // The board writes its brief on the first tick, so the youth
        // focus is its default until then — but the academy is real from
        // world load, and it is what separates a trading club from a
        // buying one at the same standing.
        let philosophy = ClubPhilosophy::derive(
            VisionYouthFocus::Balanced,
            academy.tier().value(),
            academy.development_identity,
        );

        Club {
            id,
            name,
            location,
            finance,
            status,
            academy,
            colors,
            board: ClubBoard::new(),
            teams,
            continental_squads: ContinentalSquads::default(),
            domestic_squad: None,
            disciplinary_matches: TeamDiscipline::default(),
            transfer_plan: ClubTransferPlan::new(),
            philosophy,
            philosophy_under_review: false,
            facilities,
            rivals: Vec::new(),
            market_ledger: ClubMarketLedger::default(),
            key_departures: Vec::new(),
            loan_placements: LoanPlacementLedger::default(),
            affairs: ClubAffairLog::new(),
        }
    }

    /// The squad that represents the club: Main when one exists,
    /// otherwise the first registered squad.
    pub fn first_team(&self) -> Option<&Team> {
        self.teams.main_or_first()
    }

    /// Mutable variant of [`Self::first_team`].
    pub fn first_team_mut(&mut self) -> Option<&mut Team> {
        self.teams.main_or_first_mut()
    }

    /// The competition the club's first team plays in, when registered.
    pub fn league_id(&self) -> Option<u32> {
        self.first_team()?.league_id
    }

    pub fn is_rival(&self, other_club_id: u32) -> bool {
        self.rivals.contains(&other_club_id)
    }

    /// File a dated happening in the club's diary. The single entry
    /// point, so every writer records the date the same way and the
    /// press never has to guess when something occurred.
    pub fn record_affair(&mut self, affair: ClubAffair, date: NaiveDate) {
        self.affairs.record(affair, date);
    }

    /// A loanee is home. The country that had him is a placement this
    /// club made, and how much football he got there is what it learned
    /// about sending the next one — a destination that plays them
    /// strengthens, one that benches them weakens, and neither closes.
    ///
    /// A domestic spell has no row and nudges nothing: a club does not
    /// learn its own country from lending inside it.
    pub fn on_loanee_returned_from(&mut self, borrower_country_id: u32, start_share: f32) {
        self.loan_placements
            .record_outcome(borrower_country_id, start_share);
    }

    /// The club has placed a loanee abroad. Recorded on the parent, where
    /// [`Club::market_ledger`] records the borrower's side of the same
    /// deal.
    pub fn on_loanee_placed(&mut self, borrower_country_id: u32, date: NaiveDate) {
        self.loan_placements
            .record_placement(borrower_country_id, date);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_philosophy_is_reachable_from_a_real_brief() {
        assert_eq!(
            ClubPhilosophy::derive(
                VisionYouthFocus::DevelopYouth,
                8,
                AcademyDevelopmentIdentity::Balanced,
            ),
            ClubPhilosophy::DevelopAndSell
        );
        assert_eq!(
            ClubPhilosophy::derive(
                VisionYouthFocus::Balanced,
                3,
                AcademyDevelopmentIdentity::PlayerTrading,
            ),
            ClubPhilosophy::DevelopAndSell,
            "a trading academy is a trading club at any standing"
        );
        assert_eq!(
            ClubPhilosophy::derive(
                VisionYouthFocus::SignExperienced,
                4,
                AcademyDevelopmentIdentity::Balanced,
            ),
            ClubPhilosophy::SignToCompete
        );
        assert_eq!(
            ClubPhilosophy::derive(
                VisionYouthFocus::Balanced,
                4,
                AcademyDevelopmentIdentity::Balanced,
            ),
            ClubPhilosophy::Balanced
        );
        assert_eq!(
            ClubPhilosophy::derive(
                VisionYouthFocus::DevelopYouth,
                2,
                AcademyDevelopmentIdentity::Balanced,
            ),
            ClubPhilosophy::LoanFocused,
            "it wants young players and its academy cannot produce them"
        );
    }

    #[test]
    fn a_club_with_no_stated_preference_is_not_thereby_a_loan_club() {
        for tier in [1u8, 4, 8] {
            assert_eq!(
                ClubPhilosophy::derive(
                    VisionYouthFocus::Balanced,
                    tier,
                    AcademyDevelopmentIdentity::Balanced,
                ),
                ClubPhilosophy::Balanced,
                "a club that has decided nothing is Balanced at academy tier {tier},                  whatever division it plays in — a catch-all here hands most of                  the world a financial-relief loan trigger it never asked for"
            );
        }
    }
}
