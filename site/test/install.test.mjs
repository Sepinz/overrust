// Runs the installers against a release served from localhost: the GitHub
// API's release list and a download folder with an archive and its
// SHA256SUMS.txt. Nothing is fetched from the internet, and the install
// goes into a temporary folder.
//
// install.sh runs where `sh`, `curl` and `tar` are found (Linux, macOS, Git
// Bash). install.ps1 runs on Windows and needs OVERRUST_BIN, a real
// overrust.exe, because it runs `overrust --version` after installing.

import { test, before, after } from 'node:test';
import assert from 'node:assert/strict';
import { spawn, spawnSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { createServer } from 'node:http';
import { chmodSync, copyFileSync, existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const site = join(dirname(fileURLToPath(import.meta.url)), '..');
const has = (cmd, args = ['--version']) => spawnSync(cmd, args, { stdio: 'ignore' }).status === 0;
const windows = process.platform === 'win32';
const VERSION = 'v9.8.7';
const TRIPLE = 'x86_64-unknown-linux-gnu';
const WIN_TRIPLE = 'x86_64-pc-windows-msvc';

let work;
let server;
let base;
/** Published path → bytes; tests swap entries to break things. */
const served = new Map();

/** Runs a command without blocking the event loop, which serves the mock release. */
function run(cmd, args, options) {
  return new Promise((ok, fail) => {
    const child = spawn(cmd, args, options);
    let stdout = '';
    let stderr = '';
    child.stdout.on('data', (d) => (stdout += d));
    child.stderr.on('data', (d) => (stderr += d));
    child.on('error', fail);
    child.on('close', (status) => ok({ status, stdout, stderr }));
  });
}

const sha256 = (b) => createHash('sha256').update(b).digest('hex');

function sums() {
  const lines = [...served]
    .filter(([p]) => p.startsWith(`/dl/${VERSION}/overrust-`))
    .map(([p, b]) => `${sha256(b)}  ${p.split('/').pop()}`);
  served.set(`/dl/${VERSION}/SHA256SUMS.txt`, Buffer.from(lines.join('\n') + '\n'));
}

before(async () => {
  work = mkdtempSync(join(tmpdir(), 'overrust-install-'));
  // The newest release is a draft, which the installers must skip, as
  // GitHub lists drafts to people who can push to the repository.
  const releases = [
    { url: 'x', tag_name: 'v99.0.0', name: 'draft', draft: true, prerelease: true },
    { url: 'x', tag_name: VERSION, name: VERSION, draft: false, prerelease: true },
    { url: 'x', tag_name: 'v0.0.1', name: 'old', draft: false, prerelease: false },
  ];
  served.set('/api/releases', Buffer.from(JSON.stringify(releases)));
  server = createServer((req, res) => {
    const body = served.get(new URL(req.url, 'http://x').pathname);
    if (body) res.writeHead(200).end(body);
    else res.writeHead(404).end('not found');
  });
  await new Promise((ok) => server.listen(0, '127.0.0.1', ok));
  base = `http://127.0.0.1:${server.address().port}`;
});
after(() => {
  server?.close();
  rmSync(work, { recursive: true, force: true });
});

function env(home, extra = {}) {
  return {
    ...process.env,
    HOME: home,
    OVERRUST_HOME: join(home, '.overrust'),
    OVERRUST_API: `${base}/api`,
    OVERRUST_DOWNLOADS: `${base}/dl`,
    ...extra,
  };
}

// ---- install.sh --------------------------------------------------------------

const shSkip = !has('sh', ['-c', 'command -v curl && command -v tar']) ? 'needs sh, curl and tar' : false;

/** A release archive for install.sh, with a fake `overrust` that prints its version. */
function tarball() {
  const name = `overrust-${VERSION}-${TRIPLE}`;
  const dir = join(work, 'tar', name);
  mkdirSync(dir, { recursive: true });
  writeFileSync(join(dir, 'overrust'), `#!/bin/sh\necho "overrust ${VERSION.slice(1)} (fake)"\n`);
  chmodSync(join(dir, 'overrust'), 0o755);
  const out = join(work, `${name}.tar.gz`);
  // Relative paths: GNU tar on Windows reads `C:` as a remote host.
  const r = spawnSync('tar', ['-czf', `${name}.tar.gz`, '-C', 'tar', name], { cwd: work });
  assert.equal(r.status, 0, String(r.stderr));
  served.set(`/dl/${VERSION}/${name}.tar.gz`, readFileSync(out));
  sums();
  return name;
}

/** A path as the POSIX shell sees it: `C:\a\b` is `/c/a/b` in Git Bash. */
const posix = (p) => (windows ? p.replace(/^([A-Za-z]):/, (_, d) => `/${d.toLowerCase()}`).replace(/\\/g, '/') : p);

function sh(home, extra) {
  const h = posix(home);
  return run('sh', [join(site, 'static/install.sh')], {
    // XDG_CONFIG_HOME: fish, where installed, keeps its path there.
    env: env(home, {
      HOME: h,
      OVERRUST_HOME: `${h}/.overrust`,
      XDG_CONFIG_HOME: `${h}/.config`,
      SHELL: '/bin/bash',
      OVERRUST_TARGET: TRIPLE,
      ...extra,
    }),
  });
}

test('install.sh installs the newest release and checks it', { skip: shSkip }, async () => {
  tarball();
  const home = mkdtempSync(join(work, 'home-'));
  const r = await sh(home, { OVERRUST_NO_MODIFY_PATH: '1' });
  assert.equal(r.status, 0, r.stderr + r.stdout);
  assert.match(r.stdout, new RegExp(`installing OverRust ${VERSION} \\(${TRIPLE}\\)`));
  assert.match(r.stdout, /installed overrust 9\.8\.7 \(fake\)/);
  assert.match(r.stdout, /add .* to your PATH/);
  assert.ok(existsSync(join(home, '.overrust/bin/overrust')));
  assert.ok(!existsSync(join(home, '.profile')), 'OVERRUST_NO_MODIFY_PATH=1 changed .profile');
});

test('install.sh adds itself to PATH once', { skip: shSkip }, async () => {
  tarball();
  const home = mkdtempSync(join(work, 'home-'));
  writeFileSync(join(home, '.bashrc'), '# mine\n');
  for (let i = 0; i < 2; i++) {
    const r = await sh(home, { OVERRUST_VERSION: VERSION });
    assert.equal(r.status, 0, r.stderr + r.stdout);
  }
  for (const rc of ['.profile', '.bashrc']) {
    const text = readFileSync(join(home, rc), 'utf8');
    assert.equal(text.match(/# overrust$/gm)?.length, 1, `${rc}:\n${text}`);
  }
  assert.match(readFileSync(join(home, '.bashrc'), 'utf8'), /^# mine\n/);
  assert.ok(!existsSync(join(home, '.zshrc')), 'created a .zshrc for a bash user');
  assert.ok(!existsSync(join(home, '.bash_profile')), 'created a .bash_profile that was not there');
});

test('install.sh reaches zsh and bash login shells', { skip: shSkip }, async () => {
  tarball();
  const home = mkdtempSync(join(work, 'home-'));
  // zsh never reads .profile; bash ignores it when .bash_profile exists.
  writeFileSync(join(home, '.bash_profile'), '# mine\n');
  const r = await sh(home, { SHELL: '/bin/zsh' });
  assert.equal(r.status, 0, r.stderr + r.stdout);
  for (const rc of ['.zshrc', '.bash_profile', '.profile']) {
    const text = readFileSync(join(home, rc), 'utf8');
    assert.match(text, /^export PATH=".*\/\.overrust\/bin:\$PATH" # overrust$/m, `${rc}:\n${text}`);
  }
});

test('install.sh refuses an install folder a profile would expand', { skip: shSkip }, async () => {
  const home = mkdtempSync(join(work, 'home-'));
  for (const bad of ['$(touch pwned)', 'a"b', 'a`id`']) {
    const r = await sh(home, { OVERRUST_HOME: `${posix(home)}/${bad}` });
    assert.notEqual(r.status, 0, bad);
    assert.match(r.stderr, /OVERRUST_HOME must not contain/, bad);
  }
  assert.ok(!existsSync(join(home, 'pwned')));
  assert.ok(!existsSync(join(home, '.profile')));
});

test('install.sh refuses an archive that fails its checksum', { skip: shSkip }, async () => {
  const name = tarball();
  const good = served.get(`/dl/${VERSION}/${name}.tar.gz`);
  served.set(`/dl/${VERSION}/${name}.tar.gz`, Buffer.concat([good, Buffer.from('tampered')]));
  try {
    const home = mkdtempSync(join(work, 'home-'));
    const r = await sh(home, { OVERRUST_NO_MODIFY_PATH: '1' });
    assert.notEqual(r.status, 0);
    assert.match(r.stderr, /checksum mismatch/);
    assert.ok(!existsSync(join(home, '.overrust/bin/overrust')), 'installed a tampered archive');
  } finally {
    served.set(`/dl/${VERSION}/${name}.tar.gz`, good);
  }
});

test('install.sh says so when a release has no binary for the system', { skip: shSkip }, async () => {
  tarball();
  const home = mkdtempSync(join(work, 'home-'));
  const r = await sh(home, { OVERRUST_TARGET: 'riscv64-unknown-linux-gnu', OVERRUST_NO_MODIFY_PATH: '1' });
  assert.notEqual(r.status, 0);
  assert.match(r.stderr, /no download for riscv64-unknown-linux-gnu in v9\.8\.7/);
});

// ---- install.ps1 ---------------------------------------------------------------

const bin = process.env.OVERRUST_BIN && resolve(process.env.OVERRUST_BIN);
const psSkip = !windows ? 'Windows only' : !bin ? 'set OVERRUST_BIN' : false;

/** A release archive for install.ps1 holding the real overrust.exe. */
function zip() {
  const name = `overrust-${VERSION}-${WIN_TRIPLE}`;
  const dir = join(work, 'zip', name);
  mkdirSync(dir, { recursive: true });
  copyFileSync(bin, join(dir, 'overrust.exe'));
  const out = join(work, `${name}.zip`);
  const r = spawnSync('powershell', ['-NoProfile', '-Command', `Compress-Archive -Force -Path '${dir}' -DestinationPath '${out}'`], {
    encoding: 'utf8',
  });
  assert.equal(r.status, 0, r.stderr);
  served.set(`/dl/${VERSION}/${name}.zip`, readFileSync(out));
  sums();
  return name;
}

function ps(home, extra = { OVERRUST_NO_MODIFY_PATH: '1' }) {
  // NO_MODIFY_PATH by default: a test must not touch the user's real PATH.
  return run('powershell', ['-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', join(site, 'static/install.ps1')], {
    env: env(home, extra),
  });
}

/** The user PATH as stored (not expanded), and its registry value kind. */
const READ_USER_PATH = `$k = (Get-Item 'HKCU:\\').OpenSubKey('Environment')
$v = $k.GetValue('Path', $null, [Microsoft.Win32.RegistryValueOptions]::DoNotExpandEnvironmentNames)
$kind = if ($null -eq $v) { 'None' } else { $k.GetValueKind('Path') }
Write-Output "$kind|$v"`;

function userPath() {
  const r = spawnSync('powershell', ['-NoProfile', '-Command', READ_USER_PATH], { encoding: 'utf8' });
  assert.equal(r.status, 0, r.stderr);
  const [kind, ...rest] = r.stdout.trim().split('|');
  return { kind, value: rest.join('|') };
}

function setUserPath({ kind, value }) {
  const script =
    kind === 'None'
      ? `(Get-Item 'HKCU:\\').OpenSubKey('Environment', $true).DeleteValue('Path', $false)`
      : `(Get-Item 'HKCU:\\').OpenSubKey('Environment', $true).SetValue('Path', $env:OVERRUST_TEST_VALUE, [Microsoft.Win32.RegistryValueKind]::${kind})`;
  const r = spawnSync('powershell', ['-NoProfile', '-Command', script], {
    env: { ...process.env, OVERRUST_TEST_VALUE: value },
    encoding: 'utf8',
  });
  assert.equal(r.status, 0, r.stderr);
}

// Changes the real user PATH (and restores it): only where a throwaway
// machine asks for it, as CI's Windows runner does.
const pathSkip = psSkip || (process.env.OVERRUST_TEST_USER_PATH === '1' ? false : 'set OVERRUST_TEST_USER_PATH=1 (changes the user PATH)');

test('install.ps1 adds to the user PATH and keeps its other entries as written', { skip: pathSkip }, async () => {
  zip();
  const saved = userPath();
  try {
    setUserPath({ kind: 'ExpandString', value: '%SystemRoot%\\overrust-test;C:\\overrust-test' });
    const home = mkdtempSync(join(work, 'home-'));
    const bindir = join(home, '.overrust', 'bin');
    for (let i = 0; i < 2; i++) {
      const r = await ps(home, {});
      assert.equal(r.status, 0, r.stderr + r.stdout);
    }
    assert.deepEqual(userPath(), {
      kind: 'ExpandString',
      value: `%SystemRoot%\\overrust-test;C:\\overrust-test;${bindir}`,
    });
  } finally {
    setUserPath(saved);
  }
});

test('install.ps1 replaces an overrust.exe that is running', { skip: psSkip }, async () => {
  zip();
  const home = mkdtempSync(join(work, 'home-'));
  const exe = join(home, '.overrust', 'bin', 'overrust.exe');
  assert.equal((await ps(home)).status, 0);
  // The language server runs until its input closes.
  const running = spawn(exe, ['lsp'], { stdio: ['pipe', 'ignore', 'ignore'] });
  try {
    await new Promise((ok) => setTimeout(ok, 300));
    const r = await ps(home);
    assert.equal(r.status, 0, r.stderr + r.stdout);
    assert.ok(existsSync(exe));
    assert.ok(existsSync(`${exe}.old`), 'the running copy was not moved aside');
  } finally {
    running.stdin.end();
    running.kill();
  }
});

test('install.ps1 installs the newest release and checks it', { skip: psSkip }, async () => {
  zip();
  const home = mkdtempSync(join(work, 'home-'));
  const r = await ps(home);
  assert.equal(r.status, 0, r.stderr + r.stdout);
  assert.match(r.stdout, new RegExp(`installing OverRust ${VERSION} \\(${WIN_TRIPLE}\\)`));
  assert.match(r.stdout, /installed overrust \d+\.\d+\.\d+/);
  assert.ok(existsSync(join(home, '.overrust/bin/overrust.exe')));
});

test('install.ps1 refuses an archive that fails its checksum', { skip: psSkip }, async () => {
  const name = zip();
  const good = served.get(`/dl/${VERSION}/${name}.zip`);
  served.set(`/dl/${VERSION}/${name}.zip`, Buffer.concat([good, Buffer.from('tampered')]));
  try {
    const home = mkdtempSync(join(work, 'home-'));
    const r = await ps(home);
    assert.notEqual(r.status, 0);
    assert.match(r.stderr + r.stdout, /checksum mismatch/);
    assert.ok(!existsSync(join(home, '.overrust/bin/overrust.exe')), 'installed a tampered archive');
  } finally {
    served.set(`/dl/${VERSION}/${name}.zip`, good);
  }
});
