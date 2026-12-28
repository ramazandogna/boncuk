import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import type { Tongue } from './words';

export type Kind = 'screen' | 'voice';
export type PhaseName = 'idle' | 'confirming' | 'starting' | 'recording' | 'paused' | 'finishing';
export type Phase = { name: PhaseName; kind?: Kind };
export type Area = 'display' | 'window' | 'region';
export type Resolution = 'full' | 'p1440' | 'p1080' | 'p720';
export type Place = 'notch' | 'left' | 'right';
export type Level = 'same' | 'close' | 'share';

export interface Settings {
  language: 'system' | Tongue;
  place: Place;
  beadSize: 'small' | 'normal' | 'large';
  tucked: boolean;
  followPointer: boolean;
  breeze: boolean;
  keepHours: number;
  sounds: 'off' | 'quiet' | 'normal';
  openAtLogin: boolean;
  quality: 'best' | 'high' | 'balanced';
  resolution: Resolution;
  frameRate: number;
  grid: boolean;
  showCursor: boolean;
  countdown: number;
  keys: Keys;
  clipboard: boolean;
  askWhere: boolean;
  clipLimit: number;
  clipboardShortcut: string;
  microphone: string | null;
  noise: 'off' | 'light' | 'medium' | 'strong' | 'veryStrong';
  loudness: 'youtube' | 'narration' | 'untouched';
  softenPlosives: boolean;
  digitSeek: boolean;
  startSpeed: number;
  captionLanguage: 'tr' | 'en' | 'ja';
  announcements: boolean;
  defaultAsked: boolean;
  picturesAsked: boolean;
  autoUpdate: boolean;
  openShortcut: string;
  recordShortcut: string;
  storySeen: boolean;
  setupSeen: boolean;
  useMicrophone: boolean;
  useMacSound: boolean;
  useCamera: boolean;
  usePicture: boolean;
  area: Area;
}

export type Permission = 'screen' | 'microphone' | 'camera' | 'documents' | 'notifications' | 'paste' | 'shots';
/** `denied` means that macOS will not ask again, and only System Settings can help. */
export type Grant = 'granted' | 'unasked' | 'denied';

export type Keys = Record<'record' | 'pause' | 'back' | 'listen' | 'undo' | 'microphone' | 'macSound' | 'camera' | 'picture', string>;

/** The pages of the settings. */
export type Section = 'general' | 'beadSection' | 'screenSettings' | 'voiceSettings' | 'player' | 'clipboard' | 'shortcuts' | 'news' | 'about';
/** `link` is only true or false: the page asks for it by the id. */
export interface News { id: string; date: string; title: string; text: string; link: boolean }

export type Clip = { id: number; path: string | null } & (
  { kind: 'text'; text: string } | { kind: 'picture'; width: number; height: number } | { kind: 'files'; paths: string[] });

export interface Device { id: string; name: string }

export interface Snapshot {
  settings: Settings;
  tongue: Tongue;
  phase: Phase;
  seconds: number;
  voice: { bars: number[]; canUndo: boolean } | null;
  microphone: Device | null;
  fastDisplay: boolean;
  notch: boolean;
  captions: boolean;
  /** This computer can write H.265. */
  h265: boolean;
  version: string;
  waiting: string | null;
  /** A newer Boncuk. `loading` is how much of it has arrived, in percent. */
  update: { version: string; loading: number | null } | null;
  /** What waits to be prepared, in its order, and what was finished last. */
  queue: Job[];
  /** The panel shows only this message under the bead. */
  hint: { id: number; name: 'queued' | 'ready' | 'failed' | 'onlyCopied'; copied: boolean } | null;
  /** The newest announcement, until it was read or put away. */
  news: News | null;
  isDefault: boolean;
  opensPictures: boolean;
  coffee: boolean;
  permissions: Record<Permission, Grant>;
  /** Some are missing, and the page with all of them was not shown yet. */
  asksPermits: boolean;
  folders: Record<Kind, string>;
}

export interface Entry {
  path: string;
  name: string;
  media: 'video' | 'sound' | 'picture';
  bytes: number;
  seconds: number;
  width: number;
  height: number;
  frameRate: number;
  created: number;
}

export type Goal = 'high' | 'balanced' | 'small' | 'mb100' | 'mb50' | 'mb25' | 'mb10';
export type Codec = 'h265' | 'h264';
export type RenderSound = 'same' | 'k256' | 'k128' | 'k64' | 'k32' | 'none';
/** `null` lets the goal decide. */
export interface RenderChoice { goal: Goal; resolution: Resolution | null; codec: Codec; frames: number | null; sound: RenderSound }
/** `atMost` is a promise and not a guess. */
export interface Guess { bytes: number; atMost: boolean; width: number; height: number; frameRate: number }
/** `was` is how large the file was that a copy was made from. */
export type JobState = { name: 'waiting' } | { name: 'working'; done: number } | { name: 'stopped' } | { name: 'done'; file: string; was: number | null; bytes: number; seconds: number } | { name: 'failed'; word: string };
export interface Job { id: number; name: string; kind: Kind | 'copy'; state: JobState }

export interface Plan { bytes: number; sizes: [number | null, number | null, number | null] }
export interface Line { start: number; end: number; text: string }
export interface Pane { x: number; y: number; width: number; height: number; radius: number }

interface Events {
  changed: null;
  library: null;
  opened: null;
  record: null;
  story: null;
  bar: number;
  count: number;
  /** The bar where speaking goes on. */
  head: number;
  section: Section;
  clips: null;
  clipboard: null;
  level: number;
  progress: number;
  working: { id: number; done: number };
  'tauri://drag-enter': { paths: string[] };
  'tauri://drag-leave': null;
  'tauri://drag-drop': { paths: string[] };
  key: string;
  notice: { name: string; detail: string };
  open: Entry;
}

export const on = <K extends keyof Events>(name: K, run: (value: Events[K]) => void) =>
  void listen<Events[K]>(name, event => run(event.payload));

/** Asks the app for something. Problems are logged, and `undefined` comes back. */
export async function call<T = void>(name: string, values?: Record<string, unknown>): Promise<T | undefined> {
  try {
    return await invoke<T>(name, values);
  } catch (error) {
    console.error(name, error);
    return undefined;
  }
}

/** The same, for callers that show the problem themselves. */
export const attempt = <T>(name: string, values?: Record<string, unknown>) => invoke<T>(name, values);

export const thumbnail = async (path: string, longest = 192) => {
  const bytes = await call<ArrayBuffer>('thumbnail', { path, longest });
  return bytes ? URL.createObjectURL(new Blob([bytes], { type: 'image/jpeg' })) : undefined;
};
