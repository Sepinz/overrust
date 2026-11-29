// Compile OverPy files with OverPy itself, to get reference Workshop output.
//
//   node bench/opy_reference.js <overpy package dir> <out dir> <file.opy>...
//
// Writes <out dir>/<n>.ow for each input that compiles and prints one JSON
// line per input: {file, ok, elements, out | error}.
"use strict";
const fs = require("node:fs");
const path = require("node:path");

async function main() {
    const [pkgDir, outDir, ...files] = process.argv.slice(2);
    const opy = require(path.resolve(pkgDir));
    await opy.readyPromise;
    fs.mkdirSync(outDir, { recursive: true });
    let n = 0;
    for (const f of files) {
        const src = fs.readFileSync(f, "utf8");
        const root = path.dirname(path.resolve(f)) + path.sep;
        const rec = { file: f };
        try {
            const r = await opy.compile(src, "en-US", root, path.basename(f));
            const out = path.join(outDir, `${n++}.ow`);
            fs.writeFileSync(out, r.result);
            Object.assign(rec, { ok: true, elements: r.nbElements, out });
        } catch (e) {
            rec.ok = false;
            rec.error = String((e && e.message) || e).split("\n")[0].slice(0, 300);
        }
        process.stdout.write(JSON.stringify(rec) + "\n");
    }
}

main().catch((e) => {
    process.stderr.write(String((e && e.stack) || e) + "\n");
    process.exit(1);
});
