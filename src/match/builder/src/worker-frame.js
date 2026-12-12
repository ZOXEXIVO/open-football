
// In WebGL, reading LINK_STATUS too soon synchronously waits for the GPU
// process. Yield the current Wasm frame until the result is available.
export async function matchFrame(module) {
    // The exported worker frame and the generated imports live together in
    // this wasm-bindgen module. Leave page startup and unrelated WebGL
    // contexts alone. Fall back to the normal bindings on older engines.
    if (typeof WebAssembly.Suspending !== "function" || typeof WebAssembly.promising !== "function"
        || typeof __wbg_get_imports !== "function" || typeof __wbg_finalize_init !== "function") {
        await __wbg_init({ module_or_path: module });
        return viewer => viewer.frame();
    }
    const imports = __wbg_get_imports();
    const extensions = new WeakMap();
    let running = false;
    function extension(gl) {
        if (!extensions.has(gl)) {
            extensions.set(gl, gl.getExtension("KHR_parallel_shader_compile"));
        }
        return extensions.get(gl);
    }
    for (const group of Object.values(imports)) {
        for (const [name, call] of Object.entries(group)) {
            if (name.startsWith("__wbg_linkProgram_")) {
                group[name] = (gl, program) => {
                    extension(gl);
                    return call(gl, program);
                };
            } else if (name.startsWith("__wbg_getProgramParameter_")) {
                group[name] = new WebAssembly.Suspending((gl, program, param) => {
                    const ext = running && param === gl.LINK_STATUS && extension(gl);
                    const check = () => call(gl, program, param);
                    if (!ext || gl.getProgramParameter(program, ext.COMPLETION_STATUS_KHR)) {
                        return check();
                    }
                    return new Promise((resolve, reject) => {
                        const started = performance.now();
                        const poll = () => {
                            try {
                                if (gl.isContextLost() || gl.getProgramParameter(program, ext.COMPLETION_STATUS_KHR)) {
                                    resolve(check());
                                } else if (performance.now() - started > 30000) {
                                    reject(new Error("Timed out linking the match shaders"));
                                } else {
                                    setTimeout(poll, 8);
                                }
                            } catch (error) {
                                reject(error);
                            }
                        };
                        setTimeout(poll, 8);
                    });
                });
            }
        }
    }
    const instance = await WebAssembly.instantiate(module, imports);
    const api = __wbg_finalize_init(instance, module);
    if (!api.replayworker_frame) return viewer => viewer.frame();
    const frame = WebAssembly.promising(api.replayworker_frame);
    return async viewer => {
        if (!viewer.__wbg_ptr) return viewer.frame();
        running = true;
        try {
            await frame(viewer.__wbg_ptr);
        } finally {
            running = false;
        }
    };
}
