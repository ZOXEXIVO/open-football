export class MatchRenderHost {
    constructor(canvas, worker, signal, fpsCap = 120) {
        this.canvas = canvas;
        this.worker = worker;
        this.signal = signal;
        this.events = [];
        this.samples = new Map();
        this.interval = fpsCap > 0 ? 1000 / fpsCap : 0;
        this.next = 0;
        this.frame = null;
        this.rendering = false;
        this.pending = null;
        this.display = null;
        this.bitmap = null;
        this.ready = null;
        this.audio = new ReplayAudio();
    }

    size() {
        const scale = window.devicePixelRatio || 1;
        return {
            scale,
            width: Math.max(1, Math.round(this.canvas.clientWidth * scale)),
            height: Math.max(1, Math.round(this.canvas.clientHeight * scale)),
        };
    }

    renderCanvas(bitmaps) {
        // Keep the visible canvas on the page when we can swap whole images.
        // The worker sizes the detached canvas before creating its context.
        if (bitmaps && typeof OffscreenCanvas === "function") {
            const target = new OffscreenCanvas(1, 1);
            this.display = this.canvas.getContext("bitmaprenderer", { alpha: false });
            if (this.display) return target;
        }
        return this.canvas.transferControlToOffscreen();
    }

    watch() {
        const canvas = this.canvas;
        const signal = this.signal;
        const listen = (target, type, listener, options = {}) => {
            target.addEventListener(type, listener, { ...options, signal });
        };
        const resize = () => this.sample("resize", { type: "resize", ...this.size() });
        const observer = new ResizeObserver(resize);
        observer.observe(canvas);
        listen(window, "resize", resize);
        listen(document, "fullscreenchange", resize);
        listen(document, "webkitfullscreenchange", resize);
        signal.addEventListener("abort", () => {
            observer.disconnect();
            this.audio.close();
        }, { once: true });

        canvas.tabIndex = 0;
        listen(canvas, "focus", () => this.queue({ type: "focus", focused: true }));
        const blur = () => this.queue({ type: "focus", focused: false });
        listen(canvas, "blur", blur);
        listen(window, "blur", blur);
        listen(canvas, "contextmenu", (event) => event.preventDefault());
        listen(canvas, "pointerdown", (event) => this.pointer(event, "started"));
        listen(canvas, "pointermove", (event) => this.pointer(event, "moved"));
        listen(canvas, "pointerup", (event) => this.pointer(event, "ended"));
        listen(canvas, "pointercancel", (event) => this.pointer(event, "canceled"));
        listen(canvas, "pointerleave", () => this.queue({ type: "leave" }));
        listen(canvas, "wheel", (event) => this.wheel(event), { passive: false });
        listen(canvas, "keydown", (event) => this.key(event, true));
        listen(canvas, "keyup", (event) => this.key(event, false));
        this.queue({ type: "focus", focused: document.activeElement === canvas });
    }

    pointer(event, phase) {
        const box = this.canvas.getBoundingClientRect();
        const x = event.clientX - box.left;
        const y = event.clientY - box.top;
        if (phase === "started") {
            this.canvas.focus({ preventScroll: true });
            this.canvas.setPointerCapture(event.pointerId);
            this.audio.wake();
            if (event.button === 1 || event.button === 2) {
                event.preventDefault();
            }
        }
        if (event.pointerType === "touch") {
            const input = { type: "touch", id: event.pointerId, x, y, phase };
            if (phase === "moved") {
                this.sample(`touch:${event.pointerId}`, input);
            } else {
                this.queue(input);
            }
            return;
        }
        if (phase === "canceled") {
            this.queue({ type: "focus", focused: false });
            return;
        }
        const cursor = { type: "cursor", x, y };
        // A right drag can cross the click threshold and return between frames.
        if (phase === "moved" && (event.buttons & 2)) {
            this.queue(cursor);
        } else {
            this.sample("cursor", cursor);
        }
        if (phase !== "moved" && event.button >= 0) {
            this.queue({ type: "button", button: event.button, pressed: phase === "started" });
        }
    }

    wheel(event) {
        event.preventDefault();
        const pixels = event.deltaMode !== WheelEvent.DOM_DELTA_LINE;
        const old = this.samples.get(pixels ? "scroll-pixels" : "scroll-lines");
        const x = -event.deltaX + (old?.x ?? 0);
        const y = -event.deltaY + (old?.y ?? 0);
        this.sample(pixels ? "scroll-pixels" : "scroll-lines", { type: "wheel", x, y, pixels });
    }

    key(event, pressed) {
        if (event.code === "Tab") {
            return;
        }
        if (event.code === "Space" || event.code.startsWith("Arrow")) {
            event.preventDefault();
        }
        if (!event.repeat) {
            if (pressed) {
                this.audio.wake();
            }
            this.queue({ type: "key", code: event.code, pressed, repeat: false });
        }
    }

    sample(key, value) {
        this.samples.set(key, value);
    }

    queue(event) {
        this.events.push(...this.samples.values(), event);
        this.samples.clear();
    }

    // Keep the display clock running while the worker draws. If a render just
    // misses a refresh, start the next one on reply instead of waiting another
    // full refresh. At most one request and the newest timestamp are retained.
    schedule(bitmap, report) {
        this.rendering = false;
        this.bitmap = bitmap;
        if (this.frame !== null) {
            if (this.pending !== null) {
                try {
                    if (this.bitmap) this.present();
                    this.submit(this.pending);
                } catch (error) {
                    report(error);
                }
            }
            return;
        }
        const tick = now => {
            try {
                if (this.bitmap) this.present();
                if (this.signal.aborted) return;
                if (now >= this.next) {
                    if (this.rendering) this.pending = now;
                    else this.submit(now);
                }
                this.frame = requestAnimationFrame(tick);
            } catch (error) {
                report(error);
            }
        };
        this.frame = requestAnimationFrame(tick);
    }

    submit(now) {
        if (this.signal.aborted) return;
        this.rendering = true;
        this.pending = null;
        this.next = this.next === 0 || now - this.next >= this.interval
            ? now + this.interval : this.next + this.interval;
        const events = this.events;
        events.push(...this.samples.values());
        this.samples.clear();
        this.events = [];
        this.worker.postMessage({ type: "frame", now, events });
    }

    present() {
        const { width, height } = this.bitmap;
        if (this.canvas.width !== width) this.canvas.width = width;
        if (this.canvas.height !== height) this.canvas.height = height;
        this.display.transferFromImageBitmap(this.bitmap);
        this.bitmap = null;
        if (this.ready) {
            document.dispatchEvent(this.ready);
            this.ready = null;
        }
    }

    stop() {
        cancelAnimationFrame(this.frame);
        this.frame = null;
        this.pending = null;
        this.bitmap?.close();
        this.bitmap = null;
        this.ready = null;
    }

    progress(detail) {
        if (["recording", "squad", "ready"].includes(detail.phase)) {
            this.focusIfFree();
        }
        const event = new CustomEvent("match-viewer-progress", { detail });
        // The worker reports readiness inside the draw, before sending its image.
        if (this.display && detail.phase === "ready") {
            this.ready = event;
        } else {
            document.dispatchEvent(event);
        }
    }

    focusIfFree() {
        if (document.activeElement === document.body) {
            this.canvas.focus({ preventScroll: true });
        }
    }

    playAudio(detail) {
        this.audio.play(JSON.parse(detail));
    }

    async decodePortrait({ id, blob, width, height }) {
        const url = URL.createObjectURL(blob);
        let result = null;
        let transfer = [];
        let timer;
        const image = new Image(width || undefined, height || undefined);
        const cancel = () => image.removeAttribute("src");
        this.signal.addEventListener("abort", cancel, { once: true });
        try {
            image.src = url;
            await Promise.race([
                image.decode(),
                new Promise((_, reject) => {
                    timer = setTimeout(() => reject(new Error("Portrait decode timed out")), 4000);
                }),
            ]);
            if (this.signal.aborted) return;
            if (image.naturalWidth > 2048 || image.naturalHeight > 2048) {
                throw new Error("Oversized portrait");
            }
            const canvas = new OffscreenCanvas(width || image.naturalWidth, height || image.naturalHeight);
            const context = canvas.getContext("2d", { willReadFrequently: true });
            context.drawImage(image, 0, 0, canvas.width, canvas.height);
            const pixels = context.getImageData(0, 0, canvas.width, canvas.height).data;
            result = [canvas.width, canvas.height, pixels.buffer];
            transfer = [pixels.buffer];
        } catch {
            // The viewer already has a fallback face.
        } finally {
            clearTimeout(timer);
            this.signal.removeEventListener("abort", cancel);
            cancel();
            URL.revokeObjectURL(url);
        }
        if (!this.signal.aborted) {
            this.worker.postMessage({ type: "portrait", id, result }, transfer);
        }
    }
}

class ReplayAudio {
    constructor() {
        this.context = null;
        this.asked = false;
        this.level = 0;
    }

    open() {
        if (this.asked) {
            return;
        }
        this.asked = true;
        try {
            const context = new AudioContext();
            const ceiling = context.createDynamicsCompressor();
            ceiling.threshold.value = -1;
            ceiling.knee.value = 1;
            ceiling.ratio.value = 20;
            ceiling.attack.value = 0.001;
            ceiling.release.value = 0.10;
            const master = context.createGain();
            master.gain.value = this.level;
            master.connect(ceiling).connect(context.destination);
            this.master = master;
            this.context = context;
        } catch {
            // A browser can refuse Web Audio without preventing the replay.
        }
    }

    wake() {
        this.open();
        if (this.context?.state === "suspended") {
            this.context.resume().catch(() => {});
        }
    }

    close() {
        this.context?.close().catch(() => {});
    }

    weave() {
        const rate = this.context.sampleRate;
        const noise = this.context.createBuffer(1, Math.floor(rate * 2.5), rate);
        const data = noise.getChannelData(0);
        let seed = 0x2545F491;
        let b0 = 0;
        let b1 = 0;
        let b2 = 0;
        for (let i = 0; i < data.length; i += 1) {
            seed ^= seed << 13;
            seed ^= seed >>> 17;
            seed ^= seed << 5;
            const white = (seed >>> 8) / 8388608 - 1;
            b0 = 0.99765 * b0 + white * 0.0990460;
            b1 = 0.96300 * b1 + white * 0.2965164;
            b2 = 0.57000 * b2 + white * 1.0526913;
            data[i] = (b0 + b1 + b2 + white * 0.1848) * 0.30;
        }
        return noise;
    }

    play(command) {
        if (command.action === "listen") {
            this.level = command.level;
            if (this.level > 0) {
                this.open();
            }
            if (this.context) {
                this.master.gain.setTargetAtTime(this.level, this.context.currentTime, 0.08);
            }
            return;
        }
        if (this.context?.state !== "running") {
            return;
        }
        const output = this.context.createStereoPanner();
        output.pan.value = Math.max(-1, Math.min(1, command.pan));
        output.connect(this.master);
        const source = this.context.createBufferSource();
        this.noise ??= this.weave();
        source.buffer = this.noise;
        // Restore the mixer's f32 delay so both paths start on the same sample.
        const at = this.context.currentTime + Math.max(Math.fround(command.delay ?? 0), 0.006);
        let duration = 0;
        if (command.action === "net") {
            this.band(source, this.envelope(output, at, 0.45, 0.012, 0.34), 3000, 0.5);
            duration = 0.40;
        } else {
            const knock = command.knock;
            const thump = this.context.createOscillator();
            thump.frequency.setValueAtTime(knock.body, at);
            thump.frequency.exponentialRampToValueAtTime(knock.settled, at + knock.settle_time);
            thump.connect(this.envelope(output, at, knock.level, knock.attack, knock.pulse));
            thump.start(at);
            thump.stop(at + knock.pulse);

            for (const band of knock.bands) {
                const gain = this.envelope(output, at, band.level, band.attack, band.decay);
                this.band(source, gain, band.hz, band.q);
                duration = Math.max(duration, band.decay);
            }
        }
        source.start(at, command.offset);
        source.stop(at + duration);
    }

    envelope(output, at, level, attack, decay) {
        const gain = this.context.createGain();
        gain.gain.setValueAtTime(0.0001, at);
        gain.gain.linearRampToValueAtTime(level, at + attack);
        gain.gain.exponentialRampToValueAtTime(0.0001, at + decay);
        gain.connect(output);
        return gain;
    }

    band(source, gain, frequency, q) {
        const filter = this.context.createBiquadFilter();
        filter.type = "bandpass";
        filter.frequency.value = frequency;
        filter.Q.value = q;
        source.connect(filter).connect(gain);
    }
}

export async function startRenderWorker({canvas, module, config, glueUrl, workerUrl, signal, fail, starting}) {
    if (typeof canvas.transferControlToOffscreen !== "function" || signal.aborted) {
        return false;
    }
    let worker;
    try {
        worker = new Worker(workerUrl);
    } catch {
        return false;
    }
    const host = new MatchRenderHost(canvas, worker, signal, config.fps_cap);
    return new Promise((resolve) => {
        let transferred = false;
        let stopped = false;
        let timer;
        const terminate = () => {
            clearTimeout(timer);
            worker.terminate();
        };
        const stop = () => {
            if (stopped) {
                return;
            }
            stopped = true;
            host.stop();
            signal.removeEventListener("abort", stop);
            if (transferred) {
                // Allow the worker to drop its session. A failed worker may
                // never acknowledge, so do not depend on it for termination.
                timer = setTimeout(terminate, 500);
                try { worker.postMessage({ type: "stop" }); } catch { terminate(); }
            } else {
                terminate();
            }
            resolve(false);
        };
        signal.addEventListener("abort", stop, { once: true });
        function report(error) {
            if (stopped) return;
            if (transferred) {
                fail(error);
            }
            stop();
        }
        worker.addEventListener("error", (event) => {
            event.preventDefault();
            report(event.message || "match renderer worker failed");
        });
        worker.addEventListener("messageerror", () => report("match renderer worker response could not be read"));
        worker.addEventListener("message", ({ data }) => {
            if (data.type === "stopped") {
                terminate();
                return;
            }
            if (stopped) {
                data.bitmap?.close();
                return;
            }
            if (data.type === "capabilities") {
                if (!data.rendering) {
                    stop();
                    return;
                }
                try {
                    const offscreen = host.renderCanvas(data.bitmaps);
                    transferred = true;
                    const handheld = matchMedia("(any-pointer: coarse)").matches
                        || navigator.maxTouchPoints > 1 || /iPhone|iPad|Android|Mobile/.test(navigator.userAgent);
                    worker.postMessage({
                        type: "start", canvas: offscreen, bitmaps: !!host.display,
                        module, config, glueUrl, handheld, ...host.size(),
                    }, [offscreen]);
                    host.watch();
                    resolve(true);
                } catch (error) {
                    report(error);
                }
            } else if (data.type === "starting") {
                starting();
            } else if (data.type === "frame") {
                host.schedule(data.bitmap, report);
            } else if (data.type === "match-viewer-audio") {
                host.playAudio(data.detail);
            } else if (data.type === "match-viewer-portrait") {
                host.decodePortrait(data);
            } else if (data.type === "match-viewer-progress") {
                host.progress(data.detail);
            } else if (data.type === "match-viewer-error") {
                report(data.detail);
            }
        });
    });
}
