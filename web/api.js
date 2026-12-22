// The page gets its API token from the launch URL's fragment (never sent to
// the server in a URL), keeps it for this tab only, and removes it from the
// address bar.
const fromUrl = new URLSearchParams(location.hash.slice(1)).get('token');
if (fromUrl) {
  sessionStorage.setItem('relief-token', fromUrl);
  history.replaceState(null, '', location.pathname);
}
export const token = sessionStorage.getItem('relief-token');

/** Calls the local API with the token; throws with the server's message on failure. */
export async function api(path, options = {}) {
  const res = await fetch(path, { ...options, headers: { ...options.headers, 'X-Relief-Token': token ?? '' } });
  if (!res.ok) {
    const body = await res.json().catch(() => ({}));
    throw new Error(body.error ?? `${res.status} ${res.statusText}`);
  }
  return res.headers.get('content-type')?.includes('json') ? res.json() : res;
}

/** POSTs a JSON body. */
export const post = (path, body) =>
  api(path, { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(body ?? {}) });

/** Saves a response as a file (downloads must send the token, so no bare links). */
export async function download(path, filename) {
  const blob = await (await api(path)).blob();
  const a = Object.assign(document.createElement('a'), { href: URL.createObjectURL(blob), download: filename });
  a.click();
  setTimeout(() => URL.revokeObjectURL(a.href), 1000);
}
