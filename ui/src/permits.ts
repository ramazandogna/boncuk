import { call, type Grant, type Permission, type Snapshot } from './api';
import { icon, type Icon } from './icons';
import { w, type Word } from './words';

const ROWS: [Permission, Icon, Word, Word][] = [
  ['screen', 'screen', 'permitScreen', 'permitScreenNote'],
  ['microphone', 'microphone', 'microphone', 'permitMicrophoneNote'],
  ['camera', 'camera', 'camera', 'permitCameraNote'],
  ['documents', 'file', 'documents', 'permitDocumentsNote'],
];

const control = (name: Permission, grant: Grant) => grant === 'granted'
  ? `<span class="ok">${icon('check')}${w('allowed')}</span>`
  : `<button class="pl d" data-a="permit" data-v="${name}">${w(grant === 'denied' ? 'openSystem' : 'allow')}</button>`;

export const permit = (name: string) => name === 'documents' ? call('permit_documents') : call('permit', { name });

/** The same rows in the story and in the settings. */
export const permits = (app: Snapshot) => ROWS.map(([name, sign, word, note]) =>
  `<div class="st permit"><span class="ic">${icon(sign)}</span><span>${w(word)}<small>${w(note)}</small></span>${control(name, app.permissions[name])}</div>`).join('');

export const complete = (app: Snapshot) => ROWS.every(([name]) => app.permissions[name] === 'granted');
