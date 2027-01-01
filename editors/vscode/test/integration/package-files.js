// The files of packages.js: a mode and a package it uses.
'use strict';

const fs = require('fs');
const path = require('path');

const LIB = 'pub fn two() -> Number { 2 }\n';
const PRIVATE = LIB.replace('pub ', '');
const MAIN = 'use a::two;\nglobal o: Number;\nrule "r" { o = two(); }\n';

/** Writes the mode `m`, which uses the package `a` beside it, unlocked. */
function write(ws) {
  const files = {
    'a/overrust.toml': '[package]\nname = "a"\nversion = "0.1.0"\nentry = "lib.ovr"\n',
    'a/lib.ovr': LIB,
    'm/overrust.toml': '[package]\nname = "m"\nversion = "0.1.0"\n\n[dependencies]\na = { path = "../a" }\n',
    'm/main.ovr': MAIN,
  };
  for (const [name, text] of Object.entries(files)) {
    fs.mkdirSync(path.dirname(path.join(ws, name)), { recursive: true });
    fs.writeFileSync(path.join(ws, name), text);
  }
}

module.exports = { LIB, PRIVATE, write };
