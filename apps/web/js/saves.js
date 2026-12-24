// SPDX-License-Identifier: GPL-2.0-or-later
// The saves of one game.

import { t, plural, savedAt } from './texts.js';
import {
  h, card, row, iconButton, confirm, page, toast,
} from './dom.js';

/** An empty zip file is this long. */
const EMPTY_ZIP = 22;

async function download(app, id) {
  try {
    const blob = await app.engine.exportSaves(id);
    if (blob.size <= EMPTY_ZIP) {
      toast(t('no_saves'));
      return;
    }
    const url = URL.createObjectURL(blob);
    const link = h('a', { href: url, download: `${id} saves.zip` });
    document.body.append(link);
    link.click();
    link.remove();
    // The download reads the address a little later.
    setTimeout(() => URL.revokeObjectURL(url), 60000);
  } catch (error) {
    toast(error.message);
  }
}

export function savesScreen(app, { id }) {
  const game = app.game(id);
  if (!game) return null;
  const list = h('div', { class: 'card' });

  const slotRow = (slot) => h('div', { class: 'row' },
    h('span', { class: 'row-main' },
      h('span', { class: 'row-title strong' }, t('slot', slot.number)),
      slot.savedAt != null && h('span', { class: 'row-text' }, savedAt(slot.savedAt))),
    iconButton('trash', t('delete_slot', slot.number), () => confirm({
      title: t('delete_slot_title', slot.number),
      text: t('delete_slot_text'),
      action: t('delete'),
      onConfirm: async () => {
        try {
          await app.engine.call({ call: 'deleteSave', id, number: slot.number });
        } catch (error) {
          toast(error.message);
        }
        await app.refresh();
      },
    }), { 'data-key': `delete-${slot.number}` }));

  app.engine.call({ call: 'saves', id }).then((slots) => {
    list.replaceChildren(...(slots.length ? slots.map(slotRow) : [row({ title: t('no_saves') })]));
  }, (error) => toast(error.message));

  const input = h('input', {
    type: 'file', hidden: true,
    onchange: async () => {
      const file = input.files[0];
      input.value = '';
      if (!file) return;
      try {
        const count = await app.engine.importSaves(id, file);
        await app.refresh();
        toast(plural('saves_came', count));
      } catch (error) {
        toast(error.message);
      }
    },
  });

  return page({
    title: t('saves'),
    onBack: app.back,
    content: [
      game.continuedAt != null && !game.error && card(h('button', {
        type: 'button', class: 'row', 'data-key': 'last', onclick: () => app.start(game, true),
      },
      app.picture(game, game.lastPicture, 'thumb'),
      h('span', { class: 'row-main' },
        h('span', { class: 'row-title strong' }, t('last_place')),
        h('span', { class: 'row-text' }, savedAt(game.continuedAt))))),
      list,
      card(
        row({ title: t('save_to_file'), symbol: 'saves', key: 'export', onclick: () => download(app, id) }),
        row({ title: t('bring_saves'), symbol: 'upload', key: 'import', onclick: () => input.click() }),
        input,
      ),
      h('p', { class: 'quiet' }, t('saves_format')),
    ],
  });
}
