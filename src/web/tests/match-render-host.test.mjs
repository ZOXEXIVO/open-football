import assert from "node:assert/strict";
import test from "node:test";
import { MatchRenderHost } from "../assets/static/js/match-render-host.js";

function playback(t, cap = 0) {
    let callback;
    const requests = [];
    const presented = [];
    const controller = new AbortController();
    const worker = { postMessage: message => requests.push(message) };
    const host = new MatchRenderHost({}, worker, controller.signal, cap);
    host.display = { transferFromImageBitmap: image => presented.push(image) };
    globalThis.requestAnimationFrame = fn => {
        assert.equal(callback, undefined, "a single display loop");
        callback = fn;
        return 1;
    };
    globalThis.cancelAnimationFrame = () => { callback = undefined; };
    t.after(() => {
        host.stop();
        delete globalThis.requestAnimationFrame;
        delete globalThis.cancelAnimationFrame;
    });
    const tick = now => {
        const run = callback;
        callback = undefined;
        run?.(now);
    };
    const reply = image => host.schedule(image, error => { throw error; });
    reply();
    return { host, tick, reply, requests, presented, controller };
}

test("a late draw starts its successor without waiting for another refresh", t => {
    const { host, tick, reply, requests, presented } = playback(t);
    tick(16.7);
    tick(33.3);
    host.sample("cursor", { x: 1 });
    tick(50);
    host.sample("cursor", { x: 2 });
    assert.equal(requests.length, 1);
    const image = { width: 1280, height: 720 };
    reply(image);
    assert.deepEqual(presented, [image]);
    assert.deepEqual(requests[1], { type: "frame", now: 50, events: [{ x: 2 }] });
    tick(66.7);
    assert.equal(requests.length, 2);
    reply();
    assert.equal(requests[2].now, 66.7);
});

test("18 ms draws on a 60 Hz display keep up with the worker over sustained playback", t => {
    const { host, tick, reply, presented } = playback(t);
    let now = 0;
    let due = Infinity;
    host.worker.postMessage = () => {
        assert.equal(due, Infinity, "only one render in flight");
        due = now + 18;
    };
    let shown = 0;
    for (let frame = 1; frame <= 600; frame++) {
        const refresh = frame * 1000 / 60;
        const previous = presented.length;
        if (due < refresh) {
            now = due;
            due = Infinity;
            reply({ width: 1920, height: 1080 });
        }
        now = refresh;
        tick(now);
        if (presented.length > previous) shown++;
    }
    // At 18 ms per render the worker can finish at most 555 frames in 10 s.
    assert.ok(shown >= 550 && shown <= 555, `showed ${shown} frames`);
});

test("on-time replies respect the cap and shutdown releases an unpresented image", t => {
    const { host, tick, reply, requests, presented, controller } = playback(t, 60);
    tick(10);
    const image = { width: 1280, height: 720 };
    reply(image);
    tick(18.3);
    assert.deepEqual(presented, [image]);
    assert.equal(requests.length, 1);
    tick(26.7);
    let closed = 0;
    reply({ close: () => { closed++; } });
    controller.abort();
    host.stop();
    tick(50);
    assert.equal(closed, 1);
    assert.equal(requests.length, 2);
});
