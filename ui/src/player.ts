import { convertFileSrc } from '@tauri-apps/api/core';
import { getCurrentWindow } from '@tauri-apps/api/window';
import { attempt, call, on, type Entry, type Level, type Line, type Plan, type Snapshot } from './api';
import { command, draw, escape, hint, keyed, other, ownsKey, press, sound } from './dom';
import { icon, logo, type Icon } from './icons';
import { clock, onWindows, size, speak, speedName, w } from './words';

const SPEEDS = [1, 1.25, 1.5, 2, .5];
const LEVELS: Level[] = ['same', 'close', 'share'];
const own = getCurrentWindow();
const page = document.getElementById('page')!;

let app: Snapshot;
let file: Entry;
/** One element for the whole life of a file, so that drawing never interrupts it. */
let media: HTMLVideoElement | null = null;
let picture: HTMLImageElement | null = null;
let full = false;
let speed = 1;
/** They stay for the next file. */
let volume = 1, muted = false;
let wave: number[] = [];
let captions: { on: boolean; lines: Line[]; state: '' | 'working' | 'empty' } = { on: false, lines: [], state: '' };
let shrink: { open: boolean; plan: Plan | null; running: number | null; message: string } = { open: false, plan: null, running: null, message: '' };
let problem = '';
const zoom = { z: 1, x: 0, y: 0 };

const length = () => media && Number.isFinite(media.duration) ? media.duration : file.seconds;

function render() {
  const { media: kind } = file, still = kind === 'picture', on = !!media && !media.paused;
  // The view stays in the page. A video that is taken out and put back stutters, and the
  // second click of a double click would land on something new.
  if (!page.firstElementChild) page.innerHTML = '<div class="mw" role="dialog"><div class="mh" data-tauri-drag-region></div><div class="pv"><div class="over"></div><div class="cap" hidden></div><div class="hop" aria-hidden="true"></div></div><div class="alt"></div></div>';
  const [frame, head, view, over, controls] = ['.mw', '.mh', '.pv', '.over', '.alt'].map(name => page.querySelector<HTMLElement>(name)!);
  frame.classList.toggle('full', full);
  frame.setAttribute('aria-label', file.name);
  draw(head, `${logo()}<b>${escape(file.name)}</b><span class="iz">${still && file.width ? `${file.width} × ${file.height}` : 'Boncuk'}</span><button class="ib" data-a="close" aria-label="${w('close')}">${icon('close')}</button>`);
  over.innerHTML = problem ? `<p class="sb" role="alert">${problem}</p>` : kind === 'sound' ? waveform() : '';
  const small = (a: string, name: Icon, label: string, more = '') => `<button class="pl yu" data-a="${a}" ${more} aria-label="${label}" title="${label}">${icon(name)}</button>`;
  const quiet = muted || !volume;
  draw(controls, `${still ? '' : `<div class="line"><svg class="sk" viewBox="0 0 100 34" preserveAspectRatio="none" role="slider" tabindex="0" aria-label="${w('position')}" aria-valuemin="0" aria-valuemax="100"><rect y="14" width="100" height="6" rx="1" fill="var(--hair)"/><rect class="done" y="14" width="0" height="6" rx="1" fill="var(--dolu)"/>${
      app.settings.digitSeek ? Array.from({ length: 9 }, (_, i) => `<rect x="${(i + 1) * 10 - .12}" y="24" width=".24" height="4" fill="var(--mut)"/>`).join('') : ''}</svg><i class="tip" hidden></i></div>`}
    <div class="ct">${still
      ? `${small('beside', 'left', w('pictureBack'), 'data-v="back"')}${small('beside', 'right', w('pictureOn'), 'data-v="on"')}<button class="pl yu" data-a="zoom" data-v="-1" aria-label="${w('zoomOut')}">${icon('minus')}</button><button class="pl pct" data-a="zoom" data-v="0" aria-label="${w('zoomFit')}">%${Math.round(zoom.z * 100)}</button><button class="pl yu" data-a="zoom" data-v="1" aria-label="${w('zoomIn')}">${icon('plus')}</button><span class="bo"></span>`
      : `<button class="pl d pb" data-a="play" ${keyed(' ')} aria-label="${w(on ? 'pause' : 'play')}">${icon(on ? 'pause' : 'play')}</button>${small('hop', 'back10', w('keysBack'), 'data-v="-10"')}${small('hop', 'on10', w('skipOn'), 'data-v="10"')}<span class="tn"></span><span class="bo"></span>
        ${small('mute', quiet ? 'mute' : 'sound', w(quiet ? 'unmute' : 'mute'))}<input class="vol" type="range" min="0" max="100" value="${quiet ? 0 : Math.round(volume * 100)}" aria-label="${w('volume')}"><button class="pl" data-a="speed" aria-label="${w('speed')}" title="${w('speed')}">${speedName(speed)}</button>`}
      ${app.captions && !still ? `<button class="pl" data-a="captions" aria-pressed="${captions.on}" title="${w('captions')}">${icon('captions')}${captions.state ? w(captions.state === 'working' ? 'writingCaptions' : 'noSpeech') : `<span class="tx">${w('captions')}</span>`}</button>` : ''}
      <button class="pl" data-a="shrink" aria-expanded="${shrink.open}" title="${w('shrink')}">${icon('shrink')}<span class="tx">${w('shrink')}</span></button>
      <button class="pl" data-a="copy" ${keyed('⌘+c')} title="${w('copy')}">${icon('copy')}<span class="tx">${w('copy')} ${hint('⌘+c')}</span></button>
      ${kind === 'sound' ? '' : small('full', full ? 'unfull' : 'full', w(full ? 'leaveFullscreen' : 'fullscreen'))}</div>
    ${shrink.open ? shrinkCard() : ''}${asks() ? `<div class="asks"><span>${w(still ? 'pictureAsk' : 'defaultAsk')}</span><button class="pl" data-a="later">${w('notNow')}</button><button class="pl d" data-a="default">${w('defaultMake')}</button></div>` : ''}`);
  const shown = picture ?? (kind === 'video' ? media : null);
  view.querySelectorAll(':scope > :is(img, video)').forEach(old => { if (old !== shown) old.remove(); });
  if (shown && shown.parentElement !== view) view.prepend(shown);
  move();
}

/** Asked once for sound and video, and once for pictures. */
const asks = () => !full && (file.media === 'picture' ? !app.settings.picturesAsked && !app.opensPictures : !app.settings.defaultAsked && !app.isDefault);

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
  tell(icon(media.paused ? 'play' : 'pause'), 0);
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
  render();
  await call('full_screen', { on });
  keepInside();
  move();
  wake();
}

/** Tells for a moment what a click or a key did, in the picture itself. */
function tell(html: string, side: number) {
  const said = page.querySelector<HTMLElement>('.hop');
  if (!said) return;
  said.innerHTML = html;
  said.className = `hop ${side < 0 ? 'left' : side > 0 ? 'right' : 'mid'}`;
  // Reading the size starts the movement again.
  void said.offsetWidth;
  said.classList.add('go');
}

let hopped = { at: 0, by: 0 };
/** Jumps, and counts together what is asked for quickly: 10, 20, 30. */
function hop(by: number) {
  if (!media) return;
  const now = performance.now();
  hopped = { at: now, by: now - hopped.at < 800 && Math.sign(by) === Math.sign(hopped.by) ? hopped.by + by : by };
  seek(media.currentTime + by);
  const seconds = Math.abs(hopped.by);
  tell(by < 0 ? `${icon('back')}<b>${seconds}</b>` : `<b>${seconds}</b>${icon('back')}`, by);
  wake();
}

/** The next picture of the folder, or the one before. A little nudge says there is none. */
async function beside(back: boolean) {
  const { path } = file;
  if (await call<boolean>('beside', { path, back }) || file.path !== path) return;
  picture?.animate([{ translate: '0' }, { translate: `${back ? 10 : -10}px` }, { translate: '0' }], { duration: 220, easing: 'ease-out' });
}

function setVolume(next: number, silent = false) {
  volume = Math.min(1, Math.max(0, next));
  muted = silent;
  if (media) { media.volume = volume; media.muted = muted; }
}

/** A click plays or pauses. Two clicks jump at the sides and fill the screen in the
 *  middle, so the first one waits a moment for a second. */
let waiting = 0, acted = false;
function clicked(event: MouseEvent, view: Element) {
  if (!media || problem) return;
  const box = view.getBoundingClientRect(), part = (event.clientX - box.left) / box.width, side = part < 1 / 3 ? -1 : part > 2 / 3 ? 1 : 0;
  if (side && side === Math.sign(hopped.by) && performance.now() - hopped.at < 700) return hop(side * 10);
  if (event.detail % 2) {
    acted = false;
    clearTimeout(waiting);
    waiting = setTimeout(() => { acted = true; void toggle(); }, 230);
    return;
  }
  clearTimeout(waiting);
  // A slow second click comes after the first one already did its work.
  if (acted) void toggle();
  acted = false;
  if (side) hop(side * 10);
  else void setFull(!full);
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
    await own.close();
  },
  play: () => toggle(),
  speed() {
    speed = SPEEDS[(SPEEDS.indexOf(speed) + 1) % SPEEDS.length];
    if (media) media.playbackRate = speed;
    sound('sec');
    render();
  },
  full: () => setFull(!full),
  hop: value => hop(+value),
  mute() { setVolume(volume || 1, !!volume && !muted); render(); },
  copy: () => call('copy', { path: file.path }),
  default: () => call('make_default', { pictures: file.media === 'picture' }),
  later: () => call('set', { key: file.media === 'picture' ? 'picturesAsked' : 'defaultAsked', value: true }),
  beside: value => beside(value === 'back'),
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
  if (button) { if (!button.disabled) void actions[button.dataset.a!](button.dataset.v ?? ''); return; }
  const view = (event.target as Element).closest('.pv');
  if (view) clicked(event, view);
});
page.addEventListener('input', event => {
  const slider = event.target as HTMLInputElement;
  if (!slider.matches('.vol')) return;
  setVolume(+slider.value / 100);
  page.querySelector('[data-a=mute]')!.innerHTML = icon(volume ? 'sound' : 'mute');
});
// The keys belong to the video again once the slider is let go.
page.addEventListener('change', event => { if ((event.target as Element).matches('.vol')) (event.target as HTMLElement).blur(); });
/** The time under the pointer, on the line. */
page.addEventListener('pointermove', event => {
  const tip = page.querySelector<HTMLElement>('.tip'), line = (event.target as Element).closest?.('.line');
  if (!tip) return;
  tip.hidden = !line;
  if (!line) return;
  const box = line.querySelector('.sk')!.getBoundingClientRect(), part = Math.min(1, Math.max(0, (event.clientX - box.left) / box.width));
  tip.textContent = clock(part * length());
  tip.style.left = `${Math.max(22, Math.min(box.width - 22, part * box.width))}px`;
});
page.addEventListener('dblclick', event => { if (picture && (event.target as Element).closest('.pv')) void setFull(!full); });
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
  if (key === 'f' && !command(event) && file.media !== 'sound') { event.preventDefault(); return void setFull(!full); }
  if (picture && !command(event)) {
    if (key === 'arrowright' || key === 'arrowleft') void beside(key === 'arrowleft');
    else if (key === '+' || key === '=') setZoom(zoom.z * 1.5);
    else if (key === '-') setZoom(zoom.z / 1.5);
    else if (key === '0') setZoom(1);
    else return;
    return event.preventDefault();
  }
  if (!media || command(event)) return;
  if (app.settings.digitSeek && /^[0-9]$/.test(event.key)) seek(length() * +event.key / 10);
  else if (event.key === 'ArrowRight' || event.key === 'ArrowLeft') {
    const way = event.key === 'ArrowRight' ? 1 : -1;
    if (event.shiftKey) media.pause();
    if (event.shiftKey) seek(media.currentTime + way / (file.frameRate || 30));
    else hop(way * 5);
  } else if (event.key === 'ArrowUp' || event.key === 'ArrowDown') {
    setVolume((muted ? 0 : volume) + (event.key === 'ArrowUp' ? .1 : -.1));
    render();
    tell(`${icon(volume ? 'sound' : 'mute')}<b>${Math.round(volume * 100)}</b>`, 0);
  } else if (key === 'j' || key === 'l') hop(key === 'j' ? -10 : 10);
  else if (key === 'k') void toggle();
  else if (key === 'm') void actions.mute('');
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
  element.volume = volume;
  element.muted = muted;
  speed = app.settings.startSpeed;
  element.defaultPlaybackRate = element.playbackRate = speed;
  element.onplay = () => { render(); wake(); run(); };
  element.onpause = () => { render(); wake(); savePosition(); };
  element.onended = () => { render(); wake(); };
  element.onseeked = move;
  element.onerror = () => { if (media === element) { problem = w('cannotPlay'); render(); } };
  element.onloadedmetadata = async () => {
    const at = await call<number>('position', { path: entry.path }) ?? 0;
    if (media !== element) return;
    if (at > 0) element.currentTime = at;
    move();
    // Opening a file is asking for it. If the page may not start by itself, the button is there.
    void element.play().catch(() => {});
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
