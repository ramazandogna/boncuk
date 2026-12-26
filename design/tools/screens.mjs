// Pictures of the real pages in ui/dist, for the README files and the website.
//   pnpm ui:build && PLAYWRIGHT=<folder of playwright-core> node design/tools/screens.mjs [site folder]
// The app behind the pages is made up here, so no window opens and nothing is recorded.
// Writes design/screens/<name>-<tr|en>-<light|dark>.webp. With a folder of the website it
// also copies the pictures that the website shows.
import fs from 'node:fs';
import http from 'node:http';
import { createRequire } from 'node:module';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const { chromium } = createRequire(import.meta.url)(process.env.PLAYWRIGHT ?? 'playwright-core');
const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '../..');
const pages = path.join(root, 'ui/dist'), out = path.join(root, 'design/screens'), site = process.argv[2];
const README = ['tr', 'en'], MORE = ['de', 'es', 'fr', 'pt', 'ru', 'ar', 'hi', 'zh', 'ja', 'ko'];
const SITE = ['screen', 'count', 'voice', 'render', 'clips'];
const version = /^version = "(.+)"/m.exec(fs.readFileSync(path.join(root, 'Cargo.toml'), 'utf8'))[1];

const TYPES = { '.js': 'text/javascript', '.css': 'text/css', '.html': 'text/html' };
const server = http.createServer((ask, answer) => {
  const file = path.join(pages, new URL(ask.url, 'http://x').pathname.replace(/\/$/, '/index.html'));
  if (!fs.existsSync(file)) return answer.writeHead(404).end();
  answer.writeHead(200, { 'content-type': TYPES[path.extname(file)] ?? 'application/octet-stream' }).end(fs.readFileSync(file));
});
await new Promise(done => server.listen(0, '127.0.0.1', done));
const address = `http://127.0.0.1:${server.address().port}`;

const settings = {
  language: 'system', place: 'notch', beadSize: 'normal', tucked: false, followPointer: true, breeze: true, keepHours: 0, sounds: 'quiet', openAtLogin: false,
  quality: 'high', resolution: 'full', frameRate: 60, grid: true, showCursor: true, countdown: 3, clipboard: true, askWhere: true, clipLimit: 50, microphone: null,
  noise: 'medium', loudness: 'youtube', softenPlosives: true, digitSeek: true, startSpeed: 1, captionLanguage: 'en', announcements: true, updates: true, defaultAsked: true,
  openShortcut: 'ctrl+alt+KeyB', recordShortcut: 'ctrl+alt+KeyR', clipboardShortcut: 'ctrl+alt+KeyV', storySeen: true, permissionsSeen: true,
  useMicrophone: true, useMacSound: true, useCamera: false, usePicture: false, area: 'display',
  keys: { record: '⌘+r', pause: '⌘+p', back: '⌘+j', listen: ' ', undo: '⌘+z', microphone: '⌘+m', macSound: '⌘+s', camera: '⌘+k', picture: '⌘+g' },
};
const granted = { screen: 'granted', microphone: 'granted', camera: 'granted', documents: 'granted' };
const bars = Array.from({ length: 240 }, (_, i) => Math.abs(Math.sin(i * .31) * Math.sin(i * .07 + 1)) * .8 + .03);

const entries = tr => [
  { path: '/a.mp4', name: tr ? 'Sunum provası' : 'Talk rehearsal', media: 'video', bytes: 1.2e9, seconds: 134, width: 3456, height: 2234, frameRate: 60, created: 1 },
  { path: '/b.m4a', name: tr ? 'Bölüm 4, anlatım' : 'Chapter 4, narration', media: 'sound', bytes: 1.9e6, seconds: 121, width: 0, height: 0, frameRate: 0, created: 1 },
  { path: '/c.png', name: tr ? 'Kapak' : 'Cover', media: 'picture', bytes: 8e5, seconds: 0, width: 1600, height: 900, frameRate: 0, created: 1 },
];
const clips = tr => [
  { id: 9, kind: 'picture', width: 1600, height: 900, path: '/a.png' },
  { id: 8, kind: 'text', text: tr ? 'Toplantı saat üçte, adres sonra gelecek.' : 'The meeting is at three. The address comes later.', path: null },
  { id: 7, kind: 'files', paths: ['/x/Boncuk.pdf', '/x/Logo.svg'], path: '/x/Boncuk.pdf' },
  { id: 6, kind: 'text', text: 'https://ramazandogna.com', path: null },
  { id: 5, kind: 'text', text: 'pnpm check && cargo test', path: null },
  { id: 4, kind: 'text', text: '#1238B0', path: null },
];

/** Stands in for the app. It runs inside the page. */
const app = ({ snapshot, entries, clips, file }) => {
  const listeners = {}, callbacks = {};
  let id = 1;
  const picture = async () => {
    const canvas = Object.assign(document.createElement('canvas'), { width: 640, height: 400 }), c = canvas.getContext('2d');
    const sky = c.createLinearGradient(0, 0, 640, 400);
    [['#0d2a8f', 0], ['#2f63e6', .5], ['#8fd0f5', 1]].forEach(([color, at]) => sky.addColorStop(at, color));
    c.fillStyle = sky; c.fillRect(0, 0, 640, 400);
    c.strokeStyle = '#d8432f'; c.lineWidth = 9; c.beginPath(); c.moveTo(0, 90); c.bezierCurveTo(200, 10, 260, 260, 640, 120); c.stroke();
    for (const [size, color] of [[118, '#0a2690'], [78, '#fff'], [50, '#4aa9e4'], [25, '#070a14']]) { c.fillStyle = color; c.beginPath(); c.arc(320, 215, size, 0, 7); c.fill(); }
    return (await new Promise(done => canvas.toBlob(done, 'image/jpeg', .92))).arrayBuffer();
  };
  const answers = {
    'plugin:event|listen': ({ event, handler }) => { (listeners[event] ??= []).push(callbacks[handler]); return 1; },
    snapshot: () => structuredClone(snapshot), library: () => entries, media_file: ({ path }) => entries.find(e => e.path === path), choose_media: () => entries[0],
    render_guess: () => ({ bytes: 1e7, atMost: true, width: 1670, height: 1080, frameRate: 30 }), clips: () => ({ denied: false, clips }), thumbnail: picture,
    microphones: () => [], player_file: () => file, plan: () => ({ bytes: file.bytes, sizes: [21e6, 9e6, 4e6] }), waveform: () => Array.from({ length: 110 }, (_, i) => Math.abs(Math.sin(i * .5))), position: () => 0,
  };
  window.__TAURI_INTERNALS__ = {
    transformCallback: run => { callbacks[id] = run; return id++; }, convertFileSrc: () => 'data:,', metadata: { currentWindow: { label: 'panel' }, currentWebview: { label: 'panel' } },
    invoke: async (name, values) => answers[name]?.(values) ?? null,
  };
  window.emit = (event, payload) => (listeners[event] ?? []).forEach(run => run({ event, payload }));
};

const tab = n => async page => { await page.keyboard.press(`Meta+${n}`); await page.waitForTimeout(400); };
const pick = async page => {
  await tab(2)(page);
  const wave = await page.locator('.wv').boundingBox();
  await page.mouse.move(wave.x + 120, wave.y + 40); await page.mouse.down(); await page.mouse.move(wave.x + 230, wave.y + 40); await page.mouse.up();
};
const takeVideo = async page => { await tab(4)(page); await page.click('[data-a=takeFile][data-v="/a.mp4"]'); await page.click('[data-v=mb10]'); await page.waitForTimeout(150); };
const windowed = (view, width, height, act) => ({ view, width: width + 24, height: height + 24, box: () => ({ x: 12, y: 12, width, height }), act });

const SCREENS = {
  language: { width: 660, height: 440, select: '.story', snapshot: { settings: { storySeen: false } } },
  welcome: { width: 660, height: 640, select: '.story', snapshot: { settings: { storySeen: false } }, act: page => page.keyboard.press('Enter') },
  screen: {},
  confirm: { snapshot: { phase: { name: 'confirming', kind: 'screen' } } },
  count: { snapshot: { phase: { name: 'starting', kind: 'screen' } }, act: page => page.evaluate(() => window.emit('count', 3)) },
  recording: { snapshot: { phase: { name: 'recording', kind: 'screen' }, seconds: 42 } },
  voice: { height: 560, snapshot: { voice: { bars, canUndo: false } }, act: pick },
  library: { act: tab(3) },
  render: { act: takeVideo },
  clips: windowed('clips', 784, 516),
};

const browser = await chromium.launch();
const painter = await browser.newPage();
const toWebp = async (png, file) => {
  const data = await painter.evaluate(async data => {
    const image = Object.assign(new Image(), { src: `data:image/png;base64,${data}` });
    await image.decode();
    const canvas = Object.assign(document.createElement('canvas'), { width: image.width, height: image.height });
    canvas.getContext('2d').drawImage(image, 0, 0);
    return canvas.toDataURL('image/webp', .9).split(',')[1];
  }, png.toString('base64'));
  fs.writeFileSync(file, Buffer.from(data, 'base64'));
};

const problems = [];
async function shoot(name, tongue, scheme) {
  const { view = 'panel', width = 428, height = 440, select = '.main', snapshot = {}, box, act } = SCREENS[name], tr = tongue === 'tr';
  const page = await browser.newPage({ viewport: { width, height }, colorScheme: scheme, deviceScaleFactor: 2 });
  page.on('pageerror', error => problems.push(`${name} ${tongue}: ${error.message}`));
  await page.addInitScript(app, {
    entries: entries(tr), clips: clips(tr), file: entries(tr)[0],
    snapshot: {
      tongue, phase: { name: 'idle' }, seconds: 0, voice: null, microphone: { id: 'a', name: tr ? 'MacBook Pro Mikrofonu' : 'MacBook Pro Microphone' }, fastDisplay: true, notch: true,
      captions: true, h265: true, version, waiting: null, update: null, render: null, isDefault: false, coffee: false, permissions: granted, folders: { voice: '~/Documents/Boncuk/Voice', screen: '~/Documents/Boncuk/Screen Records' },
      ...snapshot, settings: { ...settings, ...snapshot.settings },
    },
  });
  await page.goto(`${address}/?view=${view}`);
  // macOS draws the glass behind the real window. Here it is a plain colour.
  await page.addStyleTag({ content: `html{background:transparent}.gl{--gl:${scheme === 'dark' ? 'rgb(24 33 58/.94)' : 'rgb(248 250 255/.94)'}}` });
  await page.waitForTimeout(250);
  await act?.(page);
  await page.waitForTimeout(500);
  const clip = box?.() ?? await page.evaluate(select => {
    const r = document.querySelector(select).getBoundingClientRect();
    return { x: Math.max(0, r.x - 12), y: Math.max(0, r.y - 6), width: r.width + 24, height: r.height + 30 };
  }, select);
  const file = path.join(out, `${name}-${tongue}-${scheme}.webp`);
  // The website shows more languages than the README files.
  const mine = README.includes(tongue), png = await page.screenshot({ omitBackground: true, clip });
  await page.close();
  if (mine) await toWebp(png, file);
  if (site && SITE.includes(name)) await toWebp(png, path.join(site, 'src/assets/boncuk', path.basename(file)));
}

/** The bead at work on a desktop, for the top of the README files. */
async function desktop(tongue, scheme) {
  const page = await browser.newPage({ viewport: { width: 1180, height: 640 }, deviceScaleFactor: 2 });
  const bead = fs.readFileSync(path.join(root, 'design/icon/boncuk.svg')).toString('base64');
  const panel = fs.readFileSync(path.join(out, `screen-${tongue}-${scheme}.webp`)).toString('base64'), dark = scheme === 'dark';
  await page.setContent(`<style>*{margin:0;box-sizing:border-box}body{height:640px;overflow:hidden;position:relative;font:500 14px -apple-system,system-ui;color:${dark ? '#eef2fc' : '#0b1433'};
    background:${dark ? 'radial-gradient(700px 520px at 80% 8%,#2747a8,transparent),radial-gradient(720px 560px at 12% 90%,#123a6b,transparent),#0b1230' : 'radial-gradient(700px 520px at 80% 8%,#a9c0ff,transparent),radial-gradient(720px 560px at 12% 90%,#bfe3f7,transparent),#dfe8f8'}}
    header{height:34px;padding:0 20px;display:flex;align-items:center;justify-content:space-between;background:${dark ? 'rgb(8 12 30/.4)' : 'rgb(255 255 255/.4)'}}
    .notch{position:absolute;left:50%;top:0;width:190px;height:34px;margin-left:-95px;background:#000;border-radius:0 0 12px 12px}
    .cord{position:absolute;left:50%;top:34px;width:6px;height:36px;margin-left:-3px;background:repeating-linear-gradient(35deg,#e5604d 0 5px,#a5241a 5px 8px)}
    .bead{position:absolute;left:50%;top:52px;width:84px;margin-left:-42px;filter:drop-shadow(0 12px 14px rgb(7 28 112/.4))}
    .panel{position:absolute;left:50%;top:150px;width:428px;margin-left:-214px;filter:drop-shadow(0 30px 40px rgb(7 20 70/.3))}</style>
    <header><b>Finder</b><span>09:41</span></header><div class="notch"></div><div class="cord"></div><img class="bead" src="data:image/svg+xml;base64,${bead}"><img class="panel" src="data:image/webp;base64,${panel}">`);
  await page.waitForTimeout(200);
  await toWebp(await page.screenshot(), path.join(out, `desktop-${tongue}-${scheme}.webp`));
  await page.close();
}

/** The card of Boncuk on the home page of the website. */
async function card() {
  const page = await browser.newPage({ viewport: { width: 640, height: 400 }, deviceScaleFactor: 2.5 });
  const bead = fs.readFileSync(path.join(root, 'design/icon/boncuk.svg')).toString('base64'), panel = fs.readFileSync(path.join(out, 'render-en-light.webp')).toString('base64');
  await page.setContent(`<style>*{margin:0}body{width:640px;height:400px;overflow:hidden;position:relative;background:radial-gradient(360px 260px at 20% 0,#dbe8fb,transparent),radial-gradient(300px 240px at 100% 100%,#f7d9cd,transparent),#b9cbec}
    i{position:absolute;left:157px;top:0;width:6px;height:128px;background:repeating-linear-gradient(35deg,#e5604d 0 5px,#a5241a 5px 8px)}
    .bead{position:absolute;left:70px;top:112px;width:180px;filter:drop-shadow(0 18px 20px rgb(7 28 112/.35))}.panel{position:absolute;left:298px;top:26px;width:320px;filter:drop-shadow(0 20px 26px rgb(7 20 70/.22))}</style>
    <i></i><img class="bead" src="data:image/svg+xml;base64,${bead}"><img class="panel" src="data:image/webp;base64,${panel}">`);
  await page.waitForTimeout(200);
  await toWebp(await page.screenshot(), path.join(site, 'src/assets/boncuk/card.webp'));
  await page.close();
}

try {
  fs.mkdirSync(out, { recursive: true });
  const looks = ['tr', 'en'].flatMap(tongue => ['light', 'dark'].map(scheme => [tongue, scheme]));
  await Promise.all(looks.map(async look => {
    for (const name of Object.keys(SCREENS)) await shoot(name, ...look);
    await desktop(...look);
  }));
  if (site) {
    await card();
    await Promise.all(MORE.map(async tongue => { for (const scheme of ['light', 'dark']) for (const name of SITE) await shoot(name, tongue, scheme); }));
  }
  if (problems.length) throw new Error(problems.join('\n'));
} finally {
  await browser.close();
  server.close();
}
