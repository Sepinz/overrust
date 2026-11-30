// The home page: the examples' tabs and the install command.

import { tabKey } from './site.js';

function tabs(list, onSelect) {
  const buttons = [...list.querySelectorAll('[role="tab"]')];
  const select = (b) => {
    for (const x of buttons) {
      const on = x === b;
      x.setAttribute('aria-selected', String(on));
      x.tabIndex = on ? 0 : -1;
    }
    onSelect(b);
  };
  list.addEventListener('click', (e) => {
    const b = e.target.closest('[role="tab"]');
    if (b) select(b);
  });
  list.addEventListener('keydown', (e) => {
    const i = buttons.indexOf(document.activeElement);
    const to = i < 0 ? -1 : tabKey(e, i, buttons.length);
    if (to < 0) return;
    buttons[to].focus();
    select(buttons[to]);
  });
}

const bar = document.querySelector('.exhibit-bar');
if (bar) {
  tabs(bar, (b) => {
    for (const p of document.querySelectorAll('.exhibit-panes')) p.hidden = p.id !== b.getAttribute('aria-controls');
    document.getElementById('ex-open').href = b.dataset.play;
  });
}

const install = document.querySelector('.install-tabs');
const cmd = document.getElementById('install-cmd');
if (install && cmd) {
  // Windows visitors see the PowerShell command first.
  if (/Windows/.test(navigator.userAgent)) {
    const win = install.querySelectorAll('[role="tab"]')[1];
    install.querySelectorAll('[role="tab"]').forEach((b) => {
      b.setAttribute('aria-selected', String(b === win));
      b.tabIndex = b === win ? 0 : -1;
    });
    cmd.textContent = win.dataset.cmd;
  }
  tabs(install, (b) => (cmd.textContent = b.dataset.cmd));
  document.getElementById('install-copy').addEventListener('click', async (e) => {
    const button = e.currentTarget;
    try {
      await navigator.clipboard.writeText(cmd.textContent);
      button.textContent = 'Copied';
    } catch {
      button.textContent = 'Copy failed';
    }
    setTimeout(() => (button.textContent = 'Copy'), 1500);
  });
}
