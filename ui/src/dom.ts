import { call } from './api';

export const escape = (text: string) => text.replace(/[&<>"']/g, c => `&#${c.charCodeAt(0)};`);

const SYMBOLS: Record<string, string> = { ' ': '<span style="font-size:13px">␣</span>', Enter: '↩', Escape: 'esc', Backspace: '⌫' };

/** The label of a key. It comes from the same value that makes the key work. */
export const hint = (key: string) => `<kbd aria-hidden="true">${SYMBOLS[key] ?? key.toUpperCase().replace('+', '')}</kbd>`;
export const keyed = (key: string) => `data-k="${key}" aria-keyshortcuts="${key === ' ' ? 'Space' : key.replace('⌘+', 'Meta+')}"`;

export const sound = (name: 'ac' | 'kapa' | 'tik' | 'sec' | 'at' | 'bitti') => void call('sound', { name });

/** Presses the button whose `data-k` is this key. */
export function press(root: HTMLElement, key: string, command: boolean) {
  const wanted = (command ? '⌘+' : '') + key.toLowerCase();
  const button = [...root.querySelectorAll<HTMLButtonElement>('[data-k]')]
    .find(b => b.dataset.k!.toLowerCase() === wanted && !b.disabled && !b.closest('[inert]'));
  button?.click();
  return !!button;
}

/** True when the focused control should get Space or Return itself. */
export function ownsKey(event: KeyboardEvent) {
  const active = document.activeElement;
  if (active?.matches('select, input')) return !event.metaKey;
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
