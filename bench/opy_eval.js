// Black-box probe of OverPy's observable behaviour: compiles each snippet
// given on the command line as the body of a rule and prints the Workshop
// conditions and actions OverPy writes.
//
//   node bench/opy_eval.js 'hudHeader(getAllPlayers(), "a")' 'x = round(1.5)'
//   node bench/opy_eval.js --player '...'   (the rule is @Event eachPlayer)
//   node bench/opy_eval.js --raw '...'      (a whole program; prints all)
//   node bench/opy_eval.js --opt '...'      (with OverPy's optimisations)
//
// `\n` in a snippet is a line break. Used while writing the OverRust front
// end to observe how OverPy spells and expands a construct; no OverPy
// source is read.
const path = require('path');
(async () => {
  const dir = path.resolve(__dirname, 'competitors/overpy/node_modules/overpy');
  const opy = require(dir); await opy.readyPromise;
  let args = process.argv.slice(2), raw = false, player = false, opt = false;
  for (;;) {
    if (args[0] === '--raw') raw = true;
    else if (args[0] === '--player') player = true;
    else if (args[0] === '--opt') opt = true;
    else break;
    args = args.slice(1);
  }
  const block = (out, k) => {
    const i = out.indexOf(k + ' {');
    if (i < 0) return null;
    const lines = out.slice(i).split('\n').slice(1);
    const end = lines.findIndex(l => /^ {0,4}\}/.test(l));
    return lines.slice(0, end).map(l => l.trim()).join('\n');
  };
  for (const s of args) {
    const body = s.replace(/\\n/g, '\n');
    const src = raw ? body
      : (opt ? '' : '#!disableOptimizations\n')
        + 'globalvar x\nglobalvar y\nglobalvar z\nplayervar px\nplayervar py\nsubroutine sub\n'
        + 'rule "probe":\n' + (player ? '    @Event eachPlayer\n' : '')
        + body.split('\n').map(l => '    ' + l).join('\n') + '\n';
    let out;
    try {
      const r = await opy.compile(src, 'en-US', process.cwd() + path.sep, 'x.opy');
      out = r.result;
      if (!raw) {
        const c = block(out, 'conditions'), a = block(out, 'actions');
        out = (c ? 'COND ' + c + '\n' : '') + (a === null ? '' : a);
      }
    } catch (e) { out = 'ERROR ' + String(e.message || e).split('\n')[0]; }
    console.log('>>> ' + s + '\n' + out);
  }
})();
