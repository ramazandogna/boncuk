import { call, thumbnail, type Clip, type Settings } from './api';
import { escape, hint, sound } from './dom';
import { icon } from './icons';
import { lower, w } from './words';

/** What was copied, newest first, with a search field that always has the keyboard. */
let clips: Clip[] = [];
let denied = false;
let query = '';
let at = 0;
let changed = () => {};
let resized = () => {};

const pictures = new Map<string, string>();
/** macOS writes ş in a file name as two characters. People search for one. */
const name = (path: string) => path.slice(path.lastIndexOf('/') + 1).normalize('NFC');
const words = (clip: Clip) => clip.kind === 'text' ? clip.text : clip.kind === 'files' ? clip.paths.map(name).join(', ') : w('picture');
const isPicture = (path: string) => /\.(png|jpe?g|heic|gif|tiff?|webp)$/i.test(path);

function found() {
  const wanted = lower(query.trim());
  return wanted ? clips.filter(clip => lower(words(clip)).includes(wanted)) : clips;
}

function picture(path: string) {
  const known = pictures.get(path);
  if (known === undefined) {
    pictures.set(path, '');
    void thumbnail(path, 640).then(url => { if (url) { pictures.set(path, url); changed(); } });
  }
  return known ? `<img src="${known}" alt="">` : `<span class="hole">${icon('picture')}</span>`;
}

function inside(clip: Clip) {
  if (clip.kind === 'text') return `<span class="tx">${escape(clip.text.trim().slice(0, 300))}</span>`;
  const shown = clip.path && isPicture(clip.path) ? picture(clip.path) : '';
  const label = clip.kind === 'picture' ? `${clip.width} × ${clip.height}` : escape(words(clip));
  return `${shown}<small>${clip.kind === 'files' && !shown ? icon('file') : ''}<span>${label}</span></small>`;
}

const rows = () => {
  const list = found();
  at = Math.max(0, Math.min(at, list.length - 1));
  if (!list.length) return `<div class="sb empty">${w(query ? 'nothingFound' : denied ? 'clipsDenied' : 'clipsEmpty')}</div>`;
  return list.map((clip, i) => `<div class="cb${i === at ? ' on' : ''}"><button data-a="useClip" data-v="${clip.id}" ${i === at ? 'aria-current="true"' : ''}>${inside(clip)}</button>
    <span class="sd2">${i < 9 ? hint(`⌥${i + 1}`) : ''}${clip.path && isPicture(clip.path) ? `<button class="ib" data-a="open" data-v="${escape(clip.path)}" aria-label="${w('look')}">${icon('look')}</button>` : ''}
    <button class="ib" data-a="removeClip" data-v="${clip.id}" aria-label="${w('throwAway')}">${icon('trash')}</button></span></div>`).join('');
};

export const clipsPage = (settings: Settings) => settings.clipboard
  ? `<input class="q" type="search" data-a="query" value="${escape(query)}" placeholder="${w('search')}" aria-label="${w('search')}" autocomplete="off" spellcheck="false">
    <div class="cbs" data-scroll>${rows()}</div><div class="sb keysline">${w('clipsKeys')}</div>`
  : `<div class="clo">${icon('clipboard')}<div class="cp">${w('clipsTitle')}</div><div class="sb">${w('clipsText')}</div><button class="pl d" data-a="clipsOn">${w('turnOn')}</button></div>`;

const field = () => document.querySelector<HTMLInputElement>('.q');

/** Draws only the list, so that the search field keeps its caret. */
function list() {
  const box = document.querySelector<HTMLElement>('.cbs');
  if (!box) return;
  box.innerHTML = rows();
  box.querySelector('.on')?.scrollIntoView({ block: 'nearest' });
  resized();
}

export function focusSearch() {
  const input = field();
  if (!input || document.activeElement === input) return;
  input.focus({ preventScroll: true });
  input.setSelectionRange(query.length, query.length);
}

export async function loadClips() {
  const next = await call<{ clips: Clip[]; denied: boolean }>('clips');
  if (!next) return;
  ({ clips, denied } = next);
  const kept = new Set(clips.map(clip => clip.path));
  for (const [path, url] of pictures) if (!kept.has(path)) { URL.revokeObjectURL(url); pictures.delete(path); }
  changed();
}

/** Every time the panel opens, the list starts from the top. */
export function resetClips() { query = ''; at = 0; }

export const useClip = (id: number) => call('use_clip', { id });
export const removeClip = (id: number) => call('remove_clips', { id });

/** True when the key belongs to this page. */
export function clipKey(event: KeyboardEvent) {
  if (event.isComposing) return true;
  const chosen = found()[at] as Clip | undefined, { key } = event;
  const done = (action?: unknown) => { void action; event.preventDefault(); return true; };
  if (event.altKey && /^Digit[1-9]$/.test(event.code)) {
    const clip = found()[+event.code.slice(5) - 1];
    return done(clip && useClip(clip.id));
  }
  // The field knows these itself.
  if (event.metaKey && /^[acvxz]$/i.test(key)) return true;
  if (key === 'Backspace' && chosen && (event.metaKey || !query)) return done(removeClip(chosen.id));
  if (event.metaKey || event.ctrlKey || event.altKey) return false;
  if (key === 'ArrowDown' || key === 'ArrowUp') {
    at += key === 'ArrowDown' ? 1 : -1;
    list();
    sound('tik');
    return done();
  }
  // A button that was reached with Tab gets its own Return and Space.
  if (document.activeElement !== field() && document.activeElement?.matches('button:focus-visible')) return false;
  if (key === 'Enter') return done(chosen && useClip(chosen.id));
  if (key === ' ' && !query) return done(chosen?.path && isPicture(chosen.path) && call('open', { path: chosen.path }));
  if (key === 'Escape' && query) { resetClips(); changed(); return done(); }
  if (key.length !== 1) return false;
  focusSearch();
  return true;
}

export function startClips(render: () => void, measure: () => void) {
  changed = render;
  resized = measure;
  // A picture has no height until it is loaded.
  document.addEventListener('load', event => { if ((event.target as Element).closest?.('.cbs')) measure(); }, true);
  document.addEventListener('input', event => {
    if (event.target !== field()) return;
    query = field()!.value;
    at = 0;
    list();
  });
}
