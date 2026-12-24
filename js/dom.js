// SPDX-License-Identifier: GPL-2.0-or-later
// Small helpers to build the page. Text always goes in as text, never as HTML.

import { t } from './texts.js';

export function h(tag, props, ...children) {
  const node = document.createElement(tag);
  for (const [name, value] of Object.entries(props || {})) {
    if (value == null || value === false) continue;
    if (name.startsWith('on')) node.addEventListener(name.slice(2), value);
    else if (name === 'class') node.className = value;
    else node.setAttribute(name, value === true ? '' : value);
  }
  node.append(...children.flat().filter((child) => child != null && child !== false));
  return node;
}

// Line icons on a 24 × 24 grid.
const ICONS = {
  back: 'M20 12H5M11 5l-7 7 7 7',
  close: 'M6 6l12 12M18 6L6 18',
  settings: 'M4 7h9M17 7h3M4 17h3M11 17h9M15 4.5v5M9 14.5v5',
  add: 'M12 5v14M5 12h14',
  play: 'M8 5.5v13l10.5-6.5z',
  more: 'M5 12h.01M12 12h.01M19 12h.01',
  folder: 'M3 7.5a2 2 0 0 1 2-2h4l2 2.5h8a2 2 0 0 1 2 2v7.5a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z',
  archive: 'M4 8v10a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8M3 4h18v4H3zM10 12h4',
  saves: 'M12 4v11M7 10.5l5 5 5-5M4 20h16',
  upload: 'M12 16V5M7 9.5l5-5 5 5M4 20h16',
  trash: 'M5 7h14M10 7V4.5h4V7M7 7l1 13h8l1-13',
  check: 'M5 12.5l4.5 4.5L19 7.5',
  warning: 'M12 4l9 16H3zM12 10v4M12 17h.01',
  games: 'M4 4h6v6H4zM14 4h6v6h-6zM4 14h6v6H4zM14 14h6v6h-6z',
  menu: 'M6 3h9l4 4v14H6zM9 9h4M9 13h7M9 17h7',
  auto: 'M4 7h11M4 12h11M4 17h7M16 14v7l5-3.5z',
  skip: 'M4 6v12l8-6zM13 6v12l8-6z',
  older: 'M4 6h16M4 10h16M4 14h16M4 18h10',
  hide: 'M3 3l18 18M10 6.2a10 10 0 0 1 2-.2c5 0 8.5 4.5 9.5 6a18 18 0 0 1-2.8 3.3M6.5 7.6A17 17 0 0 0 2.500 12c1 1.500 4.500 6 9.500 6 1.6 0 3-.4 4.300-1.100M10 10a3 3 0 0 0 4 4',
  full: 'M4 9V4h5M15 4h5v5M20 15v5h-5M9 20H4v-5',
  unfull: 'M9 4v5H4M20 9h-5V4M15 20v-5h5M4 15h5v5',
  tap: 'M12 12h.01M12 5a7 7 0 1 0 0 14 7 7 0 0 0 0-14z',
  hold: 'M12 12h.01M12 8a4 4 0 1 0 0 8 4 4 0 0 0 0-8zM12 3a9 9 0 1 0 0 18 9 9 0 0 0 0-18z',
  two: 'M9 6a6 6 0 1 0 0 12A6 6 0 0 0 9 6zM15 6a6 6 0 1 0 0 12 6 6 0 0 0 0-12z',
  swipe: 'M12 4v15M6 13l6 6 6-6',
  choice: 'M4 4h16v6H4zM4 14h16v6H4z',
  home: 'M12 15V3M8 6.5l4-4 4 4M8 10H5v11h14V10h-3',
};

export function icon(name) {
  const ns = 'http://www.w3.org/2000/svg';
  const svg = document.createElementNS(ns, 'svg');
  svg.setAttribute('viewBox', '0 0 24 24');
  svg.setAttribute('class', `icon icon-${name}`);
  svg.setAttribute('aria-hidden', 'true');
  svg.setAttribute('focusable', 'false');
  const path = document.createElementNS(ns, 'path');
  path.setAttribute('d', ICONS[name]);
  svg.append(path);
  return svg;
}

export const iconButton = (name, label, onclick, extra = {}) => h('button', {
  type: 'button', class: 'icon-button', 'aria-label': label, title: label, onclick, ...extra,
}, icon(name));

export const button = (label, onclick, { kind = 'filled', symbol, ...props } = {}) => h('button', {
  type: 'button', class: `button ${kind}`, onclick, ...props,
}, symbol && icon(symbol), h('span', null, label));

export const card = (...rows) => h('div', { class: 'card' }, ...rows);

/** One line of a card: icon, words and a value at the end. */
export function row({ title, symbol, text, value, onclick, href, danger, key }) {
  const tag = href ? 'a' : onclick ? 'button' : 'div';
  return h(tag, {
    class: `row${danger ? ' danger' : ''}`,
    type: tag === 'button' ? 'button' : null,
    href,
    target: href ? '_blank' : null,
    rel: href ? 'noopener' : null,
    'data-key': key,
    onclick,
  },
  symbol && icon(symbol),
  h('span', { class: 'row-main' },
    h('span', { class: 'row-title' }, title),
    text && h('span', { class: 'row-text' }, text)),
  value != null && h('span', { class: 'row-value' }, String(value)));
}

export const section = (title, ...content) => h('section', { class: 'section' }, h('h2', null, title), ...content);

/** A dialog over the page. The browser keeps the focus inside it. */
export function dialog({ title, className = '', content = [], actions = [], onClose }) {
  const id = `dialog-${Math.random().toString(36).slice(2)}`;
  const node = h('dialog', { class: className, 'aria-labelledby': id },
    h('div', { class: 'dialog-body' },
      h('h2', { id }, title),
      h('div', { class: 'dialog-content', tabindex: className === 'sheet' ? '0' : null }, ...content),
      h('div', { class: 'dialog-actions' }, ...actions)));
  node.addEventListener('click', (event) => {
    if (event.target === node) node.close();
  });
  node.addEventListener('close', () => {
    node.remove();
    onClose?.();
  });
  document.body.append(node);
  node.showModal();
  return node;
}

export function confirm({ title, text, action, onConfirm }) {
  const node = dialog({
    title,
    content: [h('p', null, text)],
    actions: [
      button(t('cancel'), () => node.close(), { kind: 'text', autofocus: true }),
      button(action, () => {
        node.close();
        onConfirm();
      }, { kind: 'text danger' }),
    ],
  });
}

export function closeDialogs() {
  for (const node of document.querySelectorAll('dialog')) node.close();
}

let toastTimer = 0;

/** A short message at the bottom of the page. */
export function toast(message) {
  const region = document.getElementById('toast');
  clearTimeout(toastTimer);
  region.replaceChildren(h('div', { class: 'banner' },
    h('span', null, message),
    iconButton('close', t('close'), () => region.replaceChildren())));
  toastTimer = setTimeout(() => region.replaceChildren(), 8000);
}

/** A page with a title, a way back and a column that does not grow too wide. */
export function page({ title, onBack, content, bottom, className = '' }) {
  return h('div', { class: `screen ${className}` },
    h('header', { class: 'top' },
      iconButton('back', t('back'), onBack, { 'data-key': 'back' }),
      h('h1', null, title)),
    h('main', { class: 'column' }, ...content),
    bottom && h('footer', { class: 'bottom' }, h('div', { class: 'column' }, ...bottom)));
}
