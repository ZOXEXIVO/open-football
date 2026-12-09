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

function reportError(error) {
    self.postMessage({ type: "match-viewer-error", detail: String(error) });
    self.close();
}

function run(viewer, fpsCap) {
    const interval = fpsCap > 0 ? 1000 / fpsCap : 0;
    let next = 0;
    function frame(now) {
        try {
            if (now >= next) {
                next = Math.max(now, next + interval);
                viewer.frame();
            }
            self.requestAnimationFrame(frame);
        } catch (error) {
            reportError(error);
        }
    }
    self.requestAnimationFrame(frame);
}

let viewer;
let pendingInput;
let portraitId = 0;
const portraits = new Map();

self.decodeMatchPortrait = (blob, width, height) => new Promise((resolve) => {
    const id = ++portraitId;
    portraits.set(id, resolve);
    self.postMessage({ type: "match-viewer-portrait", id, blob, width, height });
});

function sendInput(events) {
    viewer.input(JSON.stringify(events));
    self.postMessage({ type: "input-accepted" });
}

self.addEventListener("message", async ({ data }) => {
    if (data.type === "portrait") {
        portraits.get(data.id)?.(data.result);
        portraits.delete(data.id);
        return;
    }
    if (data.type === "input") {
        if (viewer) {
            sendInput(data.events);
        } else {
            pendingInput = data.events;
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
        self.postMessage({ type: "starting" });
        viewer = new ReplayWorker(canvas, JSON.stringify(config), scale, handheld);
        if (pendingInput) {
            sendInput(pendingInput);
            pendingInput = null;
        }
        run(viewer, config.fps_cap ?? 120);
    } catch (error) {
        reportError(error);
    }
});

self.postMessage({ type: "capabilities", rendering: typeof self.requestAnimationFrame === "function" && supportsWebGl() });
