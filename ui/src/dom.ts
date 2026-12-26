import { call } from './api';
import { onWindows } from './words';

export const escape = (text: string) => text.replace(/[&<>"']/g, c => `&#${c.charCodeAt(0)};`);

const SYMBOLS: Record<string, string> = { ' ': '<span style="font-size:13px">␣</span>', Enter: '↩', Escape: 'esc', Backspace: '⌫' };

/** The label of a key. It comes from the same value that makes the key work. */
export const hint = (key: string) => `<kbd aria-hidden="true">${SYMBOLS[key] ?? (onWindows ? key.toUpperCase().replace('⌘+', 'Ctrl+').replace('⌥', 'Alt+') : key.toUpperCase().replace('+', ''))}</kbd>`;
/** The key for commands: ⌘, or Ctrl on Windows. Keys are kept as `⌘+r` on both. */
export const command = (event: KeyboardEvent) => onWindows ? event.ctrlKey : event.metaKey;
/** The other one of the two, which has no work in our pages. */
export const other = (event: KeyboardEvent) => onWindows ? event.metaKey : event.ctrlKey;
/** `ctrl+alt+KeyB`, one name for each key. */
export const keyNames = (keys: string) => {
  const names: Record<string, string> = onWindows ? { ctrl: 'Ctrl', alt: 'Alt', shift: 'Shift', super: 'Win', cmd: 'Win' } : { ctrl: '⌃', alt: '⌥', shift: '⇧', super: '⌘', cmd: '⌘' };
  return keys.split('+').map(k => names[k] ?? k.replace(/^(Key|Digit)/, ''));
};
export const keyed = (key: string) => `data-k="${key}" aria-keyshortcuts="${key === ' ' ? 'Space' : key.replace('⌘+', onWindows ? 'Control+' : 'Meta+')}"`;

export const sound = (name: 'ac' | 'kapa' | 'tik' | 'sec' | 'at' | 'bitti') => void call('sound', { name });

/** Presses the button whose `data-k` is this key. */
export function press(root: HTMLElement, key: string, withCommand: boolean) {
  const wanted = (withCommand ? '⌘+' : '') + key.toLowerCase();
  const button = [...root.querySelectorAll<HTMLButtonElement>('[data-k]')]
    .find(b => b.dataset.k!.toLowerCase() === wanted && !b.disabled && !b.closest('[inert]'));
  button?.click();
  return !!button;
}

/** True when the focused control should get Space or Return itself. */
export function ownsKey(event: KeyboardEvent) {
  const active = document.activeElement;
  if (active?.matches('select, input')) return !command(event);
  return (event.key === ' ' || event.key === 'Enter') && !!active?.matches('button:focus-visible');
}

/** Draws again without losing the keyboard focus. */
export function draw(root: HTMLElement, html: string) {
  const active = document.activeElement as HTMLElement | null;
  const { a, v } = active?.dataset ?? {};
  const visible = active?.matches(':focus-visible');
  const scrolled = [...root.querySelectorAll<HTMLElement>('[data-scroll]')].map(e => e.scrollTop);
  root.innerHTML = html;
  root.querySelectorAll<HTMLElement>('[data-scroll]').forEach((e, i) => { e.scrollTop = scrolled[i] ?? 0; });
  if (a && visible) root.querySelector<HTMLElement>(`[data-a="${a}"]${v ? `[data-v="${CSS.escape(v)}"]` : ''}`)?.focus({ preventScroll: true });
}
