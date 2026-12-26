import './style.css';
import { onWindows } from './words';

const view = new URLSearchParams(location.search).get('view') ?? 'panel';
document.body.dataset.view = view;
if (onWindows) document.documentElement.dataset.windows = '';
// The browser's own menu has nothing to offer here.
addEventListener('contextmenu', event => event.preventDefault());

if (view === 'settings') void import('./settings').then(page => page.start());
else if (view === 'clips') void import('./clips').then(page => page.start());
else if (view === 'player') void import('./player').then(page => page.start());
else void import('./panel').then(page => page.start());
