// The drawings of the prototype. All of them are our own.

let uid = 0;
export const bead = (live = false) => {
  const u = `b${uid++}`;
  return `<defs><radialGradient id="${u}" cx=".36" cy=".27" r=".86"><stop stop-color="#3c69ea"/><stop offset=".42" stop-color="#1238b8"/><stop offset="1" stop-color="#071c70"/></radialGradient><radialGradient id="${u}w" cx=".4" cy=".3" r=".9"><stop offset=".5" stop-color="#fff"/><stop offset="1" stop-color="#cfdcf2"/></radialGradient></defs><path d="M49 8C71 6 92 24 93.500 50C95 76 76 95.500 51 96C25 96.500 6 78 6.500 53C7 28 26 10 49 8z" fill="url(#${u})"/><path d="M12 62C16 82 32 92.500 51 92.500C70 92 85 80 89.500 62C82 78 68 86 51 86.500C33 87 19 78 12 62z" fill="#5f90ff" opacity=".5"/><ellipse cx="49.500" cy="19" rx="6" ry="4.700" fill="#030b35"/><path d="M43.700 20.500Q49.500 26 55.300 20.500" fill="none" stroke="#86a9ff" stroke-width="1.300" stroke-linecap="round"/><path d="M53 33C68 32.500 78 43 77.500 57C77 71 66 80.500 52 80C38 79.500 28 70 28.500 56C29 43 39 33.500 53 33z" fill="url(#${u}w)"/><g class="ey"><path d="M54 42C63.500 42 69.500 49 69 57.500C68.500 66 62 72 53.500 71.500C45 71 39 65 39.500 56.500C40 48 46 42 54 42z" fill="#4aa9e4"/><path class="gb" d="M54.500 49.500C59.500 49.500 62.500 53 62.200 57.500C62 62 58.500 65 54 64.800C49.500 64.500 46.500 61 46.800 56.800C47 52.500 50 49.500 54.500 49.500z" fill="#070a14" ${live ? 'style="fill:#d1301f"' : ''}/></g><path d="M17 45C19 31 27 22 37 18" fill="none" stroke="#fff" stroke-width="4.500" stroke-linecap="round" opacity=".82"/><circle cx="15.800" cy="54" r="2.200" fill="#fff" opacity=".7"/>`;
};
const loop = `<path d="M50 1Q41 8 46.500 19M50 1Q58 8 52.500 19" fill="none" stroke="#8e1c13" stroke-width="7" stroke-linecap="round"/><path d="M50 1Q41 8 46.500 19M50 1Q58 8 52.500 19" fill="none" stroke="#d8432f" stroke-width="4" stroke-dasharray="3.500 2" stroke-linecap="butt"/><ellipse cx="50" cy="0" rx="7.500" ry="6" fill="#c8342a"/><path d="M45 2Q50-5 55-1M46 4Q52 1 56 2" fill="none" stroke="#8e1c13" stroke-width="1.500" stroke-linecap="round"/>`;
export const logo = () => `<svg class="lo" viewBox="4 -7 92 105" aria-hidden="true">${bead()}${loop}</svg>`;

export type Eye = 'calm' | 'ask' | 'live' | 'count';
export const eye = (state: Eye, count = 0) => `<svg viewBox="0 0 100 100" aria-hidden="true"><circle cx="50" cy="50" r="49" fill="#1238b0"/><circle cx="50" cy="50" r="48.3" fill="none" stroke="#fff" stroke-opacity=".28" stroke-width="1.4"/><circle cx="50" cy="50" r="33" fill="#fff"/><circle cx="50" cy="50" r="23" fill="${state === 'calm' ? '#4aa9e4' : '#d1301f'}"/>${{
  live: '<rect x="41.5" y="41.5" width="17" height="17" rx="4" fill="#fff"/>',
  count: count ? `<text x="50" y="62" text-anchor="middle" fill="#fff" font-size="33" font-weight="700" font-family="-apple-system,system-ui">${count}</text>` : '<circle cx="50" cy="50" r="5" fill="#fff"/>',
  ask: '<circle cx="50" cy="50" r="9.5" fill="#fff"/>',
  calm: '<circle cx="50" cy="50" r="11.5" fill="#070a14"/>',
}[state]}<path d="M13 40C17 26 27 16 40 12.5" fill="none" stroke="#fff" stroke-width="3.6" stroke-linecap="round" opacity=".8"/></svg>`;

export const coffee = '<svg viewBox="0 0 110 110" aria-hidden="true"><path d="M54 4C82 2 105 24 106 53C107 83 85 106 56 107C27 107.500 4 86 4 57C4 28 26 6 54 4z" fill="#1238b0"/><path d="M14 41C18 25 30 14 45 11" fill="none" stroke="#fff" stroke-width="3.400" stroke-linecap="round" opacity=".8"/><circle cx="55" cy="56" r="38" fill="#fff"/><circle cx="55" cy="56" r="31" fill="#4aa9e4"/><path d="M74 40 86 30a5.500 5.500 0 0 1 8 8L82 49" fill="none" stroke="#fff" stroke-width="6" stroke-linejoin="round"/><circle cx="56.500" cy="58" r="24.500" fill="#0b1433" opacity=".16"/><circle cx="55" cy="56" r="24" fill="#fff"/><circle cx="55" cy="56" r="20" fill="#8a5a36"/><path d="M55 38.500a17.500 17.500 0 1 1-12 30.200C47 66 45 61 49 58C54 54 47 47 55 38.500z" fill="#2a130a"/><circle cx="46" cy="49" r="1.800" fill="#c79566"/><circle cx="43.500" cy="54.500" r="1.200" fill="#c79566"/></svg>';

const drawings = {
  grip: '<path stroke-width="2.600" d="M9.500 6.500h0M14.500 6.500h0M9.500 12h0M14.500 12h0M9.500 17.500h0M14.500 17.500h0"/>',
  down: '<path d="m7 10 5 5 5-5"/>',
  again: '<path d="M19.5 12a7.5 7.5 0 1 1-2.300-5.400M19.500 4v4.200h-4.200"/>',
  check: '<path d="M5 12.500l4.500 4.500L19 7.500"/>',
  bead: '<path d="M12 3v4"/><circle cx="12" cy="14" r="7"/><circle cx="12" cy="14" r="2.6"/>',
  full: '<path d="M9 4H6a2 2 0 0 0-2 2v3M15 4h3a2 2 0 0 1 2 2v3M9 20H6a2 2 0 0 1-2-2v-3M15 20h3a2 2 0 0 0 2-2v-3"/>',
  unfull: '<path d="M4 9h3a2 2 0 0 0 2-2V4M20 9h-3a2 2 0 0 1-2-2V4M4 15h3a2 2 0 0 1 2 2v3M20 15h-3a2 2 0 0 0-2 2v3"/>',
  minus: '<path d="M6 12h12"/>',
  plus: '<path d="M6 12h12M12 6v12"/>',
  microphone: '<rect x="9" y="3" width="6" height="11" rx="3"/><path d="M5.500 11.500a6.500 6.500 0 0 0 13 0M12 18v3"/>',
  sound: '<path d="M3 9.500v5h3.300L11 18.500v-13L6.300 9.500zM14.800 9.300a4 4 0 0 1 0 5.400M17.700 6.500a8 8 0 0 1 0 11"/>',
  keyboard: '<rect x="3" y="6" width="18" height="12" rx="3"/><path d="M7 10h.1M12 10h.1M17 10h.1M8 14h8"/>',
  camera: '<rect x="3" y="7" width="12" height="10" rx="3"/><path d="m15 11 6-3.200v8.400L15 13"/>',
  picture: '<rect x="3" y="5" width="18" height="14" rx="3.500"/><circle cx="8.500" cy="10" r="1.500"/><path d="m4 17 5-4.500 3.500 3 3.500-3.500 4.500 4.500"/>',
  settings: '<path d="M4 7.500h8.500M18.500 7.500H20M4 16.500h1.500M11.500 16.500H20"/><circle cx="15.500" cy="7.500" r="3"/><circle cx="8.500" cy="16.500" r="3"/>',
  close: '<path d="m7 7 10 10M17 7 7 17"/>',
  trash: '<path d="M5 7h14M10 4h4M7 7l1 13h8l1-13M10.500 11v5M13.500 11v5"/>',
  clipboard: '<rect x="5.500" y="5" width="13" height="15.500" rx="3"/><path d="M9.500 3.500h5v3h-5zM9 11.500h6M9 15.500h4"/>',
  text: '<path d="M5 7h14M5 12h14M5 17h8"/>',
  link: '<path d="M10 14a4 4 0 0 0 5.700 0l3-3a4 4 0 0 0-5.700-5.700l-1 1M14 10a4 4 0 0 0-5.700 0l-3 3a4 4 0 0 0 5.700 5.700l1-1"/>',
  search: '<circle cx="10.800" cy="10.800" r="6.300"/><path d="m15.500 15.500 4.500 4.500"/>',
  hand: '<path d="M8.500 12V6a1.500 1.500 0 0 1 3 0v5M11.500 10.500V4.800a1.500 1.500 0 0 1 3 0V11M14.500 11V6.800a1.500 1.500 0 0 1 3 0V14c0 4-2.300 6.500-5.500 6.500-2.500 0-3.900-1-5.200-3.200L4.700 13.700c-.8-1.400 1.100-2.700 2.200-1.400l1.600 1.900"/>',
  folder: '<path d="M3.500 8V7a2.500 2.500 0 0 1 2.500-2.500h3.200l2.300 2.500H18A2.500 2.500 0 0 1 20.500 9.500V16A2.500 2.500 0 0 1 18 18.500H6A2.500 2.500 0 0 1 3.500 16zM3.500 10.500h17"/>',
  file: '<path d="M7 3.500h6.500L18 8v12.500H7zM13.500 3.500V8H18"/>',
  look: '<path d="M2.500 12S6 5.500 12 5.500 21.500 12 21.500 12 18 18.500 12 18.500 2.500 12 2.500 12z"/><circle cx="12" cy="12" r="2.800"/>',
  left: '<path d="M14.500 6.500L9 12l5.500 5.500"/>',
  right: '<path d="M9.500 6.500L15 12l-5.500 5.500"/>',
  back: '<path d="M11 6.500L5.500 12l5.500 5.500M18.500 6.500L13 12l5.500 5.500"/>',
  back10: '<path d="M4.500 11.500a7.500 7.500 0 1 0 3.400-6.200M8.800 2.500 7.500 5.600l3.200 1.200"/><text x="12" y="14.600" text-anchor="middle" font-size="7.500" font-weight="700" fill="currentColor" stroke="none">10</text>',
  on10: '<path d="M19.500 11.500a7.500 7.500 0 1 1-3.400-6.200M15.200 2.500l1.300 3.100-3.200 1.200"/><text x="12" y="14.600" text-anchor="middle" font-size="7.500" font-weight="700" fill="currentColor" stroke="none">10</text>',
  mute: '<path d="M3 9.500v5h3.300L11 18.500v-13L6.300 9.500zM15.500 9.500l5 5M20.500 9.500l-5 5"/>',
  play: '<path d="M7.500 5.500v13l10-6.500z" fill="currentColor"/>',
  pause: '<path d="M9 6v12M15 6v12" stroke-width="2.600"/>',
  shrink: '<path d="M4 10h6V4M20 14h-6v6M10 10 4 4M14 14l6 6"/>',
  copy: '<rect x="8" y="8" width="12" height="12" rx="3"/><path d="M5 15.500A2.500 2.500 0 0 1 4 13.500V7a3 3 0 0 1 3-3h6.500a2.500 2.500 0 0 1 2 1"/>',
  captions: '<rect x="3" y="5" width="18" height="14" rx="3.500"/><path d="M7 11h4M13.500 11H17M7 15h7M16.500 15h.5"/>',
  general: '<circle cx="12" cy="12" r="8"/><circle cx="12.500" cy="12.500" r="3"/>',
  screen: '<rect x="3" y="5" width="18" height="12" rx="3"/><path d="M9 20.500h6"/>',
  news: '<path d="M4 10v4h3l8 4V6l-8 4zM18.500 9.500a4 4 0 0 1 0 5M8 14.500 9.500 19"/>',
  info: '<circle cx="12" cy="12" r="8"/><path d="M12 11v5M12 8v.1"/>',
};

export type Icon = keyof typeof drawings;
export const icon = (name: Icon, off = false) =>
  `<svg class="g" viewBox="0 0 24 24" aria-hidden="true">${drawings[name]}${off ? '<path d="M4 4 20 20" stroke="var(--shu)" stroke-width="2"/>' : ''}</svg>`;
