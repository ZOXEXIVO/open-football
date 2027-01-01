use super::agent::{AGENT_BYTES, AgentRow, AgentRules, RuleError};
use super::blocks::BlockConfig;
use chrono::Utc;
use hashlink::LinkedHashMap;
use parking_lot::{Mutex, RwLock};
use serde::Serialize;
use std::array;
use std::cmp::Reverse;
use std::collections::{HashMap, HashSet, VecDeque};
use std::hash::{BuildHasher, RandomState};
use std::net::IpAddr;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};
use tokio::task::yield_now;

pub(super) const IDLE: Duration = Duration::from_secs(30 * 60);
pub(super) const PAGE_SIZE: usize = 50;
const SHARDS: usize = 64;
const HISTORY_LIMIT: usize = 20;
const PATH_BYTES: usize = 512;

#[derive(Clone, Default, Serialize)]
pub(super) struct Visit {
    at: i64,
    path: String,
}

struct Activity {
    last: Instant,
    hits: u64,
    agent: Arc<str>,
    pages: VecDeque<Visit>,
}

impl Activity {
    fn visit(&mut self, agent: &str, path: &str, now: Instant) {
        if now.duration_since(self.last) >= IDLE {
            self.hits = 0;
            self.pages.clear();
        }
        self.hits = self.hits.saturating_add(1);
        self.last = now;
        if self.agent.as_ref() != agent {
            self.agent = Arc::from(agent);
        }

        // Reuse the oldest path buffer once the per-client history fills.
        let mut visit = if self.pages.len() == HISTORY_LIMIT {
            self.pages.pop_front().unwrap_or_default()
        } else {
            Visit::default()
        };
        visit.at = Utc::now().timestamp();
        visit.path.clear();
        if path.len() > PATH_BYTES {
            let end = path.floor_char_boundary(PATH_BYTES - '…'.len_utf8());
            visit.path.push_str(&path[..end]);
            visit.path.push('…');
        } else {
            visit.path.push_str(path);
        }
        self.pages.push_back(visit);
    }
}

#[derive(Default)]
struct Shard {
    // Oldest first. Moving an IP to the back costs one hash lookup.
    clients: LinkedHashMap<IpAddr, Activity, RandomState>,
    blocked: HashMap<IpAddr, AtomicU64>,
}

impl Shard {
    fn record(&mut self, ip: IpAddr, agent: &str, path: &str, now: Instant) {
        if self.blocked.contains_key(&ip) {
            return;
        }
        let agent = &agent[..agent.floor_char_boundary(AGENT_BYTES)];
        if let Some(client) = self.clients.to_back(&ip) {
            client.visit(agent, path, now);
        } else {
            let mut client = Activity {
                last: now,
                hits: 0,
                agent: Arc::from(agent),
                pages: VecDeque::new(),
            };
            client.visit(agent, path, now);
            self.clients.insert(ip, client);
        }
    }

    fn expire(&mut self, now: Instant) -> bool {
        for _ in 0..256 {
            if !self
                .clients
                .front()
                .is_some_and(|(_, c)| now.duration_since(c.last) >= IDLE)
            {
                return false;
            }
            self.clients.pop_front();
        }
        true
    }
}

pub(super) struct Traffic {
    pub agents: AgentRules,
    block_files: Mutex<()>,
    hash: RandomState,
    shards: [RwLock<Shard>; SHARDS],
}

impl Default for Traffic {
    fn default() -> Self {
        Self {
            agents: AgentRules::default(),
            block_files: Mutex::default(),
            hash: RandomState::new(),
            shards: array::from_fn(|_| RwLock::default()),
        }
    }
}

impl Traffic {
    fn shard_index(&self, ip: IpAddr) -> usize {
        self.hash.hash_one(ip) as usize % SHARDS
    }

    fn shard(&self, ip: IpAddr) -> &RwLock<Shard> {
        &self.shards[self.shard_index(ip)]
    }

    // Called exactly once per public request. A rejection never refreshes page history.
    pub(super) fn reject_ip(&self, ip: IpAddr) -> bool {
        let shard = self.shard(ip).read();
        if let Some(count) = shard.blocked.get(&ip) {
            count.fetch_add(1, Ordering::Relaxed);
            return true;
        }
        false
    }

    pub(super) fn set_blocked(&self, ip: IpAddr, blocked: bool) {
        let ip = ip.to_canonical();
        let mut shard = self.shard(ip).write();
        if blocked {
            shard.blocked.entry(ip).or_default();
        } else {
            shard.blocked.remove(&ip);
        }
    }

    pub(super) fn export_blocks(&self) -> BlockConfig {
        let mut ips = Vec::new();
        let agents = {
            let _guard = self.block_files.lock();
            for shard in &self.shards {
                ips.extend(shard.read().blocked.keys().copied());
            }
            self.agents.snapshot()
        };
        ips.sort_unstable();
        BlockConfig {
            version: BlockConfig::VERSION,
            ips,
            user_agents: agents.into_iter().map(|r| r.pattern.to_string()).collect(),
        }
    }

    pub(super) fn import_blocks(
        &self,
        config: BlockConfig,
        replace: bool,
    ) -> Result<(), RuleError> {
        let mut by_shard: [HashSet<IpAddr>; SHARDS] = array::from_fn(|_| HashSet::new());
        for ip in config.ips {
            let ip = ip.to_canonical();
            by_shard[self.shard_index(ip)].insert(ip);
        }

        // Serialize file operations without locking out public requests while the
        // matcher builds. All fallible work finishes before any IP is changed.
        let _guard = self.block_files.lock();
        self.agents
            .import(config.user_agents.iter().map(String::as_str), replace)?;
        for (shard, ips) in self.shards.iter().zip(by_shard) {
            if !replace && ips.is_empty() {
                continue;
            }
            let mut shard = shard.write();
            if replace {
                shard.blocked.retain(|ip, _| ips.contains(ip));
            }
            for ip in ips {
                shard.blocked.entry(ip).or_default();
            }
        }
        Ok(())
    }

    pub(super) fn record(&self, ip: IpAddr, agent: &str, path: &str) {
        let mut shard = self.shard(ip).write();
        shard.record(ip, agent, path, Instant::now());
    }

    pub(super) fn history(&self, ip: IpAddr) -> Vec<Visit> {
        let ip = ip.to_canonical();
        let shard = self.shard(ip).read();
        let Some(client) = shard.clients.get(&ip).filter(|c| c.last.elapsed() < IDLE) else {
            return Vec::new();
        };
        client.pages.iter().rev().cloned().collect()
    }

    pub(super) async fn expire(&self, now: Instant) {
        for shard in &self.shards {
            while shard.write().expire(now) {
                yield_now().await;
            }
        }
    }

    // Only the authenticated dashboard takes a snapshot. Copy cheap Arc handles
    // under one read lock at a time, then filter and rank outside all locks.
    pub(super) fn page(&self, blocked: bool, search: &str, page: usize) -> ClientPage {
        let now = Instant::now();
        let mut result = ClientPage::default();
        for shard in &self.shards {
            result.collect(&shard.read(), now, blocked);
        }
        if blocked {
            result.agents = self.agents.snapshot();
            result.blocked += result.agents.len();
            for rule in &result.agents {
                result.rejected = result.rejected.saturating_add(rule.rejected);
            }
        } else {
            result.blocked += self.agents.len();
        }
        result.select(blocked, search, page);
        result
    }
}

pub(super) struct ClientRow {
    pub ip: IpAddr,
    pub hits: u64,
    pub rejected: u64,
    pub last_visit: Option<i64>,
    pub agent: Arc<str>,
}

impl ClientRow {
    fn from_activity(ip: IpAddr, activity: Option<&Activity>, rejected: u64) -> Self {
        Self {
            ip,
            hits: activity.map_or(0, |c| c.hits),
            rejected,
            last_visit: activity.and_then(|c| c.pages.back()).map(|page| page.at),
            agent: activity.map(|c| Arc::clone(&c.agent)).unwrap_or_default(),
        }
    }
}

#[derive(Default)]
pub(super) struct ClientPage {
    pub active: usize,
    pub blocked: usize,
    pub hits: u64,
    pub rejected: u64,
    pub matched: usize,
    pub number: usize,
    pub pages: usize,
    pub rows: Vec<ClientRow>,
    pub agents: Vec<AgentRow>,
}

impl ClientPage {
    fn collect(&mut self, shard: &Shard, now: Instant, blocked: bool) {
        self.blocked += shard.blocked.len();
        for (&ip, client) in &shard.clients {
            if now.duration_since(client.last) >= IDLE {
                continue;
            }
            self.hits += client.hits;
            if !shard.blocked.contains_key(&ip) {
                self.active += 1;
                if !blocked {
                    self.rows
                        .push(ClientRow::from_activity(ip, Some(client), 0));
                }
            }
        }
        if blocked {
            for (&ip, count) in &shard.blocked {
                let rejected = count.load(Ordering::Relaxed);
                self.rejected = self.rejected.saturating_add(rejected);
                let latest = shard
                    .clients
                    .get(&ip)
                    .filter(|c| now.duration_since(c.last) < IDLE);
                self.rows
                    .push(ClientRow::from_activity(ip, latest, rejected));
            }
        }
    }

    fn select(&mut self, blocked: bool, search: &str, page: usize) {
        if !search.is_empty() {
            let query = search.to_ascii_lowercase();
            self.agents
                .retain(|rule| rule.pattern.to_ascii_lowercase().contains(&query));
            self.rows.retain(|row| {
                row.ip.to_string().contains(&query)
                    || row.agent.to_ascii_lowercase().contains(&query)
            });
        }
        self.agents.sort_by_key(|rule| Reverse(rule.rejected));
        self.matched = self.rows.len();
        self.pages = self.matched.div_ceil(PAGE_SIZE).max(1);
        self.number = page.clamp(1, self.pages);
        let start = (self.number - 1) * PAGE_SIZE;
        let order = |row: &ClientRow| {
            let count = if blocked { row.rejected } else { row.hits };
            (Reverse(count), row.ip)
        };
        if start > 0 {
            self.rows.select_nth_unstable_by_key(start, order);
            self.rows.drain(..start);
        }
        if self.rows.len() > PAGE_SIZE {
            self.rows.select_nth_unstable_by_key(PAGE_SIZE, order);
            self.rows.truncate(PAGE_SIZE);
        }
        self.rows.sort_unstable_by_key(order);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::http::{HeaderMap, header::USER_AGENT};
    use std::net::Ipv4Addr;
    use std::thread;
    use tokio::runtime::Builder;

    #[test]
    fn idle_clients_expire_even_without_requests_and_blocks_survive() {
        let traffic = Traffic::default();
        let ip = IpAddr::V4(Ipv4Addr::LOCALHOST);
        let first = Instant::now();
        {
            let mut shard = traffic.shard(ip).write();
            shard.record(ip, "original", "/en", first);
            shard.record(ip, "latest", "/en/about", first + Duration::from_secs(60));
            assert!(!shard.expire(first + IDLE));
            assert_eq!(shard.clients[&ip].hits, 2);
            assert_eq!(&*shard.clients[&ip].agent, "latest");
        }
        traffic.set_blocked(ip, true);
        assert!(traffic.reject_ip(ip));
        assert_eq!(traffic.history(ip).len(), 2);
        Builder::new_current_thread()
            .build()
            .unwrap()
            .block_on(traffic.expire(first + IDLE + Duration::from_secs(60)));
        assert!(traffic.shard(ip).read().clients.is_empty());
        assert!(traffic.history(ip).is_empty());
        let page = traffic.page(true, "", 1);
        assert_eq!(page.blocked, 1);
        assert_eq!(page.rows[0].rejected, 1);
        assert!(page.rows[0].agent.is_empty());
        traffic.set_blocked(ip, false);
        assert!(!traffic.reject_ip(ip));
    }

    #[test]
    fn hit_after_idle_timeout_starts_over_before_next_cleanup() {
        let traffic = Traffic::default();
        let ip = IpAddr::V4(Ipv4Addr::LOCALHOST);
        let mut shard = traffic.shard(ip).write();
        let t = Instant::now();
        shard.record(ip, "old", "/old", t);
        shard.record(ip, &"é".repeat(900), "/new", t + IDLE);
        assert_eq!(shard.clients[&ip].hits, 1);
        assert_eq!(shard.clients[&ip].agent.len(), AGENT_BYTES);
        assert_eq!(shard.clients[&ip].pages.len(), 1);
        assert_eq!(shard.clients[&ip].pages[0].path, "/new");
    }

    #[test]
    fn history_keeps_only_recent_pages_newest_first_and_bounds_path_size() {
        let traffic = Traffic::default();
        let ip = Ipv4Addr::LOCALHOST.into();
        for n in 0..=HISTORY_LIMIT {
            traffic.record(ip, "test", &format!("/en/teams/{n}"));
        }
        traffic.record(ip, "test", &format!("/{}", "界".repeat(400)));
        let pages = traffic.history(ip);
        assert_eq!(pages.len(), HISTORY_LIMIT);
        assert!(pages[0].path.len() <= PATH_BYTES && pages[0].path.ends_with('…'));
        assert_eq!(pages[1].path, format!("/en/teams/{HISTORY_LIMIT}"));
        assert_eq!(pages.last().unwrap().path, "/en/teams/2");
        let visible = traffic.page(false, "", 1);
        assert_eq!(visible.hits, HISTORY_LIMIT as u64 + 2);
        assert_eq!(visible.rows[0].last_visit, Some(pages[0].at));
    }

    #[test]
    fn rejection_counts_are_per_block_concurrent_and_ranked() {
        let traffic = Traffic::default();
        let first = Ipv4Addr::LOCALHOST.into();
        let second = Ipv4Addr::new(192, 0, 2, 1).into();
        traffic.record(first, "test", "/en");
        traffic.set_blocked(first, true);
        traffic.set_blocked(second, true);
        assert!(traffic.reject_ip(first));
        thread::scope(|scope| {
            for _ in 0..8 {
                scope.spawn(|| {
                    for _ in 0..1000 {
                        assert!(traffic.reject_ip(second));
                    }
                });
            }
        });
        traffic.set_blocked(second, true);
        let blocked = traffic.page(true, "", 1);
        assert_eq!(blocked.rejected, 8001);
        assert_eq!(
            (blocked.rows[0].ip, blocked.rows[0].rejected),
            (second, 8000)
        );
        assert_eq!((blocked.rows[1].ip, blocked.rows[1].hits), (first, 1));
        assert!(traffic.history(second).is_empty());
        traffic.set_blocked(second, false);
        traffic.set_blocked(second, true);
        assert_eq!(traffic.page(true, "", 1).rejected, 1);
    }

    #[test]
    fn filtered_agent_rules_rank_by_rejections_and_keep_global_totals() {
        let traffic = Traffic::default();
        let mut headers = HeaderMap::new();
        for (pattern, count) in [("GreenBot", 1), ("Crawler", 5), ("BlueBot", 2)] {
            traffic.agents.set(pattern, true).unwrap();
            headers.insert(USER_AGENT, pattern.parse().unwrap());
            for _ in 0..count {
                assert!(traffic.agents.reject(&headers));
            }
        }
        let page = traffic.page(true, "BoT", 1);
        assert_eq!((page.blocked, page.rejected), (3, 8));
        assert_eq!(page.agents.len(), 2);
        assert_eq!(&*page.agents[0].pattern, "BlueBot");
        assert_eq!(page.agents[1].rejected, 1);
        let active = traffic.page(false, "", 1);
        assert_eq!(active.blocked, 3);
        assert!(active.agents.is_empty());
    }

    #[test]
    fn concurrent_updates_and_large_paginated_snapshots() {
        let traffic = Traffic::default();
        let hot = IpAddr::V4(Ipv4Addr::LOCALHOST);
        thread::scope(|scope| {
            for worker in 0..8 {
                let stats = &traffic;
                scope.spawn(move || {
                    for index in 0..4096 {
                        stats.record(
                            Ipv4Addr::from(worker * 4096 + index as u32).into(),
                            "Browser",
                            "/en",
                        );
                        stats.record(hot, "Hot", "/en/about");
                    }
                });
            }
        });
        let first = traffic.page(false, "", 1);
        assert_eq!(first.active, 32769);
        assert_eq!(first.hits, 65536);
        assert_eq!(first.rows.len(), PAGE_SIZE);
        assert_eq!((first.rows[0].ip, first.rows[0].hits), (hot, 32768));
        let filtered = traffic.page(false, "HOT", 100);
        assert_eq!(filtered.matched, 1);
        let last = traffic.page(false, "browser", usize::MAX);
        assert_eq!(last.rows.len(), 32768 % PAGE_SIZE);
        assert_eq!(last.number, last.pages);
    }
}
