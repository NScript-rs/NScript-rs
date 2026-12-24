// SPDX-License-Identifier: GPL-2.0-or-later
// Bringing a game in: picking or dropping it, the copy and what was found.

import { t, plural, size, percent } from './texts.js';
import { canPickFolder, hasMouse } from './device.js';
import {
  h, button, card, row, page, toast,
} from './dom.js';

const ARCHIVE = /\.(zip|7z|rar|cbz|exe|001)$/i;

/** Copies one game. It goes on when its screen is left. */
async function copy(app, name, total, work) {
  const task = { name, done: 0, total, running: true, id: null, error: null };
  app.task = task;
  if (app.screen.name === 'add') app.replace('copy');
  else if (app.screen.name !== 'copy') app.go('copy');
  else app.rerender();
  const progress = (done, all) => {
    if (app.task !== task) return;
    task.done = done;
    task.total = all;
    app.taskChanged();
  };
  let lock = null;
  try {
    // A long copy should not stop because the device went to sleep.
    lock = await navigator.wakeLock?.request('screen').catch(() => null);
    const { usage, quota } = await app.engine.storage();
    if (usage != null && quota != null && total > quota - usage) throw new Error(t('no_space', size(total)));
    if (app.task !== task) return;
    task.id = await work(progress);
  } catch (error) {
    if (app.task !== task) return;
    if (error.code === 'stopped') {
      app.task = null;
      app.rerender();
      return;
    }
    task.error = error.message || t('cannot_read');
  } finally {
    lock?.release().catch(() => {});
  }
  if (app.task !== task) return;
  task.running = false;
  await app.refresh();
  if (app.task === task && task.id != null && app.screen.name === 'copy') {
    app.task = null;
    app.replace('check', { id: task.id });
  }
}

function addArchive(app, file) {
  return copy(app, file.name, file.size, (progress) => app.engine.addArchive(file, progress));
}

function addFolder(app, files, name) {
  if (!files.length) {
    toast(t('cannot_read'));
    return null;
  }
  const total = files.reduce((sum, { file }) => sum + file.size, 0);
  return copy(app, name, total, (progress) => app.engine.addFolder(files, name, progress));
}

function busy(app) {
  if (!app.task?.running) return false;
  toast(t('one_at_a_time'));
  return true;
}

/** Files of a picked folder. Their paths start with the name of the folder. */
function picked(app, list) {
  let name = 'Game';
  const files = [...list].map((file) => {
    const parts = (file.webkitRelativePath || file.name).split('/');
    if (parts.length > 1) name = parts.shift();
    return { path: parts.join('/'), file };
  });
  addFolder(app, files, name);
}

async function walk(entry, path, files) {
  if (entry.isFile) {
    const file = await new Promise((resolve, reject) => entry.file(resolve, reject));
    files.push({ path: path + entry.name, file });
    return;
  }
  const reader = entry.createReader();
  // A reader gives at most 100 entries at a time, and an empty list at the end.
  for (;;) {
    const batch = await new Promise((resolve, reject) => reader.readEntries(resolve, reject));
    if (!batch.length) return;
    for (const child of batch) await walk(child, `${path}${entry.name}/`, files);
  }
}

async function dropped(app, entries, plain) {
  if (busy(app)) return;
  try {
    const [first] = entries;
    if (entries.length === 1 && first.isFile && ARCHIVE.test(first.name)) {
      addArchive(app, await new Promise((resolve, reject) => first.file(resolve, reject)));
      return;
    }
    if (!entries.length) {
      if (plain) addArchive(app, plain);
      return;
    }
    const files = [];
    let name = 'Game';
    if (entries.length === 1 && first.isDirectory) {
      await walk(first, '', files);
      // Paths are from the dropped folder itself.
      for (const file of files) file.path = file.path.slice(first.name.length + 1);
      name = first.name;
    } else {
      for (const entry of entries) await walk(entry, '', files);
    }
    addFolder(app, files, name);
  } catch (error) {
    toast(error.message || t('cannot_read'));
  }
}

/** Takes an archive or folder dropped anywhere outside a game. */
export function dropTarget(app) {
  const overlay = document.getElementById('drop');
  let depth = 0;
  const hasFiles = (event) => event.dataTransfer?.types.includes('Files');
  const allowed = () => !['play', 'help'].includes(app.screen.name) && !document.querySelector('dialog');
  const hide = () => {
    depth = 0;
    overlay.hidden = true;
  };
  addEventListener('dragenter', (event) => {
    if (!hasFiles(event) || !allowed()) return;
    event.preventDefault();
    depth += 1;
    overlay.textContent = t('drop_now');
    overlay.hidden = false;
  });
  addEventListener('dragleave', () => {
    depth -= 1;
    if (depth <= 0) hide();
  });
  addEventListener('dragover', (event) => {
    if (hasFiles(event)) event.preventDefault();
  });
  addEventListener('drop', (event) => {
    if (!hasFiles(event)) return;
    // Otherwise the browser would open the file instead of the page.
    event.preventDefault();
    hide();
    if (!allowed()) return;
    // The entries must be taken before the event is over.
    const entries = [...event.dataTransfer.items]
      .map((item) => item.webkitGetAsEntry?.())
      .filter(Boolean);
    dropped(app, entries, event.dataTransfer.files[0]);
  });
}

/** A button that opens a file picker. */
function picker(app, title, text, symbol, key, attributes, take) {
  const input = h('input', {
    type: 'file', hidden: true, ...attributes,
    onchange: () => {
      if (input.files.length && !busy(app)) take(input.files);
      input.value = '';
    },
  });
  return [row({ title, text, symbol, key, onclick: () => input.click() }), input];
}

export function addScreen(app) {
  return page({
    title: t('add_game'),
    onBack: app.back,
    content: [
      card(
        // No `accept`: iPhones would grey out 7z and rar files.
        picker(app, t('open_archive'), t('open_archive_text'), 'archive', 'archive', {},
          (files) => addArchive(app, files[0])),
        canPickFolder && picker(app, t('choose_folder'), t('choose_folder_text'), 'folder', 'folder',
          { webkitdirectory: true, multiple: true }, (files) => picked(app, files)),
      ),
      hasMouse() && h('div', { class: 'drop-hint' }, t('drop_hint')),
      h('p', { class: 'quiet' }, `${t('copied_into_app')} ${t('stays_here')}`),
    ],
  });
}

function bar(task) {
  const node = h('progress', { 'aria-label': t('copied_label'), max: '1' });
  if (task.total > 0) node.value = task.done / task.total;
  return node;
}

/** A copy that goes on while the player is elsewhere. */
export function copyNotice(app) {
  const task = app.task;
  if (!task) return null;
  const key = task.error ? 'adding_failed' : task.id != null ? 'added_name' : 'copying_name';
  return h('button', {
    type: 'button', class: 'card notice', 'data-key': 'notice',
    onclick: () => {
      if (task.id == null) {
        app.go('copy');
        return;
      }
      app.task = null;
      app.go('check', { id: task.id });
    },
  }, h('span', null, t(key, task.name)), task.running && bar(task));
}

export function copyScreen(app) {
  const task = app.task;
  if (!task) return null;
  const amount = h('span');
  const part = h('span');
  const progress = bar(task);
  const stop = () => {
    if (task.running) app.engine.stopAdding();
    app.task = null;
    app.back();
  };
  const view = page({
    title: t('add_game'),
    onBack: app.back,
    content: [
      h('div', null,
        h('h2', { class: 'headline' }, task.name || t('preparing')),
        task.error
          ? h('p', { class: 'error', role: 'alert' }, task.error)
          : h('p', { class: 'quiet' }, `${t('copying_note')} ${t('keep_open')}`)),
      !task.error && h('div', null, progress, h('div', { class: 'progress-line' }, amount, part)),
      !task.error && h('p', { class: 'quiet' }, t('copy_footnote')),
    ],
    bottom: [button(t(task.error ? 'close' : 'stop_copying'), stop, { kind: 'outlined', 'data-key': 'stop' })],
  });
  view.update = () => {
    if (app.task !== task || !(task.total > 0)) return;
    progress.value = task.done / task.total;
    amount.textContent = t('progress_of', size(task.done), size(task.total));
    part.textContent = percent(task.done / task.total);
  };
  view.update();
  return view;
}

export function checkScreen(app, { id }) {
  const game = app.game(id);
  if (!game) return null;
  const good = (title, value, extra = {}) => row({ symbol: 'check', title, value, ...extra });
  return page({
    title: t('add_game'),
    onBack: app.back,
    content: [
      h('div', null,
        h('h2', { class: 'headline' }, game.title ?? game.id),
        game.error
          ? h('p', { class: 'error' }, game.error)
          : h('p', { class: 'quiet' }, t('can_be_played'))),
      game.encoding != null && card(
        good(t('check_script'), game.encoding),
        good(t('check_picture'), t('picture_size', game.width, game.height)),
        good(t('check_size'), size(game.bytes)),
        good(t('check_archives'), game.archives ? plural('archives', game.archives) : t('loose_files')),
        game.saves > 0 && good(t('check_saves'), game.saves, { text: t('saves_kept') }),
        row({
          symbol: game.hasFont ? 'check' : 'warning',
          title: t('check_font'),
          text: game.hasFont ? null : t('font_note'),
          value: t(game.hasFont ? 'font_included' : 'font_not_included'),
        }),
      ),
    ],
    bottom: [
      !game.error && button(t('play'), () => app.start(game, false), { symbol: 'play', 'data-key': 'play' }),
      button(t('later'), app.back, { kind: 'text', 'data-key': 'later' }),
    ],
  });
}
