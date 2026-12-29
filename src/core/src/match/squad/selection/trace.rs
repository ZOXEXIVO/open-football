//! One decision per final senior sheet, including players filtered out before the offer.
use super::SelectionContext;
use super::helpers::{DEFAULT_SQUAD_SIZE, HARD_CONDITION_FLOOR};
use super::model::{EligibilityDecision, EligibilityEvaluator};
use super::observation::{CandidateEligibility, SelectionPool};
use crate::r#match::MatchSquad;
use crate::transfers::pipeline::TransferTrace;
use crate::{Club, Team, TeamType};
use std::cell::Cell;

#[derive(Clone, Copy)]
struct Evidence {
    offered: bool,
    admitted: bool,
    pins: usize,
    places: usize,
    eligibility: Option<CandidateEligibility>,
}

#[derive(Clone, Copy)]
struct Probe {
    player: u32,
    team: u32,
    keeper: bool,
    passes: u8,
    last: Option<Evidence>,
    first: Option<Evidence>,
}

// Each sheet is selected synchronously on one worker. Keep the latest pass
// local to that call and leave the installed selection observer untouched.
thread_local! {
    static ACTIVE: Cell<Option<Probe>> = const { Cell::new(None) };
}

pub(crate) struct SelectionTrace {
    previous: Option<Probe>,
    fixture: String,
    forced: bool,
    own: bool,
    ruling: EligibilityDecision,
    low_condition: bool,
    already_named: bool,
}

impl Drop for SelectionTrace {
    fn drop(&mut self) {
        ACTIVE.set(self.previous);
    }
}

impl SelectionTrace {
    pub(crate) fn begin(
        club: Option<&Club>,
        team: &Team,
        ctx: &SelectionContext,
        opponent: u32,
        home: bool,
    ) -> Option<Self> {
        let id = TransferTrace::target()?;
        if team.team_type != TeamType::Main || ctx.is_friendly {
            return None;
        }
        let (regular, p) = club?.teams.players_by_side().find(|(_, p)| p.id == id)?;
        let rules = &ctx.eligibility;
        let day = ctx.date;
        let (left, right) = if home {
            (team.id, opponent)
        } else {
            (opponent, team.id)
        };
        let fixture = format!(
            "fixture={day}_{left}_{right} team={} competition={:?} club={} regular={} assigned={:?} force={}",
            team.id,
            rules.competition,
            team.club_id,
            regular.id,
            rules.assignment(p, day),
            p.is_force_match_selection,
        );
        let previous = ACTIVE.replace(Some(Probe {
            player: id,
            team: team.id,
            keeper: p.positions.is_goalkeeper(),
            passes: 0,
            last: None,
            first: None,
        }));
        Some(Self {
            previous,
            fixture,
            forced: p.is_force_match_selection,
            own: regular.id == team.id,
            ruling: EligibilityEvaluator::evaluate(p, rules, day, false),
            low_condition: p.player_attributes.condition_percentage() < HARD_CONDITION_FLOOR,
            already_named: rules
                .named_earlier
                .as_ref()
                .is_some_and(|ids| ids.contains(&id)),
        })
    }

    pub(super) fn observe(pool: &SelectionPool<'_>) {
        let Some(mut probe) = ACTIVE.get().filter(|s| s.team == pool.team.id) else {
            return;
        };
        let id = probe.player;
        let own = pool.team.players.find(id);
        let offered = pool.offered.iter().copied().find(|p| p.id == id);
        let admitted = pool.available.iter().any(|p| p.id == id);
        let pins = pool
            .available
            .iter()
            .filter(|p| p.is_force_match_selection && p.positions.is_goalkeeper() == probe.keeper)
            .count();
        probe.passes += 1;
        probe.last = Some(Evidence {
            offered: offered.is_some(),
            admitted,
            pins,
            places: if probe.keeper {
                1
            } else {
                DEFAULT_SQUAD_SIZE - 1
            },
            eligibility: own
                .or(offered)
                .map(|p| CandidateEligibility::of(pool, p, own.is_some(), admitted)),
        });
        if probe.passes == 1 {
            probe.first = probe.last;
        }
        ACTIVE.set(Some(probe));
    }

    fn reason(&self, started: bool, evidence: Option<Evidence>) -> String {
        if !self.forced {
            return "setting_off".into();
        }
        if started {
            return "forced_start".into();
        }
        if self.already_named {
            return "earlier_sheet".into();
        }
        if let EligibilityDecision::HardBlocked { reason } = self.ruling {
            return format!("{reason:?}");
        }
        let Some(e) = evidence else {
            return "missing_evidence".into();
        };
        if !e.admitted {
            if let EligibilityDecision::Withheld { reason } = self.ruling {
                return format!("{reason:?}");
            }
            if self.low_condition {
                return "below_condition_floor".into();
            }
            if !self.own && !e.offered {
                return "missing_offer".into();
            }
            return "unexplained_exclusion".into();
        }
        if e.pins > e.places {
            return "excess_pins".into();
        }
        "unexplained_omission".into()
    }

    pub(crate) fn finish(self, sheet: &MatchSquad) {
        let Some(probe) = ACTIVE.get() else {
            return;
        };
        let id = probe.player;
        let started = sheet.main_squad.iter().any(|p| p.id == id);
        let outcome = if started {
            "start"
        } else if sheet.substitutes.iter().any(|p| p.id == id) {
            "bench"
        } else {
            "absent"
        };
        let evidence = probe.last.map_or_else(
            || "pool=unknown".to_owned(),
            |e| {
                format!(
                    "offered={} pool={} candidate={:?} pins={} places={}",
                    e.offered, e.admitted, e.eligibility, e.pins, e.places
                )
            },
        );
        // A second pass includes only the travelling party. An eligible
        // visitor left behind was considered in the first pass.
        let decision = probe.last.filter(|e| self.own || e.offered).or(probe.first);
        TransferTrace::line(
            id,
            "selection",
            format!(
                "{} own={} eligibility={:?} {evidence} passes={} outcome={outcome} reason={}",
                self.fixture,
                self.own,
                self.ruling,
                probe.passes,
                self.reason(started, decision)
            ),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::r#match::squad::selection::model::EligibilityReason;

    #[test]
    fn a_missing_offer_and_an_unexplained_omission_are_distinct_from_overflow() {
        let mut trace = SelectionTrace {
            previous: ACTIVE.get(),
            fixture: String::new(),
            forced: true,
            own: false,
            ruling: EligibilityDecision::Eligible,
            low_condition: false,
            already_named: false,
        };
        let mut evidence = Evidence {
            offered: false,
            admitted: false,
            pins: 0,
            places: 10,
            eligibility: None,
        };
        assert_eq!(trace.reason(false, None), "missing_evidence");
        assert_eq!(trace.reason(false, Some(evidence)), "missing_offer");
        evidence.offered = true;
        assert_eq!(trace.reason(false, Some(evidence)), "unexplained_exclusion");
        evidence.admitted = true;
        evidence.pins = 10;
        assert_eq!(trace.reason(false, Some(evidence)), "unexplained_omission");
        evidence.pins = 11;
        assert_eq!(trace.reason(false, Some(evidence)), "excess_pins");
        trace.ruling = EligibilityDecision::HardBlocked {
            reason: EligibilityReason::WithAnotherSide,
        };
        assert_eq!(trace.reason(false, Some(evidence)), "WithAnotherSide");
        trace.already_named = true;
        assert_eq!(trace.reason(false, Some(evidence)), "earlier_sheet");
    }
}
