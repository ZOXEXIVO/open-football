use aho_corasick::{AhoCorasick, MatchKind};
use arc_swap::ArcSwap;
use axum::http::{HeaderMap, header::USER_AGENT};
use parking_lot::Mutex;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

const MAX_RULES: usize = 128;
pub(super) const AGENT_BYTES: usize = 512;

struct Rule {
    pattern: Arc<str>,
    rejected: AtomicU64,
}

#[derive(Default)]
struct Filters {
    matcher: Option<AhoCorasick>,
    rules: Vec<Arc<Rule>>,
}

#[derive(Default)]
pub(super) struct AgentRules {
    current: ArcSwap<Filters>,
    edit: Mutex<()>,
}

pub(super) struct AgentRow {
    pub pattern: Arc<str>,
    pub rejected: u64,
}

#[derive(Debug)]
pub(super) enum RuleError {
    Invalid,
    Limit,
    Build,
}

impl AgentRules {
    pub(super) fn reject(&self, headers: &HeaderMap) -> bool {
        let filters = self.current.load();
        let Some(matcher) = &filters.matcher else {
            return false;
        };
        for value in headers.get_all(USER_AGENT) {
            if let Some(hit) = matcher.find(value.as_bytes()) {
                filters.rules[hit.pattern().as_usize()]
                    .rejected
                    .fetch_add(1, Ordering::Relaxed);
                return true;
            }
        }
        false
    }

    pub(super) fn set(&self, pattern: &str, block: bool) -> Result<(), RuleError> {
        let pattern = pattern.trim();
        if pattern.is_empty()
            || pattern.len() > AGENT_BYTES
            || !pattern.bytes().all(|b| b.is_ascii_graphic() || b == b' ')
        {
            return Err(RuleError::Invalid);
        }

        // Only edits serialize. Readers keep using the old matcher and the
        // same counters until the complete replacement is published.
        let _edit = self.edit.lock();
        let mut rules = self.current.load().rules.clone();
        let existing = rules
            .iter()
            .position(|r| r.pattern.eq_ignore_ascii_case(pattern));
        match (block, existing) {
            (true, None) if rules.len() >= MAX_RULES => return Err(RuleError::Limit),
            (true, None) => rules.push(Arc::new(Rule {
                pattern: Arc::from(pattern),
                rejected: AtomicU64::default(),
            })),
            (false, Some(index)) => {
                rules.remove(index);
            }
            _ => return Ok(()),
        }
        let matcher = if rules.is_empty() {
            None
        } else {
            let matcher = AhoCorasick::builder()
                .ascii_case_insensitive(true)
                .match_kind(MatchKind::LeftmostLongest)
                .build(rules.iter().map(|r| r.pattern.as_bytes()))
                .map_err(|_| RuleError::Build)?;
            Some(matcher)
        };
        self.current.store(Arc::new(Filters { matcher, rules }));
        Ok(())
    }

    pub(super) fn len(&self) -> usize {
        self.current.load().rules.len()
    }

    pub(super) fn snapshot(&self) -> Vec<AgentRow> {
        self.current
            .load()
            .rules
            .iter()
            .map(|rule| AgentRow {
                pattern: Arc::clone(&rule.pattern),
                rejected: rule.rejected.load(Ordering::Relaxed),
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::thread;

    #[test]
    fn matches_full_headers_literally_and_credits_the_leftmost_longest_rule() {
        let filters = AgentRules::default();
        let mut headers = HeaderMap::new();
        filters.set("bot", true).unwrap();
        filters.set("bot.*", true).unwrap();
        filters.set("ot", true).unwrap();
        assert!(!filters.reject(&headers));
        headers.append(USER_AGENT, "browser".parse().unwrap());
        assert!(!filters.reject(&headers));
        let long = format!("{}BoaT Bot.* Bot/2.0", "a".repeat(AGENT_BYTES));
        headers.append(USER_AGENT, long.parse().unwrap());
        assert!(filters.reject(&headers));
        let counts: Vec<_> = filters.snapshot().iter().map(|r| r.rejected).collect();
        assert_eq!(counts, [0, 1, 0]);
        headers.insert(USER_AGENT, "BOT/1".parse().unwrap());
        assert!(filters.reject(&headers));
        filters.set("ot", false).unwrap();
        let counts: Vec<_> = filters.snapshot().iter().map(|r| r.rejected).collect();
        assert_eq!(counts, [1, 1]);
    }

    #[test]
    fn a_full_rule_list_still_allows_duplicates_and_removal() {
        let filters = AgentRules::default();
        for index in 0..MAX_RULES {
            filters.set(&format!("bot-{index}"), true).unwrap();
        }
        assert!(matches!(filters.set("extra", true), Err(RuleError::Limit)));
        filters.set("BOT-0", true).unwrap();
        filters.set("Bot-0", false).unwrap();
        filters.set("extra", true).unwrap();
        assert_eq!(filters.len(), MAX_RULES);
    }

    #[test]
    fn concurrent_edits_preserve_unmodified_counters() {
        let filters = AgentRules::default();
        let mut headers = HeaderMap::new();
        headers.insert(USER_AGENT, "ExampleBot".parse().unwrap());
        filters.set("bot", true).unwrap();
        thread::scope(|scope| {
            for _ in 0..4 {
                scope.spawn(|| {
                    for _ in 0..1000 {
                        assert!(filters.reject(&headers));
                    }
                });
            }
            for n in 0..4 {
                let filters = &filters;
                scope.spawn(move || filters.set(&format!("crawler-{n}"), true).unwrap());
            }
        });
        let rows = filters.snapshot();
        assert_eq!((rows.len(), rows[0].rejected), (5, 4000));
    }
}
