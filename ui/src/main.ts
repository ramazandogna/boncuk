import './style.css';
import { call } from './api';
import { onWindows } from './words';

const view = new URLSearchParams(location.search).get('view') ?? 'panel';
document.body.dataset.view = view;
if (onWindows) document.documentElement.dataset.windows = '';
// The browser's own menu has nothing to offer here.
addEventListener('contextmenu', event => event.preventDefault());

// The panel and the clipboard leave the other app in front, and macOS shows the pointer
// that this one wants. So Boncuk is told when it is over something to press.
if (!onWindows && (view === 'panel' || view === 'clips')) {
  let hand = false;
  const tell = (next: boolean) => { if (next !== hand) void call('hand', { on: hand = next }); };
  addEventListener('pointerover', event => tell(!!(event.target as Element).closest?.(':is(button, select, summary, [role=slider], [role=option]):not(:disabled)')));
  document.documentElement.addEventListener('pointerleave', () => tell(false));
}

if (view === 'settings') void import('./settings').then(page => page.start());
else if (view === 'clips') void import('./clips').then(page => page.start());
else if (view === 'player') void import('./player').then(page => page.start());
else void import('./panel').then(page => page.start());
