import { call, type Job, type Snapshot } from './api';
import { escape, sound } from './dom';
import { icon, type Icon } from './icons';
import { clock, isWord, lower, percent, size, w } from './words';

/** What waits to be prepared: under the panel, and as a small message under the bead. */

let app: Snapshot;
let redraw: () => void;
/** `null` until the person chose: then the list is open where it matters. */
let wide: boolean | null = null;

const RING = 50.3;
const ring = (job: Job) => {
  const { state } = job;
  if (state.name === 'done') return `<span class="qi ok">${icon('check')}</span>`;
  if (state.name === 'failed') return `<span class="qi no">${icon('info')}</span>`;
  const sign: Icon = job.kind === 'screen' ? 'screen' : job.kind === 'voice' ? 'microphone' : 'shrink';
  return `<span class="qi"><svg class="qr" viewBox="0 0 20 20" aria-hidden="true"><circle cx="10" cy="10" r="8"/>${
    state.name === 'working' ? `<circle class="rr" cx="10" cy="10" r="8" stroke-dasharray="${RING}" stroke-dashoffset="${RING * (1 - state.done)}"/>` : ''}</svg>${icon(sign)}</span>`;
};

const about = (job: Job) => {
  const { state } = job;
  switch (state.name) {
    case 'waiting': return w('inLine');
    case 'stopped': return w('jobStopped');
    case 'working': return `${w(job.kind === 'copy' ? 'rendering' : 'preparing')} <bdi data-part>${percent(Math.floor(state.done * 100) / 100)}</bdi>`;
    case 'failed': return isWord(state.word) ? w(state.word) : '';
    case 'done': return `<bdi dir="ltr">${state.was ? `<s>${size(state.was)}</s> ` : `${clock(state.seconds)} · `}${size(state.bytes)}</bdi>`;
  }
};

const button = (action: string, id: number | string, sign: Icon, label: string) =>
  `<button class="ib" data-a="${action}" data-v="${escape(String(id))}" aria-label="${label}" title="${label}">${icon(sign)}</button>`;

/** What can be done with a finished file. */
const finished = (job: Job, file: string) =>
  `${button('open', file, 'play', w('play'))}${app.settings.askWhere && job.kind !== 'copy' ? button('placeJob', job.id, 'folder', w('choosePlace')) : button('reveal', file, 'folder', w('reveal'))}`;

const row = (job: Job) => {
  const { state, id } = job, name = escape(job.name);
  const tools = state.name === 'done' ? finished(job, state.file)
    : state.name === 'stopped' ? button('resumeJob', id, 'play', w('resume'))
      : state.name === 'failed' ? button('resumeJob', id, 'again', w('tryAgain'))
        : button('stopJob', id, 'pause', w('stop'));
  return `<li data-job="${id}"><button class="grip" data-a="grip" data-v="${id}" aria-label="${name}: ${lower(w('jobMove'))}" title="${w('jobMove')}"><span class="qi dots">${icon('grip')}</span>${ring(job)}</button><span><b title="${name}">${name}</b><small${state.name === 'failed' ? ' class="warn"' : ''}>${about(job)}</small></span>${tools}${
    button('removeJob', id, 'close', w('jobRemove'))}</li>`;
};

const isDone = (job: Job) => job.state.name === 'done';

/** The card under the panel. `here` is true on the page where people come for it. */
export function queueCard(next: Snapshot, here: boolean) {
  app = next;
  const { queue } = app;
  if (!queue.length) { wide = null; return ''; }
  const open = wide ?? (here || queue.some(job => job.state.name === 'failed'));
  const left = queue.filter(job => !isDone(job)).length;
  const lead = queue.find(job => job.state.name === 'working') ?? queue.find(job => !isDone(job)) ?? queue[queue.length - 1];
  return `<section class="queue gl" data-glass aria-label="${w('queue')}"><header><button data-a="queue" data-v="${open ? '' : 'on'}" aria-expanded="${open}">${
    open ? `<b>${w('queue')}</b><small>${left ? w('queueCount', String(left)) : w('queueDone')}</small>`
      : `<span data-job="${lead.id}" class="lead">${ring(lead)}<span><b>${escape(lead.name)}</b><small>${about(lead)}</small></span></span>${left > 1 ? `<em>${left}</em>` : ''}`}<i class="chev">${icon('down')}</i></button>${
    open && queue.some(isDone) ? `<button class="pl" data-a="tidyQueue">${w('queueTidy')}</button>` : ''}</header>${
    open ? `<ol data-scroll>${queue.map(row).join('')}</ol>` : ''}</section>`;
}

// The message under the bead

/** How long it stays, in milliseconds. Not while the pointer is on it. */
const STAYS = { queued: 5000, ready: 8000, failed: 12000, onlyCopied: 12000 };
let hinted = '', timer = 0, above = false;

function leave() {
  clearTimeout(timer);
  if (app.hint && !above) timer = setTimeout(() => void call('end_hint'), STAYS[app.hint.name]);
}

export function hintPill(next: Snapshot) {
  app = next;
  const hint = app.hint!, job = app.queue.find(job => job.id === hint.id);
  const key = `${hint.id} ${hint.name}`;
  const fresh = key !== hinted;
  if (fresh) { hinted = key; leave(); }
  // The whole message is the way to the permission.
  if (hint.name === 'onlyCopied') return `<div class="hint gl${fresh ? ' new' : ''}" data-glass role="status"><button data-a="permit" data-v="paste"><span class="qi">${icon('clipboard')}</span><span><b>${w('copied')}</b><small>${w('permitPaste')}: <u>${lower(w('allow'))}</u></small></span></button></div>`;
  const file = job?.state.name === 'done' ? job.state.file : null;
  const title = w(hint.name === 'queued' ? 'hintQueued' : hint.name === 'failed' ? 'hintFailed' : job?.kind === 'copy' ? 'hintRendered' : 'hintReady');
  const text = !job ? '' : hint.name === 'ready' && hint.copied ? w('copied') : about(job);
  return `<div class="hint gl${fresh ? ' new' : ''}" data-glass role="status"${job ? ` data-job="${job.id}"` : ''}><button data-a="openPanel">${job ? ring(job) : `<span class="qi ok">${icon('check')}</span>`}<span><b>${title}</b><small>${text}</small></span></button>${
    job && file ? finished(job, file) : ''}</div>`;
}

export const noHint = () => { clearTimeout(timer); hinted = ''; };

// While it works

/** The ring grows without drawing the page again. */
export function working({ id, done }: { id: number; done: number }) {
  const job = app?.queue.find(job => job.id === id);
  if (job?.state.name !== 'working') return;
  job.state.done = done;
  document.querySelectorAll<HTMLElement>(`[data-job="${id}"]`).forEach(line => {
    line.querySelector('.rr')?.setAttribute('stroke-dashoffset', `${RING * (1 - done)}`);
    const part = line.querySelector('[data-part]');
    if (part) part.textContent = percent(Math.floor(done * 100) / 100);
  });
}

function move(id: number, to: number) {
  const from = app.queue.findIndex(job => job.id === id);
  if (from < 0 || to < 0 || to >= app.queue.length || to === from) return;
  // Shown at once. The app answers with the same list in a moment.
  app.queue.splice(to, 0, ...app.queue.splice(from, 1));
  sound('tik');
  void call('move_job', { id, to });
  redraw();
}

export const queueActions: Record<string, (value: string) => unknown> = {
  queue(value) { wide = !!value; sound('tik'); redraw(); },
  stopJob(id) { sound('tik'); return call('job', { id: +id, on: false }); },
  resumeJob(id) { sound('sec'); return call('job', { id: +id, on: true }); },
  removeJob: id => call('remove_job', { id: +id }),
  placeJob: id => call('place_job', { id: +id }),
  tidyQueue() { sound('tik'); return call('tidy_queue'); },
  openPanel: () => call('open_panel'),
  /** It is only held or moved with the arrow keys. */
  grip: () => undefined,
};

export function setUpQueue(draw: () => void, page: HTMLElement) {
  redraw = draw;
  // The list never pushes the panel over the edge of a small display.
  document.documentElement.style.setProperty('--screen', `${screen.availHeight}px`);
  page.addEventListener('pointerover', event => {
    const on = !!(event.target as Element).closest('.hint');
    if (on !== above) { above = on; leave(); }
  });
  document.documentElement.addEventListener('pointerleave', () => { if (above) { above = false; leave(); } });

  page.addEventListener('keydown', event => {
    const grip = (event.target as Element).closest<HTMLElement>('.grip');
    const step = { ArrowUp: -1, ArrowDown: 1 }[event.key];
    if (!grip || !step) return;
    event.preventDefault();
    event.stopPropagation();
    const id = +grip.dataset.v!;
    move(id, app.queue.findIndex(job => job.id === id) + step);
  });

  // A line follows the pointer, and the others make room for it.
  page.addEventListener('pointerdown', event => {
    const grip = (event.target as Element).closest<HTMLElement>('.grip'), line = grip?.closest('li'), all = line?.parentElement;
    if (!grip || !line || !all || event.button !== 0) return;
    event.preventDefault();
    let from = event.clientY;
    line.classList.add('held');
    const follow = (e: PointerEvent) => {
      const at = e.clientY, before = line.previousElementSibling as HTMLElement | null, after = line.nextElementSibling as HTMLElement | null;
      const middle = line.offsetTop + line.offsetHeight / 2 + at - from;
      if (before && middle < before.offsetTop + before.offsetHeight / 2) { from -= before.offsetHeight; all.insertBefore(line, before); }
      else if (after && middle > after.offsetTop + after.offsetHeight / 2) { from += after.offsetHeight; all.insertBefore(after, line); }
      line.style.transform = `translateY(${at - from}px)`;
    };
    const drop = () => {
      removeEventListener('pointermove', follow);
      removeEventListener('pointerup', drop);
      removeEventListener('pointercancel', drop);
      line.classList.remove('held');
      line.style.transform = '';
      move(+grip.dataset.v!, [...all.children].indexOf(line));
    };
    addEventListener('pointermove', follow);
    addEventListener('pointerup', drop);
    addEventListener('pointercancel', drop);
  });
}
