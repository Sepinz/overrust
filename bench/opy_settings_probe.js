// Black-box probe of how OverPy writes lobby settings.
//
//   node bench/opy_settings_probe.js <overpy package dir> < probes.jsonl
//
// Each input line is a JSON object: {"id": ..., "settings": <object>}.
// OverPy compiles `settings <object>` followed by an empty rule, in one
// process, and one JSON line is printed per probe: {"id", "text"} with the
// Workshop `settings { ... }` block OverPy wrote, or {"id", "error"}.
// Only OverPy's output is read; no OverPy source is.
"use strict";
const path = require("node:path");
const readline = require("node:readline");

async function main() {
    const opy = require(path.resolve(process.argv[2]));
    await opy.readyPromise;
    const rl = readline.createInterface({ input: process.stdin });
    for await (const line of rl) {
        if (!line.trim()) continue;
        const { id, settings } = JSON.parse(line);
        const src = "settings " + JSON.stringify(settings, null, 4) + '\nrule "x":\n    pass\n';
        let out;
        try {
            const r = await opy.compile(src, "en-US", process.cwd() + path.sep, "probe.opy");
            const text = typeof r === "string" ? r : r.result;
            const end = text.indexOf("\nrule");
            out = { id, text: end < 0 ? text : text.slice(0, end) };
        } catch (e) {
            out = { id, error: String(e && e.message ? e.message : e).slice(0, 300) };
        }
        process.stdout.write(JSON.stringify(out) + "\n");
    }
}

main().catch((e) => {
    console.error(e);
    process.exit(1);
});
