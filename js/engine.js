// SPDX-License-Identifier: GPL-2.0-or-later
// What the page knows of the engine. The engine itself runs in a worker, see worker.js.

import { t } from './texts.js';

/** Codes for `nscript_key`, see crates/mobile/src/web.rs. */
const KEYS = {
  Enter: 128, ' ': 129, Escape: 130, ArrowUp: 131, ArrowDown: 132, ArrowLeft: 133, ArrowRight: 134,
  PageUp: 135, PageDown: 136, Tab: 137, Insert: 138, Shift: 139,
};
const BUTTON = { leftDown: 0, leftUp: 1, right: 2, middle: 3, wheelUp: 4, wheelDown: 5, skip: 6, noSkip: 7 };
const PHASE = { down: 0, move: 1, up: 2, cancel: 3 };
/** Calls that change files. */
const CHANGES = new Set(['removeGame', 'deleteSave', 'library']);
/** Pixels of a wheel or touch pad for one step. */
const WHEEL = 40;

function coded(code, message) {
  return Object.assign(new Error(message ?? code), { code });
}

/** Holds a lock as long as the page is open: two tabs would write over each other's files. */
async function lock() {
  // After a reload the old page can take a moment to go.
  for (let tries = 0; tries < 15; tries += 1) {
    const isOurs = await new Promise((answer) => {
      navigator.locks.request('nscript', { ifAvailable: true }, (held) => {
        answer(Boolean(held));
        return held && new Promise(() => {});
      });
    });
    if (isOurs) return;
    await new Promise((done) => setTimeout(done, 150));
  }
  throw coded('open-elsewhere');
}

async function check() {
  const has = globalThis.OffscreenCanvas && globalThis.AudioWorkletNode && globalThis.WebAssembly
    && navigator.locks && navigator.storage?.getDirectory && globalThis.crypto?.randomUUID;
  if (!has) throw coded('unsupported');
  try {
    await navigator.storage.getDirectory();
  } catch {
    // Safari does this in private windows.
    throw coded('private');
  }
}

export class Engine {
  #worker;
  #waiting = new Map();
  #next = 1;
  #language;
  #progress = null;
  #adding = null;
  session = null;

  static async start({ language }) {
    await check();
    await lock();
    const engine = new Engine();
    engine.#language = language;
    await engine.#start();
    return engine;
  }

  async #start() {
    const worker = new Worker(new URL('worker.js', import.meta.url), { type: 'module' });
    this.#worker = worker;
    await new Promise((done, failed) => {
      worker.onerror = (event) => failed(coded('failed', event.message));
      worker.onmessage = ({ data }) => {
        if (data.ready) return done();
        const { name, message } = data.error;
        const code = name === 'SecurityError' || name === 'UnknownError' ? 'private' : 'failed';
        return failed(coded(code, message));
      };
    });
    worker.onerror = null;
    worker.onmessage = ({ data }) => this.#hear(data);
    await this.#ask('call', { call: 'language', code: this.#language });
  }

  /** Ends the worker, whatever it does, and starts a new one. */
  async #restart(error) {
    this.#worker.terminate();
    const waiting = [...this.#waiting.values()];
    this.#waiting.clear();
    this.session = null;
    const started = this.#start();
    await started.catch(() => {});
    for (const { failed } of waiting) failed(error);
    return started;
  }

  #hear(data) {
    if (data.id) {
      const { done, failed } = this.#waiting.get(data.id);
      this.#waiting.delete(data.id);
      if (data.error) failed(this.#explain(data.error));
      else done(data.answer);
    } else if (data.picture) {
      if (this.session) this.session.show(data.picture);
      else data.picture.close();
    } else if (data.state) {
      this.session?.update(data.state);
    } else if (data.progress) {
      this.#progress?.(...data.progress);
    } else if (data.died) {
      const { session } = this;
      session?.fail(data.died);
      this.#restart(coded('failed', data.died)).catch(() => {});
    }
  }

  #explain({ code, message }) {
    const text = { full: 'disk_full', unreadable: 'cannot_read' }[code];
    return coded(code, text ? t(text) : message);
  }

  #ask(request, ...args) {
    return this.#send(request, args);
  }

  #send(request, args, transfer = []) {
    const id = this.#next;
    this.#next += 1;
    return new Promise((done, failed) => {
      this.#waiting.set(id, { done, failed });
      this.#worker.postMessage({ id, request, args }, transfer);
    });
  }

  /** See the requests in crates/mobile/src/api.rs. */
  call(request) {
    if (request.call === 'language') this.#language = request.code;
    return this.#ask(CHANGES.has(request.call) ? 'change' : 'call', request);
  }

  addArchive(file, progress) {
    return this.#add('archive', progress, 'addArchive', file);
  }

  addFolder(files, name, progress) {
    return this.#add('folder', progress, 'addFolder', files, name);
  }

  async #add(kind, progress, ...request) {
    // Some browsers ask the player, others decide alone. Without it they may delete the game
    // when the disk is full.
    navigator.storage.persist?.().catch(() => {});
    this.#progress = progress;
    this.#adding = kind;
    try {
      return await this.#ask(...request);
    } finally {
      this.#progress = null;
      this.#adding = null;
    }
  }

  stopAdding() {
    if (this.#adding === 'folder') this.#worker.postMessage({ stop: true });
    // Unpacking does not listen.
    else if (this.#adding) this.#restart(coded('stopped')).catch(() => {});
  }

  async exportSaves(id) {
    return new Blob([await this.#ask('exportSaves', id)], { type: 'application/zip' });
  }

  importSaves(id, file) {
    return this.#ask('importSaves', id, file);
  }

  async fileUrl(path) {
    const data = await this.#ask('file', path);
    if (!data) throw new Error(path);
    return URL.createObjectURL(new Blob([data], { type: 'image/png' }));
  }

  async storage() {
    const { usage = null, quota = null } = await navigator.storage.estimate?.() ?? {};
    const persisted = await navigator.storage.persisted?.() ?? null;
    return { usage, quota, persisted };
  }

  /** Must be called in a click, or the browser allows no sound. */
  play(id, options) {
    const speaker = openSpeaker();
    return this.#play(id, options, speaker);
  }

  async #play(id, { canvas, ...options }, speaker) {
    const session = new Session(this.#worker, (...request) => this.#ask(...request), canvas, speaker);
    this.session = session;
    try {
      const port = await speaker.ready;
      const place = { width: canvas.clientWidth, height: canvas.clientHeight };
      const rate = port ? speaker.context.sampleRate : 0;
      const all = { ...options, ...place, port, rate };
      await this.#send('open', [id, all], port ? [port] : []);
      session.listen();
      return session;
    } catch (error) {
      session.end();
      throw error;
    }
  }
}

/** Opens the sound inside the click. `ready` gives the port for the worker, or null. */
function openSpeaker() {
  let context;
  try {
    // Without it an iPhone is silent when its switch says so, as for a ringing phone.
    if (navigator.audioSession) navigator.audioSession.type = 'playback';
    context = new AudioContext({ latencyHint: 'interactive' });
  } catch (error) {
    console.log(`no sound: ${error}`);
    return { context: null, ready: Promise.resolve(null) };
  }
  context.resume().catch(() => {});
  const load = async () => {
    await context.audioWorklet.addModule(new URL('speaker.js', import.meta.url));
    const node = new AudioWorkletNode(context, 'speaker', { numberOfInputs: 0, outputChannelCount: [2] });
    const { port1, port2 } = new MessageChannel();
    node.port.postMessage(port1, [port1]);
    node.connect(context.destination);
    return port2;
  };
  const ready = load().catch((error) => {
    console.log(`no sound: ${error}`);
    return null;
  });
  return { context, ready };
}

/** A game that is open. It sends `state` after each change. */
class Session extends EventTarget {
  state = {
    stage: 'loading', title: '', width: 0, height: 0, page: '', finishedPages: 0, waitsFor: 'time',
    isAutomatic: false, isSkipping: false, menuIsOpen: false, message: null,
  };
  #worker;
  #ask;
  #canvas;
  #screen;
  #picture = null;
  #speaker;
  #isPaused = false;
  #isOver = false;
  #listening = new AbortController();
  #wheel = 0;

  constructor(worker, ask, canvas, speaker) {
    super();
    this.#worker = worker;
    this.#ask = ask;
    this.#canvas = canvas;
    this.#screen = canvas.getContext('bitmaprenderer', { alpha: false });
    this.#speaker = speaker;
  }

  /** Shows a picture of the game. Only the last one before the browser draws matters. */
  show(picture) {
    if (this.#picture) this.#picture.close();
    else requestAnimationFrame(() => this.#draw());
    this.#picture = picture;
  }

  #draw() {
    const picture = this.#picture;
    this.#picture = null;
    if (this.#isOver) {
      picture.close();
      return;
    }
    const { width, height } = picture;
    if (this.#canvas.width !== width || this.#canvas.height !== height) {
      this.#canvas.width = width;
      this.#canvas.height = height;
    }
    this.#screen.transferFromImageBitmap(picture);
  }

  update(state) {
    this.state = state;
    this.dispatchEvent(new Event('state'));
  }

  fail(message) {
    this.end();
    this.update({ ...this.state, stage: 'failed', message: t('engine_stopped', message) });
  }

  #command(call, args = {}) {
    if (!this.#isOver) this.#worker.postMessage({ command: { call, ...args } });
  }

  #input(input, ...args) {
    if (!this.#isOver && !this.#isPaused) this.#worker.postMessage({ input, args });
  }

  automatic(on) {
    this.#command('automatic', { on });
  }

  skip(on) {
    this.#command('skip', { on });
  }

  menu() {
    this.#command('menu');
  }

  hideText() {
    this.#command('hideText');
  }

  next() {
    this.#command('next');
  }

  smooth(on) {
    this.#command('smooth', { on });
  }

  clearMessage() {
    this.#command('clearMessage');
  }

  pages() {
    return this.#question('pages');
  }

  log() {
    return this.#question('log');
  }

  async #question(call) {
    if (this.#isOver) return [];
    return this.#ask('ask', call);
  }

  async pause() {
    if (this.#isPaused || this.#isOver) return;
    this.#isPaused = true;
    this.#speaker.context?.suspend().catch(() => {});
    await this.#ask('pause');
  }

  resume() {
    if (!this.#isPaused || this.#isOver) return;
    this.#isPaused = false;
    this.#speaker.context?.resume().catch(() => {});
    this.#ask('resume').catch((error) => this.fail(error.message));
  }

  async close() {
    if (this.#isOver) return;
    this.end();
    await this.#ask('close');
  }

  end() {
    this.#isOver = true;
    this.#listening.abort();
    this.#speaker.context?.close().catch(() => {});
  }

  /** Passes on touches, the mouse and keys. */
  listen() {
    const { signal } = this.#listening;
    const canvas = this.#canvas;
    const on = (type, act, target = canvas, options = {}) => {
      target.addEventListener(type, act, { signal, ...options });
    };
    const place = (event) => {
      const box = canvas.getBoundingClientRect();
      return [event.clientX - box.left, event.clientY - box.top];
    };
    const isMouse = (event) => event.pointerType === 'mouse';
    const touch = (phase) => (event) => {
      if (isMouse(event)) return;
      event.preventDefault();
      this.#input('touch', phase, event.pointerId, ...place(event));
    };

    on('pointerdown', (event) => {
      canvas.setPointerCapture(event.pointerId);
      if (!isMouse(event)) return;
      this.#input('pointer', ...place(event));
      if (event.button === 0) this.#input('button', BUTTON.leftDown);
    });
    on('pointerup', (event) => {
      if (!isMouse(event)) return;
      this.#input('pointer', ...place(event));
      const button = [BUTTON.leftUp, BUTTON.middle, BUTTON.right][event.button];
      if (button !== undefined) this.#input('button', button);
    });
    on('pointermove', (event) => {
      if (isMouse(event)) this.#input('pointer', ...place(event));
    });
    on('pointerdown', touch(PHASE.down));
    on('pointermove', touch(PHASE.move));
    on('pointerup', touch(PHASE.up));
    on('pointercancel', touch(PHASE.cancel));
    on('contextmenu', (event) => event.preventDefault());
    on('wheel', (event) => {
      event.preventDefault();
      // Lines, pages and pixels.
      const step = event.deltaMode === 0 ? event.deltaY : event.deltaY * WHEEL;
      this.#wheel = Math.sign(step) === Math.sign(this.#wheel) ? this.#wheel + step : step;
      if (Math.abs(this.#wheel) < WHEEL) return;
      this.#input('button', this.#wheel < 0 ? BUTTON.wheelUp : BUTTON.wheelDown);
      this.#wheel = 0;
    }, canvas, { passive: false });

    const key = (isDown) => (event) => {
      if (event.key === 'Control') {
        this.#input('button', isDown ? BUTTON.skip : BUTTON.noSkip);
        return;
      }
      const code = KEYS[event.key] ?? this.#plainKey(event);
      if (!code || event.metaKey || event.altKey) return;
      event.preventDefault();
      this.#input('key', code, isDown);
    };
    on('keydown', key(true));
    on('keyup', key(false));
    on('blur', () => this.#input('button', BUTTON.noSkip));

    new ResizeObserver((_, observer) => {
      if (signal.aborted) return observer.disconnect();
      const { clientWidth: width, clientHeight: height } = canvas;
      if (width && height) this.#worker.postMessage({ input: 'place', args: [width, height] });
      return undefined;
    }).observe(canvas);
    on('visibilitychange', () => document.hidden && this.pause().catch(() => {}), document);
    on('pagehide', () => this.pause().catch(() => {}), window);
    // A phone call or another app can take the sound away.
    if (this.#speaker.context) {
      on('statechange', () => {
        const { context } = this.#speaker;
        if (!this.#isPaused && context.state === 'interrupted') context.resume().catch(() => {});
      }, this.#speaker.context);
    }
    if (document.hidden) this.pause().catch(() => {});
  }

  #plainKey({ key }) {
    if (/^F([1-9]|10|12)$/.test(key)) return Number(key.slice(1));
    return /^[a-z0-9]$/i.test(key) ? key.toUpperCase().charCodeAt(0) : null;
  }
}
