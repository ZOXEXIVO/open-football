//! The in-match substitution ledger: one [`SubstitutionRecord`] per swap
//! the engine actually made, plus the budget checks the substitution pass
//! asks before it makes another.
//!
//! Distinct from [`SubstitutionInfo`](super::super::result::SubstitutionInfo),
//! which is the same event as it leaves the match on the result — this
//! one is live state, keyed to the match clock.

use super::match_context::MatchContext;
use crate::r#match::engine::flow::result::SubstitutionReason;
use crate::r#match::engine::result::ExitReason;
use crate::r#match::{MatchField, MatchPlayer, PlayerSide};
use std::mem;

pub struct SubstitutionRecord {
    pub team_id: u32,
    pub player_out_id: u32,
    pub player_in_id: u32,
    pub match_time: u64,
    /// Reason the swap fired. Stamped at the call-site so post-match
    /// emit logic can distinguish protective swaps (injury / youth)
    /// from discretionary tactical hooks.
    pub reason: SubstitutionReason,
    /// How long the match actually stopped for while the change was played
    /// out, in ms — see
    /// [`SubstitutionBreak`](super::super::touchline::SubstitutionBreak), whose
    /// window
    /// closes when the last man reaches his slot rather than on a clock.
    ///
    /// Zero until that window closes, and zero forever on the instant path
    /// (`OF_SUB_WALK_OFF`) and anywhere a swap is made outside a live match.
    /// The replay reads it to hold its substitution shot for exactly as long
    /// as the change lasted instead of guessing at a constant.
    pub break_ms: u64,
}

/// A stoppage remains open through separate medical and tactical passes.
/// Index zero is home. Neither side can spend the other side's opportunity.
#[derive(Debug, Clone, Copy)]
pub struct SubstitutionWindows {
    spent: [u8; 2],
    charged: [bool; 2],
    interval: bool,
    limit: u8,
}

impl Default for SubstitutionWindows {
    fn default() -> Self {
        Self::new(Self::PER_TEAM)
    }
}

impl SubstitutionWindows {
    pub const PER_TEAM: u8 = 3;

    pub fn new(limit: u8) -> Self {
        Self {
            spent: [0; 2],
            charged: [false; 2],
            interval: false,
            limit,
        }
    }

    pub fn allowance(&self) -> u8 {
        self.limit
    }

    pub fn grant_extra_time(&mut self) {
        self.limit = self.limit.saturating_add(1);
    }

    pub fn spent(&self, home: bool) -> u8 {
        self.spent[usize::from(!home)]
    }

    pub fn charged(&self, home: bool) -> bool {
        self.charged[usize::from(!home)]
    }

    pub fn available(&self, home: bool) -> bool {
        self.interval || self.charged(home) || self.spent(home) < self.limit
    }

    pub fn open(&mut self, home: bool) {
        let side = usize::from(!home);
        if !self.interval && !self.charged[side] {
            self.spent[side] = self.spent[side].saturating_add(1);
            self.charged[side] = true;
        }
    }

    pub fn open_interval(&mut self) {
        self.charged = [false; 2];
        self.interval = true;
    }

    pub fn at_interval(&self) -> bool {
        self.interval
    }

    pub fn close_interval(&mut self) {
        self.interval = false;
    }

    pub fn restart(&mut self) {
        self.charged = [false; 2];
        self.interval = false;
    }
}

impl MatchContext {
    /// He has left the pitch for good: his stat line and his physical state
    /// are taken now, at the minute he went, and stand over whatever the
    /// final whistle would have recorded for him.
    pub fn record_departure(&mut self, player: &MatchPlayer, reason: ExitReason) {
        self.participation
            .leave(player.id, self.total_match_time, reason);
        let minutes = player.minutes_played_at(self.total_match_time);
        self.substituted_out_stats
            .push((player.id, player.to_match_end_stats(minutes)));
        self.substituted_out_physical_snapshots
            .push(player.to_physical_snapshot(self.total_match_time));
        #[cfg(feature = "match-logs")]
        player.tally_motion(&mut self.tally);
    }

    /// Update the role snapshots used for runs, line height and pair play
    /// after a reshuffle. Event statistics stay on the live field players.
    pub(crate) fn sync_roles(&mut self, field: &MatchField) {
        let active: Vec<_> = field.players.iter().filter(|p| !p.off_pitch).collect();
        for &player in &active {
            self.participation.observe(player, self.total_match_time);
            self.players.refresh_role(player);
        }
        self.refresh_partnerships(field, &active);
        self.invalidate_skill_aggregates();
    }

    pub(crate) fn refresh_partnerships(&mut self, field: &MatchField, active: &[&MatchPlayer]) {
        let mut map = mem::take(&mut self.chemistry);
        map.rebuild(active, |team| {
            let shape = if field.side_of(team) == PlayerSide::Left {
                field.left_team_tactics.tactic_type
            } else {
                field.right_team_tactics.tactic_type
            };
            self.formation_familiarity(team).of(shape)
        });
        self.chemistry = map;
    }

    /// Extra time brings one more change and one more stoppage to make it
    /// in, where the competition's rules allow it.
    pub fn grant_extra_time_allowance(&mut self) {
        if !self.allow_extra_time_extra_sub {
            return;
        }
        if self.max_substitutions_per_team < usize::MAX {
            self.max_substitutions_per_team += 1;
        }
        self.substitution_windows.grant_extra_time();
    }

    pub fn subs_used_by_team(&self, team_id: u32) -> usize {
        self.substitutions
            .iter()
            .filter(|s| s.team_id == team_id)
            .count()
    }

    pub fn can_substitute(&self, team_id: u32) -> bool {
        let windows = &self.substitution_windows;
        self.subs_used_by_team(team_id) < self.max_substitutions_per_team
            && windows.available(team_id == self.field_home_team_id)
    }

    pub fn record_substitution(
        &mut self,
        team_id: u32,
        player_out_id: u32,
        player_in_id: u32,
        match_time: u64,
        reason: SubstitutionReason,
    ) {
        self.substitutions.push(SubstitutionRecord {
            team_id,
            player_out_id,
            player_in_id,
            match_time,
            reason,
            break_ms: 0,
        });
    }
}
