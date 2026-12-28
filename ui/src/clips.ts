import { call, on, thumbnail, type Clip, type Snapshot } from './api';
import { command, escape, hint, sound } from './dom';
import { icon, type Icon } from './icons';
import { decimal, lower, onWindows, speak, w, type Word } from './words';

/** The clipboard: a window of its own in the middle of the screen. The search field
 *  always has the keyboard, the arrows choose, and everything can be dragged out. */

type Sort = 'all' | Clip['kind'];
const SORTS: [Sort, Word][] = [['all', 'clipsAll'], ['text', 'clipsWords'], ['picture', 'clipsPictures'], ['files', 'clipsFiles']];
/** So far the pointer goes with the button down before it is a drag. */
const DRAG = 6;

const page = document.getElementById('page')!;
let app: Snapshot;
let clips: Clip[] = [];
let denied = false;
let query = '';
let sort: Sort = 'all';
/** The clip that is chosen. Not its place, which changes when something is copied. */
let chosen = 0;

const pictures = new Map<string, string>();
/** macOS writes ş in a file name as two characters. People search for one. */
const name = (path: string) => path.slice(Math.max(path.lastIndexOf('/'), onWindows ? path.lastIndexOf('\\') : -1) + 1).normalize('NFC');
const words = (clip: Clip) => clip.kind === 'text' ? clip.text : clip.kind === 'files' ? clip.paths.map(name).join(', ') : w('picture');
const isPicture = (path: string) => /\.(png|jpe?g|heic|gif|tiff?|webp)$/i.test(path);
const isLink = (text: string) => /^https?:\/\/\S+$/.test(text.trim());

function found() {
  const wanted = lower(query.trim());
  return clips.filter(clip => (sort === 'all' || clip.kind === sort) && (!wanted || lower(words(clip)).includes(wanted)));
}

function picture(path: string) {
  const known = pictures.get(path);
  if (known === undefined) {
    pictures.set(path, '');
    void thumbnail(path, 960).then(url => { if (url) { pictures.set(path, url); show(); } });
  }
  return known;
}

const sign = (clip: Clip): Icon => clip.kind === 'text' ? (isLink(clip.text) ? 'link' : 'text') : clip.kind === 'picture' ? 'picture' : 'file';

function face(clip: Clip) {
  const url = clip.path && isPicture(clip.path) ? picture(clip.path) : '';
  return url ? `<img src="${url}" alt="" draggable="false">` : `<i>${icon(sign(clip))}</i>`;
}

const line = (clip: Clip) => clip.kind === 'picture' ? `${w('picture')} ${clip.width} × ${clip.height}` : words(clip).trim().replace(/\s+/g, ' ').slice(0, 120);

const row = (clip: Clip, i: number) => `<div class="cr" role="option" id="c${clip.id}" data-id="${clip.id}" aria-selected="${clip.id === chosen}">
  ${face(clip)}<span>${escape(line(clip))}</span>${i < 9 ? hint(`⌥${i + 1}`) : ''}</div>`;

function preview(clip: Clip) {
  const url = clip.path && isPicture(clip.path) ? picture(clip.path) : '';
  const inside = clip.kind === 'text' ? `<pre>${escape(clip.text.trim())}</pre>`
    : url ? `<img src="${url}" alt="" draggable="false">`
      : `<ul>${(clip.kind === 'files' ? clip.paths : []).map(path => `<li>${icon('file')}<span>${escape(name(path))}</span></li>`).join('')}</ul>`;
  const about = clip.kind === 'text' ? w('clipsLetters', decimal(clip.text.length, 0)) + (clip.text.length === 2000 ? '+' : '')
    : clip.kind === 'picture' ? `${clip.width} × ${clip.height}` : clip.paths.length > 1 ? w('clipsCount', `${clip.paths.length}`) : name(clip.paths[0]);
  return `<div class="see ${clip.kind}${url ? ' img' : ''}" data-id="${clip.id}">${inside}</div>
    <div class="abt"><span>${escape(about)}</span><span>${icon('hand')}${w('clipsDrag')}</span></div>`;
}

const empty = () => !app.settings.clipboard
  ? `<div class="clo"><span class="orb">${icon('clipboard')}</span><b>${w('clipsTitle')}</b><p>${w('clipsText')}</p><button class="pl d" data-a="on">${w('turnOn')} ${hint('Enter')}</button></div>`
  : `<div class="clo"><span class="orb">${icon('clipboard')}</span><p>${w(query || sort !== 'all' ? 'nothingFound' : denied ? 'clipsDenied' : 'clipsEmpty')}</p></div>`;

const key = (label: string, word: Word) => `<span><kbd>${label}</kbd>${w(word)}</span>`;

/** The frame is drawn once, so that the search field keeps its caret. */
function frame() {
  page.innerHTML = `<div class="cw gl" data-glass role="dialog" aria-label="${w('clipboard')}">
    <header>${icon('search')}<input class="cq" type="text" role="combobox" aria-expanded="true" aria-controls="list" value="${escape(query)}" placeholder="${w('search')}" aria-label="${w('search')}" autocomplete="off" spellcheck="false">
      <div class="seg" role="group"></div></header>
    <div class="cm"></div>
    <footer>${key('↑↓', 'clipsChoose')}${key('←→', 'clipsSort')}<i></i>${key('⌫', 'clipsRemove')}<span><kbd>␣</kbd>${lower(w('look'))}</span><div class="how"></div></footer></div>`;
}

/** What Enter does: it pastes, or only copies until macOS lets us press ⌘V. */
const how = () => app.permissions.paste === 'granted' ? `<button class="pl d" data-a="use">${w('paste')} <kbd>↩</kbd></button>`
  : `<button class="pl" data-a="permit" title="${w('permitPasteNote')}">${w('permitPaste')}: ${lower(w('allow'))}</button><button class="pl d" data-a="use">${w('copy')} <kbd>↩</kbd></button>`;

let drawn = '';
function show() {
  const list = app.settings.clipboard ? found() : [], i = Math.max(0, list.findIndex(clip => clip.id === chosen)), clip = list[i];
  chosen = clip?.id ?? 0;
  page.querySelector('.seg')!.innerHTML = SORTS.map(([value, word]) => `<button data-a="sort" data-v="${value}" aria-pressed="${sort === value}" tabindex="-1">${w(word)}</button>`).join('');
  const body = page.querySelector<HTMLElement>('.cm')!;
  page.querySelector('footer')!.toggleAttribute('inert', !clip);
  page.querySelector('.how')!.innerHTML = how();
  field().setAttribute('aria-activedescendant', clip ? `c${clip.id}` : '');
  if (!clip) { drawn = ''; body.innerHTML = empty(); return; }
  if (!body.querySelector('.cl')) body.innerHTML = '<div class="cl" id="list" role="listbox"></div><div class="cs"></div>';
  body.querySelector('.cl')!.innerHTML = list.map(row).join('');
  const next = preview(clip), side = body.querySelector<HTMLElement>('.cs')!;
  if (next !== drawn) { drawn = next; side.innerHTML = next; }
  body.querySelector('[aria-selected=true]')?.scrollIntoView({ block: 'nearest' });
}

const field = () => page.querySelector<HTMLInputElement>('.cq')!;

function choose(id: number, quiet = false) {
  if (!id || id === chosen) return;
  chosen = id;
  if (!quiet) sound('tik');
  show();
}

function step(by: number) {
  const list = found(), i = list.findIndex(clip => clip.id === chosen);
  if (!list.length) return;
  // One step from the end comes round. A long jump stops there.
  const to = Math.abs(by) === 1 ? (i + by + list.length) % list.length : Math.max(0, Math.min(list.length - 1, i + by));
  choose(list[to].id);
}

function setSort(next: Sort) {
  if (next === sort) return;
  sort = next;
  chosen = 0;
  sound('tik');
  show();
}

const use = (id: number) => id && call('use_clip', { id });

function remove() {
  const list = found(), i = list.findIndex(clip => clip.id === chosen);
  if (i < 0) return;
  const gone = chosen;
  // The next one takes its place, so that several can go one after the other.
  chosen = (list[i + 1] ?? list[i - 1])?.id ?? 0;
  void call('remove_clips', { id: gone });
}

const turnOn = async () => { await call('set', { key: 'clipboard', value: true }); await refresh(); };

async function load() {
  const next = await call<{ clips: Clip[]; denied: boolean }>('clips');
  if (!next) return;
  ({ clips, denied } = next);
  const kept = new Set(clips.map(clip => clip.path));
  for (const [path, url] of pictures) if (!kept.has(path)) { URL.revokeObjectURL(url); pictures.delete(path); }
  show();
}

async function refresh() {
  const next = await call<Snapshot>('snapshot');
  if (!next) return;
  const same = app && app.tongue === next.tongue;
  app = next;
  speak(app.tongue);
  if (!same) frame();
  await load();
  field().focus();
}

/** Every time it opens, the search is empty and the newest is chosen. */
async function open() {
  query = '';
  sort = 'all';
  chosen = 0;
  if (app) field().value = '';
  await refresh();
  page.querySelector('.cl')?.scrollTo(0, 0);
}

addEventListener('keydown', event => {
  if (event.isComposing) return;
  const { key, altKey } = event, metaKey = command(event), input = field();
  const done = (action?: unknown) => { void action; event.preventDefault(); };
  if (altKey && /^Digit[1-9]$/.test(event.code)) return done(use(found()[+event.code.slice(5) - 1]?.id ?? 0));
  if (key === 'Escape') {
    if (!query) return done(call('close_clipboard'));
    query = input.value = '';
    return done(show());
  }
  if (key === 'ArrowDown' || key === 'ArrowUp') return done(step((key === 'ArrowDown' ? 1 : -1) * (metaKey ? 1e6 : 1)));
  if (key === 'PageDown' || key === 'PageUp') return done(step(key === 'PageDown' ? 7 : -7));
  if (key === 'Enter') return done(app.settings.clipboard ? use(chosen) : turnOn());
  if (key === 'Backspace' && (metaKey || !query)) return done(event.repeat || remove());
  if (key === 'Tab' || ((key === 'ArrowLeft' || key === 'ArrowRight') && !query)) {
    const at = SORTS.findIndex(s => s[0] === sort), by = key === 'ArrowLeft' || event.shiftKey ? -1 : 1;
    return done(setSort(SORTS[(at + by + SORTS.length) % SORTS.length][0]));
  }
  if (key === ' ' && !query) {
    const clip = clips.find(c => c.id === chosen);
    return done(clip?.path && isPicture(clip.path) && (call('close_clipboard'), call('open', { path: clip.path })));
  }
  if (metaKey && key === ',') return done(call('settings', { section: 'clipboard' }));
  if (key.length === 1) input.focus();
});

/** A press is a click or the start of a drag. macOS takes the drag over, and then the
 *  page never hears of the button again. */
let held: { id: number; x: number; y: number } | null = null;
let seen = '';
page.addEventListener('pointerdown', event => {
  const target = event.target as Element, at = target.closest<HTMLElement>('[data-id]');
  if (!target.closest('input')) event.preventDefault();
  held = at && event.button === 0 ? { id: +at.dataset.id!, x: event.clientX, y: event.clientY } : null;
  if (held) choose(held.id, true);
});
addEventListener('pointermove', event => {
  if (held && event.buttons & 1) {
    if (Math.hypot(event.clientX - held.x, event.clientY - held.y) < DRAG) return;
    void call('drag_clip', { id: held.id });
    held = null;
    return;
  }
  // The list may move under a pointer that lies still. Only a hand chooses.
  const place = `${event.clientX} ${event.clientY}`;
  if (place === seen) return;
  seen = place;
  if (event.buttons) return;
  const id = (event.target as Element).closest<HTMLElement>('.cr')?.dataset.id;
  if (id) choose(+id, true);
});
addEventListener('pointerup', event => {
  if (held && (event.target as Element).closest('.cr')) void use(held.id);
  held = null;
});
page.addEventListener('click', event => {
  const { a, v } = (event.target as Element).closest<HTMLElement>('[data-a]')?.dataset ?? {};
  if (a === 'sort') setSort(v as Sort);
  if (a === 'use') void use(chosen);
  if (a === 'on') void turnOn();
  if (a === 'permit') void call('permit', { name: 'paste' });
  field().focus();
});
page.addEventListener('input', () => { query = field().value; chosen = 0; show(); });

export async function start() {
  on('clipboard', () => void open());
  on('changed', () => void refresh());
  on('clips', () => void load());
  await open();
  const { width, height } = page.getBoundingClientRect(), r = page.querySelector('.cw')!.getBoundingClientRect();
  await call('layout', { width, height, panes: [{ x: r.x, y: r.y, width: r.width, height: r.height, radius: 26 }] });
}
