//! Browser I/O for one recording. Dropping the owner terminates its parser.
//! Pending fetches keep only a weak reference to the receiving session.

use super::loader::{Delivery, Recording, Request, Weave};
use super::replay::{
    ChunkPayload, MatchEvent, RecordingMetadata, Sample, StateEntry, TackleSample,
};
use crate::app::browser::Browser;
use crate::app::config::ViewerConfig;
use crate::app::perf::FrameCost;
use js_sys::{Array, Float32Array, Object, Reflect, Uint8Array, Uint32Array};
use log::error;
use serde::Deserialize;
use serde_json::value::RawValue;
use std::cell::RefCell;
use std::collections::HashMap;
use std::collections::HashSet;
use std::mem::take;
use std::rc::Rc;
use wasm_bindgen::closure::Closure;
use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_futures::{JsFuture, spawn_local};
use web_sys::{
    AbortController, AbortSignal, Blob, BlobPropertyBag, Event, MessageEvent, Response, Url, Worker,
};
use web_time::Instant;

#[derive(Deserialize, Default)]
struct Residue {
    #[serde(default)]
    events: Vec<MatchEvent>,
    #[serde(default)]
    tackles: Vec<TackleSample>,
    #[serde(default)]
    states: HashMap<u32, Vec<StateEntry>>,
    #[serde(default, rename = "keeperMotion")]
    keeper: Option<Box<RawValue>>,
}

#[derive(Default)]
struct Inbox {
    replies: Vec<Delivery>,
    outstanding: HashSet<usize>,
    disabled: bool,
}

impl Inbox {
    fn disconnect(&mut self) {
        self.disabled = true;
        self.replies
            .extend(self.outstanding.drain().map(Delivery::ChunkFailed));
    }
}

pub(crate) struct Requests {
    cancel: AbortController,
    workshop: Option<Workshop>,
    inbox: Rc<RefCell<Inbox>>,
}

impl Drop for Requests {
    fn drop(&mut self) {
        self.cancel.abort();
    }
}

impl Requests {
    pub fn new() -> Result<Self, JsValue> {
        Ok(Self {
            cancel: AbortController::new()?,
            workshop: None,
            inbox: Rc::default(),
        })
    }

    pub fn pump(&mut self, recording: &mut Recording, config: &ViewerConfig, seconds: f32) -> bool {
        if self.inbox.borrow().disabled {
            self.workshop = None;
        }
        let mut replies = take(&mut self.inbox.borrow_mut().replies);
        let reading = !replies.is_empty() || recording.loader.reading();
        recording.pump(seconds, replies.drain(..), |request| {
            self.send(config, request)
        });
        let mut inbox = self.inbox.borrow_mut();
        if inbox.replies.is_empty() {
            inbox.replies = replies;
        }
        reading
    }

    fn send(&mut self, config: &ViewerConfig, request: Request) {
        let debug = config.debug;
        let url = match request {
            Request::Metadata => config.metadata_url(),
            Request::Chunk(index) => {
                let url = config.chunk_url(index);
                if self.commission(index, &url, debug) {
                    return;
                }
                url
            }
        };
        let signal = self.cancel.signal();
        let recipient = Rc::downgrade(&self.inbox);
        spawn_local(async move {
            let body = Self::get(url, signal).await;
            if let Some(inbox) = recipient.upgrade() {
                let reply = Self::decode(request, body.as_deref(), debug);
                inbox.borrow_mut().replies.push(reply);
            }
        });
    }

    fn decode(request: Request, body: Option<&[u8]>, debug: bool) -> Delivery {
        match request {
            Request::Metadata => body
                .and_then(|bytes| {
                    serde_json::from_slice::<RecordingMetadata>(bytes)
                        .inspect_err(|error| error!("bad recording metadata: {error}"))
                        .ok()
                })
                .map_or(Delivery::MetadataMissing, Delivery::Metadata),
            Request::Chunk(index) => {
                let started = Instant::now();
                let chunk = body.and_then(|bytes| {
                    serde_json::from_slice::<ChunkPayload>(bytes)
                        .inspect_err(|error| error!("bad chunk {index}: {error}"))
                        .ok()
                });
                if debug && let Some(bytes) = body {
                    FrameCost::announce_chunk(
                        index,
                        bytes.len(),
                        started.elapsed().as_secs_f32() * 1000.,
                    );
                }
                chunk.map_or(Delivery::ChunkFailed(index), |chunk| {
                    Delivery::Chunk(index, chunk)
                })
            }
        }
    }

    fn commission(&mut self, index: usize, url: &str, debug: bool) -> bool {
        if self.inbox.borrow().disabled {
            return false;
        }
        if self.workshop.is_none() {
            self.workshop = Workshop::hire(&self.inbox, debug);
        }
        let mut inbox = self.inbox.borrow_mut();
        if self
            .workshop
            .as_ref()
            .is_some_and(|shop| shop.post(index, url))
        {
            inbox.outstanding.insert(index);
            return true;
        }
        inbox.disconnect();
        self.workshop = None;
        false
    }

    /// The chunks are stored gzipped and served with `Content-Encoding: gzip`,
    /// so the browser has already inflated them by the time this sees them.
    ///
    /// **Bytes rather than text**, which is not a detail at a megabyte and a
    /// half. `Response::text` hands back a JavaScript string, and a JavaScript
    /// string is UTF-16: the browser transcodes the UTF-8 it just inflated on
    /// the way out, and `as_string` transcodes it back on the way into
    /// WebAssembly's memory. Two passes over the whole document, both of them
    /// on the main thread, to arrive at the bytes that were already there.
    /// `array_buffer` skips both — what comes back is copied into wasm as a
    /// straight `memcpy` — and `serde_json` is as happy reading a slice as a
    /// string.
    async fn get(url: String, signal: AbortSignal) -> Option<Vec<u8>> {
        let response: Response = JsFuture::from(Browser::fetch(&url, &signal)?)
            .await
            .ok()?
            .dyn_into()
            .ok()?;
        if !response.ok() {
            return None;
        }
        let buffer = JsFuture::from(response.array_buffer().ok()?).await.ok()?;
        Some(Uint8Array::new(&buffer).to_vec())
    }
}

/// A plain dedicated Web Worker that fetches and parses chunks so the replay's
/// own thread never has to.
///
/// # Why a worker, and why this shape
///
/// A chunk is five minutes of twenty-three tracks — 4.5 MB of JSON — and
/// parsed here it cost 34–46 ms in one frame, three deep when the read-ahead
/// asked together: the recorded `worst 141` in the frame log, and the one
/// stutter no amount of render tuning could touch. The deferred-players split
/// (see [`ChunkPayload`]) took the samples out of that parse but the envelope
/// scan still walked all of the document on this thread.
///
/// The worker does the whole read — fetch, inflate, parse — off-thread, and
/// hands back the one shape whose crossing is cheap: flat `Float32Array`s,
/// moved by transfer rather than copied by the structured clone. What lands on
/// this thread is a memcpy and a span table; the samples are built from it a
/// player at a time under the same budget the JSON path uses.
///
/// It is a PLAIN worker on purpose. No atomics, no shared memory, no
/// cross-origin isolation — COOP/COEP headers would break the cross-origin
/// player photographs — and no file: the script travels as a blob URL minted
/// from the string below, so the build recipe and the asset list know nothing
/// about it.
struct Workshop {
    worker: Worker,
    /// Both closures live exactly as long as the worker does; dropping either
    /// would unhook it mid-session.
    _mail: Closure<dyn FnMut(MessageEvent)>,
    _mishap: Closure<dyn FnMut(Event)>,
}

impl Workshop {
    /// The worker's whole program. It answers `{index, url}` with either
    /// `{index, ok: false}` or `{index, ok: true, bytes, parse, ball,
    /// positions, spans, meta}`, where `ball` and `positions` are
    /// `[t, x, y, z]` quads, `spans` is `(id, first sample, samples)` triples
    /// over `positions`, and `meta` is the events and states re-serialised
    /// small — so the types that already read them stay their only definition.
    const LOOM: &'static str = include_str!("parser.js");

    /// Builds the worker, or answers why not with nothing: a page that blocks
    /// blob workers throws here, and the caller falls back to parsing on this
    /// thread — slower, never wronger.
    fn hire(inbox: &Rc<RefCell<Inbox>>, debug: bool) -> Option<Workshop> {
        let source = Array::of1(&JsValue::from_str(Self::LOOM));
        let options = BlobPropertyBag::new();
        options.set_type("text/javascript");
        let blob = Blob::new_with_str_sequence_and_options(&source, &options).ok()?;
        let url = Url::create_object_url_with_blob(&blob).ok()?;
        let worker = Worker::new(&url);
        let _ = Url::revoke_object_url(&url);
        let worker = worker.ok()?;
        let mail = {
            let inbox = Rc::clone(inbox);
            Closure::<dyn FnMut(MessageEvent)>::new(move |event: MessageEvent| {
                let mut inbox = inbox.borrow_mut();
                let reply = Self::unpack(event.data(), debug);
                if let Delivery::Woven(index, _) | Delivery::ChunkFailed(index) = &reply
                    && inbox.outstanding.remove(index)
                {
                    inbox.replies.push(reply);
                }
            })
        };
        worker.set_onmessage(Some(mail.as_ref().unchecked_ref()));
        let mishap = {
            let inbox = Rc::clone(inbox);
            Closure::<dyn FnMut(Event)>::new(move |_: Event| inbox.borrow_mut().disconnect())
        };
        worker.set_onerror(Some(mishap.as_ref().unchecked_ref()));
        Some(Workshop {
            worker,
            _mail: mail,
            _mishap: mishap,
        })
    }

    fn post(&self, index: usize, url: &str) -> bool {
        let order = Object::new();
        let set = |key: &str, value: JsValue| {
            Reflect::set(&order, &JsValue::from_str(key), &value).is_ok()
        };
        set("index", JsValue::from_f64(index as f64))
            && set("url", JsValue::from_str(&Self::absolute(url)))
            && self.worker.post_message(&order).is_ok()
    }

    fn absolute(url: &str) -> String {
        if !url.starts_with('/') {
            return url.to_string();
        }
        Browser::origin()
            .map(|origin| format!("{origin}{url}"))
            .unwrap_or_else(|| url.to_string())
    }

    /// One answer off the worker, as a [`Delivery`]. Anything malformed —
    /// which would take a bug in the loom above, not bad data, since the
    /// worker answers `ok: false` for those — degrades to a failed chunk
    /// rather than a wrong one.
    fn unpack(data: JsValue, debug: bool) -> Delivery {
        let take = |name: &str| Reflect::get(&data, &JsValue::from_str(name)).ok();
        let index = match take("index").and_then(|value| value.as_f64()) {
            Some(index) if index >= 0.0 => index as usize,
            // No index means the answer cannot be attributed to a request;
            // failing a chunk that nothing asked for is a harmless no-op in
            // `pump`, where failing silently here would strand a real one.
            _ => usize::MAX,
        };
        if !take("ok")
            .and_then(|value| value.as_bool())
            .unwrap_or(false)
        {
            return Delivery::ChunkFailed(index);
        }

        let floats = |name: &str| {
            take(name)
                .and_then(|value| value.dyn_into::<Float32Array>().ok())
                .map(|array| array.to_vec())
                .unwrap_or_default()
        };
        let ball = Sample::from_quads(&floats("ball"));
        let positions = floats("positions");
        let spans: Vec<(u32, usize, usize)> = take("spans")
            .and_then(|value| value.dyn_into::<Uint32Array>().ok())
            .map(|array| array.to_vec())
            .unwrap_or_default()
            .as_chunks::<3>()
            .0
            .iter()
            .map(|triple| (triple[0], triple[1] as usize, triple[2] as usize))
            .collect();
        let residue: Residue = take("meta")
            .and_then(|value| value.as_string())
            .and_then(|meta| {
                serde_json::from_str(&meta)
                    .inspect_err(|error| error!("bad chunk residue: {error}"))
                    .ok()
            })
            .unwrap_or_default();

        if debug {
            let bytes = take("bytes")
                .and_then(|value| value.as_f64())
                .unwrap_or(0.0);
            let parse = take("parse")
                .and_then(|value| value.as_f64())
                .unwrap_or(0.0);
            FrameCost::announce_woven(index, bytes as usize, parse as f32);
        }

        Delivery::Woven(
            index,
            Weave {
                ball,
                events: residue.events,
                tackles: residue.tackles,
                states: residue.states,
                keeper: residue.keeper,
                positions,
                spans,
            },
        )
    }
}

impl Drop for Workshop {
    fn drop(&mut self) {
        self.worker.set_onmessage(None);
        self.worker.set_onerror(None);
        self.worker.terminate();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_parsers_deliver_the_same_keeper_timeline() {
        use crate::recording::fixtures::OVERHEAD;
        use crate::recording::playback::Playback;
        let residue: Residue = serde_json::from_str(OVERHEAD).unwrap();
        let fallback = Requests::decode(Request::Chunk(0), Some(OVERHEAD.as_bytes()), false);
        let woven = Delivery::Woven(
            0,
            Weave {
                ball: Vec::new(),
                events: residue.events,
                tackles: residue.tackles,
                states: residue.states,
                keeper: residue.keeper,
                positions: Vec::new(),
                spans: Vec::new(),
            },
        );
        let play = |reply| {
            let mut r = Recording::new(Playback::new(270570.));
            r.pump(
                0.,
                [Delivery::Metadata(RecordingMetadata {
                    chunk_count: 1,
                    chunk_duration_ms: 300000,
                    total_duration_ms: 273000,
                    segments: None,
                })],
                |_| {},
            );
            r.pump(0., [reply], |_| {});
            (270570..272000)
                .step_by(10)
                .map(|t| {
                    r.tracks
                        .keepers
                        .at(200, t as f64, 270570., 272000.)
                        .unwrap()
                })
                .collect::<Vec<_>>()
        };
        let direct = play(fallback);
        assert_eq!(play(woven), direct);
        assert_eq!(direct[62].held, Some(271190));
        assert_eq!(direct[62].contact.unwrap().0, 271190);
    }

    #[test]
    fn worker_failure_moves_only_outstanding_requests_to_retry_once() {
        let mut inbox = Inbox::default();
        inbox.outstanding.extend([1, 4]);
        inbox.disconnect();
        inbox.disconnect();
        assert!(inbox.disabled);
        assert!(inbox.outstanding.is_empty());
        assert_eq!(inbox.replies.len(), 2);
        for id in [1, 4] {
            assert!(
                inbox
                    .replies
                    .iter()
                    .any(|d| matches!(d, Delivery::ChunkFailed(index) if *index == id))
            );
        }
    }

    #[test]
    fn fallback_rejects_bad_json_and_retains_deferred_players() {
        assert!(matches!(
            Requests::decode(Request::Metadata, None, false),
            Delivery::MetadataMissing
        ));
        let request = Request::Chunk(4);
        assert!(matches!(
            Requests::decode(request, Some(b"{"), false),
            Delivery::ChunkFailed(4)
        ));
        let bytes = br#"{"players":{"7":[[0,1,2],[5,7,9,1.5]]}}"#;
        let Delivery::Chunk(4, chunk) = Requests::decode(request, Some(bytes), false) else {
            panic!("expected a deferred JSON chunk")
        };
        assert_eq!(ChunkPayload::open(&chunk.players[&7])[1].z, 1.5);
    }
}
