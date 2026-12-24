// SPDX-License-Identifier: GPL-2.0-or-later
// Settings, the help with touches and the licences.

import { t, size } from './texts.js';
import {
  settings, save, encodingOf, setEncoding,
} from './settings.js';
import {
  h, button, card, row, icon, page, section, dialog,
} from './dom.js';
import { iosNote, showsIosNote } from './library.js';
import { chooseLanguage } from './app.js';

const SOURCE = 'https://github.com/NScript-rs/NScript-rs';
const ENCODINGS = [null, 'Shift-JIS', 'GBK', 'UTF-8'];

/** Buttons side by side, of which one is chosen. */
function choice(name, legend, options, chosen, onChoose) {
  return h('fieldset', { class: 'card choice' },
    h('legend', { class: 'sr-only' }, legend),
    options.map(([value, label, lang]) => {
      const input = h('input', {
        type: 'radio', name, 'data-key': `${name}-${value}`, onchange: () => onChoose(value),
      });
      input.checked = value === chosen;
      return h('label', null, input, h('span', { lang }, label));
    }));
}

function setting(app, name) {
  return (value) => {
    save({ [name]: value });
    app.rerender();
  };
}

function textSection(app) {
  const toggle = h('input', {
    type: 'checkbox', role: 'switch', class: 'switch', 'data-key': 'show-text',
    onchange: () => setting(app, 'showText')(toggle.checked),
  });
  toggle.checked = settings.showText;
  const slider = h('input', {
    type: 'range', min: '15', max: '30', step: '1', 'aria-label': t('text_size'), 'data-key': 'text-size',
    disabled: !settings.showText,
    oninput: () => save({ textSize: Number(slider.value) }),
  });
  slider.value = settings.textSize;
  return section(t('section_text'), card(
    h('label', { class: 'row' }, h('span', { class: 'row-main row-title' }, t('show_text')), toggle),
    h('div', { class: 'row slider' },
      h('span', { class: 'small-a', 'aria-hidden': 'true', lang: 'ja' }, 'あ'),
      slider,
      h('span', { class: 'large-a', 'aria-hidden': 'true', lang: 'ja' }, 'あ'))));
}

function encodingSection(app, id) {
  const found = app.game(id)?.encoding;
  const automatic = found ? t('encoding_automatic_found', found) : t('encoding_automatic');
  const open = () => {
    const chosen = encodingOf(id);
    const node = dialog({
      title: t('encoding'),
      content: ENCODINGS.map((encoding) => {
        const input = h('input', {
          type: 'radio', name: 'encoding',
          // A click, not a change, so that arrow keys only move.
          onclick: () => {
            setEncoding(id, encoding);
            node.close();
            app.rerender();
            document.querySelector('[data-key="encoding"]')?.focus();
          },
        });
        input.checked = encoding === chosen;
        return h('label', { class: 'option' }, input, h('span', null, encoding ?? automatic));
      }),
      actions: [button(t('cancel'), () => node.close(), { kind: 'text' })],
    });
  };
  return section(t('section_wrong'), card(row({
    title: t('encoding'), value: encodingOf(id) ?? automatic, key: 'encoding', onclick: open,
  })));
}

function storageSection(app) {
  const used = h('span', { class: 'row-value' }, '…');
  const kept = h('p', { class: 'quiet' });
  app.engine.storage().then(({ usage, quota, persisted }) => {
    used.textContent = usage == null ? t('unknown')
      : quota == null ? size(usage) : t('storage_of', size(usage), size(quota));
    if (persisted != null) kept.textContent = t(persisted ? 'storage_kept' : 'storage_may_go');
  }, () => {
    used.textContent = t('unknown');
  });
  return section(t('storage'),
    card(h('div', { class: 'row' }, h('span', { class: 'row-main row-title' }, t('storage_used')), used)),
    kept,
    showsIosNote() && iosNote());
}

function aboutSection(app) {
  return section(t('section_about'), card(
    row({ title: t('version'), value: app.version }),
    row({ title: t('license'), value: 'GPL-2.0-or-later' }),
    row({ title: t('source'), text: SOURCE, href: SOURCE, key: 'source' }),
    row({ title: t('font_licences'), text: t('about_fonts'), key: 'licences', onclick: () => app.go('licences') })));
}

export function settingsScreen(app, { id }) {
  const game = id == null ? null : app.game(id);
  if (id != null && !game) return null;
  return page({
    title: game ? t('settings_for', game.title ?? game.id) : t('settings'),
    onBack: app.back,
    content: [
      !game && section(t('language'), choice('language', t('language'), [
        ['auto', t('language_auto')], ['en', 'English', 'en'], ['zh', '中文', 'zh-Hans'], ['ja', '日本語', 'ja'],
      ], settings.language, chooseLanguage)),
      game && encodingSection(app, id),
      textSection(app),
      section(t('section_picture'), choice('smooth', t('section_picture'),
        [[true, t('smooth')], [false, t('sharp')]], settings.smooth, setting(app, 'smooth'))),
      section(t('section_skip'), choice('skip', t('section_skip'),
        [['game', t('skip_game')], ['all', t('skip_all')], ['read', t('skip_read')]],
        settings.skip, setting(app, 'skip'))),
      section(t('section_side'), choice('side', t('section_side'),
        [['both', t('side_both')], ['left', t('side_left')], ['right', t('side_right')]],
        settings.side, setting(app, 'side'))),
      !game && section(t('section_help'), card(row({
        title: t('touch_help'), key: 'help', onclick: () => app.go('help'),
      }))),
      !game && storageSection(app),
      !game && aboutSection(app),
    ],
  });
}

/** How to play by touch. With a game it is shown before that game starts. */
export function helpScreen(app, { id, resumes }) {
  const game = id == null ? null : app.game(id);
  const gesture = (symbol, name) => h('li', null,
    icon(symbol),
    h('div', null, h('strong', null, t(name)), h('p', { class: 'quiet' }, t(`${name}_text`))));
  return page({
    title: t('help_title'),
    onBack: app.back,
    content: [
      game && h('p', { class: 'quiet' }, t('help_first')),
      h('ul', { class: 'gestures' },
        gesture('tap', 'help_tap'),
        gesture('hold', 'help_hold'),
        gesture('two', 'help_two'),
        gesture('swipe', 'help_swipe'),
        gesture('choice', 'help_choice')),
    ],
    bottom: game && [button(t('start_playing'), () => {
      if (app.closing) return;
      save({ seenHelp: true });
      app.replace('play', { game, resumes });
    }, { symbol: 'play', 'data-key': 'start' })],
  });
}

export function licencesScreen(app) {
  const texts = h('div', null);
  for (const name of ['BIZUDGothic-OFL.txt', 'NotoSansSC-OFL.txt']) {
    const node = h('pre', { class: 'licence', lang: 'en' });
    texts.append(node);
    // They go where the fonts go.
    fetch(`shared/${name}`).then((answer) => (answer.ok ? answer.text() : ''), () => '')
      .then((text) => {
        node.textContent = text;
      });
  }
  return page({ title: t('font_licences'), onBack: app.back, content: [h('p', null, t('about_fonts')), texts] });
}
