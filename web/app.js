// The page gets its API token from the launch URL's fragment (never sent to
// the server in a URL), keeps it for this tab only, and removes it from the
// address bar.
const fromUrl = new URLSearchParams(location.hash.slice(1)).get('token');
if (fromUrl) {
  sessionStorage.setItem('relief-token', fromUrl);
  history.replaceState(null, '', location.pathname);
}
const token = sessionStorage.getItem('relief-token');

/** Calls the local API with the token; throws with the server's message on failure. */
export async function api(path, options = {}) {
  const res = await fetch(path, { ...options, headers: { ...options.headers, 'X-Relief-Token': token ?? '' } });
  if (!res.ok) {
    const body = await res.json().catch(() => ({}));
    throw new Error(body.error ?? `${res.status} ${res.statusText}`);
  }
  return res.headers.get('content-type')?.includes('json') ? res.json() : res;
}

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
document.getElementById('op-summary').textContent = 'Operation details appear here.';
