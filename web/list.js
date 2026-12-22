// The scanned-card list: merged cards, conflicts and unreadable cards.
import { api, post } from './api.js';
import { NEEDS } from './cards.js';

const el = (tag, props = {}, ...kids) => {
  const e = Object.assign(document.createElement(tag), props);
  e.append(...kids);
  return e;
};
const when = (unix) => new Date(unix * 1000).toLocaleString();
const EPOCH = Date.UTC(2026, 0, 1) / 1000; // record times are minutes since then
const issued = (min) => when(EPOCH + min * 60);

function member(m) {
  const facts = [m.age ?? null, m.group, m.person_id].filter((x) => x != null);
  return `${m.name} (${facts.join(', ')})`;
}

function fields(record) {
  const [kind, r] = Object.entries(record)[0];
  const rows = kind === 'Person'
    ? [['Name', r.name], ['Age', r.age], ['Born', r.birth_year], ['Group', r.group], ['Sex', r.sex ?? ''], ['Blood type', r.blood_type ?? ''],
       ['Allergies', r.allergies], ['Conditions', r.conditions], ['Medications', r.medications],
       ['Triage', r.triage ? `${r.triage.category}${r.triage.note ? ` — ${r.triage.note}` : ''} (${issued(r.triage.at_min)})` : ''],
       ['Household card', r.household_id], ["Relative's phone", r.relative_phone], ['Note', r.note], ['Issued', issued(r.issued_min)], ['Issued by', r.issuer]]
    : [['Location', r.location_hint], ['GPS', r.gps ? r.gps.join(', ') : ''],
       ['Members', r.members.map(member).join('; ')],
       ['Needs', NEEDS.filter((_, i) => r.needs & (1 << i)).join(', ') || 'none recorded'],
       ['Injured (minor / serious / critical)', r.injured.join(' / ')], ['Trapped', r.trapped],
       ['Contact phone', r.contact_phone], ['Note', r.note], ['Issued', issued(r.issued_min)], ['Issued by', r.issuer]];
  return el('dl', { className: 'report' }, ...rows.filter(([, v]) => v !== '' && v != null).flatMap(([k, v]) => [el('dt', { textContent: k }), el('dd', { textContent: String(v) })]));
}

/** One version of a card: its image and fields. */
function version(v) {
  const image = v.image_png_b64 ? [el('img', { src: `data:image/png;base64,${v.image_png_b64}`, alt: 'Image stored on the card', className: 'pixel' })] : [];
  return [...image, fields(v.record)];
}

function title(card) {
  const [kind, r] = Object.entries(card.record)[0];
  return kind === 'Person' ? r.name || '(no name)' : r.location_hint || `${r.members.length} member(s)`;
}

/** `onClear` runs after the list is deleted. */
export function mountList(root, onClear) {
  const status = el('p', { className: 'status', role: 'status' });
  const search = el('input', { type: 'search', placeholder: 'P-7K2Q…' });
  const list = el('div');
  const detail = el('div', { className: 'card', hidden: true });
  const unreadable = el('div');
  const refresh = el('button', { type: 'button', textContent: 'Refresh' });
  const clear = el('button', { type: 'button', textContent: 'Clear list' });
  const failures = el('div', { className: 'card', hidden: true });
  let cards = [];
  let loads = 0;
  let openId = null; // the card shown in the detail

  root.append(failures, el('div', { className: 'card' },
    el('h2', {}, 'Scanned cards'),
    el('div', { className: 'row' }, el('label', { className: 'field' }, el('span', {}, 'Find by short id'), search), refresh, clear),
    status, list),
  detail,
  el('div', { className: 'card' }, el('h2', {}, 'Unreadable cards'), el('p', { className: 'hint', textContent: "Cards that decoded but can't be opened with this operation's key, or were changed. They are never merged." }), unreadable));

  function show(card) {
    openId = card.short_id;
    detail.hidden = false;
    const kids = [el('h2', { textContent: `${card.short_id} · ${title(card)}` })];
    for (const c of card.conflicts) {
      kids.push(el('p', { className: 'warn', textContent: c === 'DuplicateId'
        ? 'Duplicate id: another card has the same id and issue time but different content. Compare the versions below.'
        : `Location conflict: versions are ${Math.round(c.Location.meters)} m apart.` }));
    }
    kids.push(...version(card));
    if (card.history.length) {
      kids.push(el('details', { open: card.conflicts.length > 0 }, el('summary', { textContent: `${card.history.length} other version(s)` }), ...card.history.flatMap(version)));
    }
    kids.push(el('p', { className: 'hint', textContent: `Seen ${card.sightings.length} time(s): ${card.sightings.map((s) => `${when(s.at_unix)} (${s.source === 'Webcam' ? 'webcam' : s.source.Photo})`).join(', ')}` }));
    detail.replaceChildren(...kids);
  }

  function render() {
    const q = search.value.trim().toUpperCase();
    const shown = cards.filter((c) => !q || c.short_id.includes(q));
    list.replaceChildren(...shown.map((c) => el('button', {
      type: 'button',
      className: 'list-item',
      textContent: `${c.short_id} · ${title(c)}${c.conflicts.length ? ' · ⚠ conflict' : ''} · seen ${c.sightings.length}×`,
      onclick: () => {
        show(c);
        detail.scrollIntoView({ block: 'nearest' });
      },
    })));
    if (cards.length && !shown.length) list.append(el('p', { className: 'hint', textContent: 'No card with that id.' }));
  }

  async function load() {
    const mine = ++loads; // only the latest load may draw, so a slow one can't undo a lock
    try {
      const r = await api('/api/cards');
      if (mine !== loads) return;
      cards = r.cards;
      status.textContent = cards.length ? `${cards.length} card(s).` : 'No cards scanned yet.';
      unreadable.replaceChildren(...(r.unreadable.length
        ? r.unreadable.map((u) => el('p', { textContent: `${when(u.at_unix)} · ${u.source === 'Webcam' ? 'webcam' : u.source.Photo} · ${u.reason}` }))
        : [el('p', { className: 'hint', textContent: 'None.' })]));
      render();
      const open = cards.find((c) => c.short_id === openId);
      if (open) show(open); // a new scan may have added a version or a conflict
    } catch (e) {
      if (mine !== loads) return;
      cards = [];
      list.replaceChildren();
      detail.hidden = true;
      detail.replaceChildren();
      openId = null;
      status.textContent = e.message === 'locked'
        ? 'Locked: unlock the keys on the Operation tab to read scanned cards. Scans are kept sealed until then.'
        : `Error: ${e.message}`;
    }
  }

  search.addEventListener('input', render);
  refresh.addEventListener('click', load);
  clear.addEventListener('click', async () => {
    if (!confirm('Delete every scanned card from this laptop? This cannot be undone.')) return;
    try {
      await post('/api/cards/clear');
      openId = null;
      detail.hidden = true;
      onClear();
      load();
    } catch (e) {
      status.textContent = `Error: ${e.message}`;
    }
  });
  return {
    reload: load,
    /** Lists the photos of the last upload that gave no card, and why; `null` clears it. */
    showFailures(r) {
      failures.hidden = !r?.failures.length;
      if (failures.hidden) return;
      failures.replaceChildren(
        el('h2', {}, 'Photos to check'),
        el('p', { className: 'hint', textContent: `${r.photos} photo(s) scanned: ${r.found.length} card(s) found, ${r.failures.length} problem(s).` }),
        ...r.failures.map((f) => el('p', { textContent: `${f.photo}: ${f.reason}` })),
      );
    },
  };
}
