function counted(response, total) {
    if (!response.body || typeof ReadableStream !== "function") {
        return response;
    }
    const reader = response.body.getReader();
    let received = 0;
    let lastUpdate = -Infinity;
    const body = new ReadableStream({
        async pull(controller) {
            const chunk = await reader.read();
            if (chunk.done) {
                controller.close();
                self.postMessage({ type: "preparing" });
                return;
            }
            received += chunk.value.byteLength;
            const now = performance.now();
            if (total > 0 && lastUpdate !== Infinity && (now - lastUpdate >= 50 || received >= total)) {
                self.postMessage({ type: "progress", received });
                lastUpdate = received >= total ? Infinity : now;
            }
            controller.enqueue(chunk.value);
        },
        cancel(reason) {
            return reader.cancel(reason);
        },
    });
    return new Response(body, { headers: response.headers });
}

self.addEventListener("message", async ({ data: { url, total } }) => {
    self.postMessage({ type: "started" });
    try {
        const response = await fetch(url);
        if (!response.ok) {
            throw new Error(`match viewer download returned HTTP ${response.status}`);
        }
        const source = counted(response, total);
        let module;
        if (typeof WebAssembly.compileStreaming === "function") {
            module = await WebAssembly.compileStreaming(source);
            if (source === response) {
                self.postMessage({ type: "preparing" });
            }
        } else {
            const bytes = await source.arrayBuffer();
            if (source === response) {
                self.postMessage({ type: "preparing" });
            }
            module = await WebAssembly.compile(bytes);
        }
        try {
            self.postMessage({ type: "compiled", module });
        } catch {
            self.postMessage({ type: "unavailable" });
        }
    } catch (error) {
        self.postMessage({ type: "failed", message: String(error) });
    } finally {
        self.close();
    }
}, { once: true });
