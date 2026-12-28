import { call, on, thumbnail, type Area, type Entry, type Keys, type Kind, type Pane, type Place, type Resolution, type Section, type Snapshot } from './api';
import { command, draw, escape, hint, keyed, keyNames, other, ownsKey, press, sound } from './dom';
import { coffee, eye, icon, logo, type Eye, type Icon } from './icons';
import { complete, permit, permits, unasked } from './permits';
import { hintPill, noHint, queueActions, queueCard, setUpQueue, working } from './queue';
import { awaitsFile, hover, renderActions, renderPage, setUp, take as takeFile } from './render';
import { clock, decimal, isWord, LANGUAGES, lower, size, speak, w, type Word } from './words';

/** Bars of the waveform for each second. The same number is in the core. */
const RATE = 12;
/** Ten seconds, for the button that goes back. */
const BACK = 10 * RATE;
/** A short take does not fill the whole width. */
const LEAST = 72;

type Tab = 'screen' | 'voice' | 'library' | 'render' | 'clipboard';
type Mode = 'end' | 'over' | 'again';

const page = document.getElementById('page')!;
let app: Snapshot;
let tab: Tab = 'screen';
let list: Entry[] = [];
let started = 0;
let story: number | null = null;
/** The questions of macOS come one after the other. */
let askingAll = false;
/** The person was asked for the screen in this run. It works only after a restart. */
let askedScreen = false;
let note = '';
/** What the bead counts now. */
let count = 0;
let noteTimer = 0;

/** The voice take as it is drawn. The real one is in the app. */
const take = {
  bars: [] as number[],
  head: 0,
  selection: null as [number, number] | null,
  mode: 'end' as Mode,
  /** The part that was changed last, and what to say about it. */
  fresh: null as [number, number] | null,
  message: '',
  playing: 0,
};

const TOGGLES: [name: 'useMicrophone' | 'useMacSound' | 'useCamera' | 'usePicture', icon: Icon, word: Word, key: keyof Keys][] = [
  ['useMicrophone', 'microphone', 'microphone', 'microphone'],
  ['useMacSound', 'sound', 'macSound', 'macSound'],
  ['useCamera', 'camera', 'camera', 'camera'],
  ['usePicture', 'picture', 'picture', 'picture'],
];

const phase = () => app.phase.name;
const busy = (kind: Kind) => app.phase.kind === kind && phase() !== 'idle' && phase() !== 'confirming';
const live = (kind: Kind) => app.phase.kind === kind && (phase() === 'recording' || phase() === 'paused');
const asking = (kind: Kind) => app.phase.kind === kind && phase() === 'confirming';

// Pages

const eyeButton = (action: string, label: string, state: Eye) =>
  `<button class="eye" data-a="${action}" ${keyed(app.settings.keys.record)} aria-label="${label}">${eye(state, count)}</button>`;
const cancelButton = () => `<button class="pl" data-a="cancel" ${keyed('Escape')}>${w('cancel')} ${hint('Escape')}</button>`;
const startButton = () => `<button class="pl d" data-a="confirm" ${keyed('Enter')}>${w('start')} ${hint('Enter')}</button>`;

const nav = (off = false) => `<div class="nv"${off ? ' inert style="opacity:.4"' : ''}><div class="sr gl" data-glass role="group"><i class="on"></i>${
  (['screen', 'voice', 'library', 'render', 'clipboard'] as const).map((t, i) =>
    `<button data-a="tab" data-v="${t}" ${keyed(`⌘+${i + 1}`)} aria-pressed="${tab === t}">${w(t)}</button>`).join('')
}</div><div class="sr one gl" data-glass><button data-a="settings" ${keyed('⌘+,')} aria-label="${w('settings')}">${icon('settings')}</button></div></div>`;

/** The settings that belong to each tab. */
const SETTINGS: Record<Tab, [section: Section, word: Word]> = {
  screen: ['screenSettings', 'toScreenSettings'], voice: ['voiceSettings', 'toVoiceSettings'], library: ['general', 'toLibrarySettings'], render: ['general', 'toLibrarySettings'], clipboard: ['clipboard', 'toClipboardSettings'],
};

const footer = (): string => phase() === 'confirming' ? '' :
  `<div class="fo"><button data-a="settings" data-v="${SETTINGS[tab][0]}">${icon('settings')}${w(SETTINGS[tab][1])}</button><button data-a="coffee">${coffee}${w('coffee')}</button><button data-a="link" data-v="author">Ramazan Doğan</button></div>${newer()}`;

/** A newer Boncuk, for whoever does not want it to come by itself. It stays until it is in. */
function newer() {
  const { update } = app;
  if (!update || (app.settings.autoUpdate && update.loading === null)) return '';
  return `<div class="up" role="status"><span>${update.loading === null ? w('updateReady', update.version) : w('updateLoading', `${update.loading}`)}</span>${
    update.loading === null ? `<button class="pl d" data-a="update">${w('updateNow')}</button>` : `<i class="meter"><i style="width:${update.loading}%"></i></i>`}</div>`;
}

const card = (content: string, name = '') => `${nav()}<div class="p gl sb2 ${name}" data-glass>${content}${footer()}</div>`;

/** Something that Boncuk has to say, under the panel. */
const news = () => phase() !== 'idle' || !app.news ? '' :
  `<div class="news said gl" data-glass role="status">${logo()}<span><b>${escape(app.news.title)}</b><small>${escape(app.news.text)}</small></span>${
    app.news.link ? `<button class="pl d" data-a="readNews">${w('newsMore')}</button>` : ''}<button class="ib" data-a="seenNews" aria-label="${w('close')}">${icon('close')}</button></div>`;

/** `ctrl+alt+KeyV`, one cap for each key. */
const caps = (keys: string) => keyNames(keys).map(k => `<kbd>${k}</kbd>`).join('');

/** What the clipboard is and how it opens. It has a window of its own. */
function clipboardPage() {
  const on = app.settings.clipboard;
  return card(`<button class="eye orb" data-a="${on ? 'clips' : 'clipsOn'}" ${keyed('Enter')} aria-label="${w(on ? 'clipsOpen' : 'turnOn')}">${icon('clipboard')}</button>
    <div class="cp">${w('clipsTitle')}</div><div class="sb">${w(on ? 'clipsHow' : 'clipsOffText')}</div>
    <div class="iki" style="grid-template-columns:${on ? 'auto ' : ''}1fr">${on ? `<div class="caps" aria-label="${w('keysClipboard')}">${caps(app.settings.clipboardShortcut)}</div>` : ''}<button class="pl d" data-a="${on ? 'clips' : 'clipsOn'}">${w(on ? 'clipsOpen' : 'turnOn')} ${hint('Enter')}</button></div>`);
}

function summary() {
  const used = TOGGLES.filter(t => app.settings[t[0]]).map(t => w(t[2]));
  if (!used.length) return w('allOff');
  return `${used.map((name, i) => i && name !== w('macSound') ? lower(name) : name).join(', ')} ${w('on')}`;
}

function screenPage() {
  if (busy('screen') && phase() === 'starting') return startingPage();
  if (busy('screen')) return phase() === 'recording' || phase() === 'paused' ? recordingBar() : waiting(phase() === 'finishing');
  const ask = asking('screen');
  const areas: [Area, Word][] = [['display', 'display'], ['window', 'window'], ['region', 'region']];
  const sizes: [Resolution, string][] = [['full', w('full')], ['p1440', '1440p'], ['p1080', '1080p'], ['p720', '720p']];
  return card(`${eyeButton(ask ? 'confirm' : 'ask', ask ? w('start') : w('recordScreen'), ask ? 'ask' : 'calm')}
    <div class="cp">${ask ? w('startScreen') : `${w('recordScreen')} ${hint(app.settings.keys.record)}`}</div>${ask
      ? `<div class="sb">${summary()}</div><div class="seg" role="group" aria-label="${w('area')}">${areas.map(([area, word]) =>
        `<button data-a="area" data-v="${area}" aria-pressed="${app.settings.area === area}">${w(word)}</button>`).join('')
      }</div><div class="seg four" role="group" aria-label="${w('resolution')}">${sizes.map(([size, name]) =>
        `<button data-a="resolution" data-v="${size}" aria-pressed="${app.settings.resolution === size}">${name}</button>`).join('')
      }</div><div class="iki">${cancelButton()}${startButton()}</div>`
      : `<div class="tg">${TOGGLES.map(([name, sign, word, key]) =>
        `<button class="tb" data-a="switch" data-v="${name}" ${keyed(app.settings.keys[key])} aria-pressed="${app.settings[name]}"><span>${icon(sign)}</span>${w(word)}${hint(app.settings.keys[key])}</button>`).join('')
      }</div>`}`, ask ? 'asks' : '');
}

/** Counting down, or choosing on the screen. The eye and Esc go back. */
const startingPage = () => card(`${eyeButton('cancel', w('cancel'), 'count')}<div class="cp" role="status">${count || app.settings.countdown === 0 ? w('starting') : w('choosing')}</div>
  <div class="iki" style="grid-template-columns:1fr">${cancelButton()}</div>`);

const waiting = (finishing: boolean) =>
  card(finishing ? `<div class="busy" role="status"><i class="spin"></i>${w('finishing')}</div>` : `<div class="busy"><i class="spin"></i></div>`);

function recordingBar() {
  const paused = phase() === 'paused';
  return `<div class="bar gl${paused ? ' dr2' : ''}" data-glass>${eyeButton('stop', w('endScreen'), 'live')}
    <div class="tm"><span data-t>${clock(seconds())}</span> ${hint(app.settings.keys.record)}</div>
    <button class="ib" data-a="pause" ${keyed(app.settings.keys.pause)} aria-label="${paused ? w('resume') : w('pause')}" style="color:var(--ink)">${icon(paused ? 'play' : 'pause')}${hint(app.settings.keys.pause)}</button>${
    TOGGLES.map(([name, sign, word, key]) =>
      `<button class="ib" data-a="switch" data-v="${name}" ${keyed(app.settings.keys[key])} aria-pressed="${app.settings[name]}" aria-label="${w(word)}">${icon(sign, !app.settings[name])}${hint(app.settings.keys[key])}</button>`).join('')
  }</div>`;
}

const microphoneName = () => escape(app.microphone?.name ?? w('noMicrophone'));

function voicePage() {
  const ask = asking('voice'), speaking = live('voice'), working = busy('voice') && !speaking;
  if (!app.voice) {
    if (working) return startingPage();
    return card(`${eyeButton(ask ? 'confirm' : 'ask', ask ? w('start') : w('recordVoice'), ask ? 'ask' : 'calm')}
      <div class="cp">${ask ? w('startVoice') : `${w('recordVoice')} ${hint(app.settings.keys.record)}`}</div>${ask
        ? `<div class="sb">${microphoneName()}</div><div class="iki">${cancelButton()}${startButton()}</div>`
        : `<div class="lv" aria-hidden="true" style="margin:auto auto 6px">${'<i style="height:3px"></i>'.repeat(14)}</div><div class="sb">${microphoneName()}</div>`}`);
  }
  const counting = phase() === 'starting';
  const { bars, head, selection } = take, n = bars.length, atEnd = head >= n;
  const place = 100 / Math.max(n, LEAST);
  const title = counting ? w('starting') : speaking ? w(take.mode === 'end' ? 'recording' : take.mode === 'again' ? 'sayingAgain' : 'recordingOver')
    : ask ? w(selection ? 'askAgain' : atEnd ? 'askContinue' : 'askOver')
      : selection ? w('selected', decimal((selection[1] - selection[0]) / RATE))
        : w(!n ? 'recordVoice' : atEnd ? 'goOn' : 'recordOver');
  const below = speaking ? w('touchToStop') : ask ? (selection || !atEnd ? w('willReplace') : microphoneName())
    : counting ? '' : w(!n ? 'nothingLeft' : atEnd ? 'dragToSelect' : 'replacesAsYouSpeak');
  const off = speaking || working || !n ? 'disabled' : '';
  return `${nav(speaking || working)}<div class="p gl" data-glass><div class="uc">${ask || counting ? cancelButton()
    : `<button class="pl sd" data-a="listen" ${keyed(app.settings.keys.listen)} ${off}>${take.playing ? w('quiet') : w('listen')} ${hint(app.settings.keys.listen)}</button>`}
    ${eyeButton(counting ? 'cancel' : speaking ? 'stop' : ask ? 'confirm' : 'ask', speaking ? w('stop') : title, counting ? 'count' : speaking ? 'live' : ask ? 'ask' : 'calm')}
    ${ask ? startButton() : `<button class="pl d sd" data-a="done" ${keyed('Enter')} ${working || !n ? 'disabled' : ''}>${w('done')} ${hint('Enter')}</button>`}</div>
    <div class="cp">${title}${ask || selection || speaking || counting ? '' : ` ${hint(app.settings.keys.record)}`}</div>
    <div class="ara">${selection && phase() === 'idle'
      ? `<div class="pop gl" style="left:${Math.min(59, Math.max(41, (selection[0] + selection[1]) / 2 * place))}%"><button data-a="ask" ${keyed(app.settings.keys.record)}>${icon('microphone')}${w('sayAgain')} ${hint(app.settings.keys.record)}</button><button class="rd" data-a="cut" ${keyed('Backspace')}>${icon('trash')}${w('throwAway')} ${hint('Backspace')}</button></div>`
      : `<div class="sb">${below}</div>`}</div>
    <div class="wv">${wave()}</div>
    <div class="ln">${app.voice.canUndo && take.message && !speaking
      ? `<span role="status">${take.message}</span><button data-a="undo" ${keyed(app.settings.keys.undo)}>${w('undo')} ${hint(app.settings.keys.undo)}</button>`
      : `<span data-t>${clock(head / RATE)}</span>${app.voice.canUndo && !speaking ? `<button data-a="undo" ${keyed(app.settings.keys.undo)}>${w('undo')} ${hint(app.settings.keys.undo)}</button>` : ''}<span data-t>${clock(n / RATE)}</span>`}</div>
    <div class="iki go"><button class="pl" data-a="back" ${keyed(app.settings.keys.back)} ${ask || working || !head ? 'disabled' : ''}>${icon('back')}${w('tenBack')} ${hint(app.settings.keys.back)}</button>
      <button class="pl" data-a="flip" ${keyed(app.settings.keys.pause)} ${ask || working ? 'disabled' : ''}>${icon(speaking ? 'pause' : 'microphone')}${w(speaking ? 'pause' : 'goOnShort')} ${hint(app.settings.keys.pause)}</button></div>${speaking || working ? '' : footer()}</div>`;
}

/** Only what moves while speaking or listening. The buttons stay as they are. */
function follow() {
  const box = page.querySelector('.wv'), times = page.querySelectorAll('.ln [data-t]');
  if (!box || times.length < 2 || take.head < 2) return render();
  box.innerHTML = wave();
  times[0].textContent = clock(take.head / RATE);
  times[1].textContent = clock(take.bars.length / RATE);
}

function wave() {
  const { bars, head, selection, fresh } = take, n = Math.max(bars.length, LEAST);
  const step = 310 / n, shown = Math.min(n, 78), out: string[] = [];
  for (let j = 0; j < shown; j++) {
    const i = Math.floor(j * n / shown);
    if (i >= bars.length) break;
    // The loudest of the bars that share this place, so that nothing disappears.
    const value = Math.min(1, Math.max(.05, ...bars.slice(i, Math.floor((j + 1) * n / shown) || i + 1)) ** .6);
    const chosen = selection && i >= selection[0] && i < selection[1], changed = fresh && i >= fresh[0] && i < fresh[1];
    out.push(`<rect x="${(j * 310 / shown + 1).toFixed(1)}" y="${(48 - value * 36).toFixed(1)}" width="2.3" height="${(value * 72).toFixed(1)}" rx="1.15" fill="${chosen ? 'var(--shu)' : changed ? 'var(--mavi)' : 'var(--ink)'}" opacity="${chosen || changed || i < head || selection ? 1 : .3}"/>`);
  }
  const x = Math.min(308, head * step);
  return `<svg viewBox="0 0 310 96" preserveAspectRatio="none" role="img" aria-label="${w('waveform', decimal(bars.length / RATE))}">${selection
    ? `<rect x="${selection[0] * step}" width="${(selection[1] - selection[0]) * step}" height="96" rx="6" fill="var(--shu)" opacity=".14"/>` : ''}${out.join('')}${selection
    ? `<path d="M${selection[0] * step + 1} 8V88M${selection[1] * step - 1} 8V88" stroke="var(--shu)" stroke-width="2.5" stroke-linecap="round"/>`
    : `<path d="M${x + 1} 6V90" stroke="var(--shu)" stroke-width="2" stroke-linecap="round"/><circle cx="${x + 1}" cy="7" r="4.5" fill="var(--shu)"/>`}</svg>`;
}

const thumbs = new Map<string, string>();
const soundThumb = `<svg class="th" viewBox="0 0 64 42" aria-hidden="true"><path fill="#1238b0" d="M0 0H64V42H0z"/>${
  [8, 18, 26, 14, 22, 30, 12, 20, 9].map((h, i) => `<rect x="${9 + i * 5.3}" y="${21 - h / 2}" width="2.6" height="${h}" rx="1.3" fill="#fff"/>`).join('')}</svg>`;

function thumb(entry: Entry) {
  if (entry.media === 'sound') return soundThumb;
  const known = thumbs.get(entry.path);
  if (known) return `<img class="th" src="${known}" alt="">`;
  if (known === undefined) {
    thumbs.set(entry.path, '');
    void thumbnail(entry.path).then(url => {
      if (!url) return;
      thumbs.set(entry.path, url);
      if (tab === 'library' || tab === 'render') render();
    });
  }
  return `<span class="th">${icon(entry.media === 'picture' ? 'picture' : 'screen')}</span>`;
}

const libraryPage = () => card(`${list.length ? `<div class="li" data-scroll>${list.map(e => {
  const name = escape(e.name), path = escape(e.path);
  const about = e.media === 'picture' ? `${e.width} × ${e.height}` : clock(e.seconds);
  return `<div class="it"><button data-a="open" data-v="${path}">${thumb(e)}<span><b>${name}</b><small>${about}, ${size(e.bytes)}</small></span></button><button class="ib" data-a="reveal" data-v="${path}" title="${w('reveal')}" aria-label="${name}: ${lower(w('reveal'))}">${icon('folder')}</button><button class="ib" data-a="remove" data-v="${path}" aria-label="${name}: ${lower(w('remove'))}">${icon('trash')}</button></div>`;
}).join('')}</div>` : `<div class="sb" style="margin:auto">${w('empty')}</div>`}<button class="dr" data-a="choose">${w('openOther')}</button>`);

/** Steps of the first start: the language, the permissions, what Boncuk does by itself, what
 *  it is, two to read, and where to hang the bead. */
const TONGUE = 0, PERMITS = 1, SETUP = 2, INTRO = 3, HANG = 6;

/** The Mac's language is chosen already, or English when Boncuk does not speak it. */
const tonguePage = () => `<div class="story gl" data-glass><h2>${w('language')}</h2><div class="tongues" role="group" aria-label="${w('language')}">${LANGUAGES.map(([code, name]) =>
  `<button data-a="tongue" data-v="${code}" lang="${code}" aria-pressed="${code === app.tongue}">${name}</button>`).join('')}</div>
  <div class="pr"><button class="pl d" data-a="story" data-v="${PERMITS}" ${keyed('Enter')}>${w('next')}</button></div>${dots(TONGUE)}</div>`;

/** One button asks for everything, one question after the other. People who had Boncuk
 *  when it asked for fewer see this once, on its own. */
function permitsPage(alone: boolean) {
  const again = askedScreen && app.permissions.screen !== 'granted', left = unasked(app).filter(name => !(name === 'screen' && askedScreen));
  const next = (main: boolean, word: Word) => `<button class="pl${main ? ' d' : ''}" data-a="permitted" ${main ? keyed('Enter') : ''}>${w(word)}</button>`;
  return `<div class="story gl" data-glass><h2>${w('permitTitle')}</h2><p>${w('permitText')}</p><div class="permits">${permits(app)}</div>${
    again ? `<p style="font-size:14px">${w('permitRestart')}</p>` : ''}<div class="pr">${
    left.length ? `${next(false, 'later')}<button class="pl d" data-a="permitAll" ${keyed('Enter')} ${askingAll ? 'disabled' : ''}>${w('permitAll')}</button>`
      : again ? `${next(false, 'later')}<button class="pl d" data-a="restart" ${keyed('Enter')}>${w('restart')}</button>`
        : next(true, complete(app) ? alone ? 'done' : 'next' : 'later')}</div>${alone ? '' : dots(PERMITS)}</div>`;
}

/** What Boncuk does by itself. People who had it before see this once, on its own. */
function setupPage(alone: boolean) {
  return `<div class="story gl" data-glass><h2>${w('setupTitle')}</h2><p>${w('setupText')}</p><div class="permits">${alone && app.permissions.notifications !== 'granted' ? permits(app, 'notifications') : ''}
    <div class="st permit"><span class="ic">${icon('play')}</span><span>${w('defaultOpen')}<small>${w('defaultNote')}</small></span>${app.isDefault ? `<span class="ok">${icon('check')}</span>` : `<button class="pl d" data-a="makeDefault">${w('defaultMake')}</button>`}</div>
    <button class="st permit" role="switch" aria-checked="${app.settings.openAtLogin}" data-a="flipLogin"><span class="ic">${icon('general')}</span><span>${w('openAtLogin')}</span><i class="sw"></i></button></div>
    <div class="pr"><button class="pl d" data-a="setUp" ${keyed('Enter')}>${w(alone ? 'done' : 'next')}</button></div>${alone ? '' : dots(SETUP)}</div>`;
}

/** What Boncuk is for, in three lines. */
const JOBS: [Icon, Word, Word][] = [['screen', 'screen', 'introScreen'], ['microphone', 'voice', 'introVoice'], ['clipboard', 'clipboard', 'introClips']];

const dots = (step: number) => `<div class="dt" aria-hidden="true">${Array.from({ length: HANG + 1 }, (_, i) => `<i class="${i === step ? 'a' : ''}"></i>`).join('')}</div>`;

function storyPage(step: number) {
  if (step === TONGUE) return tonguePage();
  if (step === PERMITS) return permitsPage(false);
  if (step === SETUP) return setupPage(false);
  const [title, text] = ([['introTitle', 'introText'], ['story2', 'story2Text'], ['story3', 'story3Text'], ['story4', 'story4Text']] as const)[step - INTRO];
  return `<div class="story gl" data-glass><h2>${w(title)}</h2><p>${w(text)}</p>${step !== INTRO ? '' : `<div class="three">${JOBS.map(([sign, name, what]) =>
    `<div><span class="orb">${icon(sign)}</span><b>${w(name)}</b><small>${w(what)}</small></div>`).join('')}</div>`}<div class="pr">${step < HANG
    ? `<button class="pl" data-a="story" data-v="${HANG}">${w('skip')}</button><button class="pl d" data-a="story" data-v="${step + 1}" ${keyed('Enter')}>${w('next')}</button>`
    : `<button class="pl" data-a="hang" data-v="left">${w('toLeft')}</button>${app.notch ? `<button class="pl d" data-a="hang" data-v="notch">${w('toNotch')}</button>` : ''}<button class="pl${app.notch ? '' : ' d'}" data-a="hang" data-v="right">${w('toRight')}</button>`}</div>
    ${dots(step)}${step !== INTRO ? '' : `<p style="font-size:14px;margin-top:14px">${w('storyHint')}</p>`}</div>`;
}

/** An older Boncuk did not count and did not update by itself, so its people are told. */
const asksSetup = () => !app.settings.setupSeen && phase() === 'idle';
const asksPermits = () => app.asksPermits && phase() === 'idle';

// Drawing

/** A button that is replaced between press and release never gets its click. So nothing
 *  is drawn while one is held. */
let held = false, late = false;
addEventListener('pointerdown', event => { held = !!(event.target as Element).closest?.('button'); }, true);
for (const name of ['pointerup', 'pointercancel', 'blur'] as const) addEventListener(name, () => {
  held = false;
  // The click comes right after this, and must find its button.
  if (late) setTimeout(render);
}, true);

function render() {
  if (held) { late = true; return; }
  late = false;
  // A screen recording has the whole panel, whichever tab was open.
  if (busy('screen')) tab = 'screen';
  if (busy('voice')) tab = 'voice';
  // After a recording the panel makes way, and only a small message stays.
  if (app.hint && story === null) {
    draw(page, hintPill(app));
    shown = null;
    return measure();
  }
  noHint();
  const content = story !== null ? storyPage(story) : asksSetup() ? setupPage(true) : asksPermits() ? permitsPage(true) : `<div class="main" role="group" aria-label="Boncuk">${{ screen: screenPage, voice: voicePage, library: libraryPage, render: () => card(renderPage(app, list), 'rn'), clipboard: clipboardPage }[tab]()}</div>`;
  draw(page, content + (story === null && !asksSetup() && !asksPermits() ? (['idle', 'confirming'].includes(phase()) ? queueCard(app, tab === 'render') : '') + news() : '') + (note ? `<div class="note gl" data-glass role="status">${note}</div>` : ''));
  page.querySelector<HTMLElement>('.wv')?.addEventListener('pointerdown', select);
  glide();
  measure();
  tellAwaiting();
}

/** While there is a place to drop a file on, a click in Finder does not close the panel. */
let awaiting = false;
function tellAwaiting() {
  const wanted = tab === 'render' && !app.hint && awaitsFile();
  if (wanted === awaiting) return;
  awaiting = wanted;
  void call('await_file', { on: wanted });
}

/** The mark under the tabs slides to its new place, and the page comes in from that side. */
let shown: { tab: Tab; left: number; width: number } | null = null;
const still = matchMedia('(prefers-reduced-motion: reduce)');
function glide() {
  const mark = page.querySelector<HTMLElement>('.nv .on'), chosen = page.querySelector<HTMLElement>('.nv [aria-pressed=true]');
  if (!mark || !chosen) { shown = null; return; }
  const next = { tab, left: chosen.offsetLeft, width: chosen.offsetWidth }, was = shown;
  shown = next;
  mark.style.cssText = `left:${next.left}px;width:${next.width}px`;
  if (!was || was.tab === tab || still.matches) return;
  const easing = 'cubic-bezier(.3,1.25,.4,1)', side = Math.sign(next.left - was.left);
  mark.animate([{ left: `${was.left}px`, width: `${was.width}px` }, { left: `${next.left}px`, width: `${next.width}px` }], { duration: 300, easing });
  page.querySelectorAll('.p > :not(.fo)').forEach((part, i) => part.animate(
    [{ opacity: 0, transform: `translateX(${side * 18}px)` }, { opacity: 1, transform: 'none' }],
    { duration: 260, delay: Math.min(i, 4) * 22, easing: 'cubic-bezier(.2,.8,.3,1)', fill: 'backwards' }));
}

let told = '';
/** Tells the app how large the page is and where it wants glass. */
function measure() {
  const panes: Pane[] = [...page.querySelectorAll<HTMLElement>('[data-glass]')].map(e => {
    const r = e.getBoundingClientRect();
    return { x: r.x, y: r.y, width: r.width, height: r.height, radius: Math.min(parseFloat(getComputedStyle(e).borderRadius) || 0, r.height / 2) };
  });
  const { width, height } = page.getBoundingClientRect();
  const next = JSON.stringify([width, height, panes]);
  if (next === told) return;
  told = next;
  void call('layout', { width, height, panes });
}

const seconds = () => phase() === 'recording' ? (performance.now() - started) / 1000 : app.seconds;

/** The clock runs only while something is recorded. */
let ticking = 0;
function tick() {
  clearInterval(ticking);
  if (!live('screen') || phase() === 'paused') return;
  ticking = setInterval(() => {
    const label = page.querySelector('[data-t]');
    if (label) label.textContent = clock(seconds());
  }, 500);
}

async function refresh() {
  const next = await call<Snapshot>('snapshot');
  if (!next) return;
  const was = app;
  app = next;
  speak(app.tongue);
  started = performance.now() - app.seconds * 1000;
  if (!was) {
    story = app.settings.storySeen ? null : Number(localStorage.getItem('step') ?? TONGUE);
    localStorage.removeItem('step');
  }
  if (app.waiting === 'record') setTimeout(record);
  syncTake(was);
  tick();
  meter();
  render();
}

function syncTake(was?: Snapshot) {
  const wasLive = was?.phase.kind === 'voice' && was.phase.name === 'recording';
  if (live('voice')) {
    if (!wasLive) begin();
    return;
  }
  // The app adds the new part in a moment. Until then the bars drawn here are right.
  if (app.phase.kind === 'voice' && phase() === 'finishing') return;
  const bars = app.voice?.bars ?? [];
  if (wasLive || was?.phase.name === 'finishing') {
    if (take.fresh && take.mode !== 'end') {
      const said = decimal((take.fresh[1] - take.fresh[0]) / RATE);
      take.message = w(take.mode === 'again' ? 'putInstead' : 'recordedOver', said);
    } else take.fresh = null;
  }
  const changed = bars.length !== take.bars.length;
  take.bars = bars;
  if (!was) take.head = bars.length;
  take.head = Math.min(take.head, bars.length);
  if (changed && take.selection && take.selection[1] > bars.length) take.selection = null;
  if (!app.voice) Object.assign(take, { bars: [], head: 0, selection: null, fresh: null, message: '' });
}

/** Speaking starts: from here on the bars come one by one. */
function begin() {
  const { selection, bars } = take;
  take.message = '';
  if (selection) {
    take.mode = 'again';
    take.bars = [...bars.slice(0, selection[0]), ...bars.slice(selection[1])];
    take.head = selection[0];
    take.selection = null;
  } else take.mode = take.head < bars.length ? 'over' : 'end';
  take.fresh = [take.head, take.head];
}

let metering = false;
function meter() {
  const wanted = tab === 'voice' && !app.voice && phase() !== 'starting' && !live('voice') && story === null;
  if (wanted === metering) return;
  metering = wanted;
  void call('meter', { on: wanted });
}

const SHAPE = [5, 8, 12, 9, 15, 11, 17, 17, 11, 15, 9, 12, 8, 5];
function level(value: number) {
  const loud = Math.min(1, Math.max(0, 1 + Math.log10(Math.max(value, 1e-4)) / 2.2));
  page.querySelectorAll<HTMLElement>('.lv i').forEach((bar, i) => { bar.style.height = `${Math.max(3, SHAPE[i] * loud * 1.05)}px`; });
}

// Listening

let playTimer = 0;
function hush(tell = true) {
  if (!take.playing) return;
  clearInterval(playTimer);
  take.playing = 0;
  if (tell) void call('listen', { from: null });
}

async function listenFrom() {
  if (take.playing) { hush(); return render(); }
  if (take.head >= take.bars.length) take.head = 0;
  take.selection = null;
  const from = take.head;
  take.playing = 1;
  await call('listen', { from });
  const begun = performance.now();
  playTimer = setInterval(() => {
    take.head = from + Math.floor((performance.now() - begun) / 1000 * RATE);
    if (take.head < take.bars.length) return follow();
    take.head = take.bars.length;
    hush();
    render();
  }, 1000 / RATE);
  render();
}

// Selecting in the waveform

function select(event: PointerEvent) {
  if (event.button !== 0 || !app.voice) return;
  event.preventDefault();
  if (live('voice')) return void call('stop');
  if (asking('voice')) void call('cancel');
  hush();
  const box = (event.currentTarget as HTMLElement).getBoundingClientRect(), n = Math.max(take.bars.length, LEAST);
  const bar = (e: PointerEvent) => Math.min(take.bars.length, Math.max(0, Math.round((e.clientX - box.left) / box.width * n)));
  const from = bar(event);
  Object.assign(take, { head: from, selection: null, fresh: null, message: '' });
  sound('tik');
  const show = () => { const old = page.querySelector('.wv svg'); if (old) old.outerHTML = wave(); };
  const move = (e: PointerEvent) => {
    const to = bar(e);
    take.selection = Math.abs(to - from) > 2 ? [Math.min(from, to), Math.max(from, to)] : null;
    show();
  };
  const up = () => {
    removeEventListener('pointermove', move);
    removeEventListener('pointerup', up);
    removeEventListener('pointercancel', up);
    if (take.selection) { take.head = take.selection[0]; sound('sec'); }
    render();
  };
  addEventListener('pointermove', move);
  addEventListener('pointerup', up);
  addEventListener('pointercancel', up);
  show();
}

// Actions

let asked = 0;
const kindNow = (): Kind => tab === 'voice' ? 'voice' : 'screen';

function record() {
  if (tab !== 'screen' && tab !== 'voice') { tab = 'screen'; render(); }
  page.querySelector<HTMLElement>('.eye')?.click();
}

const actions: Record<string, (value: string) => unknown> = {
  ...renderActions,
  ...queueActions,
  tab(value) {
    if (value === tab) return;
    hush();
    if (phase() === 'confirming') void call('cancel');
    tab = value as Tab;
    sound('sec');
    if (tab === 'library' || (tab === 'render' && app.permissions.documents === 'granted')) void loadLibrary();
    meter();
    render();
  },
  ask() { hush(); asked = performance.now(); return call('ask', { kind: kindNow() }); },
  confirm() {
    // The second half of a double-click is not an answer.
    if (performance.now() - asked < 350) return;
    return call('confirm', { head: take.head, selection: kindNow() === 'voice' ? take.selection : null });
  },
  cancel: () => call('cancel'),
  stop: () => call('stop'),
  pause: () => call(phase() === 'paused' ? 'resume' : 'pause'),
  switch(value) {
    const name = value as (typeof TOGGLES)[number][0], next = !app.settings[name];
    sound(next ? 'sec' : 'tik');
    return call('switch', { name, on: next });
  },
  area(value) {
    sound('sec');
    if (value !== 'display') say(w(value === 'window' ? 'windowHint' : 'regionHint'));
    return call('set', { key: 'area', value });
  },
  resolution(value) { sound('sec'); return call('set', { key: 'resolution', value }); },
  update: () => call('install_update'),
  listen: () => void listenFrom(),
  async done() {
    hush();
    if (live('voice')) await call('stop');
    await call('finish_voice');
  },
  /** While speaking the app goes back and on by itself. Else only the place moves. */
  back() {
    if (live('voice')) return call('back');
    hush();
    Object.assign(take, { head: Math.max(0, take.head - BACK), selection: null });
    sound('tik');
    render();
  },
  /** Stops speaking, or goes on without asking again. */
  flip() {
    if (live('voice')) return call('stop');
    hush();
    return call('go_on', { head: take.head, selection: take.selection });
  },
  cut() {
    const chosen = take.selection;
    if (!chosen) return;
    Object.assign(take, { selection: null, head: chosen[0], fresh: null, message: w('thrownAway', decimal((chosen[1] - chosen[0]) / RATE)) });
    return call('cut', { from: chosen[0], to: chosen[1] });
  },
  undo() { hush(); Object.assign(take, { selection: null, fresh: null, message: '' }); return call('undo'); },
  open: path => call('open', { path }),
  reveal: path => call('reveal', { path }),
  remove: path => call('remove', { path }),
  clips: () => call('open_clipboard'),
  clipsOn: () => call('set', { key: 'clipboard', value: true }),
  choose: () => call('choose'),
  settings: section => call('settings', { section: section || null }),
  coffee() { sound('sec'); return app.coffee ? call('link', { name: 'coffee' }) : say(w('coffeeSoon')); },
  link: name => call('link', { name }),
  async permit(value) {
    if (value === 'screen') askedScreen = true;
    await permit(value);
    await refresh();
  },
  restart() {
    if (story !== null) localStorage.setItem('step', String(story));
    return call('restart');
  },
  async permitAll() {
    askingAll = true;
    render();
    for (const name of unasked(app)) {
      if (name === 'screen') askedScreen = true;
      await permit(name);
      await refresh();
      // It is given in System Settings. The next question waits until the person is back.
      if (name === 'paste' && app.permissions.paste !== 'granted') break;
    }
    askingAll = false;
    render();
  },
  async permitted() {
    if (story !== null) actions.story(String(SETUP));
    await call('end_permits');
  },
  async flipLogin() { sound('tik'); await call('set', { key: 'openAtLogin', value: !app.settings.openAtLogin }); },
  makeDefault: () => call('make_default', { pictures: false }).then(refresh),
  async setUp() {
    if (story !== null) actions.story(String(INTRO));
    await call('end_setup');
  },
  readNews: () => app.news && call('open_news', { id: app.news.id }).then(() => actions.seenNews('')),
  seenNews: () => app.news && call('read_news', { id: app.news.id }),
  async tongue(value) { sound('sec'); await call('set', { key: 'language', value }); await refresh(); },
  story(value) { story = +value; sound('tik'); render(); },
  async hang(value) {
    story = null;
    await call('end_story', { place: value as Place });
    await refresh();
  },
};

page.addEventListener('click', event => {
  const button = (event.target as Element).closest<HTMLButtonElement>('[data-a]');
  if (button && !button.disabled) void actions[button.dataset.a!](button.dataset.v ?? '');
});

addEventListener('keydown', event => {
  if (event.altKey || other(event) || (event.repeat && event.key.length > 1) || ownsKey(event)) return;
  if (command(event) && event.key.toLowerCase() === 'q') return void call('quit');
  if (press(page, event.key, command(event))) return event.preventDefault();
  if (command(event) && event.key.toLowerCase() === 'a' && tab === 'voice' && take.bars.length && phase() === 'idle') {
    hush();
    Object.assign(take, { selection: [0, take.bars.length], head: 0 });
    sound('sec');
    render();
  }
  if (event.key !== 'Tab') event.preventDefault();
});

function say(text: string) {
  note = text;
  clearTimeout(noteTimer);
  // Long sentences stay longer.
  noteTimer = setTimeout(() => { note = ''; render(); }, 3500 + text.length * 40);
  render();
}

async function loadLibrary() {
  list = await call<Entry[]>('library') ?? [];
  render();
}

export async function start() {
  setUp({ thumb, render, say }, page);
  setUpQueue(render, page);
  on('changed', () => void refresh());
  on('opened', () => { void refresh(); if (tab === 'library') void loadLibrary(); });
  on('library', () => { if (tab === 'library' || tab === 'render') void loadLibrary(); });
  on('working', working);
  on('tauri://drag-enter', ({ paths }) => hover(paths.length > 0));
  on('tauri://drag-leave', () => hover(false));
  on('tauri://drag-drop', ({ paths }) => {
    hover(false);
    if (!paths.length || phase() !== 'idle' || app.hint) return;
    if (tab !== 'render') actions.tab('render');
    void takeFile(paths[0]);
  });
  on('record', record);
  on('story', () => { story = INTRO; render(); });
  on('level', level);
  on('head', head => Object.assign(take, { head, selection: null, fresh: null }));
  on('count', left => { count = left; if (phase() === 'starting') render(); });
  on('key', key => press(page, key, true));
  on('notice', ({ name, detail }) => {
    if (isWord(name)) say(escape(w(name, detail)));
  });
  on('bar', value => {
    if (!live('voice') || !take.fresh) return;
    if (take.mode === 'again') take.bars.splice(take.head, 0, value);
    else take.bars[take.head] = value;
    take.fresh[1] = ++take.head;
    follow();
  });
  // Back from System Settings: look again what is allowed now.
  addEventListener('focus', () => { if (story === PERMITS || story === SETUP || asksSetup() || asksPermits()) void refresh(); });
  matchMedia('(prefers-color-scheme: dark)').addEventListener('change', render);
  await refresh();
}

