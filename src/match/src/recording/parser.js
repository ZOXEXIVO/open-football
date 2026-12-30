onmessage = async (event) => {
    const { index, url } = event.data;
    try {
        const started = performance.now();
        const response = await fetch(url);
        if (!response.ok) {
            postMessage({ index, ok: false });
            return;
        }
        const body = await response.arrayBuffer();
        const doc = JSON.parse(new TextDecoder().decode(body));
        const quads = (rows) => {
            const flat = new Float32Array((rows ? rows.length : 0) * 4);
            let at = 0;
            for (const row of rows || []) {
                flat[at++] = row[0];
                flat[at++] = row[1];
                flat[at++] = row[2];
                flat[at++] = row.length > 3 ? row[3] : 0;
            }
            return flat;
        };
        const ball = quads(doc.ball);
        const players = doc.players || {};
        const ids = Object.keys(players);
        let total = 0;
        for (const id of ids) total += players[id].length;
        const positions = new Float32Array(total * 4);
        const spans = new Uint32Array(ids.length * 3);
        let cursor = 0;
        ids.forEach((id, slot) => {
            const rows = players[id];
            spans[slot * 3] = Number(id);
            spans[slot * 3 + 1] = cursor;
            spans[slot * 3 + 2] = rows.length;
            let at = cursor * 4;
            for (const row of rows) {
                positions[at++] = row[0];
                positions[at++] = row[1];
                positions[at++] = row[2];
                positions[at++] = row.length > 3 ? row[3] : 0;
            }
            cursor += rows.length;
        });
        const meta = JSON.stringify({
            events: doc.events || [],
            tackles: doc.tackles || [],
            states: doc.states || {},
            keeperMotion: doc.keeperMotion,
        });
        postMessage(
            {
                index,
                ok: true,
                bytes: body.byteLength,
                parse: performance.now() - started,
                ball,
                positions,
                spans,
                meta,
            },
            [ball.buffer, positions.buffer, spans.buffer],
        );
    } catch (fault) {
        postMessage({ index, ok: false });
    }
};
