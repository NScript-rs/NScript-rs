// SPDX-License-Identifier: GPL-2.0-or-later
// Starts the engine and moves between the screens.

import { Engine } from './engine.js';
import { setLanguage, t } from './texts.js';
import { settings, save } from './settings.js';
import { hasMouse } from './device.js';
import { h, button, closeDialogs, toast } from './dom.js';
import { libraryScreen, gameScreen } from './library.js';
import { addScreen, copyScreen, checkScreen, dropTarget } from './add.js';
import { savesScreen } from './saves.js';
import { settingsScreen, helpScreen, licencesScreen } from './options.js';
import { playScreen } from './play.js';

const screens = {
  library: libraryScreen,
  game: gameScreen,
  add: addScreen,
  copy: copyScreen,
  check: checkScreen,
  saves: savesScreen,
  settings: settingsScreen,
  help: helpScreen,
  licences: licencesScreen,
  play: playScreen,
};

const root = document.getElementById('app');
// The browser's history has one entry for each screen above the library.
let stack = [{ name: 'library' }];
let view = null;
const pictures = new Map();

export const app = {
  version: '0.1.1',
  engine: null,
  /** Null until the first answer. */
  games: null,
  /** The game that is being copied, see add.js. */
  task: null,
  /** A game that is still saving after it was left. */
  closing: null,

  get screen() {
    return stack[stack.length - 1];
  },

  game(id) {
    return app.games?.find((game) => game.id === id);
  },

  go(name, params = {}) {
    app.screen.scroll = scrollY;
    stack.push({ name, ...params });
    history.pushState({ depth: stack.length - 1 }, '');
    render(true);
  },

  /** For screens that are over once their job is done. */
  replace(name, params = {}) {
    stack[stack.length - 1] = { name, ...params };
    history.replaceState({ depth: stack.length - 1 }, '');
    render(true);
  },

  back() {
    if (stack.length > 1) history.back();
  },

  toLibrary() {
    if (stack.length > 1) history.go(1 - stack.length);
  },

  /** Draws the screen again after something changed, unless a game is running. */
  rerender() {
    if (app.screen.name !== 'play') render(false);
  },

  taskChanged() {
    view?.update?.();
  },

  async refresh() {
    try {
      app.games = await app.engine.call({ call: 'library' });
    } catch (error) {
      toast(error.message);
      app.games ??= [];
    }
    forgetPictures();
    if (app.screen.name !== 'help') app.rerender();
  },

  /** Must be called in a click handler, so that sound may start on iPhones. */
  start(game, resumes) {
    if (app.closing) {
      toast(t('saving_place'));
      return;
    }
    if (!settings.seenHelp && !hasMouse()) app.go('help', { id: game.id, resumes });
    else app.go('play', { game, resumes });
  },

  /** The picture of a game, or a coloured tile with its title while there is none. */
  picture(game, path, className = '') {
    let hash = 0;
    const title = game.title ?? game.id;
    for (const letter of title) hash = (hash * 31 + letter.codePointAt(0)) | 0;
    const node = h('div', { class: `picture tile-${Math.abs(hash) % 6} ${className}` },
      h('span', { class: 'picture-title', 'aria-hidden': 'true' }, title));
    if (!path) return node;
    // The engine writes new pictures to the same file.
    const key = `${path}|${game.continuedAt}`;
    let kept = pictures.get(key);
    if (!kept) {
      kept = { url: null };
      kept.promise = app.engine.fileUrl(path).then((url) => {
        kept.url = url;
        return url;
      });
      pictures.set(key, kept);
    }
    const show = (url) => node.replaceChildren(h('img', { src: url, alt: '' }));
    if (kept.url) show(kept.url);
    else kept.promise.then(show, () => {});
    return node;
  },
};

function forgetPictures() {
  const used = new Set();
  for (const game of app.games) {
    used.add(`${game.cover}|${game.continuedAt}`);
    used.add(`${game.lastPicture}|${game.continuedAt}`);
  }
  for (const [key, kept] of pictures) {
    if (used.has(key)) continue;
    pictures.delete(key);
    kept.promise.then((url) => URL.revokeObjectURL(url), () => {});
  }
}

function render(isNew) {
  const entry = app.screen;
  const focused = isNew ? null : document.activeElement?.dataset?.key;
  const top = isNew ? entry.scroll ?? 0 : scrollY;
  if (isNew && view?.dispose) leaveGame(view);
  view = screens[entry.name](app, entry);
  if (!view) {
    app.toLibrary();
    return;
  }
  document.documentElement.classList.toggle('is-playing', entry.name === 'play');
  root.replaceChildren(view);
  view.mounted?.();
  scrollTo(0, top);
  if (focused) root.querySelector(`[data-key="${CSS.escape(focused)}"]`)?.focus({ preventScroll: true });
  else if (isNew && entry.name !== 'play') {
    const heading = root.querySelector('h1');
    heading?.setAttribute('tabindex', '-1');
    heading?.focus({ preventScroll: true });
  }
}

/** Leaving the play screen saves the place and ends the game. */
function leaveGame(left) {
  app.closing = left.dispose().then(async () => {
    app.closing = null;
    await app.refresh();
  });
}

addEventListener('popstate', (event) => {
  const depth = event.state?.depth ?? 0;
  if (!app.engine) return;
  closeDialogs();
  if (depth >= stack.length) {
    // "Forward": those screens are gone.
    history.go(stack.length - 1 - depth);
    return;
  }
  if (depth === stack.length - 1) return;
  const left = stack.splice(depth + 1);
  // A game is left for the library, not for the screen it was started from.
  if (left.some((entry) => entry.name === 'play') && depth > 0) history.go(-depth);
  else render(true);
});

addEventListener('beforeunload', (event) => {
  if (app.task?.running) event.preventDefault();
});

export function applyLanguage() {
  const code = setLanguage(settings.language);
  // The engine writes its messages in the same language.
  return app.engine?.call({ call: 'language', code });
}

export async function chooseLanguage(language) {
  save({ language });
  await applyLanguage();
  await app.refresh();
}

function message(text, ...more) {
  return h('div', { class: 'screen centered' }, h('p', { role: 'status' }, text), ...more);
}

async function start() {
  // Entries of an earlier visit of this page lead nowhere.
  if (history.state?.depth > 0) history.go(-history.state.depth);
  history.replaceState({ depth: 0 }, '');
  history.scrollRestoration = 'manual';
  const language = setLanguage(settings.language);
  root.replaceChildren(h('div', { class: 'screen centered' },
    h('div', { class: 'spinner', role: 'progressbar', 'aria-label': t('loading') })));
  navigator.serviceWorker?.register('sw.js').catch(() => {});
  try {
    app.engine = await Engine.start({ language });
    await app.engine.call({ call: 'language', code: language });
  } catch (error) {
    app.engine = null;
    const known = {
      'open-elsewhere': 'start_elsewhere',
      unsupported: 'start_unsupported',
      private: 'start_private',
    }[error.code];
    root.replaceChildren(message(known ? t(known) : `${t('start_failed')} ${error.message ?? ''}`,
      button(t('try_again'), () => location.reload())));
    return;
  }
  dropTarget(app);
  render(true);
  await app.refresh();
  addEventListener('languagechange', () => {
    if (settings.language === 'auto' && app.screen.name !== 'play') chooseLanguage('auto');
  });
  // Another visit may have changed things, for example the day.
  document.addEventListener('visibilitychange', () => {
    if (!document.hidden && app.screen.name === 'library') app.refresh();
  });
}

start();
