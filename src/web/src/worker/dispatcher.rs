//! Coordinator-side `MatchDispatcher` impl. A dispatch spreads its batch
//! across every Ready worker (plus the local rayon pool) using a shared
//! work queue, so a single matchday never sits on one worker while the
//! rest of the fleet idles — and a worker dying mid-batch never stalls or
//! drops the run.
//!
//! Routing model (work-stealing):
//!
//!   1. Snapshot the `Ready` worker slots and prepend a virtual `Local`
//!      target (skipped when `local_threads = 0`). Each slot carries the
//!      chunk size it pulls per round: `2 × threads`, large enough to
//!      keep that worker's rayon pool busy without a long straggler tail
//!      on the chunk's own internal parallelism.
//!   2. Seed one shared queue with every match index and spawn one task
//!      per slot. Each task greedily pulls a chunk off the queue, runs
//!      it, records the result, and loops until the queue drains. Greedy
//!      pull self-balances: a faster slot comes back for more sooner, so
//!      throughput — not a static weight — decides how much each slot
//!      does.
//!   3. **Failure handling.** When a remote chunk fails (I/O error,
//!      error response, or shape mismatch) the worker is marked
//!      `Unreachable` and its connection dropped (so it leaves the ready
//!      set for the next dispatch), the in-flight chunk is handed back to
//!      the FRONT of the queue for a healthy slot to retry, and that slot
//!      stops pulling — a dead worker is fenced off and never touched
//!      again for the rest of the batch. The other slots keep draining
//!      the queue, including the requeued chunk.
//!   4. **Safety net.** After all slot tasks finish, any match still
//!      unprocessed (every slot that could have run it failed, or a task
//!      panicked) is played on the local rayon pool. A total worker
//!      wipeout degrades to local-only; the caller always gets a full,
//!      correctly-sized result set.
//!
//! Fast path: a batch that fits in a single local chunk skips every
//! remote slot — the network round-trip would cost more than the local
//! pool takes to play it.
//!
//! Local fallback: with no Ready targets and no local share the
//! dispatcher returns `Err` so the engine pool runs the rayon path on the
//! unmodified input.

use crate::worker::protocol::{MatchEnvelope, MatchOutcome, Request, Response};
use crate::worker::registry::{BatchOutcome, LatencyTimer, ReadyWorker, WorkerRegistry};
use crate::worker::transport::Frame;
use crate::worker::wire::{LeagueMatchWire, SquadFixtureWire, SquadWire};
use core::MatchRuntime;
use core::r#match::{
    FixtureContext, Match, MatchDispatcher, MatchResult, MatchResultRaw, RecordingArtifacts,
    SquadFixture,
};
use log::{debug, info, warn};
use std::collections::{HashMap, VecDeque};
use std::future::Future;
use std::io;
use std::sync::Arc;
use std::time::Duration;
use tokio::net::TcpStream;
use tokio::runtime::Handle;
use tokio::sync::Mutex;
use tokio::task::block_in_place;
use tokio::task::spawn_blocking;
use tokio::time::timeout;

/// Upper bound on a single remote batch round-trip (request write +
/// response read). A stopped or wedged worker that never delivers a
/// FIN/RST — host slept, cable pulled, process paused, or simply hung —
/// would otherwise leave `Frame::read` blocked forever. That matters
/// here far more than for a typical client: the dispatch slot task is
/// awaited synchronously by the matchday's rayon thread (which is itself
/// inside `block_on`), so one unresponsive worker freezes the entire
/// simulation with no way to cancel mid-day. The timeout converts that
/// unbounded hang into an ordinary batch failure the fence/requeue/
/// safety-net path already handles: the worker is marked Unreachable,
/// its chunk retried on a healthy slot, and processing continues.
///
/// One minute — far above the realistic worst case (chunks are only
/// `2 × threads` fast matches, which a live worker answers in well under
/// a second even on modest hardware) so a slow-but-alive worker is never
/// fenced by accident. A false fence is self-healing anyway: its chunk
/// runs elsewhere and the health monitor redials it within `HEALTH_INTERVAL`.
const REMOTE_BATCH_TIMEOUT: Duration = Duration::from_secs(60);

pub struct DistributedDispatcher {
    registry: WorkerRegistry,
    runtime: Handle,
    /// `0` disables the coordinator's local share — every chunk is routed
    /// to a remote worker (or the rayon-fallback path when no workers are
    /// Ready). Otherwise the local rayon pool participates as a virtual
    /// slot so the coordinator's CPU isn't idle while workers crunch.
    local_threads: usize,
}

enum Target {
    Local,
    Remote(ReadyWorker),
}

impl Target {
    fn label(&self) -> &str {
        match self {
            Target::Local => "local",
            Target::Remote(w) => &w.address,
        }
    }
}

/// One dispatch target plus the chunk size it pulls per round. Chunks are
/// sized at `2 × threads` so each round-trip carries enough work to keep
/// the target's rayon pool fully occupied.
struct Slot {
    target: Target,
    chunk_size: usize,
}

impl MatchDispatcher for DistributedDispatcher {
    fn dispatch_league(&self, matches: Vec<Match>) -> Result<Vec<MatchResult>, Vec<Match>> {
        let registry = self.registry.clone();
        let local_threads = self.local_threads;
        self.run_blocking(async move {
            let ready = registry.ready_handles().await;
            let slots = Self::build_slots(matches.len(), local_threads, ready);
            if slots.is_empty() {
                return Err(matches);
            }
            Ok(Self::execute_league(matches, slots, registry).await)
        })
    }

    fn dispatch_squads(
        &self,
        matches: Vec<SquadFixture>,
    ) -> Result<Vec<(usize, MatchResultRaw)>, Vec<SquadFixture>> {
        let registry = self.registry.clone();
        let local_threads = self.local_threads;
        self.run_blocking(async move {
            let ready = registry.ready_handles().await;
            let slots = Self::build_slots(matches.len(), local_threads, ready);
            if slots.is_empty() {
                return Err(matches);
            }
            Ok(Self::execute_squads(matches, slots, registry).await)
        })
    }
}

impl DistributedDispatcher {
    pub fn new(registry: WorkerRegistry, runtime: Handle, local_threads: usize) -> Self {
        DistributedDispatcher {
            registry,
            runtime,
            local_threads,
        }
    }

    /// Bridge sync→async without nested-runtime panics. The dispatcher
    /// is reached from sync code that is itself often running under an
    /// outer `Handle::block_on` (e.g. the simulator runs inside
    /// `spawn_blocking` + `handle.block_on(simulate())`). On that
    /// thread the runtime context is already active, so a second
    /// `block_on` panics with "Cannot start a runtime from within a
    /// runtime". `block_in_place` tells the multi-thread runtime to
    /// hand this thread's other work off to a sibling worker, after
    /// which we can drive a fresh `block_on` safely. When no runtime
    /// is current (e.g. a test calling `MatchPool::play` directly with
    /// no DistributedDispatcher installed but a hand-built one), fall
    /// back to plain `block_on`.
    fn run_blocking<F>(&self, fut: F) -> F::Output
    where
        F: Future,
    {
        if Handle::try_current().is_ok() {
            block_in_place(|| self.runtime.block_on(fut))
        } else {
            self.runtime.block_on(fut)
        }
    }

    /// Build the dispatch targets for a batch: an optional local rayon
    /// slot plus one slot per Ready worker, each carrying the chunk size
    /// it pulls per round (`2 × threads`).
    ///
    /// Fast path: a batch that fits in a single local chunk skips every
    /// remote slot — the network/serialization round-trip would cost more
    /// than the local pool takes to play these matches. Cuts tail latency
    /// on idle days and the last stragglers of a matchday.
    ///
    /// Returns an empty vec when no remote worker is Ready; the caller then
    /// returns `Err` and the engine pool plays the whole batch in one pass.
    /// Pulling it through the local share instead would play it chunk by
    /// chunk, each chunk waiting on its slowest match before the next
    /// starts.
    fn build_slots(total: usize, local_threads: usize, ready: Vec<ReadyWorker>) -> Vec<Slot> {
        if total == 0 || ready.is_empty() {
            return Vec::new();
        }
        if local_threads > 0 && total <= local_threads * 2 {
            return vec![Slot {
                target: Target::Local,
                chunk_size: local_threads * 2,
            }];
        }
        let mut slots = Vec::with_capacity(ready.len() + 1);
        if local_threads > 0 {
            slots.push(Slot {
                target: Target::Local,
                chunk_size: (local_threads * 2).max(1),
            });
        }
        for w in ready {
            let chunk_size = w.threads.max(1) * 2;
            slots.push(Slot {
                target: Target::Remote(w),
                chunk_size,
            });
        }
        slots
    }

    /// Drain up to `chunk_size` indices off the front of the shared
    /// pending queue. Returns an empty vec once the queue is drained —
    /// the slot loop reads that as "no more work, stop". Pure helper so
    /// the pull/clamp behaviour can be unit-tested without spawning
    /// TcpStream-bearing slots.
    fn pull_chunk(pending: &mut VecDeque<usize>, chunk_size: usize) -> Vec<usize> {
        let n = chunk_size.min(pending.len());
        pending.drain(0..n).collect()
    }

    fn describe_slots(slots: &[Slot]) -> String {
        slots
            .iter()
            .map(|s| format!("{}@{}", s.target.label(), s.chunk_size))
            .collect::<Vec<_>>()
            .join(", ")
    }

    async fn execute_league(
        matches: Vec<Match>,
        slots: Vec<Slot>,
        registry: WorkerRegistry,
    ) -> Vec<MatchResult> {
        let total = matches.len();
        let lg_label = matches
            .first()
            .map(|m| m.league_id().to_string())
            .unwrap_or_else(|| "?".to_string());
        info!(
            "dispatch league={} matches={} slots=[{}]",
            lg_label,
            total,
            Self::describe_slots(&slots)
        );

        let matches = Arc::new(matches);
        let pending = Arc::new(Mutex::new((0..total).collect::<VecDeque<usize>>()));

        let mut tasks = Vec::with_capacity(slots.len());
        for slot in slots {
            let matches = Arc::clone(&matches);
            let pending = Arc::clone(&pending);
            let registry = registry.clone();
            tasks.push(tokio::spawn(async move {
                Self::run_league_slot(slot, matches, pending, registry).await
            }));
        }

        let mut results: Vec<Option<MatchResult>> = (0..total).map(|_| None).collect();
        for t in tasks {
            if let Ok(items) = t.await {
                for (i, r) in items {
                    Self::accept_once(&mut results, i, r);
                }
            }
        }

        // Safety net: a match is still `None` only when every slot that
        // could have run it failed (or a slot task panicked outright).
        // Play the remainder on the local rayon pool so the caller always
        // gets a full result set — a total worker wipeout degrades to
        // local-only, it never drops matches.
        let missing: Vec<usize> = results
            .iter()
            .enumerate()
            .filter(|(_, r)| r.is_none())
            .map(|(i, _)| i)
            .collect();
        if !missing.is_empty() {
            warn!(
                "dispatch league={}: {} matches unprocessed after worker failures — running locally",
                lg_label,
                missing.len()
            );
            let chunk: Vec<Match> = missing.iter().map(|&i| matches[i].clone()).collect();
            let local = spawn_blocking(move || MatchRuntime::engine_pool().play_local(chunk))
                .await
                .unwrap_or_default();
            for (i, r) in missing.into_iter().zip(local) {
                results[i] = Some(r);
            }
        }

        results
            .into_iter()
            .enumerate()
            .map(|(i, row)| row.unwrap_or_else(|| matches[i].clone().play()))
            .collect()
    }

    async fn run_league_slot(
        slot: Slot,
        matches: Arc<Vec<Match>>,
        pending: Arc<Mutex<VecDeque<usize>>>,
        registry: WorkerRegistry,
    ) -> Vec<(usize, MatchResult)> {
        let mut out: Vec<(usize, MatchResult)> = Vec::new();
        loop {
            let indices = {
                let mut q = pending.lock().await;
                Self::pull_chunk(&mut q, slot.chunk_size)
            };
            if indices.is_empty() {
                break;
            }
            let count = indices.len();
            let chunk: Vec<Match> = indices.iter().map(|&i| matches[i].clone()).collect();
            match &slot.target {
                Target::Local => {
                    let timer = LatencyTimer::start();
                    let results =
                        spawn_blocking(move || MatchRuntime::engine_pool().play_local(chunk))
                            .await
                            .unwrap_or_default();
                    let elapsed = timer.elapsed();
                    info!(
                        "local: completed league chunk matches={} in {} ms",
                        count,
                        elapsed.as_millis()
                    );
                    registry.record_local_batch(count, elapsed).await;
                    for (i, r) in indices.into_iter().zip(results) {
                        out.push((i, r));
                    }
                }
                Target::Remote(worker) => {
                    match Self::play_remote_league(worker, &registry, chunk).await {
                        Ok(results) => {
                            for (i, r) in indices.into_iter().zip(results) {
                                out.push((i, r));
                            }
                        }
                        Err(()) => {
                            // The worker died on this chunk. `record_batch`
                            // (inside play_remote_league) has already marked
                            // it Unreachable and dropped its connection, so
                            // it's gone from the next dispatch's ready set.
                            // Hand the chunk back to the front of the queue
                            // for a healthy slot to retry, then stop pulling
                            // — this slot must not touch the dead worker
                            // again.
                            Self::requeue_front(&pending, indices).await;
                            warn!(
                                "worker {} fenced off after failure; {} matches requeued",
                                worker.address, count
                            );
                            break;
                        }
                    }
                }
            }
        }
        out
    }

    /// Send one request over a worker's connection and read its reply,
    /// bounded by [`REMOTE_BATCH_TIMEOUT`]. On timeout the partially
    /// driven write/read future is dropped; the caller then fences the
    /// worker and discards the connection, so the half-consumed stream is
    /// never reused.
    ///
    /// A batch's replays arrive ahead of it, one [`Response::Artifacts`] frame
    /// each, so this drains frames until a terminal one turns up and hands the
    /// replays back beside it keyed by the position they had in the request.
    /// The timeout covers the whole exchange, replays included — a worker that
    /// stops talking half way through is as fenced as one that never answered.
    async fn request_with_timeout(
        stream: &mut TcpStream,
        req: &Request,
    ) -> io::Result<(Response, HashMap<usize, RecordingArtifacts>)> {
        match timeout(REMOTE_BATCH_TIMEOUT, async {
            Frame::write(stream, req).await?;
            let mut replays = HashMap::new();
            loop {
                match Frame::read(stream).await? {
                    Response::Artifacts { pos, artifacts } => {
                        replays.insert(pos, artifacts);
                    }
                    terminal => return Ok((terminal, replays)),
                }
            }
        })
        .await
        {
            Ok(result) => result,
            Err(_) => Err(io::Error::new(
                io::ErrorKind::TimedOut,
                format!(
                    "no response within {}s — worker fenced",
                    REMOTE_BATCH_TIMEOUT.as_secs()
                ),
            )),
        }
    }

    async fn play_remote_league(
        worker: &ReadyWorker,
        registry: &WorkerRegistry,
        matches: Vec<Match>,
    ) -> Result<Vec<MatchResult>, ()> {
        let count = matches.len();
        let envelopes: Vec<MatchEnvelope> = matches
            .iter()
            .map(|m| MatchEnvelope::League(LeagueMatchWire::from_match(m)))
            .collect();
        let req = Request::PlayBatch { items: envelopes };

        let mut stream = worker.connection.lock().await;
        let timer = LatencyTimer::start();
        let recv = Self::request_with_timeout(&mut stream, &req).await;
        drop(stream);
        let latency = timer.elapsed_ms();

        match recv {
            Ok((Response::PlayBatch { items }, mut replays))
                if Self::league_batch(&items, &matches) =>
            {
                info!(
                    "remote {}: completed league chunk matches={} in {} ms",
                    worker.address, count, latency
                );
                registry
                    .record_batch(&worker.address, count, latency, BatchOutcome::Ok)
                    .await;
                Ok(items
                    .into_iter()
                    .enumerate()
                    .filter_map(|(pos, o)| match o {
                        MatchOutcome::League { mut result } => {
                            if let Some(details) = result.details.as_mut() {
                                Self::attach_replay(&worker.address, details, replays.remove(&pos));
                            }
                            Some(result)
                        }
                        _ => None,
                    })
                    .collect())
            }
            other => {
                let reason = match other {
                    Ok((Response::Error { reason }, _)) => reason,
                    Ok(_) => "unexpected response shape".to_string(),
                    Err(e) => format!("io: {}", e),
                };
                warn!(
                    "remote {}: league chunk failed — {}; requeueing",
                    worker.address, reason
                );
                registry
                    .record_batch(
                        &worker.address,
                        count,
                        latency,
                        BatchOutcome::Failed(reason),
                    )
                    .await;
                Err(())
            }
        }
    }

    async fn execute_squads(
        matches: Vec<SquadFixture>,
        slots: Vec<Slot>,
        registry: WorkerRegistry,
    ) -> Vec<(usize, MatchResultRaw)> {
        let total = matches.len();
        info!(
            "dispatch squads matches={} slots=[{}]",
            total,
            Self::describe_slots(&slots)
        );

        let matches = Arc::new(matches);
        let pending = Arc::new(Mutex::new((0..total).collect::<VecDeque<usize>>()));

        let mut tasks = Vec::with_capacity(slots.len());
        for slot in slots {
            let matches = Arc::clone(&matches);
            let pending = Arc::clone(&pending);
            let registry = registry.clone();
            tasks.push(tokio::spawn(async move {
                Self::run_squad_slot(slot, matches, pending, registry).await
            }));
        }

        // Squad results carry the caller's fixture idx, not the input
        // position, so completeness is tracked by position separately.
        let mut results: Vec<_> = (0..total).map(|_| None).collect();
        for t in tasks {
            if let Ok(items) = t.await {
                for (pos, pair) in items {
                    Self::accept_once(&mut results, pos, pair);
                }
            }
        }

        let missing: Vec<usize> = (0..total).filter(|&p| results[p].is_none()).collect();
        if !missing.is_empty() {
            warn!(
                "dispatch squads: {} matches unprocessed after worker failures — running locally",
                missing.len()
            );
            let chunk: Vec<SquadFixture> = missing.iter().map(|&p| matches[p].clone()).collect();
            let local =
                spawn_blocking(move || MatchRuntime::engine_pool().play_squads_local(chunk))
                    .await
                    .unwrap_or_default();
            for (pos, pair) in missing.into_iter().zip(local) {
                Self::accept_once(&mut results, pos, pair);
            }
        }

        results.into_iter().flatten().collect()
    }

    fn accept_once<T>(slots: &mut [Option<T>], index: usize, item: T) {
        if let Some(slot @ None) = slots.get_mut(index) {
            *slot = Some(item);
        }
    }

    async fn run_squad_slot(
        slot: Slot,
        matches: Arc<Vec<SquadFixture>>,
        pending: Arc<Mutex<VecDeque<usize>>>,
        registry: WorkerRegistry,
    ) -> Vec<(usize, (usize, MatchResultRaw))> {
        let mut out: Vec<(usize, (usize, MatchResultRaw))> = Vec::new();
        loop {
            let indices = {
                let mut q = pending.lock().await;
                Self::pull_chunk(&mut q, slot.chunk_size)
            };
            if indices.is_empty() {
                break;
            }
            let count = indices.len();
            let chunk: Vec<SquadFixture> = indices.iter().map(|&i| matches[i].clone()).collect();
            match &slot.target {
                Target::Local => {
                    let timer = LatencyTimer::start();
                    let results = spawn_blocking(move || {
                        MatchRuntime::engine_pool().play_squads_local(chunk)
                    })
                    .await
                    .unwrap_or_default();
                    let elapsed = timer.elapsed();
                    info!(
                        "local: completed squad chunk matches={} in {} ms",
                        count,
                        elapsed.as_millis()
                    );
                    registry.record_local_batch(count, elapsed).await;
                    for (pos, pair) in indices.into_iter().zip(results) {
                        out.push((pos, pair));
                    }
                }
                Target::Remote(worker) => {
                    match Self::play_remote_squads(worker, &registry, chunk).await {
                        Ok(results) => {
                            for (pos, pair) in indices.into_iter().zip(results) {
                                out.push((pos, pair));
                            }
                        }
                        Err(()) => {
                            Self::requeue_front(&pending, indices).await;
                            warn!(
                                "worker {} fenced off after failure; {} matches requeued",
                                worker.address, count
                            );
                            break;
                        }
                    }
                }
            }
        }
        out
    }

    async fn play_remote_squads(
        worker: &ReadyWorker,
        registry: &WorkerRegistry,
        matches: Vec<SquadFixture>,
    ) -> Result<Vec<(usize, MatchResultRaw)>, ()> {
        let count = matches.len();
        let envelopes: Vec<MatchEnvelope> = matches
            .iter()
            .map(|(idx, h, a, fixture)| {
                MatchEnvelope::Squad(SquadFixtureWire {
                    idx: *idx,
                    fixture: *fixture,
                    home: SquadWire::from_squad(h),
                    away: SquadWire::from_squad(a),
                })
            })
            .collect();
        let req = Request::PlayBatch { items: envelopes };

        let mut stream = worker.connection.lock().await;
        let timer = LatencyTimer::start();
        let recv = Self::request_with_timeout(&mut stream, &req).await;
        drop(stream);
        let latency = timer.elapsed_ms();

        match recv {
            Ok((Response::PlayBatch { items }, mut replays))
                if Self::squad_batch(&items, &matches) =>
            {
                info!(
                    "remote {}: completed squad chunk matches={} in {} ms",
                    worker.address, count, latency
                );
                registry
                    .record_batch(&worker.address, count, latency, BatchOutcome::Ok)
                    .await;
                Ok(items
                    .into_iter()
                    .enumerate()
                    .filter_map(|(pos, o)| match o {
                        MatchOutcome::Squad { idx, mut result } => {
                            Self::attach_replay(&worker.address, &mut result, replays.remove(&pos));
                            Some((idx, result))
                        }
                        _ => None,
                    })
                    .collect())
            }
            other => {
                let reason = match other {
                    Ok((Response::Error { reason }, _)) => reason,
                    Ok(_) => "unexpected response shape".to_string(),
                    Err(e) => format!("io: {}", e),
                };
                warn!(
                    "remote {}: squad chunk failed — {}; requeueing",
                    worker.address, reason
                );
                registry
                    .record_batch(
                        &worker.address,
                        count,
                        latency,
                        BatchOutcome::Failed(reason),
                    )
                    .await;
                Err(())
            }
        }
    }

    /// Push a fenced-off worker's in-flight indices back onto the FRONT
    /// of the shared queue (order preserved) so a healthy slot retries
    /// them next, rather than after every still-queued chunk.
    async fn requeue_front(pending: &Arc<Mutex<VecDeque<usize>>>, indices: Vec<usize>) {
        let mut q = pending.lock().await;
        for i in indices.into_iter().rev() {
            q.push_front(i);
        }
    }

    /// Hang a worker's baked replay off the result so the store writes it.
    ///
    /// `MatchResultRaw::position_data` arrives as `empty()` — it never crosses
    /// the wire inside the result — so without this every remotely-played match
    /// is stored with an empty segment list and the viewer says nothing was
    /// recorded. Which was true, once.
    ///
    /// Nothing is decoded or rebuilt here: the worker already produced the exact
    /// bytes `MatchStore` would have written, so all that is left is to carry
    /// them the last few feet. `None` is the ordinary case for a match played
    /// with recordings off, and leaves the empty recorder in place for the store
    /// to bake into "nothing was recorded".
    fn attach_replay(
        address: &str,
        result: &mut MatchResultRaw,
        artifacts: Option<RecordingArtifacts>,
    ) {
        let Some(artifacts) = artifacts else {
            return;
        };
        debug!(
            "remote {}: replay received — {} chunk(s), {} KiB",
            address,
            artifacts.chunks.len(),
            artifacts.byte_len() / 1024
        );
        result.recording_artifacts = Some(artifacts);
    }

    /// Never settle a correctly sized batch whose items are out of order or
    /// belong to a different edition. A rejected chunk follows the same retry
    /// path as a lost connection, keeping its coordinator seed.
    fn matches_fixture(
        raw: &MatchResultRaw,
        fixture: FixtureContext,
        home: u32,
        away: u32,
    ) -> bool {
        raw.fixture == Some(fixture)
            && (
                raw.left_team_players.team_id,
                raw.right_team_players.team_id,
            ) == (home, away)
            && raw
                .score
                .as_ref()
                .is_some_and(|s| (s.home_team.team_id, s.away_team.team_id) == (home, away))
            && (!fixture.knockout || raw.advancing_team().is_some())
    }

    fn league_batch(items: &[MatchOutcome], matches: &[Match]) -> bool {
        items.len() == matches.len()
            && items.iter().zip(matches).all(|(item, game)| {
                let MatchOutcome::League { result } = item else {
                    return false;
                };
                let home = game.home_squad.team_id;
                let away = game.away_squad.team_id;
                result.id == game.id()
                    && result.league_id == game.league_id()
                    && (result.home_team_id, result.away_team_id) == (home, away)
                    && result
                        .details
                        .as_ref()
                        .is_some_and(|raw| Self::matches_fixture(raw, game.fixture, home, away))
            })
    }

    fn squad_batch(items: &[MatchOutcome], matches: &[SquadFixture]) -> bool {
        items.len() == matches.len()
            && items
                .iter()
                .zip(matches)
                .all(|(item, (pos, home, away, fixture))| {
                    let MatchOutcome::Squad { idx, result } = item else {
                        return false;
                    };
                    pos == idx
                        && Self::matches_fixture(result, *fixture, home.team_id, away.team_id)
                })
    }
}

#[cfg(test)]
mod tests {
    use super::{DistributedDispatcher, Target};
    use crate::worker::registry::ReadyWorker;
    use std::collections::VecDeque;
    use std::sync::Arc;
    use tokio::net::{TcpListener, TcpStream};
    use tokio::runtime::Runtime;
    use tokio::sync::Mutex;

    #[test]
    fn late_reply_after_local_retry_has_one_settlement() {
        let mut slots = [None, None];
        DistributedDispatcher::accept_once(&mut slots, 1, "other fixture");
        DistributedDispatcher::accept_once(&mut slots, 2, "wrong slot");
        assert!(slots[0].is_none());
        DistributedDispatcher::accept_once(&mut slots, 0, "local retry");
        DistributedDispatcher::accept_once(&mut slots, 0, "late worker");
        assert_eq!(
            slots.into_iter().flatten().collect::<Vec<_>>(),
            ["local retry", "other fixture"]
        );
    }

    #[test]
    fn pull_chunk_drains_up_to_chunk_size() {
        let mut q: VecDeque<usize> = (0..10).collect();
        let chunk = DistributedDispatcher::pull_chunk(&mut q, 4);
        assert_eq!(chunk, vec![0, 1, 2, 3]);
        assert_eq!(q.len(), 6);
    }

    #[test]
    fn pull_chunk_clamps_to_remaining() {
        let mut q: VecDeque<usize> = (0..3).collect();
        let chunk = DistributedDispatcher::pull_chunk(&mut q, 8);
        assert_eq!(chunk, vec![0, 1, 2]);
        assert!(q.is_empty());
    }

    #[test]
    fn pull_chunk_empty_queue_returns_empty() {
        let mut q: VecDeque<usize> = VecDeque::new();
        let chunk = DistributedDispatcher::pull_chunk(&mut q, 8);
        assert!(chunk.is_empty());
    }

    /// A connected socket stands in for a worker that passed its handshake.
    /// A connected socket stands in for a worker that passed its handshake.
    /// The runtime is returned with it: the socket is registered with it.
    fn ready_worker(threads: usize) -> (Runtime, ReadyWorker) {
        let runtime = Runtime::new().unwrap();
        let worker = runtime.block_on(async {
            let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let address = listener.local_addr().unwrap().to_string();
            let stream = TcpStream::connect(&address).await.unwrap();
            ReadyWorker {
                address,
                threads,
                connection: Arc::new(Mutex::new(stream)),
            }
        });
        (runtime, worker)
    }

    /// Small batch with a local share collapses to a single local slot —
    /// no remote round-trip for work the local pool can swallow in one
    /// chunk.
    #[test]
    fn build_slots_fast_path_local_only() {
        let (_runtime, worker) = ready_worker(4);
        let slots = DistributedDispatcher::build_slots(4, 8, vec![worker]);
        assert_eq!(slots.len(), 1);
        assert!(matches!(slots[0].target, Target::Local));
        assert_eq!(slots[0].chunk_size, 16);
    }

    /// No local share and no Ready workers → no slots → caller returns
    /// `Err` and the engine pool runs its own rayon path.
    #[test]
    fn build_slots_no_targets_is_empty() {
        let slots = DistributedDispatcher::build_slots(100, 0, Vec::new());
        assert!(slots.is_empty());
    }

    /// A batch three times the local share, with no remote worker Ready, is
    /// handed back whole: the engine pool plays it in one pass instead of
    /// the local share pulling it chunk by chunk.
    #[test]
    fn with_no_ready_worker_the_engine_pool_plays_the_batch() {
        let slots = DistributedDispatcher::build_slots(3 * 8, 8, Vec::new());
        assert!(slots.is_empty());
    }

    /// A Ready remote worker still splits a large batch with the local
    /// share, each pulling chunks of twice its threads.
    #[test]
    fn a_ready_remote_worker_still_pulls_chunks() {
        let (_runtime, worker) = ready_worker(4);
        let slots = DistributedDispatcher::build_slots(100, 8, vec![worker]);
        assert_eq!(slots.len(), 2);
        assert!(matches!(slots[0].target, Target::Local));
        assert_eq!(slots[0].chunk_size, 16);
        assert!(matches!(slots[1].target, Target::Remote(_)));
        assert_eq!(slots[1].chunk_size, 8);
    }
}
