function capabilities() {
    try {
        const probe = new OffscreenCanvas(1, 1);
        const gl = probe.getContext("webgl2", { powerPreference: "high-performance" });
        if (!gl) return { rendering: false };
        let bitmaps = false;
        try {
            probe.transferToImageBitmap().close();
            bitmaps = true;
        } catch {
            // Older browsers can still draw directly to a transferred canvas.
        }
        gl.getExtension("WEBGL_lose_context")?.loseContext();
        return { rendering: true, bitmaps };
    } catch {
        return { rendering: false };
    }
}

let stopped = false;
let viewer;
let output;
function stop() {
    if (stopped) return;
    stopped = true;
    for (const resolve of portraits.values()) resolve(null);
    portraits.clear();
    try {
        viewer?.free();
    } finally {
        viewer = null;
        output = null;
        self.postMessage({type: "stopped"});
        self.close();
    }
}

function reportError(error) {
    if (stopped) return;
    self.postMessage({ type: "match-viewer-error", detail: String(error) });
    stop();
}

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

function frame({ now, events }) {
    if (events.length) viewer.input(JSON.stringify(events));
    const drawn = viewer.frame(now);
    if (!drawn || !output) {
        self.postMessage({ type: "frame" });
        return;
    }
    // Taking the image gives WebGL a fresh back buffer for the next draw.
    const bitmap = output.transferToImageBitmap();
    try {
        self.postMessage({ type: "frame", bitmap }, [bitmap]);
    } catch (error) {
        bitmap.close();
        throw error;
    }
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
    try {
        if (data.type === "frame") return frame(data);
        const { canvas, module, config, glueUrl, width, height, scale, handheld } = data;
        canvas.width = width;
        canvas.height = height;
        canvas.addEventListener("webglcontextlost", () => reportError("match viewer lost its graphics context"));
        const { default: init, ReplayWorker } = await import(glueUrl);
        await init({ module_or_path: module });
        if (stopped) return;
        self.postMessage({ type: "starting" });
        viewer = new ReplayWorker(canvas, JSON.stringify(config), scale, handheld);
        if (data.bitmaps) output = canvas;
        self.postMessage({ type: "frame" });
    } catch (error) {
        reportError(error);
    }
});

self.postMessage({ type: "capabilities", ...capabilities() });
