// Tokenizes .ovr files with the extension's grammar, as VS Code would, and
// checks the result against the compiler's own lexer view:
// - no line ends inside a string (OverRust strings are single-line),
// - keywords outside strings/comments get keyword scopes,
// - every line comment is scoped as a comment.
// Usage: node test/grammar.js <grammar.json> <file.ovr>...
const fs = require('fs');
const path = require('path');
const tm = require('vscode-textmate');
const onig = require('vscode-oniguruma');

const [grammarPath, ...files] = process.argv.slice(2);
const wasm = fs.readFileSync(require.resolve('vscode-oniguruma/release/onig.wasm')).buffer;

(async () => {
  await onig.loadWASM(wasm);
  const registry = new tm.Registry({
    onigLib: Promise.resolve({
      createOnigScanner: (s) => new onig.OnigScanner(s),
      createOnigString: (s) => new onig.OnigString(s),
    }),
    loadGrammar: async () => tm.parseRawGrammar(fs.readFileSync(grammarPath, 'utf8'), grammarPath),
  });
  const g = await registry.loadGrammar('source.overrust');
  let problems = 0;
  let tokens = 0;
  const kw = /^(rule|fn|let|if|else|while|for|return|global|player|const|enum|mod)$/;
  for (const f of files) {
    const lines = fs.readFileSync(f, 'utf8').split(/\r?\n/);
    let state = tm.INITIAL;
    let inSettings = false;
    lines.forEach((line, i) => {
      if (/^\s*settings\s*\{/.test(line)) inSettings = true;
      const r = g.tokenizeLine(line, state);
      for (const t of r.tokens) {
        tokens++;
        const text = line.slice(t.startIndex, t.endIndex);
        const scopes = t.scopes.join(' ');
        const inStr = scopes.includes('string.') && !scopes.includes('meta.interpolation');
        const inComment = scopes.includes('comment.') || scopes.includes('meta.attribute');
        if (!inSettings && !inStr && !inComment && kw.test(text) && !scopes.includes('keyword') && !scopes.includes('storage')) {
          console.log(`${f}:${i + 1}: keyword \`${text}\` scoped ${scopes}`);
          problems++;
        }
        if (text.startsWith('//') && !inStr && !inComment) {
          console.log(`${f}:${i + 1}: comment not scoped: ${scopes}`);
          problems++;
        }
      }
      // A string still open at the end of a line is a grammar bug.
      const open = r.ruleStack;
      const last = r.tokens[r.tokens.length - 1];
      if (!inSettings && last && last.scopes.some((s) => s.startsWith('string.')) && !line.trimEnd().endsWith('"')) {
        console.log(`${f}:${i + 1}: line ends inside a string`);
        problems++;
      }
      state = open;
      if (inSettings && /^\}/.test(line)) inSettings = false;
    });
  }
  // Words the compiler reads in context (not reserved by its lexer): each
  // [line, word, scope the word must get].
  const expected = [
    ['trait Scored {', 'trait', 'keyword.declaration.trait'],
    ['trait Scored {', 'Scored', 'entity.name.type.trait'],
    ['impl Scored for Zone {', 'impl', 'keyword.other'],
    ['#[subroutine] fn spawn() {}', 'subroutine', 'storage.modifier.subroutine'],
    ['#[subroutine(player)] fn spawn() {}', 'subroutine', 'storage.modifier.subroutine'],
    ['#[test(players: 2)]', 'test', 'entity.name.function.attribute'],
    ['fn find(p: Player) -> Option<Player> {', 'Option', 'support.type.primitive'],
    ['    if let Some(q) = p { return Some(q); }', 'Some', 'variable.other.enummember.option'],
    ['    None', 'None', 'variable.other.enummember.option'],
    ['let h = Hero::Ana;', 'Ana', 'variable.other.enummember'],
    ['fn double(self) -> Self { self }', 'Self', 'variable.language.self'],
  ];
  for (const [line, word, scope] of expected) {
    const t = g.tokenizeLine(line, tm.INITIAL).tokens.find((t) => line.slice(t.startIndex, t.endIndex) === word);
    if (!t || !t.scopes.some((s) => s.startsWith(scope))) {
      console.log(`\`${word}\` in \`${line}\` scoped ${t ? t.scopes.join(' ') : '(not a token)'}, not ${scope}`);
      problems++;
    }
  }
  console.log(`${files.length} files, ${tokens} tokens, ${problems} problems`);
  process.exit(problems ? 1 : 0);
})();
