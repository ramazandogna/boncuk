// Renders every screen of the prototype to design/screens/{light,dark}/*.webp.
// Usage: CHROME="/Applications/Google Chrome.app/Contents/MacOS/Google Chrome" node design/tools/screens.mjs
import { spawn } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const chrome = process.env.CHROME ?? '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome';
if (!fs.existsSync(chrome)) throw new Error(`Chrome not found at ${chrome}. Set the CHROME variable.`);

const page = pathToFileURL(path.join(root, 'prototype/index.html')).href;
const profile = fs.mkdtempSync(path.join(os.tmpdir(), 'boncuk-screens-'));
const browser = spawn(chrome, ['--headless=new', '--remote-debugging-port=0', `--user-data-dir=${profile}`, 'about:blank']);
const wait = ms => new Promise(done => setTimeout(done, ms));

const port = await new Promise((resolve, reject) => {
  const timer = setTimeout(() => reject(new Error('Chrome did not start')), 15000);
  browser.stderr.on('data', data => {
    const match = /ws:\/\/[^:]+:(\d+)/.exec(data);
    if (match) { clearTimeout(timer); resolve(match[1]); }
  });
});

// One tab per theme, so both themes render at the same time.
async function render(theme) {
  const tab = await (await fetch(`http://127.0.0.1:${port}/json/new?about:blank`, { method: 'PUT' })).json();
  const socket = new WebSocket(tab.webSocketDebuggerUrl);
  await new Promise(done => { socket.onopen = done; });
  let id = 0;
  const pending = new Map();
  socket.onmessage = event => {
    const message = JSON.parse(event.data);
    if (!message.id) return;
    const { resolve, reject } = pending.get(message.id);
    message.error ? reject(new Error(message.error.message)) : resolve(message.result);
  };
  const send = (method, params = {}) => new Promise((resolve, reject) => {
    pending.set(++id, { resolve, reject });
    socket.send(JSON.stringify({ id, method, params }));
  });
  const run = async expression => {
    const { result, exceptionDetails } = await send('Runtime.evaluate', { expression, returnByValue: true });
    if (exceptionDetails) throw new Error(exceptionDetails.exception?.description ?? exceptionDetails.text);
    return result.value;
  };

  const out = path.join(root, 'screens', theme);
  fs.mkdirSync(out, { recursive: true });
  await send('Emulation.setEmulatedMedia', { features: [{ name: 'prefers-color-scheme', value: theme }] });
  await send('Emulation.setDeviceMetricsOverride', { width: 1180, height: 800, deviceScaleFactor: 2, mobile: false });
  await send('Emulation.setScrollbarsHidden', { hidden: true });
  await send('Page.enable');
  await send('Page.navigate', { url: page });
  await wait(1200);

  const shoot = async (name, selector) => {
    const box = await run(`(() => { const r = document.querySelector(${JSON.stringify(selector)}).getBoundingClientRect();
      return { x: r.x + scrollX, y: r.y + scrollY, width: r.width, height: r.height } })()`);
    const { data } = await send('Page.captureScreenshot',
      { format: 'webp', quality: 88, captureBeyondViewport: true, clip: { ...box, scale: 1 } });
    fs.writeFileSync(path.join(out, `${name}.webp`), Buffer.from(data, 'base64'));
  };

  for (const name of await run(`[...document.querySelectorAll('[data-f]')].map(e => e.dataset.f)`)) {
    await shoot(name, `[data-f="${name}"]`);
  }
  for (let step = 0; step < 4; step++) {
    if (step) await run(`document.querySelector('#hk [data-h="${step}"]').click()`);
    await wait(900);
    await shoot(`story-${step + 1}`, '#d');
  }
  await run(`document.querySelector('[data-y=orta]').click()`);
  await wait(1800);
  await run(`document.querySelector('#pw [data-v=cam]').click()`);
  await run('document.activeElement.blur()');
  await wait(300);
  await shoot('desktop', '#d');
  socket.close();
}

try {
  await Promise.all(['light', 'dark'].map(render));
} finally {
  browser.kill();
  await wait(300);
  fs.rmSync(profile, { recursive: true, force: true });
}
