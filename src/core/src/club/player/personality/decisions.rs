use crate::club::player::model::coaching::CoachingPlan;
use crate::club::player::model::pledge::RecruitmentPledge;
use crate::club::player::model::settlement::AssuranceOutcome;
use crate::club::team::squad_life::MentoringPeriod;
use crate::shared::AppendLog;
use crate::transfers::deal::pitch::PitchReply;
use crate::utils::FormattingUtils;
use chrono::NaiveDate;

#[derive(Debug, Clone)]
pub struct PlayerDecisionHistory {
    pub assurance_outcomes: Vec<AssuranceOutcome>,
    pub items: AppendLog<PlayerDecision>,
    pub recruitment_pledges: Vec<RecruitmentPledge>,
    pub last_mentoring_session: Option<(NaiveDate, u32, bool)>,
    pub mentoring: Vec<MentoringPeriod>,
    pub coaching_interest: Option<NaiveDate>,
    pub staff_career: Option<(u32, NaiveDate)>,
    pub development_talks: Vec<PitchReply>,
    pub coaching_plans: Vec<CoachingPlan>,
}

#[derive(Debug, Clone)]
pub struct PlayerDecision {
    pub loan_registration: Option<u32>,
    pub date: NaiveDate,
    pub movement: String,
    pub decision: String,
    pub decided_by: String,
}

impl Default for PlayerDecisionHistory {
    fn default() -> Self {
        Self::new()
    }
}

impl PlayerDecisionHistory {
    /// The movements a decision that put him on the market is filed
    /// under — each carries its reason in `decision`.
    const LISTING_MOVEMENTS: [&'static str; 5] = [
        "dec_transfer_listed",
        "dec_loan_listed",
        "dec_free_transfer_listed",
        "dec_board_transfer_listed",
        "dec_board_loan_listed",
    ];

    /// A sale the board itself demanded of the manager.
    const FORCED_SALE: &'static str = "dec_board_forced_sale";

    pub fn new() -> Self {
        PlayerDecisionHistory {
            assurance_outcomes: Vec::new(),
            items: AppendLog::new(),
            recruitment_pledges: Vec::new(),
            last_mentoring_session: None,
            mentoring: Vec::new(),
            coaching_interest: None,
            staff_career: None,
            development_talks: Vec::new(),
            coaching_plans: Vec::new(),
        }
    }

    /// The last word on his being for sale was the board's own demand.
    pub fn sale_was_demanded_by_the_board(&self) -> bool {
        self.items
            .iter()
            .rev()
            .find(|d| {
                d.movement == Self::FORCED_SALE
                    || Self::LISTING_MOVEMENTS.contains(&d.movement.as_str())
            })
            .is_some_and(|d| d.movement == Self::FORCED_SALE)
    }

    /// The most recent decision that listed him, whatever the register
    /// recorded after it.
    pub fn latest_listing(&self) -> Option<&PlayerDecision> {
        self.items
            .iter()
            .rev()
            .find(|d| Self::LISTING_MOVEMENTS.contains(&d.movement.as_str()))
    }

    pub fn add(&mut self, date: NaiveDate, movement: String, decision: String, decided_by: String) {
        self.items.push(PlayerDecision {
            loan_registration: None,
            date,
            movement,
            decision,
            decided_by,
        });
    }

    pub(crate) fn loan_return(
        &mut self,
        date: NaiveDate,
        from: &str,
        to: &str,
        registration: u32,
        recall: bool,
    ) {
        self.items.push(PlayerDecision {
            loan_registration: Some(registration),
            date,
            movement: format!("{from} → {to}"),
            decision: if recall {
                "dec_loan_recalled"
            } else {
                "dec_loan_returned"
            }
            .into(),
            decided_by: String::new(),
        });
    }

    /// Record a roster or market move as a `From → To` row, appending the
    /// fee (`From → To · $2.5M`) when one changed hands. The register's
    /// transfers, loans, buyouts and returns all share this shape, so the
    /// label is composed here rather than re-spelled at each call site.
    pub fn add_move(&mut self, date: NaiveDate, from: &str, to: &str, fee: f64, decision: &str) {
        let movement = if fee > 0.0 {
            format!("{} → {} · {}", from, to, FormattingUtils::format_money(fee))
        } else {
            format!("{} → {}", from, to)
        };
        self.add(date, movement, decision.to_string(), String::new());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2031, 11, d).unwrap()
    }

    #[test]
    fn a_later_pathway_row_does_not_hide_the_listing() {
        let mut history = PlayerDecisionHistory::new();
        history.add(
            day(1),
            "dec_board_loan_listed".to_string(),
            "dec_reason_development_pathway".to_string(),
            "dec_decided_board".to_string(),
        );
        history.add(
            day(1),
            "dec_pathway_stage_changed".to_string(),
            "pathway_stage_loan_out".to_string(),
            "dec_decided_board".to_string(),
        );
        assert_eq!(
            history.latest_listing().map(|d| d.decision.as_str()),
            Some("dec_reason_development_pathway")
        );
    }

    #[test]
    fn no_listing_row_means_no_listing() {
        let mut history = PlayerDecisionHistory::new();
        history.add(
            day(1),
            "dec_pathway_stage_changed".to_string(),
            "pathway_stage_starter".to_string(),
            "dec_decided_board".to_string(),
        );
        assert!(history.latest_listing().is_none());
    }
}
