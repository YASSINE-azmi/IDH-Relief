// The Operation screen: name and issuer, and the operation's keys.
import { api, download, post } from './api.js';

const $ = (id) => document.getElementById(id);
let onStatus = () => {};

/** Whether a field differs from what was last saved (kept in `defaultValue`). */
const unsaved = (id) => $(id).value !== $(id).defaultValue;

function unsavedNote() {
  $('op-status').textContent = unsaved('op-name') || unsaved('op-issuer') ? 'Not saved yet.' : '';
}

/** Saves the name and issuer. */
async function saveOperation() {
  const [name, issuer] = [$('op-name').value, $('op-issuer').value];
  const s = await post('/api/operation', { name, issuer });
  // Saved text is no longer an edit, but anything typed since then still is.
  $('op-name').defaultValue = name;
  $('op-issuer').defaultValue = issuer;
  return s;
}

/** Warns about letters the printed card can't show. */
function issuerNote() {
  $('op-issuer-note').hidden = !/[^ -~\u00a0-\u00ff]/.test($('op-issuer').value);
}

function show(s) {
  onStatus(s);
  for (const [id, saved] of [['op-name', s.name], ['op-issuer', s.issuer]]) {
    if (!unsaved(id)) $(id).value = saved; // typed text is never thrown away
    $(id).defaultValue = saved;
  }
  unsavedNote();
  issuerNote();
  const haveKeys = s.has_private_key;
  const imported = !haveKeys && s.public_key;
  $('keys-state').textContent = haveKeys
    ? (s.unlocked ? 'Keys: unlocked — cards can be read on this laptop.' : 'Keys: locked — enter the passphrase to read cards.')
    : imported
      ? 'Public key imported: this laptop can make cards but not read them.'
      : 'No keys yet: create them, or import the public key from the laptop that reads cards.';
  $('keys-state').dataset.state = haveKeys ? (s.unlocked ? 'unlocked' : 'locked') : 'none';
  $('keys-create').hidden = haveKeys || imported;
  $('keys-unlock').hidden = !haveKeys || s.unlocked;
  $('keys-lock').hidden = !s.unlocked;
  $('keys-export').hidden = !s.public_key;
  $('keys-import').hidden = haveKeys;
}

async function run(statusEl, f) {
  statusEl.textContent = 'Working…';
  const buttons = document.querySelectorAll('#panel-operation button');
  buttons.forEach((b) => { b.disabled = true; }); // no second click while working
  try {
    const s = await f();
    statusEl.textContent = '';
    if (s?.name !== undefined) show(s);
    return true;
  } catch (e) {
    statusEl.textContent = `Error: ${e.message}`;
    return false;
  } finally {
    buttons.forEach((b) => { b.disabled = false; });
  }
}

/** `onChange` gets the operation's status whenever it changes, and once at the start. */
export async function mountOperation(onChange) {
  onStatus = onChange;
  $('op-issuer').addEventListener('input', issuerNote);
  $('op-form').addEventListener('input', unsavedNote);
  $('op-form').addEventListener('submit', (e) => {
    e.preventDefault();
    run($('op-status'), saveOperation);
  });
  $('keys-create').addEventListener('submit', async (e) => {
    e.preventDefault();
    if ($('new-pass').value !== $('new-pass2').value) {
      $('keys-status').textContent = 'The passphrases differ.';
      return;
    }
    if (!$('op-form').reportValidity()) return;
    const ok = await run($('keys-status'), async () => {
      show(await saveOperation()); // cards print the issuer, so don't lose one typed above
      await post('/api/keys/create', { passphrase: $('new-pass').value });
      return post('/api/keys/unlock', { passphrase: $('new-pass').value });
    });
    if (ok) e.target.reset();
  });
  $('keys-unlock').addEventListener('submit', async (e) => {
    e.preventDefault();
    if (await run($('keys-status'), () => post('/api/keys/unlock', { passphrase: $('pass').value }))) e.target.reset();
  });
  $('keys-lock').addEventListener('click', () => run($('keys-status'), () => post('/api/keys/lock')));
  $('keys-export').addEventListener('click', () => run($('keys-status'), () => download('/api/keys/public', 'idh-relief-public.key')));
  $('keys-import-file').addEventListener('change', async (e) => {
    const f = e.target.files[0];
    if (!f) return;
    await run($('keys-status'), async () => {
      if ($('op-form').checkValidity()) show(await saveOperation());
      return api('/api/keys/import', { method: 'POST', body: await f.text() });
    });
    e.target.value = '';
  });
  await run($('op-status'), () => api('/api/operation'));
}
