// "New update found", at the top of the window. Never over a game, and never while one is open.
import { $, app, call, el, listen, note } from './api.js';

const bar = $('update');
let found = null, busy = false;

export function drawUpdate() {
  bar.hidden = !busy && (!found || !!app.state.game || !!app.state.desktop);
}

function offer() {
  const now = el('button.btn.primary', { onclick: install }, 'Install now');
  const later = el('button.btn', { onclick: () => { found = null; call('update_later'); drawUpdate(); } }, 'Later');
  bar.replaceChildren(el('div', {}, el('strong', {}, 'New update found'), el('p', {}, `Clippy ${found} is ready. You have ${app.version}. Your clips and settings stay.`)), now, later);
}

async function install() {
  busy = true;
  const [now, later] = bar.querySelectorAll('button');
  now.disabled = later.disabled = true;
  now.textContent = 'Downloading';
  const quiet = await listen('update-progress', e => { now.textContent = e.payload < 100 ? `Downloading ${e.payload}%` : 'Installing'; });
  // When it works, Clippy closes here and opens again by itself.
  try { await call('install_update'); } catch (e) { note(e, true); }
  quiet();
  busy = false;
  offer(); drawUpdate();
}

/** Looks for a newer version. Without `asked` it stays quiet about everything but good news. */
export async function checkUpdate(asked = false) {
  if (busy) return;
  try {
    const v = await call('check_update', { asked });
    if (v !== found) { found = v; if (v) offer(); }
    drawUpdate();
    return v;
  } catch (e) { if (asked) throw e; }
}
