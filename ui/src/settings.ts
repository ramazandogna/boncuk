import { getCurrentWindow } from '@tauri-apps/api/window';
import { attempt, call, on, type Device, type Keys, type Kind, type News, type Section, type Settings, type Snapshot } from './api';
import { command, draw, escape, hint, keyNames, other, ownsKey, sound } from './dom';
import { coffee, icon, logo, type Icon } from './icons';
import { permit, permits } from './permits';
import { day, LANGUAGES, onWindows, speak, speedName, w, type Word } from './words';

const SECTIONS: [Section, Icon][] = [
  ['general', 'general'], ['beadSection', 'bead'], ['screenSettings', 'screen'], ['voiceSettings', 'microphone'], ['player', 'play'], ['clipboard', 'clipboard'], ['shortcuts', 'keyboard'], ['news', 'news'], ['about', 'info'],
];

const page = document.getElementById('page')!;
let app: Snapshot;
let devices: Device[] = [];
let section: Section = 'general';
type Anywhere = 'openShortcut' | 'recordShortcut' | 'clipboardShortcut';
/** A key that can be changed: one that works in every app, or one of the panel. */
type Slot = Anywhere | keyof Keys;
const ANYWHERE: [Anywhere, Word][] = [['openShortcut', 'keysOpen'], ['recordShortcut', 'keysAnywhere'], ['clipboardShortcut', 'keysClipboard']];
const PANEL: [keyof Keys, Word][] = [
  ['record', 'keysRecord'], ['pause', 'keysPause'], ['back', 'keysBack'], ['listen', 'keysListen'], ['undo', 'undo'],
  ['microphone', 'microphone'], ['macSound', 'macSound'], ['camera', 'camera'], ['picture', 'picture'],
];
let listening: Slot | null = null;
let problem = '';
/** What Boncuk had to say, the newest first. */
let news: News[] = [];

type Choice = [value: string | number | boolean, label: string, disabled?: boolean];

const row = (label: string, note: string, control: string) =>
  `<label class="st"><span>${label}${note ? `<small>${note}</small>` : ''}</span>${control}</label>`;

/** The value travels as JSON, so numbers stay numbers. */
const choose = (key: keyof Settings, label: string, choices: Choice[], note = '') => row(label, note,
  `<select data-c="${key}">${choices.map(([value, text, off]) =>
    `<option value='${escape(JSON.stringify(value))}'${value === (app.settings[key] ?? '') ? ' selected' : ''}${off ? ' disabled' : ''}>${escape(text)}</option>`).join('')}</select>`);

const toggle = (key: keyof Settings, label: string, note = '') =>
  `<button class="st" role="switch" aria-checked="${!!app.settings[key]}" data-a="toggle" data-v="${key}"><span>${label}${note ? `<small>${note}</small>` : ''}</span><i class="sw"></i></button>`;

/** A few choices, all of them in sight. */
const pick = (key: keyof Settings, label: string, choices: Choice[], note = '') =>
  `<div class="st pick"><span id="l-${key}">${label}${note ? `<small>${note}</small>` : ''}</span><div class="seg" role="group" aria-labelledby="l-${key}">${choices.map(([value, text, off]) =>
    `<button data-a="pick" data-key="${key}" data-v='${escape(JSON.stringify(value))}' aria-pressed="${value === app.settings[key]}" ${off ? 'disabled' : ''}>${text}</button>`).join('')}</div></div>`;

/** A row that opens one of our own pages in the browser. */
const opens = (name: string, label: string, note = '') =>
  `<button class="st" data-a="link" data-v="${name}"><span>${label}${note ? `<small>${note}</small>` : ''}</span><i class="go" aria-hidden="true">↗</i></button>`;

const named = (values: [string, Word][]): Choice[] => values.map(([value, word]) => [value, w(word)]);

const countdown = () => pick('countdown', w('countdown'), [[0, w('countdownOff')], [3, '3'], [5, '5']], w('countdownNote'));

/** `ctrl+alt+KeyB` as people know it: ⌃⌥B. */
const keysName = (keys: string) => keyNames(keys).join(onWindows ? '+' : '');

const folder = (kind: Kind, label: string) =>
  `<div class="st"><span>${label}<small>${escape(app.folders[kind])}</small></span><button class="pl" data-a="folder" data-v="${kind}" aria-label="${label}: ${w('change')}">${w('change')}</button></div>`;

/** A key that can be changed. */
const line = (slot: Slot, word: Word, keys: string) =>
   `<div class="st short"><span>${w(word)}</span><button class="keys" data-a="listen" data-v="${slot}" aria-label="${w(word)}: ${w('change')}">${listening === slot ? w('pressKeys') : keys}</button></div>`;

const warning = () => problem ? `<small class="warn" role="alert">${problem}</small>` : '';

/** What the last look for an update said. */
let looked: '' | 'working' | 'none' | 'failed' = '';

/** This version, and the way to a newer one. */
function version() {
  const { update } = app;
  const says = update ? update.loading === null ? w('updateReady', update.version) : w('updateLoading', `${update.loading}`)
    : looked === 'none' ? w('updateNone') : looked === 'failed' ? w('failed', 'github.com') : '';
  const button = update ? `<button class="pl d" data-a="update" ${update.loading === null ? '' : 'disabled'}>${w('updateNow')}</button>`
    : `<button class="pl" data-a="look" ${looked === 'working' ? 'disabled' : ''}>${w('updateCheck')}</button>`;
  return `<div class="st"><span>Boncuk ${app.version}<small role="status">${says}</small></span>${button}</div>`;
}

async function look() {
  looked = 'working';
  render();
  const found = await call<'ready' | 'none' | 'failed'>('check_update');
  looked = found === 'none' ? 'none' : found === 'ready' ? '' : 'failed';
  await refresh();
}

const pages: Record<Section, () => string> = {
  general: () => choose('keepHours', w('keep'), [[0, w('always')], ...[2, 5, 8, 12, 16, 24].map((h): Choice => [h, w('hours', `${h}`)]), [48, w('twoDays')], [168, w('oneWeek')]], w('keepNote'))
    + toggle('askWhere', w('askWhere'), w('askWhereNote')) + folder('voice', w('voiceFolder')) + folder('screen', w('screenFolder'))
    + choose('sounds', w('sounds'), named([['off', 'off'], ['quiet', 'soundQuiet'], ['normal', 'soundNormal']]))
    + choose('language', w('language'), [['system', w('languageSystem')], ...LANGUAGES])
    + toggle('openAtLogin', w('openAtLogin'))
    + `<h4>${w('permissions')}</h4><small>${w('permitManage')}</small>${permits(app)}${onWindows ? '' : permits(app, 'paste')}`,
  beadSection: () => pick('tucked', w('whereShown'), [[false, w('onScreen')], [true, w('inMenu')]], w('inMenuNote'))
    + pick('place', w('place'), (onWindows ? [['left', w('shortLeft')], ['right', w('shortRight')]] : [['left', w('shortLeft')], ['notch', w('shortNotch')], ['right', w('shortRight')]]), app.notch || onWindows ? '' : w('noNotch'))
    + pick('beadSize', w('size'), [['small', w('sizeSmall')], ['normal', w('sizeNormal')], ['large', w('sizeLarge')]])
    + toggle('followPointer', w('followPointer'), w('followNote')) + toggle('breeze', w('breeze'), w('breezeNote'))
    + `<div class="st"><span>${w('quit')}</span><button class="pl" data-a="quit">${w('quitShort')}</button></div>`,
  screenSettings: () => choose('quality', w('quality'), named([['best', 'best'], ['high', 'high'], ['balanced', 'balanced']]))
    + choose('resolution', w('resolution'), [['full', w('full')], ['p1440', '1440p'], ['p1080', '1080p'], ['p720', '720p']], w('resolutionNote'))
    + choose('frameRate', w('smoothness'), [30, 60, 120].map((f): Choice => [f, w('frames', `${f}`), f === 120 && !app.fastDisplay]), w('fastNote'))
    + countdown() + toggle('grid', w('grid'), w('gridNote')) + toggle('showCursor', w('cursor')),
  voiceSettings: () => choose('microphone', w('microphone'), [['', w('macChoice')], ...devices.map((d): Choice => [d.id, d.name])])
    + choose('noise', w('noise'), named([['off', 'off'], ['light', 'light'], ['medium', 'medium'], ['strong', 'strong'], ['veryStrong', 'veryStrong']]))
    + choose('loudness', w('loudness'), named([['youtube', 'youtube'], ['narration', 'narration'], ['untouched', 'untouched']]))
    + countdown() + toggle('softenPlosives', w('plosives'), w('plosivesNote')),
  player: () => `<div class="st"><span>${w('defaultOpen')}<small>${w('defaultNote')}</small></span>${app.isDefault
    ? `<span class="ok">${icon('check')}</span>` : `<button class="pl" data-a="default">${w('defaultMake')}</button>`}</div>`
    + `<div class="st"><span>${w('pictureOpen')}</span>${app.opensPictures ? `<span class="ok">${icon('check')}</span>` : `<button class="pl" data-a="default" data-v="pictures">${w('defaultMake')}</button>`}</div>`
    + toggle('digitSeek', w('digits'), w('digitsNote'))
    + choose('startSpeed', w('startSpeed'), [.5, 1, 1.25, 1.5, 2].map((s): Choice => [s, speedName(s)]))
    + (app.captions ? choose('captionLanguage', w('captionLanguage'), named([['tr', 'turkish'], ['en', 'english'], ['ja', 'japanese']]), w('captionNote')) : ''),
  clipboard: () => toggle('clipboard', w('clipsKeep'), w('clipsText'))
    + pick('clipLimit', w('clipLimit'), [25, 50, 100, 200].map((n): Choice => [n, `${n}`]), w('clipLimitNote'))
    + line('clipboardShortcut', 'keysClipboard', keysName(app.settings.clipboardShortcut)) + warning()
    + (onWindows ? '' : permits(app, 'paste'))
    + `<div class="st"><span>${w('clipsClear')}<small>${w('clipsClearNote')}</small></span><button class="pl" data-a="clear">${w('throwAway')}</button></div>`,
  shortcuts: () => {
    const fixed: [Word, string][] = [['keysStart', '↩  esc'], ['keysTabs', '⌘1  ⌘2  ⌘3  ⌘4  ⌘5'], ['keysSelect', '⌘A  ⌫'], ['keysPlay', `␣  ${onWindows ? 'F11' : '⌃⌘F'}  ⌘C`]];
    return `<small>${w('keysNote')}</small>${warning()}`
      + ANYWHERE.map(([key, word]) => line(key, word, keysName(app.settings[key]))).join('')
      + `<h4>${w('keysPanel')}</h4>` + PANEL.map(([key, word]) => line(key, word, hint(app.settings.keys[key]))).join('')
      + `<div class="st short"><span></span><button class="pl" data-a="usual">${w('keysUsual')}</button></div>`
      + `<h4>${w('keysFixed')}</h4>` + fixed.map(([word, keys]) => `<div class="st short"><span>${w(word)}</span><kbd>${onWindows ? keys.replaceAll('⌘', 'Ctrl+') : keys}</kbd></div>`).join('');
  },
  news: () => `<small>${w('newsNote')}</small><div class="nw">${news.map(n => `<article><time datetime="${escape(n.date)}">${day(n.date)}</time><b>${escape(n.title)}</b><p>${escape(n.text)}</p>${n.link
    ? `<button class="pl" data-a="story-link" data-v="${escape(n.id)}">${w('newsMore')}</button>` : ''}</article>`).join('')}</div>${toggle('announcements', w('announcements'))}`,
  about: () => `<div class="kh">${coffee}<div><b>${w('coffeeTitle')}</b><p>${w('coffeeText')}${app.coffee ? '' : ` ${w('coffeeSoon')}`}</p><button class="pl d" data-a="link" data-v="${app.coffee ? 'coffee' : 'project'}">${w(app.coffee ? 'coffee' : 'project')}</button></div></div>
    ${version()}${warning()}
    ${toggle('autoUpdate', w('autoUpdate'), w('autoUpdateNote'))}
    ${opens('site', w('meet'), w('meetNote'))}${opens('changes', w('changes'))}${opens('privacy', w('privacy'))}${opens('problem', w('report'), w('reportNote'))}
    <div class="st"><span>${w('madeBy')}<small>Ramazan Doğan</small></span><button class="pl" data-a="story">${w('story')}</button></div>`,
};

function render() {
  draw(page, `<div class="mw" role="dialog" aria-label="${w('settingsTitle')}"><div class="mh" data-tauri-drag-region>${logo()}<b>${w('settingsTitle')}</b><button class="ib" data-a="close" aria-label="${w('close')}">${icon('close')}</button></div>
    <div class="se"><div class="sm">${SECTIONS.map(([name, sign]) => `<button data-a="section" data-v="${name}" aria-pressed="${section === name}">${icon(sign)}${w(name)}</button>`).join('')}</div>
    <div class="sp" data-scroll><h3>${w(section)}</h3>${pages[section]()}</div></div></div>`);
}

async function set(key: string, value: unknown) {
  problem = '';
  try {
    await attempt('set', { key, value });
    sound('sec');
  } catch (error) {
    problem = key.endsWith('Shortcut') || key === 'keys' ? w('keysTaken') : w('failed', String(error));
    render();
  }
}

async function read() {
  if (section !== 'news') return;
  const found = await call<News[]>('news');
  if (found) { news = found; if (section === 'news') render(); }
}

const close = () => { sound('kapa'); void getCurrentWindow().close(); };

page.addEventListener('click', event => {
  const { a, v = '', key = '' } = (event.target as Element).closest<HTMLElement>('[data-a]')?.dataset ?? {};
  if (a === 'close') close();
  else if (a === 'section') { section = v as Section; listening = null; problem = ''; sound('tik'); render(); void read(); }
  else if (a === 'pick') void set(key, JSON.parse(v));
  else if (a === 'toggle') void set(v, !app.settings[v as keyof Settings]);
  else if (a === 'listen') { listening = v as typeof listening; problem = ''; render(); }
  else if (a === 'folder') void call('choose_folder', { kind: v });
  else if (a === 'look') void look();
  else if (a === 'update') void call('install_update');
  else if (a === 'default') void call('make_default', { pictures: v === 'pictures' }).then(refresh);
  else if (a === 'clear') void call('remove_clips', { id: null });
  else if (a === 'usual') void set('keys', {});
  else if (a === 'permit') void permit(v!).then(refresh);
  else if (a === 'story-link') void call('open_news', { id: v });
  else if (a === 'link') void call('link', { name: v });
  else if (a === 'story') { void call('story'); void getCurrentWindow().close(); }
  else if (a === 'quit') void call('quit');
});

page.addEventListener('change', event => {
  const control = event.target as HTMLSelectElement;
  const key = control.dataset.c, value: unknown = JSON.parse(control.value);
  if (key) void set(key, key === 'microphone' && value === '' ? null : value);
});

addEventListener('keydown', event => {
  if (listening) {
    event.preventDefault();
    if (event.key === 'Escape') { listening = null; return render(); }
    if (['Control', 'Alt', 'Shift', 'Meta'].includes(event.key)) return;
    if (listening in app.settings.keys) {
      const letter = event.key.toLowerCase(), key = listening;
      if (other(event) || event.altKey || !(command(event) ? letter.length === 1 && letter !== ' ' : letter === ' ')) { problem = w('keysNeedCommand'); return render(); }
      listening = null;
      void set('keys', { ...app.settings.keys, [key]: command(event) ? `⌘+${letter}` : ' ' });
      return;
    }
    const held = [event.ctrlKey && 'ctrl', event.altKey && 'alt', event.shiftKey && 'shift', event.metaKey && 'super'].filter(Boolean);
    // One modifier alone would take a normal key away from every app.
    if (held.filter(k => k !== 'shift').length < 1 || held.length < 2) { problem = w('keysTaken'); return render(); }
    const key = listening;
    listening = null;
    void set(key, [...held, event.code].join('+'));
    return;
  }
  if (ownsKey(event)) return;
  if (event.key === 'Escape' || (command(event) && event.key.toLowerCase() === 'w')) close();
  if (command(event) && event.key.toLowerCase() === 'q') void call('quit');
});

async function refresh() {
  const next = await call<Snapshot>('snapshot');
  if (!next) return;
  app = next;
  speak(app.tongue);
  render();
}

export async function start() {
  on('changed', () => void refresh());
  // Notices belong to the panel, but the update can be started from here.
  on('notice', ({ name }) => { if (name === 'updateFailed' || name === 'updateBusy') { problem = w(name); render(); } });
  on('section', next => { section = next; render(); });
  section = await call<Section | null>('section') ?? section;
  addEventListener('focus', () => void refresh());
  await refresh();
  devices = await call<Device[]>('microphones') ?? [];
  render();
}
