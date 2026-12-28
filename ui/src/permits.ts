import { call, type Grant, type Permission, type Snapshot } from './api';
import { icon, type Icon } from './icons';
import { onWindows, w, type Word } from './words';

const ROWS = [
  ['screen', 'screen', 'permitScreen', 'permitScreenNote'],
  ['microphone', 'microphone', 'microphone', 'permitMicrophoneNote'],
  ['camera', 'camera', 'camera', 'permitCameraNote'],
  ['documents', 'file', 'documents', 'permitDocumentsNote'],
  ['shots', 'picture', 'permitShots', 'permitShotsNote'],
  ['notifications', 'news', 'notifications', 'permitNotificationsNote'],
  ['paste', 'clipboard', 'permitPaste', 'permitPasteNote'],
].filter(([name]) => !(onWindows && (name === 'shots' || name === 'paste'))) as [Permission, Icon, Word, Word][];

const control = (name: Permission, grant: Grant) => grant === 'granted'
  ? `<span class="ok">${icon('check')}${w('allowed')}</span>`
  : `<button class="pl d" data-a="permit" data-v="${name}">${w(grant === 'denied' ? 'openSystem' : 'allow')}</button>`;

export const permit = (name: string) => name === 'documents' ? call('permit_documents') : name === 'shots' ? call('permit_shots') : call('permit', { name });

/** The rows in the first start and in the settings, or only one of them. */
export const permits = (app: Snapshot, only?: Permission) => ROWS.filter(([name]) => !only || name === only).map(([name, sign, word, note]) =>
  `<div class="st permit"><span class="ic">${icon(sign)}</span><span>${w(word)}<small>${w(note)}</small></span>${control(name, app.permissions[name])}</div>`).join('');

export const complete = (app: Snapshot) => ROWS.every(([name]) => app.permissions[name] === 'granted');

/** What macOS can still be asked for. The last two lead to System Settings, and the
 *  screen works only after Boncuk was opened again. */
export const unasked = (app: Snapshot) => (['microphone', 'camera', 'documents', 'shots', 'notifications', 'paste', 'screen'] as const).filter(name => app.permissions[name] === 'unasked');
