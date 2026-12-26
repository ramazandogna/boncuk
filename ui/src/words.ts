import { ar } from './words/ar';
import { de } from './words/de';
import { en, type Words } from './words/en';
import { es } from './words/es';
import { fr } from './words/fr';
import { hi } from './words/hi';
import { ja } from './words/ja';
import { ko } from './words/ko';
import { pt } from './words/pt';
import { ru } from './words/ru';
import { tr } from './words/tr';
import { zh } from './words/zh';
import { WINDOWS } from './words/windows';

const ALL = { tr, en, de, es, fr, pt, ru, ar, hi, zh, ja, ko } satisfies Record<string, Words>;

/** Every language, by the name that its speakers use. */
export const LANGUAGES: [Tongue, string][] = [
  ['tr', 'Türkçe'], ['en', 'English'], ['de', 'Deutsch'], ['es', 'Español'], ['fr', 'Français'], ['pt', 'Português'],
  ['ru', 'Русский'], ['ar', 'العربية'], ['hi', 'हिन्दी'], ['zh', '简体中文'], ['ja', '日本語'], ['ko', '한국어'],
];

export type Tongue = keyof typeof ALL;
export type Word = keyof Words;
let tongue: Tongue = 'en';
/** The pages are the same on both systems, but some things have other names and keys. */
export const onWindows = navigator.userAgent.includes('Windows');

export function speak(next: Tongue) {
  tongue = next;
  document.documentElement.lang = next;
  document.documentElement.dir = next === 'ar' ? 'rtl' : 'ltr';
}

const text = (word: Word) => onWindows ? (WINDOWS[tongue][word] ?? ALL[tongue][word]).replaceAll('⌘', 'Ctrl') : ALL[tongue][word];
export const w = (word: Word, value = '') => text(word).replace('{0}', value);
export const isWord = (text: string): text is Word => text in en;

/** Digits stay the ones that the clock and the keys use. */
const locale = () => tongue === 'ar' ? 'ar-u-nu-latn' : tongue;
export const decimal = (value: number, digits = 1) =>
  value.toLocaleString(locale(), { minimumFractionDigits: digits, maximumFractionDigits: digits });
export const percent = (part: number) => part.toLocaleString(locale(), { style: 'percent' });
export const lower = (text: string) => text.toLocaleLowerCase(tongue);

/** `2026-12-27` as people write it. */
export const day = (date: string) => {
  const at = new Date(`${date}T00:00`);
  return Number.isNaN(at.getTime()) ? '' : at.toLocaleDateString(locale(), { day: 'numeric', month: 'long', year: 'numeric' });
};

export const clock = (seconds: number) => {
  const s = Math.max(0, Math.floor(seconds)), two = (n: number) => String(n).padStart(2, '0');
  return s >= 3600 ? `${Math.floor(s / 3600)}:${two(Math.floor(s / 60) % 60)}:${two(s % 60)}` : `${Math.floor(s / 60)}:${two(s % 60)}`;
};

export const size = (bytes: number) => {
  const mb = bytes / 1e6;
  return mb >= 1000 ? `${decimal(mb / 1000)} GB` : mb >= 10 ? `${Math.round(mb)} MB` : mb >= 1 ? `${decimal(mb)} MB` : `${Math.max(1, Math.round(bytes / 1000))} KB`;
};

export const speedName = (speed: number) => `${speed.toLocaleString(locale())}×`;
