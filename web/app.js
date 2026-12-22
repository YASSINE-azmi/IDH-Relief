import { api, token } from './api.js';
import { createHttpBackend } from './backend-http.js';
import { mountCards } from './cards.js';
import { mountList } from './list.js';
import { mountLab } from './shared/lab.js';
import { mountScanner } from './shared/scanner.js';
import { mountOperation } from './operation.js';

let onScanTab = () => {}; // set once the Scan screen is up

// Tabs: selection follows focus; arrow keys, Home and End move between tabs.
const tabs = [...document.querySelectorAll('[role="tab"]')];
function select(tab) {
  for (const t of tabs) {
    const on = t === tab;
    t.ariaSelected = String(on);
    t.tabIndex = on ? 0 : -1;
    document.querySelector(`[aria-labelledby="${t.id}"]`).hidden = !on;
  }
  if (tab.id === 'tab-scan') onScanTab();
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
    : 'Open the link IDH Relief printed when it started (it carries a key made at each start).';
  conn.dataset.ok = 'false';
}
if (conn.dataset.ok === 'true') {
  const scanPanel = document.getElementById('panel-scan');
  const clearResults = () => {
    scanPanel.querySelector('.results').replaceChildren();
    list.showFailures(null);
  };
  const backend = createHttpBackend(clearResults, (summary) => {
    list.showFailures(summary);
    list.reload();
  });
  mountCards();
  scanPanel.replaceChildren();
  mountScanner(scanPanel, backend);
  const list = mountList(scanPanel, clearResults);
  onScanTab = list.reload;
  document.getElementById('panel-lab').replaceChildren();
  mountLab(document.getElementById('panel-lab'), backend);
  await mountOperation((status) => {
    // Locking takes everything that was decrypted off the screen.
    if (!status.unlocked) clearResults();
    list.reload();
  });
}
