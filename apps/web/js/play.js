// SPDX-License-Identifier: GPL-2.0-or-later
// The play screen: black, the picture and the buttons around it.

import { t } from './texts.js';
import { settings, encodingOf, skipsNewText } from './settings.js';
import { hasMouse } from './device.js';
import {
  h, button, icon, iconButton, dialog,
} from './dom.js';
import { fit, portrait, landscape } from './layout.js';

const LABELS = {
  games: 'control_games',
  menu: 'control_menu',
  auto: 'control_auto',
  skip: 'control_skip',
  older: 'control_older',
  hide: 'control_hide',
  full: 'full_screen',
};

const place = (node, box) => Object.assign(node.style, {
  left: `${box.left}px`, top: `${box.top}px`, width: `${box.width}px`, height: `${box.height}px`,
});

export function playScreen(app, { game, resumes }) {
  let session = null;
  let opening = null;
  let isOver = false;
  let isOpen = false; // buttons over the picture
  let wasHidden = false;
  let failure = null;
  let shownPage = null;
  let shownMessage = null;
  let controlsKey = '';
  let wakeLock = null;
  let messageTimer = 0;
  let barTimer = 0;
  let isPinned = false;
  const listeners = new AbortController();
  const { signal } = listeners;

  const canvas = h('canvas', {
    class: `game-picture${settings.smooth ? '' : ' sharp'}`, tabindex: '0', 'aria-label': t('game_picture'),
  });
  const probe = h('div', { class: 'safe-probe', 'aria-hidden': 'true' });
  const pageText = h('p', { 'aria-live': 'polite' });
  const textPanel = h('div', { class: 'text-panel', onclick: () => session?.next() },
    h('div', null, pageText,
      h('button', { type: 'button', class: 'sr-only' }, t('next_text'))));
  textPanel.style.fontSize = `${settings.textSize / 16}rem`;
  const bottomBar = h('div', { class: 'bar-bottom' });
  const leftColumn = h('div', { class: 'column-side left' });
  const rightColumn = h('div', { class: 'column-side right' });
  const shade = h('div', { class: 'shade', onclick: () => open(false) });
  const handle = iconButton('more', t('show_controls'), () => open(true), { class: 'icon-button handle' });
  const deskBar = h('div', {
    class: 'bar-desk',
    onpointerenter: () => clearTimeout(barTimer),
    onpointerleave: () => hideBarSoon(),
  });
  const deskToggle = iconButton('more', t('show_controls'), () => {
    isPinned = !isPinned;
    deskToggle.setAttribute('aria-pressed', String(isPinned));
    showBar(isPinned);
    if (!isPinned) hideBar();
  }, { class: 'icon-button toggle', 'aria-pressed': 'false' });
  const loading = h('div', { class: 'spinner middle', role: 'progressbar', 'aria-label': t('loading') });
  const failed = h('div', { class: 'failed', role: 'alert' });
  const banner = h('div', { class: 'play-banner', role: 'status' });
  const paused = h('button', {
    type: 'button', class: 'paused', hidden: true,
    onclick: () => {
      paused.hidden = true;
      // Right here in the click, so that sound may start again.
      session?.resume();
      keepAwake();
      canvas.focus({ preventScroll: true });
    },
  }, h('span', { class: 'button filled' }, `${t('paused')} · ${t('continue_game')}`));

  const view = h('div', { class: 'play' },
    h('h1', { class: 'sr-only' }, game.title ?? game.id),
    probe, canvas, textPanel, shade, bottomBar, leftColumn, rightColumn, handle, deskBar, deskToggle,
    loading, failed, banner, paused);

  const isPlaying = () => !failure && session?.state.stage === 'playing';

  function press(name) {
    if (name === 'games') app.toLibrary();
    else if (name === 'full') toggleFullScreen();
    else if (!session) return;
    else if (name === 'menu') session.menu();
    else if (name === 'auto') session.automatic(!session.state.isAutomatic);
    else if (name === 'skip') session.skip(!session.state.isSkipping);
    else if (name === 'hide') session.hideText();
    else if (name === 'older') older();
  }

  function control(name) {
    const isFull = name === 'full' && document.fullscreenElement;
    return h('button', {
      type: 'button', class: 'control', 'data-control': name,
      onclick: (event) => {
        if (isOpen) open(false);
        press(name);
        // Keys belong to the game again after a click or a tap.
        if (event.detail > 0 && name !== 'older') canvas.focus({ preventScroll: true });
      },
    }, icon(isFull ? 'unfull' : name), h('span', null, t(isFull ? 'leave_full_screen' : LABELS[name])));
  }

  function fill(node, names) {
    node.replaceChildren(...names.map(control));
    node.hidden = !names.length;
  }

  function toggleFullScreen() {
    const done = document.fullscreenElement
      ? document.exitFullscreen()
      : document.documentElement.requestFullscreen();
    done?.catch(() => {});
  }

  function open(value) {
    isOpen = value;
    layout();
    if (value) view.querySelector('.column-side:not([hidden]) .control')?.focus({ preventScroll: true });
    else canvas.focus({ preventScroll: true });
  }

  function showBar(stays) {
    clearTimeout(barTimer);
    deskBar.classList.add('shown');
    if (!stays) hideBarSoon();
  }

  function hideBar() {
    clearTimeout(barTimer);
    if (!isPinned) deskBar.classList.remove('shown');
  }

  function hideBarSoon() {
    clearTimeout(barTimer);
    barTimer = setTimeout(hideBar, 1800);
  }

  async function older() {
    session.automatic(false);
    session.skip(false);
    const pages = await session.pages();
    if (!isOver) textSheet(t('control_older'), pages, t('older_empty'));
  }

  async function showLog() {
    const lines = await session.log();
    if (!isOver) textSheet(t('log'), lines, t('log_empty'));
  }

  /** Older text or the log, newest at the bottom and in view. */
  function textSheet(title, parts, empty) {
    const node = dialog({
      title,
      className: 'sheet',
      content: parts.length ? parts.map((part) => h('p', null, part)) : [h('p', null, empty)],
      actions: [button(t('close'), () => node.close(), { kind: 'text' })],
      onClose: () => !isOver && canvas.focus({ preventScroll: true }),
    });
    const content = node.querySelector('.dialog-content');
    content.scrollTop = content.scrollHeight;
    content.focus({ preventScroll: true });
  }

  function insets() {
    const style = getComputedStyle(probe);
    const [top, right, bottom, left] = ['Top', 'Right', 'Bottom', 'Left']
      .map((side) => parseFloat(style[`padding${side}`]) || 0);
    return { top, right, bottom, left };
  }

  function layout() {
    if (isOver) return;
    const playing = isPlaying();
    canvas.style.visibility = playing ? 'visible' : 'hidden';
    const width = view.clientWidth;
    const height = view.clientHeight;
    const mode = !playing ? 'none' : hasMouse() ? 'desk' : width > height ? 'land' : 'portrait';
    view.dataset.mode = mode;
    textPanel.hidden = mode !== 'portrait' || !settings.showText;
    bottomBar.hidden = mode !== 'portrait';
    deskBar.hidden = mode !== 'desk';
    deskToggle.hidden = mode !== 'desk';
    if (mode !== 'land') {
      isOpen = false;
      leftColumn.hidden = true;
      rightColumn.hidden = true;
    }
    shade.hidden = true;
    handle.hidden = true;
    if (mode === 'none') return;

    const { width: gameWidth, height: gameHeight } = session.state;
    const safe = insets();
    const canFill = Boolean(document.fullscreenEnabled);

    if (mode === 'desk') {
      const key = `desk ${canFill} ${Boolean(document.fullscreenElement)}`;
      if (key !== controlsKey) {
        fill(deskBar, ['games', 'auto', 'skip', 'older', 'hide', 'menu', ...(canFill ? ['full'] : [])]);
        deskBar.hidden = false;
      }
      controlsKey = key;
      place(canvas, fit(width, height, gameWidth, gameHeight));
    } else if (mode === 'portrait') {
      if (controlsKey !== 'portrait') {
        fill(bottomBar, ['games', 'auto', 'skip', 'older', 'menu']);
        bottomBar.hidden = false;
      }
      controlsKey = 'portrait';
      const buttons = bottomBar.offsetHeight;
      const box = portrait(width, height, safe.top, buttons, gameWidth, gameHeight, settings.showText);
      place(canvas, box);
      const below = box.top + box.height;
      place(textPanel, { left: 0, top: below, width, height: Math.max(0, height - buttons - below) });
    } else {
      const cameraIsRight = safe.right > safe.left
        || (safe.right === safe.left && screen.orientation?.angle === 270);
      const areaHeight = height - safe.top - safe.bottom;
      const sides = landscape(width, areaHeight, gameWidth, gameHeight, settings.side, cameraIsRight);
      place(canvas, { ...sides.picture, top: sides.picture.top + safe.top });
      let { left, right } = sides;
      if (canFill) {
        // In the middle of the group of two, or else on the free side.
        const add = (list) => (list.length === 2 ? [list[0], 'full', list[1]] : list.length ? list : ['full']);
        [left, right] = [add(left), add(right)];
      }
      const key = `land ${left} ${right} ${Boolean(document.fullscreenElement)}`;
      if (key !== controlsKey) {
        fill(leftColumn, left);
        fill(rightColumn, right);
      }
      controlsKey = key;
      const over = sides.isOverlaid;
      leftColumn.hidden = !left.length || (over && !isOpen);
      rightColumn.hidden = !right.length || (over && !isOpen);
      for (const [column, cutout] of [[leftColumn, safe.left], [rightColumn, safe.right]]) {
        // Keep clear of the camera where the bar is wide enough for that.
        const inset = over || sides.picture.left - cutout >= 76 ? cutout : 0;
        column.classList.toggle('over', over);
        column.style.width = `${(over ? 88 : sides.picture.left - inset)}px`;
        column.style.margin = `${safe.top}px ${column === rightColumn && !over ? inset : 0}px ${safe.bottom}px ${column === leftColumn && !over ? inset : 0}px`;
        column.style.paddingLeft = over && column === leftColumn ? `${inset}px` : '';
        column.style.paddingRight = over && column === rightColumn ? `${inset}px` : '';
      }
      handle.hidden = !over || isOpen;
      handle.classList.toggle('at-left', !sides.right.length);
      shade.hidden = !over || !isOpen;
    }
    for (const name of ['auto', 'skip']) {
      const on = name === 'auto' ? session.state.isAutomatic : session.state.isSkipping;
      for (const node of view.querySelectorAll(`[data-control="${name}"]`)) node.setAttribute('aria-pressed', String(on));
    }
  }

  function showFailure(message) {
    failure = message;
    loading.hidden = true;
    paused.hidden = true;
    failed.replaceChildren(
      h('p', null, message),
      h('div', { class: 'failed-actions' },
        session && button(t('log'), showLog, { kind: 'outlined' }),
        button(t('back_to_games'), () => app.toLibrary(), { kind: 'filled' })));
    layout();
  }

  function showMessage(message) {
    if (message === shownMessage) return;
    shownMessage = message;
    clearTimeout(messageTimer);
    if (!message) {
      banner.replaceChildren();
      return;
    }
    const clear = () => session.clearMessage();
    banner.replaceChildren(h('div', { class: 'banner' }, h('span', null, message), iconButton('close', t('close'), clear)));
    messageTimer = setTimeout(clear, 10000);
  }

  function update() {
    if (isOver || failure) return;
    const state = session.state;
    if (state.stage === 'ended') {
      app.toLibrary();
      return;
    }
    if (state.stage === 'failed') {
      showMessage(null);
      showFailure(state.message ?? '');
      return;
    }
    loading.hidden = state.stage === 'playing';
    layout();
    if (state.stage !== 'playing') return;
    if (state.page !== shownPage) {
      shownPage = state.page;
      pageText.textContent = state.page;
      textPanel.scrollTop = textPanel.scrollHeight;
    }
    showMessage(state.message);
  }

  async function keepAwake() {
    try {
      await wakeLock?.release();
      wakeLock = await navigator.wakeLock?.request('screen');
      if (isOver) await wakeLock?.release();
    } catch {
      // The screen may dim.
    }
  }

  function listen() {
    const observer = new ResizeObserver(layout);
    observer.observe(view);
    observer.observe(bottomBar);
    signal.addEventListener('abort', () => observer.disconnect());
    addEventListener('resize', layout, { signal });
    document.addEventListener('fullscreenchange', layout, { signal });
    document.addEventListener('visibilitychange', () => {
      if (document.hidden) {
        wasHidden = true;
      } else if (wasHidden && !failure) {
        wasHidden = false;
        // The engine paused itself; a tap goes on.
        paused.hidden = false;
        paused.focus({ preventScroll: true });
      }
    }, { signal });
    view.addEventListener('pointermove', (event) => {
      if (event.pointerType !== 'mouse' || view.dataset.mode !== 'desk') return;
      deskToggle.classList.add('shown');
      clearTimeout(deskToggle.timer);
      deskToggle.timer = setTimeout(() => deskToggle.classList.remove('shown'), 1800);
      if (event.clientY > view.clientHeight - 64) showBar(false);
    }, { signal });
    // No menus, callouts or zooming over the game.
    for (const type of ['contextmenu', 'gesturestart', 'dblclick', 'selectstart']) {
      view.addEventListener(type, (event) => event.preventDefault(), { signal });
    }
  }

  view.mounted = () => {
    listen();
    layout();
    // Before anything is awaited: sound may only start inside the click.
    try {
      opening = Promise.resolve(app.engine.play(game.id, {
        canvas,
        resumes,
        encoding: encodingOf(game.id),
        smooth: settings.smooth,
        skipsNewText: skipsNewText(),
      }));
    } catch (error) {
      opening = Promise.reject(error);
    }
    opening.then((opened) => {
      session = opened;
      if (isOver) return;
      session.addEventListener('state', update, { signal });
      update();
      canvas.focus({ preventScroll: true });
      // So that a mouse user finds the buttons.
      if (hasMouse()) showBar(false);
    }, (error) => {
      if (!isOver) showFailure(error.message);
    });
    keepAwake();
  };

  view.dispose = () => {
    isOver = true;
    listeners.abort();
    clearTimeout(messageTimer);
    clearTimeout(barTimer);
    wakeLock?.release().catch(() => {});
    if (document.fullscreenElement) document.exitFullscreen().catch(() => {});
    return Promise.resolve(opening).then((opened) => opened?.close()).catch(() => {});
  };

  return view;
}
