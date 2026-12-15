import { strict as assert } from "node:assert";
import { readFile } from "node:fs/promises";
import { runInNewContext } from "node:vm";
import { test } from "node:test";

const source = path => readFile(new URL("../src/recording/" + path, import.meta.url), "utf8");
const worker = await source("parser.js");
const chunk = JSON.parse(await source("fixtures/overhead.json"));

test("the parser worker preserves optional keeper data and the position buffer", async () => {
    for (const keeperMotion of [chunk.keeperMotion, undefined, { version: 3 }, { version: 1, players: { 200: [null] } }]) {
        const input = JSON.stringify({ ...chunk, keeperMotion });
        let result;
        const scope = {
            performance, TextDecoder,
            fetch: async () => new Response(input),
            postMessage: value => { result = value },
        };
        runInNewContext(worker, scope);
        await scope.onmessage({ data: { index: 0, url: "fixture" } });
        assert.ok(result.ok);
        assert.deepEqual(JSON.parse(result.meta).keeperMotion, keeperMotion);
        assert.deepEqual(Array.from(result.spans), [200, 0, chunk.players[200].length]);
        assert.equal(result.positions.length, chunk.players[200].length * 4);
        assert.equal(result.ball.length, chunk.ball.length * 4);
    }
});
