function supportsWebGl() {
    try {
        const probe = new OffscreenCanvas(1, 1);
        const gl = probe.getContext("webgl2", { powerPreference: "high-performance" });
        if (!gl) {
            return false;
        }
        gl.getExtension("WEBGL_lose_context")?.loseContext();
        return true;
    } catch {
        return false;
    }
}

let stopped = false;
let request;
function stop() {
    if (stopped) return;
    stopped = true;
    if (request !== undefined) self.cancelAnimationFrame(request);
    for (const resolve of portraits.values()) resolve(null);
    portraits.clear();
    try {
        viewer?.free();
    } finally {
        viewer = null;
        self.postMessage({type: "stopped"});
        self.close();
    }
}

function reportError(error) {
    if (stopped) return;
    self.postMessage({ type: "match-viewer-error", detail: String(error) });
    stop();
}

function run(fpsCap) {
    const interval = fpsCap > 0 ? 1000 / fpsCap : 0;
    let next = 0;
    function frame(now) {
        try {
            if (now >= next) {
                next = next === 0 || now - next >= interval ? now + interval : next + interval;
                viewer.frame();
            }
            if (!stopped) request = self.requestAnimationFrame(frame);
        } catch (error) {
            reportError(error);
        }
    }
    request = self.requestAnimationFrame(frame);
}

let viewer;
let earlyInput;
let portraitId = 0;
const portraits = new Map();

self.decodeMatchPortrait = (blob, width, height) => new Promise((resolve) => {
    const id = ++portraitId;
    const timeout = setTimeout(() => {
        portraits.delete(id);
        resolve(null);
    }, 4000);
    portraits.set(id, result => {
        clearTimeout(timeout);
        resolve(result);
    });
    self.postMessage({ type: "match-viewer-portrait", id, blob, width, height });
});

function sendInput(events) {
    viewer.input(JSON.stringify(events));
    self.postMessage({ type: "input-accepted" });
}

self.addEventListener("message", async ({ data }) => {
    if (stopped) return;
    if (data.type === "stop") {
        stop();
        return;
    }
    if (data.type === "portrait") {
        portraits.get(data.id)?.(data.result);
        portraits.delete(data.id);
        return;
    }
    if (data.type === "input") {
        // The host waits for acknowledgement before sending the next batch.
        try {
            if (viewer) sendInput(data.events);
            else earlyInput = data.events;
        } catch (error) {
            reportError(error);
        }
        return;
    }
    const { canvas, module, config, glueUrl, width, height, scale, handheld } = data;
    try {
        canvas.width = width;
        canvas.height = height;
        canvas.addEventListener("webglcontextlost", () => reportError("match viewer lost its graphics context"));
        const { default: init, ReplayWorker } = await import(glueUrl);
        await init({ module_or_path: module });
        if (stopped) return;
        self.postMessage({ type: "starting" });
        viewer = new ReplayWorker(canvas, JSON.stringify(config), scale, handheld);
        if (earlyInput) {
            sendInput(earlyInput);
            earlyInput = null;
        }
        run(config.fps_cap ?? 120);
    } catch (error) {
        reportError(error);
    }
});

self.postMessage({ type: "capabilities", rendering: typeof self.requestAnimationFrame === "function" && supportsWebGl() });
