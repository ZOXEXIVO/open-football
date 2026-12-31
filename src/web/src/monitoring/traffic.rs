use hashlink::LinkedHashMap;
use parking_lot::RwLock;
use std::array;
use std::cmp::Reverse;
use std::collections::HashSet;
use std::hash::{BuildHasher, RandomState};
use std::net::IpAddr;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::task::yield_now;

pub(super) const IDLE: Duration = Duration::from_secs(30 * 60);
pub(super) const PAGE_SIZE: usize = 50;
const SHARDS: usize = 64;
const AGENT_BYTES: usize = 512;

#[derive(Clone)]
struct Activity {
    last: Instant,
    hits: u64,
    agent: Arc<str>,
}

#[derive(Default)]
struct Shard {
    // Oldest first. Moving an IP to the back costs one hash lookup.
    clients: LinkedHashMap<IpAddr, Activity, RandomState>,
    blocked: HashSet<IpAddr>,
}

impl Shard {
    fn record(&mut self, ip: IpAddr, agent: &str, now: Instant) {
        if self.blocked.contains(&ip) {
            return;
        }
        let agent = &agent[..agent.floor_char_boundary(AGENT_BYTES)];
        if let Some(client) = self.clients.to_back(&ip) {
            client.hits = if now.duration_since(client.last) >= IDLE {
                1
            } else {
                client.hits.saturating_add(1)
            };
            client.last = now;
            if client.agent.as_ref() != agent {
                client.agent = Arc::from(agent);
            }
        } else {
            self.clients.insert(
                ip,
                Activity {
                    last: now,
                    hits: 1,
                    agent: Arc::from(agent),
                },
            );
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
    hash: RandomState,
    shards: [RwLock<Shard>; SHARDS],
}

impl Default for Traffic {
    fn default() -> Self {
        Self {
            hash: RandomState::new(),
            shards: array::from_fn(|_| RwLock::default()),
        }
    }
}

impl Traffic {
    fn shard(&self, ip: IpAddr) -> &RwLock<Shard> {
        &self.shards[self.hash.hash_one(ip) as usize % SHARDS]
    }

    pub(super) fn blocked(&self, ip: IpAddr) -> bool {
        self.shard(ip).read().blocked.contains(&ip)
    }

    pub(super) fn set_blocked(&self, ip: IpAddr, blocked: bool) {
        let ip = ip.to_canonical();
        let mut shard = self.shard(ip).write();
        if blocked {
            shard.blocked.insert(ip);
        } else {
            shard.blocked.remove(&ip);
        }
    }

    pub(super) fn record(&self, ip: IpAddr, agent: &str) {
        let mut shard = self.shard(ip).write();
        shard.record(ip, agent, Instant::now());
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
        result.select(search, page);
        result
    }
}

pub(super) struct ClientRow {
    pub ip: IpAddr,
    pub hits: u64,
    pub age: Option<u64>,
    pub agent: Arc<str>,
}

impl ClientRow {
    fn from_activity(ip: IpAddr, activity: Option<&Activity>, now: Instant) -> Self {
        Self {
            ip,
            hits: activity.map_or(0, |c| c.hits),
            age: activity.map(|c| now.duration_since(c.last).as_secs()),
            agent: activity.map(|c| Arc::clone(&c.agent)).unwrap_or_default(),
        }
    }

    fn order(&self) -> (Reverse<u64>, IpAddr) {
        (Reverse(self.hits), self.ip)
    }
}

#[derive(Default)]
pub(super) struct ClientPage {
    pub active: usize,
    pub blocked: usize,
    pub hits: u64,
    pub matched: usize,
    pub number: usize,
    pub pages: usize,
    pub rows: Vec<ClientRow>,
}

impl ClientPage {
    fn collect(&mut self, shard: &Shard, now: Instant, blocked: bool) {
        self.blocked += shard.blocked.len();
        for (&ip, client) in &shard.clients {
            if now.duration_since(client.last) >= IDLE {
                continue;
            }
            self.hits += client.hits;
            if !shard.blocked.contains(&ip) {
                self.active += 1;
                if !blocked {
                    self.rows
                        .push(ClientRow::from_activity(ip, Some(client), now));
                }
            }
        }
        if blocked {
            for &ip in &shard.blocked {
                let latest = shard
                    .clients
                    .get(&ip)
                    .filter(|c| now.duration_since(c.last) < IDLE);
                self.rows.push(ClientRow::from_activity(ip, latest, now));
            }
        }
    }

    fn select(&mut self, search: &str, page: usize) {
        if !search.is_empty() {
            let query = search.to_ascii_lowercase();
            self.rows.retain(|row| {
                row.ip.to_string().contains(&query)
                    || row.agent.to_ascii_lowercase().contains(&query)
            });
        }
        self.matched = self.rows.len();
        self.pages = self.matched.div_ceil(PAGE_SIZE).max(1);
        self.number = page.clamp(1, self.pages);
        let start = (self.number - 1) * PAGE_SIZE;
        if start > 0 {
            self.rows
                .select_nth_unstable_by_key(start, ClientRow::order);
            self.rows.drain(..start);
        }
        if self.rows.len() > PAGE_SIZE {
            self.rows
                .select_nth_unstable_by_key(PAGE_SIZE, ClientRow::order);
            self.rows.truncate(PAGE_SIZE);
        }
        self.rows.sort_unstable_by_key(ClientRow::order);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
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
            shard.record(ip, "original", first);
            shard.record(ip, "latest", first + Duration::from_secs(60));
            assert!(!shard.expire(first + IDLE));
            assert_eq!(shard.clients[&ip].hits, 2);
            assert_eq!(&*shard.clients[&ip].agent, "latest");
        }
        traffic.set_blocked(ip, true);
        Builder::new_current_thread()
            .build()
            .unwrap()
            .block_on(traffic.expire(first + IDLE + Duration::from_secs(60)));
        assert!(traffic.shard(ip).read().clients.is_empty());
        assert!(traffic.blocked(ip));
        let page = traffic.page(true, "", 1);
        assert_eq!(page.blocked, 1);
        assert!(page.rows[0].agent.is_empty());
        traffic.set_blocked(ip, false);
        assert!(!traffic.blocked(ip));
    }

    #[test]
    fn hit_after_idle_timeout_starts_over_before_next_cleanup() {
        let traffic = Traffic::default();
        let ip = IpAddr::V4(Ipv4Addr::LOCALHOST);
        let mut shard = traffic.shard(ip).write();
        let t = Instant::now();
        shard.record(ip, "old", t);
        shard.record(ip, &"é".repeat(900), t + IDLE);
        assert_eq!(shard.clients[&ip].hits, 1);
        assert_eq!(shard.clients[&ip].agent.len(), AGENT_BYTES);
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
                        );
                        stats.record(hot, "Hot");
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
