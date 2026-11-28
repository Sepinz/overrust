// In-process OverPy timing (no Node start-up in the measured loop).
//
//   node bench/overpy_inproc.js <overpy package dir> <main.opy> <runs>
//
// Prints one JSON object: module load time, first (cold) compile, N warm
// compiles, OverPy's self-reported element count and output size.
"use strict";
const fs = require("node:fs");
const path = require("node:path");
const { performance } = require("node:perf_hooks");

async function main() {
    const [pkgDir, input, runsArg] = process.argv.slice(2);
    const runs = Number(runsArg || 10);
    const t0 = performance.now();
    const opy = require(path.resolve(pkgDir));
    await opy.readyPromise;
    const loadMs = performance.now() - t0;

    const src = fs.readFileSync(input, "utf8");
    const root = path.dirname(path.resolve(input)) + path.sep;
    const name = path.basename(input);

    let t = performance.now();
    const first = await opy.compile(src, "en-US", root, name);
    const coldMs = performance.now() - t;

    const warm = [];
    for (let i = 0; i < runs; i++) {
        t = performance.now();
        const r = await opy.compile(src, "en-US", root, name);
        warm.push(performance.now() - t);
        if (r.result !== first.result) throw new Error("non-deterministic output");
    }
    process.stdout.write(JSON.stringify({
        load_ms: loadMs,
        cold_ms: coldMs,
        warm_ms: warm,
        self_reported_elements: first.nbElements,
        bytes: Buffer.byteLength(first.result, "utf8"),
    }) + "\n");
}

main().catch((e) => {
    process.stderr.write(String(e && e.stack || e) + "\n");
    process.exit(1);
});
