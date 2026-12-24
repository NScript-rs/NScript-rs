// SPDX-License-Identifier: GPL-2.0-or-later
// The list of games and the page of one game.

import { t, size, lastPlayed, stoppedAt } from './texts.js';
import { settings, save, setEncoding } from './settings.js';
import { isIosSafari, isStandalone } from './device.js';
import {
  h, button, card, row, icon, iconButton, confirm, page, toast,
} from './dom.js';
import { copyNotice } from './add.js';

export const showsIosNote = () => isIosSafari && !isStandalone();

export function iosNote(onDismiss) {
  return h('aside', { class: 'note' },
    icon('home'),
    h('div', null,
      h('strong', null, t('ios_title')),
      h('p', null, t('ios_delete')),
      h('p', null, t('ios_before'))),
    onDismiss && iconButton('close', t('close'), onDismiss, { 'data-key': 'ios-close' }));
}

const titleOf = (game) => game.title ?? game.id;

/** A tap on a game goes on with it, or starts it. */
function open(app, game) {
  if (game.error) app.go('game', { id: game.id });
  else app.start(game, game.continuedAt != null);
}

const about = (app, game) => iconButton('more', t('about_game', titleOf(game)),
  () => app.go('game', { id: game.id }), { 'data-key': `about-${game.id}` });

function continueCard(app, game) {
  return h('article', { class: 'continue' },
    h('button', {
      // For the pointer; the button below does the same.
      type: 'button', class: 'plain', tabindex: '-1', 'aria-hidden': 'true', onclick: () => open(app, game),
    }, app.picture(game, game.lastPicture ?? game.cover)),
    h('div', { class: 'continue-line' },
      h('div', { class: 'continue-words' },
        h('h2', null, titleOf(game)),
        h('p', { class: 'quiet' }, game.error ? t('script_error') : stoppedAt(game.continuedAt))),
      button(t('continue_game'), () => open(app, game), { symbol: 'play', 'data-key': 'continue' }),
      about(app, game)));
}

function tile(app, game) {
  return h('li', { class: 'tile' },
    h('button', {
      type: 'button', class: 'plain tile-open', 'data-key': `open-${game.id}`, onclick: () => open(app, game),
    },
    app.picture(game, game.cover),
    h('span', { class: 'tile-title' }, titleOf(game)),
    h('span', { class: game.error ? 'tile-when error' : 'tile-when' },
      game.error ? t('script_error') : lastPlayed(game.continuedAt))),
    about(app, game));
}

export function libraryScreen(app) {
  const games = app.games;
  const add = () => app.go(app.task ? 'copy' : 'add');
  const notice = h('div', null, copyNotice(app));
  const content = [notice];
  if (games && !games.length) {
    content.push(h('div', { class: 'empty' },
      h('img', { src: 'icons/icon.svg', alt: '', width: '88', height: '88' }),
      h('p', null, t('empty_library')),
      h('p', { class: 'quiet' }, t('stays_here')),
      button(t('add_game'), add, { symbol: 'add', 'data-key': 'add' })),
    showsIosNote() && iosNote());
  } else if (games) {
    if (showsIosNote() && !settings.seenIosNote) {
      content.push(iosNote(() => {
        save({ seenIosNote: true });
        app.rerender();
      }));
    }
    // The list starts with the game that was played last.
    const latest = games[0].continuedAt != null ? games[0] : null;
    if (latest) content.push(continueCard(app, latest));
    content.push(h('ul', { class: 'grid' }, games.slice(latest ? 1 : 0).map((game) => tile(app, game))));
  } else {
    content.push(h('div', { class: 'spinner', role: 'progressbar', 'aria-label': t('loading') }));
  }
  const view = h('div', { class: 'screen library' },
    h('header', { class: 'top' },
      h('h1', null, t('games')),
      iconButton('settings', t('settings'), () => app.go('settings'), { 'data-key': 'settings' })),
    h('main', { class: 'column wide' }, ...content),
    games?.length > 0 && button(t('add_game'), add, { kind: 'floating', symbol: 'add', 'data-key': 'add' }));
  view.update = () => notice.replaceChildren(...[copyNotice(app)].filter(Boolean));
  return view;
}

export function gameScreen(app, { id }) {
  const game = app.game(id);
  if (!game) return null;
  const actions = [];
  if (!game.error) {
    if (game.continuedAt != null) {
      actions.push(
        button(t('continue_game'), () => app.start(game, true), { symbol: 'play', 'data-key': 'continue' }),
        button(t('start_at_title'), () => app.start(game, false), { kind: 'tonal', 'data-key': 'restart' }));
    } else {
      actions.push(button(t('start'), () => app.start(game, false), { symbol: 'play', 'data-key': 'continue' }));
    }
  }
  const remove = () => confirm({
    title: t('remove_title', titleOf(game)),
    text: t('remove_text'),
    action: t('remove'),
    onConfirm: async () => {
      try {
        await app.engine.call({ call: 'removeGame', id });
        setEncoding(id, null);
        app.toLibrary();
      } catch (error) {
        toast(error.message);
      }
      await app.refresh();
    },
  });
  return page({
    title: titleOf(game),
    onBack: app.back,
    className: 'game-page',
    content: [
      app.picture(game, game.lastPicture ?? game.cover, 'large'),
      h('div', { class: 'game-actions' },
        (game.continuedAt != null || game.error) && h('div', null,
          game.continuedAt != null && h('p', { class: 'quiet' }, stoppedAt(game.continuedAt)),
          game.error && h('p', { class: 'error' }, game.error)),
        actions.length > 0 && h('div', { class: 'stack' }, ...actions),
        card(
          row({ title: t('saves'), symbol: 'saves', value: game.saves, key: 'saves', onclick: () => app.go('saves', { id }) }),
          row({ title: t('game_settings'), symbol: 'settings', key: 'game-settings', onclick: () => app.go('settings', { id }) }),
          game.bytes != null && row({ title: t('files'), symbol: 'folder', value: size(game.bytes) }),
          row({ title: t('remove_game'), symbol: 'trash', danger: true, key: 'remove', onclick: remove }),
        )),
    ],
  });
}
