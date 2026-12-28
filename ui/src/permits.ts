import { call, type Grant, type Permission, type Snapshot } from './api';
import { icon, type Icon } from './icons';
import { w, type Word } from './words';

const ROWS: [Permission, Icon, Word, Word][] = [
  ['screen', 'screen', 'permitScreen', 'permitScreenNote'],
  ['microphone', 'microphone', 'microphone', 'permitMicrophoneNote'],
  ['camera', 'camera', 'camera', 'permitCameraNote'],
  ['documents', 'file', 'documents', 'permitDocumentsNote'],
  ['notifications', 'news', 'notifications', 'permitNotificationsNote'],
];

const control = (name: Permission, grant: Grant) => grant === 'granted'
  ? `<span class="ok">${icon('check')}${w('allowed')}</span>`
  : `<button class="pl d" data-a="permit" data-v="${name}">${w(grant === 'denied' ? 'openSystem' : 'allow')}</button>`;

export const permit = (name: string) => name === 'documents' ? call('permit_documents') : call('permit', { name });

/** It belongs to the clipboard and is asked for there, not in the first start. */
const PASTE: typeof ROWS = [['paste', 'clipboard', 'permitPaste', 'permitPasteNote']];

/** The rows in the first start and in the settings, or only one of them. */
export const permits = (app: Snapshot, only?: Permission) => (only ? [...ROWS, ...PASTE].filter(([name]) => name === only) : ROWS).map(([name, sign, word, note]) =>
  `<div class="st permit"><span class="ic">${icon(sign)}</span><span>${w(word)}<small>${w(note)}</small></span>${control(name, app.permissions[name])}</div>`).join('');

export const complete = (app: Snapshot) => ROWS.every(([name]) => app.permissions[name] === 'granted');

/** What macOS can still be asked for. The screen comes last: its question leads to System
 *  Settings, and it works only after Boncuk was opened again. */
export const unasked = (app: Snapshot) => (['microphone', 'camera', 'documents', 'notifications', 'screen'] as const).filter(name => app.permissions[name] === 'unasked');
