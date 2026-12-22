import { api, token } from './api.js';
import { createHttpBackend } from './backend-http.js';
import { mountCards } from './cards.js';
import { mountList } from './list.js';
import { mountLab } from './shared/lab.js';
import { mountScanner } from './shared/scanner.js';
import { mountOperation } from './operation.js';

// Tabs: selection follows focus; arrow keys, Home and End move between tabs.
const tabs = [...document.querySelectorAll('[role="tab"]')];
function select(tab) {
  for (const t of tabs) {
    const on = t === tab;
    t.ariaSelected = String(on);
    t.tabIndex = on ? 0 : -1;
    document.querySelector(`[aria-labelledby="${t.id}"]`).hidden = !on;
  }
}
for (const tab of tabs) {
  tab.addEventListener('click', () => select(tab));
  tab.addEventListener('keydown', (e) => {
    const i = tabs.indexOf(tab);
    const next = { ArrowRight: i + 1, ArrowLeft: i - 1, Home: 0, End: tabs.length - 1 }[e.key];
    if (next === undefined) return;
    e.preventDefault();
    const t = tabs[(next + tabs.length) % tabs.length];
    select(t);
    t.focus();
  });
}

const conn = document.getElementById('conn');
try {
  await api('/api/health');
  conn.textContent = 'Connected to this laptop.';
  conn.dataset.ok = 'true';
} catch {
  conn.textContent = token
    ? 'Not connected: restart IDH Relief and open the link it prints.'
    : 'Open the link IDH Relief printed when it started (it carries a one-time key).';
  conn.dataset.ok = 'false';
}
if (conn.dataset.ok === 'true') {
  const backend = createHttpBackend();
  mountCards();
  document.getElementById('panel-scan').replaceChildren();
  mountScanner(document.getElementById('panel-scan'), backend);
  const reloadList = mountList(document.getElementById('panel-scan'));
  document.getElementById('tab-scan').addEventListener('click', reloadList);
  document.getElementById('panel-scan').addEventListener('change', () => setTimeout(reloadList, 1500));
  document.getElementById('panel-lab').replaceChildren();
  mountLab(document.getElementById('panel-lab'), backend);
  await mountOperation();
}
