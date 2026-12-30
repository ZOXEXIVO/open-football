use super::*;
use serde_json::from_str;

mod frame;
mod poses;

fn recording() -> Recording {
    Recording::new(Playback::new(0.))
}

fn metadata(segments: Option<Vec<[u64; 2]>>) -> Delivery {
    Delivery::Metadata(RecordingMetadata {
        chunk_count: 20,
        chunk_duration_ms: 1000,
        total_duration_ms: 20_000,
        segments,
    })
}

fn pump(
    replay: &mut Recording,
    seconds: f32,
    incoming: impl IntoIterator<Item = Delivery>,
) -> Vec<Request> {
    let mut requests = Vec::new();
    replay.pump(seconds, incoming, |request| requests.push(request));
    requests
}

fn json(index: usize) -> Delivery {
    let doc = r#"{"ball":[[0,10,20,1]],"players":{"4":[[10,7,9]],"6":[[10,2,1,1.5]]},
        "tackles":[{"t":20,"id":6,"slide":true}],
        "events":[{"timestamp":25,"category":"ball","description":"kick"},
                  {"timestamp":15,"category":"player","description":"run"}],
        "states":{"4":[[10,"Player: Sprint"]]}}"#;
    Delivery::Chunk(index, from_str(doc).unwrap())
}

#[test]
fn metadata_is_serial_retried_and_fills_an_unknown_duration() {
    let mut replay = recording();
    assert_eq!(pump(&mut replay, 0., []), [Request::Metadata]);
    assert!(pump(&mut replay, 9., []).is_empty());
    assert!(pump(&mut replay, 0., [Delivery::MetadataMissing]).is_empty());
    assert!(pump(&mut replay, 2.9, []).is_empty());
    assert_eq!(pump(&mut replay, 0.11, []), [Request::Metadata]);
    let first = pump(&mut replay, 0., [metadata(None)]);
    assert_eq!(
        first,
        [Request::Chunk(0), Request::Chunk(1), Request::Chunk(2)]
    );
    assert_eq!(replay.playback.duration_ms, 20_000.);
    assert!(!replay.loader.ready);
    assert!(pump(&mut replay, 1., []).is_empty());
}

#[test]
fn read_ahead_is_bounded_even_while_scrubbing_out_of_order() {
    for (handheld, asked, count) in [(true, None, 2), (true, Some(99), 3), (false, Some(0), 1)] {
        let mut replay = recording();
        replay.loader.configure(handheld, asked);
        assert_eq!(pump(&mut replay, 0., [metadata(None)]).len(), count);
        for at in 1..19 {
            replay.playback.time_ms = 1000. * f64::from(at);
            pump(&mut replay, 0., []);
            assert!(replay.loader.in_flight.len() <= ChunkLoader::MAX_PENDING);
        }
        let next = pump(&mut replay, 0., [json(0)]);
        assert_eq!(next[0], Request::Chunk(18));
        assert!(!replay.loader.ready);
        assert_eq!(replay.tracks.ball.opens_at(), None);
        assert!(replay.tracks.events.is_empty());
    }
}

#[test]
fn a_missing_chunk_gets_one_retry_and_unrelated_chunks_do_not_start_playback() {
    let mut replay = recording();
    pump(&mut replay, 0., [metadata(None)]);
    let retry = pump(
        &mut replay,
        0.,
        [
            Delivery::ChunkFailed(0),
            Delivery::Chunk(1, from_str("{}").unwrap()),
        ],
    );
    assert_eq!(retry, [Request::Chunk(0)]);
    assert!(!replay.loader.ready);
    assert!(!replay.playback.playing);
    assert!(pump(&mut replay, 0., [Delivery::ChunkFailed(0)]).is_empty());
    assert!(pump(&mut replay, 20., []).is_empty());
    replay.playback.seek_to(0.06);
    pump(&mut replay, 0., []);
    assert!(replay.loader.ready && replay.playback.playing);
    replay.playback.seek_to(0.50);
    replay.playback.advance(&replay.loader, &replay.spans, 1.);
    assert_eq!(replay.playback.time_ms, 10_000.);
    assert_eq!(replay.playback.advanced_ms, 0.);
}

#[test]
fn empty_recording_requests_no_chunks_and_keeps_a_known_duration() {
    let mut replay = Recording::new(Playback::new(123.));
    assert!(pump(&mut replay, 0., [metadata(Some(vec![]))]).is_empty());
    assert!(replay.loader.ready && replay.loader.nothing_to_play());
    assert!(!replay.playback.playing);
    assert_eq!(replay.playback.duration_ms, 123.);
    assert!(pump(&mut replay, 10., []).is_empty());
}

#[test]
fn clips_prime_only_recorded_chunks_and_keep_the_distant_landing() {
    let mut replay = recording();
    let ranges = vec![[100, 800], [10_100, 10_800]];
    assert_eq!(
        pump(&mut replay, 0., [metadata(Some(ranges))]),
        [Request::Chunk(0), Request::Chunk(10)]
    );
    assert!(replay.playback.seeked);
    assert_eq!(replay.playback.time_ms, 100.);
    assert_eq!(replay.spans.snap(9000.), 10_100.);
    let landing = Delivery::Chunk(10, from_str(r#"{"ball":[[10100,22,10]]}"#).unwrap());
    pump(&mut replay, 0., [landing, json(0)]);
    assert!(replay.loader.covers(10_100.));
    replay.playback.end_frame();
    replay.playback.advance(&replay.loader, &replay.spans, 0.8);
    assert_eq!(replay.playback.time_ms, 10_100.);
    assert!(replay.playback.seeked && replay.playback.cut);
    use crate::render::{Squad, View};
    let mut view = View::default();
    let mut squad = Squad::default();
    squad.follow(&mut replay);
    view.frame(0.04, &replay, &squad);
    assert_eq!(view.dip, 1.);
    let landing = view.pose;
    replay.playback.end_frame();
    view.frame(0.56, &replay, &squad);
    assert_eq!(view.dip, 0.);
    assert_eq!(view.pose, landing);
    pump(&mut replay, 0., []);
    assert!(!replay.loader.covers(500.));
    assert_eq!(replay.tracks.ball.opens_at(), Some(10_100.));
}

#[test]
fn worker_and_fallback_yield_after_a_player_then_resume_without_losing_height() {
    for delivery in [
        json(0),
        Delivery::Woven(
            0,
            Weave {
                ball: vec![Sample {
                    t: 0,
                    x: 10.,
                    y: 20.,
                    z: 1.,
                }],
                events: Vec::new(),
                tackles: vec![TackleSample {
                    t: 20,
                    id: 6,
                    slide: true,
                }],
                states: HashMap::new(),
                keeper: None,
                positions: vec![10., 7., 9., 0., 10., 2., 1., 1.5],
                spans: vec![(4, 0, 1), (6, 1, 1)],
            },
        ),
    ] {
        let mut replay = recording();
        pump(&mut replay, 0., [metadata(None)]);
        replay.receive(delivery);
        let Recording { loader, tracks, .. } = &mut replay;
        loader.read_on(tracks, || true);
        assert_eq!(tracks.tackles.len(), 1);
        let attempt = tracks.tackles[0];
        assert_eq!((attempt.t, attempt.id, attempt.slide), (20, 6, true));
        assert_eq!(tracks.players.len(), 1);
        assert!(!loader.covers(0.));
        loader.read_on(tracks, || false);
        assert!(loader.covers(0.));
        assert_eq!(
            tracks.players.get_mut(&4).unwrap().position_at(10.),
            Some([7., 9., 0.])
        );
        assert_eq!(
            tracks.players.get_mut(&6).unwrap().position_at(10.),
            Some([2., 1., 1.5])
        );
    }
}

#[test]
fn eviction_and_reload_keep_each_event_and_state_once() {
    let mut replay = recording();
    replay.loader.configure(false, Some(0));
    pump(&mut replay, 0., [metadata(None)]);
    pump(&mut replay, 0., [json(0)]);
    assert_eq!(replay.tracks.events_at(20., false)[0].description, "run");
    assert_eq!(replay.tracks.events_at(25., false)[0].description, "kick");
    assert!(replay.tracks.events_at(26., false).is_empty());
    assert!(replay.tracks.events_at(20., true).is_empty());
    assert_eq!(replay.tracks.events_at(30., false).len(), 1);
    replay.playback.seek_to(0.5);
    assert_eq!(pump(&mut replay, 0., []), [Request::Chunk(10)]);
    assert!(replay.tracks.states.is_empty() && replay.tracks.events.is_empty());
    assert!(replay.tracks.tackles.is_empty());
    replay.playback.seek_to(0.);
    assert_eq!(pump(&mut replay, 0., []), [Request::Chunk(0)]);
    replay.tracks.events_at(0., true);
    pump(&mut replay, 0., [json(0), json(0)]);
    assert_eq!(replay.tracks.tackles.len(), 1);
    assert_eq!(replay.tracks.events_at(50., false).len(), 2);
    assert_eq!(
        replay.tracks.states.get_mut(&4).unwrap().name_at(20.),
        Some("Sprint")
    );
}
