import { convertFileSrc } from '@tauri-apps/api/core';
import { getCurrentWindow } from '@tauri-apps/api/window';
import { attempt, call, on, type Entry, type Level, type Line, type Plan, type Snapshot } from './api';
import { command, draw, escape, hint, keyed, other, ownsKey, press, sound } from './dom';
import { icon, logo } from './icons';
import { clock, onWindows, size, speak, speedName, w } from './words';

const SPEEDS = [1, 1.25, 1.5, 2, .5];
const LEVELS: Level[] = ['same', 'close', 'share'];
const frame = getCurrentWindow();
const page = document.getElementById('page')!;

let app: Snapshot;
let file: Entry;
/** One element for the whole life of a file, so that drawing never interrupts it. */
let media: HTMLVideoElement | null = null;
let picture: HTMLImageElement | null = null;
let full = false;
let speed = 1;
let wave: number[] = [];
let captions: { on: boolean; lines: Line[]; state: '' | 'working' | 'empty' } = { on: false, lines: [], state: '' };
let shrink: { open: boolean; plan: Plan | null; running: number | null; message: string } = { open: false, plan: null, running: null, message: '' };
let problem = '';
const zoom = { z: 1, x: 0, y: 0 };

const length = () => media && Number.isFinite(media.duration) ? media.duration : file.seconds;

function render() {
  const { media: kind } = file, still = kind === 'picture', on = !!media && !media.paused;
  draw(page, `<div class="mw${full ? ' full' : ''}" role="dialog" aria-label="${escape(file.name)}">
    <div class="mh" data-tauri-drag-region>${logo()}<b>${escape(file.name)}</b><span class="iz">Boncuk</span><button class="ib" data-a="close" aria-label="${w('close')}">${icon('close')}</button></div>
    <div class="pv">${problem ? `<p class="sb" role="alert">${problem}</p>` : kind === 'sound' ? waveform() : ''}<div class="cap" hidden></div></div>
    <div class="alt">${still ? '' : `<svg class="sk" viewBox="0 0 100 34" preserveAspectRatio="none" role="slider" tabindex="0" aria-label="${w('position')}" aria-valuemin="0" aria-valuemax="100"><rect y="14" width="100" height="6" rx="1" fill="var(--hair)"/><rect class="done" y="14" width="0" height="6" rx="1" fill="var(--dolu)"/>${
      app.settings.digitSeek ? Array.from({ length: 9 }, (_, i) => `<rect x="${(i + 1) * 10 - .12}" y="24" width=".24" height="4" fill="var(--mut)"/>`).join('') : ''}</svg>`}
    <div class="ct">${still
      ? `<button class="pl yu" data-a="zoom" data-v="-1" aria-label="${w('zoomOut')}">${icon('minus')}</button><button class="pl pct" data-a="zoom" data-v="0" aria-label="${w('zoomFit')}">%${Math.round(zoom.z * 100)}</button><button class="pl yu" data-a="zoom" data-v="1" aria-label="${w('zoomIn')}">${icon('plus')}</button><span class="bo"></span>`
      : `<button class="pl d pb" data-a="play" ${keyed(' ')} aria-label="${w(on ? 'pause' : 'play')}">${icon(on ? 'pause' : 'play')}</button><span class="tn"></span><span class="bo"></span><button class="pl" data-a="speed" aria-label="${w('speed')}">${speedName(speed)}</button>`}
      ${app.captions && !still ? `<button class="pl" data-a="captions" aria-pressed="${captions.on}">${icon('captions')}${captions.state ? w(captions.state === 'working' ? 'writingCaptions' : 'noSpeech') : w('captions')}</button>` : ''}
      <button class="pl" data-a="shrink" aria-expanded="${shrink.open}">${icon('shrink')}${w('shrink')}</button>
      <button class="pl" data-a="copy" ${keyed('⌘+c')}>${icon('copy')}${w('copy')} ${hint('⌘+c')}</button>
      ${kind === 'sound' ? '' : `<button class="pl yu" data-a="full" aria-label="${w(full ? 'leaveFullscreen' : 'fullscreen')}">${icon(full ? 'unfull' : 'full')}</button>`}</div>
    ${shrink.open ? shrinkCard() : ''}${asks() ? `<div class="asks"><span>${w('defaultAsk')}</span><button class="pl" data-a="later">${w('notNow')}</button><button class="pl d" data-a="default">${w('defaultMake')}</button></div>` : ''}</div></div>`);
  const view = page.querySelector<HTMLElement>('.pv')!;
  if (picture) view.prepend(picture);
  if (media && kind === 'video') view.prepend(media);
  move();
}

/** Asked once, the first time that a sound or a video is open. */
const asks = () => !full && file.media !== 'picture' && !app.settings.defaultAsked && !app.isDefault;

function shrinkCard() {
  const names = [w(file.media === 'sound' ? 'sameSound' : 'same'), w('close_'), w('share')];
  const { plan, running, message } = shrink;
  const about = w(file.media === 'sound' ? 'shrinkSound' : file.media === 'picture' ? 'shrinkPicture' : 'shrinkVideo');
  return `<div class="kc"><b>${running !== null ? w('shrinking') : w('howSmall', size(file.bytes))}</b>${running !== null
    ? `<div class="meter" role="progressbar" aria-valuenow="${Math.round(running * 100)}"><i style="width:${running * 100}%"></i></div>`
    : `<div class="ks">${LEVELS.map((level, i) => {
      const bytes = plan?.sizes[i];
      return `<button data-a="run" data-v="${level}" ${plan && !bytes ? 'disabled' : plan ? '' : 'disabled'}><b>${plan ? bytes ? size(bytes) : '—' : '…'}</b>${plan && !bytes ? w('notPossible') : names[i]}</button>`;
    }).join('')}</div>`}<p role="status">${message || (plan || running !== null ? about : w('measuring'))}</p></div>`;
}

function waveform() {
  const step = 660 / Math.max(wave.length, 1);
  return `<svg class="wave" viewBox="0 0 660 236" preserveAspectRatio="none" aria-hidden="true">${wave.map((v, i) => {
    const h = Math.max(3, v * 200);
    return `<rect data-bar="${i}" x="${(i * step + step * .22).toFixed(1)}" y="${(118 - h / 2).toFixed(1)}" width="${(step * .55).toFixed(1)}" height="${h.toFixed(1)}" rx="1.5" fill="var(--mavi)"/>`;
  }).join('')}</svg>`;
}

/** What changes while playing. The rest of the page stays as it is. */
function move() {
  if (picture) {
    picture.style.transform = `translate(${zoom.x}px, ${zoom.y}px) scale(${zoom.z})`;
    const label = page.querySelector('.pct');
    if (label) label.textContent = `%${Math.round(zoom.z * 100)}`;
  }
  if (!media) return;
  const now = media.currentTime, part = length() ? Math.min(1, now / length()) : 0;
  page.querySelector('.sk .done')?.setAttribute('width', `${part * 100}`);
  page.querySelector('.sk')?.setAttribute('aria-valuenow', `${Math.round(part * 100)}`);
  const label = page.querySelector('.tn');
  if (label) label.textContent = `${clock(now)} / ${clock(length())}`;
  page.querySelectorAll<SVGElement>('[data-bar]').forEach((bar, i) => bar.setAttribute('opacity', i / wave.length < part ? '1' : '.32'));
  const caption = page.querySelector<HTMLElement>('.cap'), line = captions.on ? captions.lines.find(l => now >= l.start && now < l.end + .3) : undefined;
  if (caption) { caption.hidden = !line; caption.textContent = line?.text ?? ''; }
}

const seek = (time: number) => {
  if (!media) return;
  media.currentTime = Math.min(length(), Math.max(0, time));
  move();
};

async function toggle() {
  if (!media) return;
  if (!media.paused) return media.pause();
  if (media.currentTime >= length() - .05) media.currentTime = 0;
  await media.play().catch(() => { problem = w('cannotPlay'); render(); });
}

function savePosition() {
  if (!media) return;
  // Near the end counts as finished.
  const seconds = media.currentTime > length() - 3 ? 0 : media.currentTime;
  void call('set_position', { path: file.path, seconds });
}

async function setFull(on: boolean) {
  if (file.media === 'sound' || full === on) return;
  full = on;
  zoom.x = zoom.y = 0;
  await frame.setFullscreen(on);
  sound('sec');
  render();
  wake();
}

let resting = 0;
/** The controls fade while playing in full screen, and come back with the pointer. */
function wake() {
  const window = page.querySelector('.mw');
  window?.classList.remove('still');
  clearTimeout(resting);
  if (full && media && !media.paused) resting = setTimeout(() => page.querySelector('.mw')?.classList.add('still'), 2200);
}

function setZoom(next: number, at?: { x: number; y: number }) {
  const before = zoom.z;
  zoom.z = Math.min(8, Math.max(1, next));
  if (zoom.z < 1.03) Object.assign(zoom, { z: 1, x: 0, y: 0 });
  else if (at) {
    // The point under the pointer stays where it is.
    zoom.x = at.x - (at.x - zoom.x) * zoom.z / before;
    zoom.y = at.y - (at.y - zoom.y) * zoom.z / before;
  }
  keepInside();
  move();
}

function keepInside() {
  const view = page.querySelector<HTMLElement>('.pv');
  if (!view || !picture) return;
  const limit = (inner: number, outer: number) => Math.max(0, (inner * zoom.z - outer) / 2);
  const x = limit(picture.offsetWidth, view.clientWidth), y = limit(picture.offsetHeight, view.clientHeight);
  zoom.x = Math.max(-x, Math.min(x, zoom.x));
  zoom.y = Math.max(-y, Math.min(y, zoom.y));
}

const actions: Record<string, (value: string) => unknown> = {
  async close() {
    if (full) return setFull(false);
    savePosition();
    sound('kapa');
    media?.pause();
    await frame.close();
  },
  play: () => toggle(),
  speed() {
    speed = SPEEDS[(SPEEDS.indexOf(speed) + 1) % SPEEDS.length];
    if (media) media.playbackRate = speed;
    sound('sec');
    render();
  },
  full: () => setFull(!full),
  copy: () => call('copy', { path: file.path }),
  default: () => call('make_default'),
  later: () => call('set', { key: 'defaultAsked', value: true }),
  zoom(value) { setZoom(+value ? zoom.z * (+value > 0 ? 1.5 : 1 / 1.5) : 1); sound('tik'); },
  async captions() {
    sound('sec');
    captions.on = !captions.on;
    render();
    if (!captions.on || captions.lines.length || captions.state === 'working') return;
    captions.state = 'working';
    render();
    const { path } = file;
    const lines = await call<Line[]>('write_captions', { path });
    if (file.path !== path) return;
    captions = { on: !!lines?.length, lines: lines ?? [], state: lines?.length ? '' : 'empty' };
    render();
  },
  async shrink() {
    shrink.open = !shrink.open;
    sound('sec');
    render();
    if (!shrink.open || shrink.plan) return;
    const { path } = file;
    const plan = await attempt<Plan>('plan', { path }).catch(() => null);
    if (file.path !== path) return;
    shrink.plan = plan;
    if (!plan) shrink.message = w('cannotShrink');
    render();
  },
  async run(level) {
    Object.assign(shrink, { running: 0, message: '' });
    render();
    try {
      const made = await attempt<Entry | null>('shrink', { path: file.path, level });
      shrink.running = null;
      if (made) return void call('open', { path: made.path });
      shrink.message = w('notSmaller');
    } catch (error) {
      console.error(error);
      Object.assign(shrink, { running: null, message: w('cannotShrink') });
    }
    render();
  },
};

page.addEventListener('click', event => {
  const button = (event.target as Element).closest<HTMLButtonElement>('[data-a]');
  if (button && !button.disabled) void actions[button.dataset.a!](button.dataset.v ?? '');
});
page.addEventListener('dblclick', event => { if ((event.target as Element).closest('.pv')) void setFull(!full); });
addEventListener('pointermove', wake);

page.addEventListener('pointerdown', event => {
  const target = event.target as Element, bar = target.closest<Element>('.sk');
  if (bar && media) {
    event.preventDefault();
    const to = (e: PointerEvent) => {
      const box = page.querySelector('.sk')!.getBoundingClientRect();
      seek((e.clientX - box.left) / box.width * length());
    };
    return follow(event, to);
  }
  if (picture && zoom.z > 1 && target.closest('.pv')) {
    const from = { x: event.clientX - zoom.x, y: event.clientY - zoom.y };
    follow(event, e => { zoom.x = e.clientX - from.x; zoom.y = e.clientY - from.y; keepInside(); move(); });
  }
});

function follow(event: PointerEvent, run: (e: PointerEvent) => void) {
  run(event);
  const end = () => { removeEventListener('pointermove', run); removeEventListener('pointerup', end); };
  addEventListener('pointermove', run);
  addEventListener('pointerup', end);
}

page.addEventListener('wheel', event => {
  const view = (event.target as Element).closest('.pv');
  if (!picture || !view) return;
  event.preventDefault();
  const box = view.getBoundingClientRect();
  setZoom(zoom.z * Math.exp(-event.deltaY / (event.ctrlKey ? 80 : 300)), { x: event.clientX - box.x - box.width / 2, y: event.clientY - box.y - box.height / 2 });
}, { passive: false });

addEventListener('keydown', event => {
  const key = event.key.toLowerCase();
  if (onWindows ? key === 'f11' : event.ctrlKey && event.metaKey && key === 'f') { event.preventDefault(); return void setFull(!full); }
  if (event.key === 'Escape' || (command(event) && key === 'w')) { event.preventDefault(); return void actions.close(''); }
  if (command(event) && key === 'q') return void call('quit');
  if (event.altKey || other(event) || ownsKey(event)) return;
  if (press(page, event.key, command(event))) return event.preventDefault();
  if (!media || command(event)) return;
  if (app.settings.digitSeek && /^[0-9]$/.test(event.key)) seek(length() * +event.key / 10);
  else if (event.key === 'ArrowRight' || event.key === 'ArrowLeft') {
    const way = event.key === 'ArrowRight' ? 1 : -1;
    if (event.shiftKey) media.pause();
    seek(media.currentTime + way * (event.shiftKey ? 1 / (file.frameRate || 30) : 5));
  } else if (event.key === 'ArrowUp' || event.key === 'ArrowDown') media.volume = Math.min(1, Math.max(0, media.volume + (event.key === 'ArrowUp' ? .1 : -.1)));
  else return;
  event.preventDefault();
  wake();
});

/** The position moves with the display, but only while something plays. */
function run() {
  move();
  if (media && !media.paused) requestAnimationFrame(run);
}

async function open(entry: Entry) {
  if (media) { savePosition(); media.pause(); media.removeAttribute('src'); media.load(); }
  file = entry;
  media = picture = null;
  problem = '';
  wave = [];
  captions = { on: false, lines: [], state: '' };
  shrink = { open: false, plan: null, running: null, message: '' };
  Object.assign(zoom, { z: 1, x: 0, y: 0 });
  document.title = entry.name;
  const source = convertFileSrc(entry.path);
  if (entry.media === 'picture') {
    picture = new Image();
    picture.alt = entry.name;
    picture.draggable = false;
    picture.onerror = () => { picture = null; problem = w('badPicture'); render(); };
    picture.src = source;
    return render();
  }
  const element = document.createElement('video');
  media = element;
  element.preload = 'auto';
  element.playsInline = true;
  element.src = source;
  element.preservesPitch = true;
  speed = app.settings.startSpeed;
  element.defaultPlaybackRate = element.playbackRate = speed;
  element.onplay = () => { render(); wake(); run(); };
  element.onpause = () => { render(); wake(); savePosition(); };
  element.onended = () => render();
  element.onseeked = move;
  element.onerror = () => { if (media === element) { problem = w('cannotPlay'); render(); } };
  element.onloadedmetadata = async () => {
    const at = await call<number>('position', { path: entry.path }) ?? 0;
    if (at > 0 && media === element) element.currentTime = at;
    move();
  };
  render();
  if (entry.media === 'sound') {
    wave = await call<number[]>('waveform', { path: entry.path, count: 110 }) ?? [];
    if (file === entry) render();
  }
}

export async function start() {
  const refresh = async () => { app = await call<Snapshot>('snapshot') ?? app; speak(app.tongue); };
  await refresh();
  on('changed', () => void refresh().then(() => file && render()));
  on('open', entry => void open(entry));
  on('progress', done => {
    if (shrink.running === null) return;
    shrink.running = done;
    const bar = page.querySelector<HTMLElement>('.meter i');
    if (bar) bar.style.width = `${done * 100}%`;
  });
  const entry = await call<Entry>('player_file');
  if (entry) await open(entry);
}
