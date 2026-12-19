import { strict as assert } from "node:assert";
import { test } from "node:test";
import { MatchRenderHost } from "../../web/assets/static/js/match-render-host.js";

function replay(t, cap = 0) {
    const callbacks = new Map();
    const requests = [];
    const shown = [];
    const canvas = { width: 640, height: 360 };
    const worker = { postMessage: message => requests.push(message) };
    const host = new MatchRenderHost(canvas, worker, new AbortController().signal, cap);
    host.display = { transferFromImageBitmap: image => shown.push(image) };
    let id = 0;
    globalThis.requestAnimationFrame = callback => {
        callbacks.set(++id, callback);
        return id;
    };
    globalThis.cancelAnimationFrame = key => callbacks.delete(key);
    t.after(() => {
        delete globalThis.requestAnimationFrame;
        delete globalThis.cancelAnimationFrame;
    });
    const refresh = now => {
        const due = [...callbacks.values()];
        callbacks.clear();
        for (const callback of due) callback(now);
    };
    return { host, canvas, requests, shown, refresh };
}

test("the page waits for a complete frame and presents it on the next refresh", t => {
    const { host, canvas, requests, shown, refresh } = replay(t);
    host.schedule(undefined, assert.fail);
    refresh(10);
    const cursor = { type: "cursor", x: 20, y: 30 };
    const press = { type: "button", button: 0, pressed: true };
    host.sample("cursor", { ...cursor, x: 10 });
    host.sample("cursor", cursor);
    host.queue(press);
    refresh(26);
    refresh(42);
    assert.deepEqual(requests, [{ type: "frame", now: 10, events: [] }]);

    const picture = { width: 1280, height: 720 };
    host.schedule(picture, assert.fail);
    assert.equal(shown.length, 0);
    assert.equal(canvas.width, 640);
    refresh(58);
    assert.deepEqual(shown, [picture]);
    assert.deepEqual(canvas, picture);
    assert.deepEqual(requests[1].events, [cursor, press]);

    // A paused tick acknowledges the request without replacing the image.
    host.schedule(undefined, assert.fail);
    refresh(74);
    assert.deepEqual(shown, [picture]);
    assert.deepEqual(requests[2], { type: "frame", now: 74, events: [] });
});

test("the loading screen stays up until the ready image is visible", t => {
    const { host, canvas, shown, refresh } = replay(t);
    const phases = [];
    globalThis.document = {
        activeElement: canvas,
        dispatchEvent: event => phases.push([event.detail.phase, shown.length]),
    };
    t.after(() => { delete globalThis.document; });
    host.progress({ phase: "building" });
    host.progress({ phase: "ready" });
    host.schedule({ width: 640, height: 360 }, assert.fail);
    assert.deepEqual(phases, [["building", 0]]);
    refresh(10);
    host.schedule({ width: 640, height: 360 }, assert.fail);
    refresh(26);
    assert.deepEqual(phases, [["building", 0], ["ready", 1]]);
});

test("a frame cap delays the next request without delaying a completed picture", t => {
    const { host, requests, shown, refresh } = replay(t, 25);
    host.schedule(undefined, assert.fail);
    refresh(100);
    host.schedule({ width: 640, height: 360 }, assert.fail);
    refresh(116);
    assert.equal(shown.length, 1);
    refresh(132);
    assert.equal(requests.length, 1);
    refresh(148);
    assert.equal(requests[1].now, 148);
    assert.equal(shown.length, 1);
});

test("leaving the replay releases a pending bitmap and cancels presentation", t => {
    const { host, requests, shown, refresh } = replay(t);
    let closed = 0;
    host.schedule({ close() { closed++; } }, assert.fail);
    host.stop();
    refresh(16);
    assert.equal(closed, 1);
    assert.equal(shown.length, 0);
    assert.equal(requests.length, 0);
});
