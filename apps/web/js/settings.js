// SPDX-License-Identifier: GPL-2.0-or-later
// Settings, kept in localStorage. Without it they last until the page is closed.

const KEY = 'nscript-settings';

const defaults = {
  language: 'auto',
  showText: true,
  textSize: 20,
  smooth: true,
  skip: 'game', // game, all, read
  side: 'both', // both, left, right
  seenHelp: false,
  seenIosNote: false,
  encodings: {},
};

function load() {
  try {
    const kept = JSON.parse(localStorage.getItem(KEY));
    return { ...defaults, ...kept, encodings: { ...kept?.encodings } };
  } catch {
    return { ...defaults, encodings: {} };
  }
}

export const settings = load();

export function save(changes) {
  Object.assign(settings, changes);
  try {
    localStorage.setItem(KEY, JSON.stringify(settings));
  } catch {
    // Kept for this visit only.
  }
}

export function encodingOf(id) {
  return Object.hasOwn(settings.encodings, id) ? settings.encodings[id] : null;
}

export function setEncoding(id, encoding) {
  const encodings = { ...settings.encodings };
  if (encoding == null) delete encodings[id];
  else encodings[id] = encoding;
  save({ encodings });
}

export const skipsNewText = () => ({ game: null, all: true, read: false })[settings.skip] ?? null;
