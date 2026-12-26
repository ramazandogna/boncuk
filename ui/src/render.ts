import { attempt, call, type Codec, type Entry, type Goal, type Guess, type RenderChoice, type RenderSound, type Snapshot } from './api';
import { escape, hint, keyed, sound } from './dom';
import { icon } from './icons';
import { clock, isWord, onWindows, percent, size, w, type Word } from './words';

/** The tab that writes a smaller copy with everything chosen by hand. */

const GOALS: [Goal, Word][] = [['high', 'high'], ['balanced', 'balanced'], ['small', 'sizeSmall']];
const SIZES: [Goal, string][] = [['mb100', '100 MB'], ['mb50', '50 MB'], ['mb25', '25 MB'], ['mb10', '10 MB']];
const RATES: RenderSound[] = onWindows ? ['k256', 'k128', 'k64'] : ['k256', 'k128', 'k64', 'k32'];
const CODECS: [Codec, string][] = [['h265', 'H.265'], ['h264', 'H.264']];
/** The encoder of Windows writes other rates. The nearest one takes the place of ours. */
const kbps = (rate: RenderSound) => (onWindows ? { k256: '192', k64: '96' }[rate as string] : undefined) ?? rate.slice(1);

const FIRST: RenderChoice = { goal: 'balanced', resolution: null, codec: 'h265', frames: null, sound: 'same' };
let choice: RenderChoice = { ...FIRST, ...JSON.parse(localStorage.getItem('render') ?? '{}') };
let file: Entry | null = null;
let guess: Guess | null = null, measured = false, turn = 0;
/** A file from Finder is above the page. */
let over = false;

/** What the page needs from the panel. */
interface Panel { thumb: (entry: Entry) => string; render: () => void; say: (text: string) => void }
let panel: Panel;

/** What a file is made of, in one line. */
const about = (e: Entry) => [clock(e.seconds), e.width ? `${e.width} × ${e.height}` : '', size(e.bytes)].filter(Boolean).map(part => `<bdi dir="ltr">${part}</bdi>`).join(' · ');

const options = (name: keyof RenderChoice, label: Word, list: [value: string | number, text: string][]) =>
  `<select data-c="${name}" aria-label="${w(label)}">${list.map(([value, text]) =>
    `<option value="${value}" ${String(choice[name] ?? '') === String(value) ? 'selected' : ''}>${text}</option>`).join('')}</select>`;

const rates = (): [string, string][] => RATES.map(rate => [rate, w('soundRate', kbps(rate))]);

const pills = (list: [Goal, string][], four: boolean) => `<div class="seg${four ? ' four' : ''}" role="group" aria-label="${w('renderGoal')}">${list.map(([goal, name]) =>
  `<button data-a="goal" data-v="${goal}" aria-pressed="${choice.goal === goal}">${name}</button>`).join('')}</div>`;

const expected = () => {
  if (!guess) return `<b>${measured ? '—' : '…'}</b><small>${measured ? '' : w('measuring')}</small>`;
  const shape = guess.width ? `<bdi dir="ltr">${guess.width} × ${guess.height}</bdi> · ${w('frames', `${Math.round(guess.frameRate)}`)}` : w('soundRate', kbps(choice.sound === 'same' ? 'k128' : choice.sound));
  return `<b${guess.bytes > file!.bytes ? ' class="warn"' : ''}>${w(guess.atMost ? 'renderAtMost' : 'renderAbout', size(guess.bytes))}</b><small>${shape}</small>`;
};

const emptyPage = (recent: Entry[]) => `<button class="dz${over ? ' over' : ''}" data-a="pickFile" ${keyed('Enter')}><span class="orb">${icon('shrink')}</span><b>${w('renderDrop')}</b><small>${w('renderPick')} ${hint('Enter')}</small></button>${
  recent.map(e => `<div class="it"><button data-a="takeFile" data-v="${escape(e.path)}">${panel.thumb(e)}<span><b>${escape(e.name)}</b><small>${about(e)}</small></span></button></div>`).join('')}`;

const head = (e: Entry, closes: boolean) => `<div class="rh">${panel.thumb(e)}<span><b>${escape(e.name)}</b><small>${about(e)}</small></span>${
  closes ? `<button class="ib" data-a="dropFile" ${keyed('Escape')} aria-label="${w('renderAgain')}">${icon('close')}</button>` : ''}</div>`;

const choicePage = (e: Entry, app: Snapshot) => `${head(e, true)}${e.media === 'video'
  ? `${pills(GOALS.map(([goal, word]) => [goal, w(word)]), false)}${pills(SIZES, true)}<div class="rs">${
    options('resolution', 'resolution', [['', w('autoSize')], ['full', `${e.width} × ${e.height}`], ['p1440', '1440p'], ['p1080', '1080p'], ['p720', '720p']])}${
    options('codec', 'renderCodec', app.h265 ? CODECS : CODECS.slice(1))}${
    options('frames', 'smoothness', [['', w('autoFrames')], ...[60, 30].map((f): [number, string] => [f, w('frames', `${f}`)])])}${
    options('sound', 'voice', [['same', w('keepSound')], ...rates(), ['none', w('noSound')]])}</div>`
  : `<div class="seg four" role="group" aria-label="${w('renderGoal')}">${RATES.map(rate =>
    `<button data-a="rate" data-v="${rate}" aria-pressed="${choice.sound === rate || (rate === 'k128' && !RATES.includes(choice.sound))}">${kbps(rate)} kbps</button>`).join('')}</div>`}
  <div class="rg"><span role="status">${expected()}</span><button class="pl d" data-a="startRender" ${keyed('Enter')} ${measured && !guess ? 'disabled' : ''}>${w('renderStart')} ${hint('Enter')}</button></div>`;

/** Round the eye: 295 is the length of the ring. */
const RING = 295;
const workingPage = (e: Entry, done: number) => `<div class="ring" role="progressbar" aria-label="${w('rendering')}" aria-valuenow="${Math.round(done * 100)}"><svg viewBox="0 0 104 104" aria-hidden="true"><circle cx="52" cy="52" r="47"/><circle class="rr" cx="52" cy="52" r="47" stroke-dasharray="${RING}" stroke-dashoffset="${RING * (1 - done)}"/></svg><b>${percent(done)}</b></div>
  <div class="cp one">${escape(e.name)}</div><div class="sb">${w('renderStay')}</div>
  <div class="iki" style="grid-template-columns:1fr"><button class="pl" data-a="stopRender" ${keyed('Escape')}>${w('cancel')} ${hint('Escape')}</button></div>`;

const donePage = (e: Entry, made: Entry) => `${head(made, false)}<div class="was"><s>${size(e.bytes)}</s><b>${size(made.bytes)}</b><small>${w('renderSafe')}</small></div>
  <div class="iki three3"><button class="pl" data-a="reveal" data-v="${escape(made.path)}" aria-label="${w('reveal')}">${icon('folder')}</button><button class="pl" data-a="open" data-v="${escape(made.path)}">${icon('play')}${w('play')}</button><button class="pl d" data-a="stopRender" ${keyed('Enter')}>${w('renderAgain')} ${hint('Enter')}</button></div>`;

const failedPage = (e: Entry, word: string) => `${head(e, false)}<div class="was"><p role="alert">${isWord(word) ? w(word) : ''}</p><small>${w('renderSafe')}</small></div>
  <div class="iki" style="grid-template-columns:1fr"><button class="pl d" data-a="backToChoice" ${keyed('Enter')}>${w('change')} ${hint('Enter')}</button></div>`;

export function renderPage(app: Snapshot, recent: Entry[]) {
  const job = app.render;
  if (job?.state.name === 'working') return workingPage(job.source, job.state.done);
  if (job?.state.name === 'done') return donePage(job.source, job.state.made);
  if (job?.state.name === 'failed') return failedPage(job.source, job.state.word);
  return file ? choicePage(file, app) : emptyPage(recent.filter(e => e.media !== 'picture').slice(0, 2));
}

/** Nothing is chosen yet, so files may come from Finder. */
export const awaitsFile = (app: Snapshot) => !file && !app.render;

/** The ring grows without drawing the page again. */
export function progress(done: number) {
  const ring = document.querySelector('.ring');
  ring?.querySelector('.rr')?.setAttribute('stroke-dashoffset', `${RING * (1 - done)}`);
  ring?.setAttribute('aria-valuenow', `${Math.round(done * 100)}`);
  const label = ring?.querySelector('b');
  if (label) label.textContent = percent(done);
}

async function measure() {
  if (!file) return;
  const mine = ++turn;
  guess = null;
  measured = false;
  panel.render();
  let problem = '';
  const next = await attempt<Guess>('render_guess', { path: file.path, choice }).catch(e => { problem = String(e); return null; });
  if (mine !== turn) return;
  guess = next;
  if (isWord(problem)) panel.say(w(problem));
  measured = true;
  panel.render();
}

function choose(next: Partial<RenderChoice>) {
  choice = { ...choice, ...next };
  localStorage.setItem('render', JSON.stringify(choice));
  sound('sec');
  void measure();
}

/** A file that was dropped or chosen. */
export async function take(path: string) {
  try {
    file = await attempt<Entry>('media_file', { path });
    sound('ac');
    void measure();
  } catch {
    panel.say(w('renderOnly'));
  }
}

export function hover(on: boolean) {
  if (over === on) return;
  over = on;
  document.querySelector('.dz')?.classList.toggle('over', on);
}

export const renderActions: Record<string, (value: string) => unknown> = {
  async pickFile() {
    try {
      const chosen = await attempt<Entry | null>('choose_media');
      if (!chosen) return;
      file = chosen;
      void measure();
    } catch {
      panel.say(w('renderOnly'));
    }
  },
  takeFile: path => take(path),
  dropFile() { file = null; turn++; sound('tik'); panel.render(); },
  goal: value => choose({ goal: value as Goal }),
  rate: value => choose({ sound: value as RenderSound }),
  startRender() {
    if (!file) return;
    sound('ac');
    return call('render', { path: file.path, choice });
  },
  stopRender() { file = null; sound('tik'); return call('cancel_render'); },
  /** The file stays, for another try with other choices. */
  backToChoice: () => call('cancel_render'),
};

export function setUp(next: Panel, page: HTMLElement) {
  panel = next;
  page.addEventListener('change', event => {
    const { name, value } = { name: (event.target as HTMLElement).dataset.c, value: (event.target as HTMLSelectElement).value };
    if (name) choose({ [name]: name === 'frames' ? +value || null : value || null });
  });
}
