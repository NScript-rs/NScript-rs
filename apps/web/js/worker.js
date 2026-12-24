// SPDX-License-Identifier: GPL-2.0-or-later
// Runs the engine, away from the thread that shows the page. engine.js sends it messages.

import { ChosenFile, Files, MemoryFile } from './files.js';
import { wasi } from './wasi.js';

const FOLDERS = { games: '/games', data: '/data' };
/** Seconds of sound to have ready. A gap makes it longer, and it shrinks again in half a minute. */
const SOUND_AHEAD = 0.09;
const MAX_SOUND_AHEAD = 0.3;
const SHRINK = 0.9993;
/** One long piece of work counts as one gap, in milliseconds. */
const SAME_GAP = 500;
/** The longest wait that is left to the next picture of the browser. */
const FRAME = 20;
const COPY = 4 << 20;

const encoder = new TextEncoder();
const decoder = new TextDecoder();

let files;
let engine;
let play = null;
let isStopped = false;
let reported = 0;

const log = (line) => console.log(line);

const page = {
  // The page shows the picture. Safari does not reliably show what a worker draws on a canvas
  // of the page itself.
  show(at, width, height) {
    if (!play) return;
    const { canvas } = play;
    if (canvas.width !== width || canvas.height !== height) {
      canvas.width = width;
      canvas.height = height;
    }
    const pixels = new Uint8ClampedArray(engine.memory.buffer, at, 4 * width * height);
    play.context.putImageData(new ImageData(pixels, width, height), 0, 0);
    const picture = canvas.transferToImageBitmap();
    postMessage({ picture }, [picture]);
  },
  progress(done, total) {
    if (performance.now() < reported + 100) return;
    reported = performance.now();
    postMessage({ progress: [done, total] });
  },
};

async function start() {
  files = await Files.open();
  for (const folder of ['/games', '/data', '/chosen', '/shared']) {
    if (!files.find(folder)) files.makeFolder(folder);
  }
  const imports = { nscript: page, wasi_snapshot_preview1: wasi(files, () => engine.memory, log) };
  const response = await fetch(new URL('../nscript.wasm', import.meta.url));
  if (!response.ok) throw new Error(`nscript.wasm: ${response.status}`);
  const module = await WebAssembly.compile(await response.arrayBuffer());
  engine = (await WebAssembly.instantiate(module, imports)).exports;
  engine.nscript_start();
  setUp(0);
  call({ call: 'tidy' });
}

function setUp(rate) {
  engine.nscript_set_up(-new Date().getTimezoneOffset(), rate);
}

/** Asks the engine. See the requests in crates/mobile/src/api.rs. */
function call(request) {
  const text = encoder.encode(JSON.stringify({ folders: FOLDERS, ...request }));
  const at = engine.nscript_room(text.length);
  new Uint8Array(engine.memory.buffer, at, text.length).set(text);
  const length = engine.nscript_call();
  const answer = new Uint8Array(engine.memory.buffer, engine.nscript_answer(), length);
  const { ok, error } = JSON.parse(decoder.decode(answer));
  if (error !== undefined) throw new Error(error);
  return ok;
}

function coded(code) {
  return Object.assign(new Error(code), { code });
}

const read = (path) => files.find(path)?.record().data;

/** Copies a game into a new pack. If it fails, nothing is left of it. */
async function add(copy) {
  isStopped = false;
  files.isFull = files.isUnreadable = false;
  await files.newPack();
  try {
    const id = await copy();
    await files.store();
    return id;
  } catch (error) {
    if (files.isFull || error.name === 'QuotaExceededError') throw coded('full');
    if (files.isUnreadable || error.name === 'NotReadableError') throw coded('unreadable');
    throw error;
  } finally {
    files.target = null;
    files.root.children.get('chosen').children.clear();
    call({ call: 'tidy' });
    await files.removeUnusedPacks();
  }
}

function addArchive(file) {
  return add(() => {
    files.put('/chosen/archive', new ChosenFile(file));
    const number = call({ call: 'startImport', path: '/chosen/archive', name: file.name });
    const { id, error } = call({ call: 'importState', import: number });
    call({ call: 'endImport', import: number });
    if (error) throw new Error(error);
    return id;
  });
}

function addFolder(list, name) {
  return add(async () => {
    const root = call({ call: 'newFolder' });
    const total = list.reduce((sum, { file }) => sum + file.size, 0);
    let done = 0;
    for (const { path, file } of list) {
      const names = path.split('/').filter((part) => part && part !== '.' && part !== '..');
      const place = `${root}/${names.join('/')}`;
      files.put(place, new MemoryFile());
      const out = files.create(place);
      for (let at = 0; at < file.size; at += COPY) {
        const data = await file.slice(at, at + COPY).arrayBuffer();
        if (isStopped) throw coded('stopped');
        out.write(new Uint8Array(data), at);
        done += data.byteLength;
        page.progress(done, total);
      }
    }
    return call({ call: 'adopt', path: root, name });
  });
}

/** Fonts and instruments that come with the page. */
async function fetchShared(name) {
  const path = `/shared/${name}`;
  if (files.find(path)) return path;
  const response = await fetch(new URL(`..${path}`, import.meta.url));
  if (!response.ok) throw new Error(`${name}: ${response.status}`);
  files.put(path, new MemoryFile(new Uint8Array(await response.arrayBuffer())));
  return path;
}

/** Plays without what cannot be had. The engine says so if it needs it. */
const wanted = (name) => fetchShared(name).catch((error) => {
  log(String(error));
  return null;
});

async function open(id, { port, rate, width, height, resumes, encoding, smooth, skipsNewText }) {
  if (play) await close();
  const kind = encoding ?? call({ call: 'library' }).find((game) => game.id === id)?.encoding;
  const [japaneseFont, chineseFont, soundfont] = await Promise.all([
    wanted('BIZUDGothic-Regular.ttf'),
    // Large, and games in Shift-JIS have no use for it.
    kind === 'Shift-JIS' ? null : wanted('NotoSansSC-Regular.otf'),
    rate ? wanted('TimGM6mb.sf2') : null,
  ]);
  setUp(rate);
  const canvas = new OffscreenCanvas(1, 1);
  play = { canvas, port, rate, revision: 0, sent: 0, ahead: SOUND_AHEAD, gaps: 0, gapAt: 0 };
  play.context = canvas.getContext('2d', { alpha: false });
  play.game = call({
    call: 'open', id, resumes, encoding, smooth, skipsNewText, japaneseFont, chineseFont, soundfont,
  });
  engine.nscript_game(play.game);
  engine.nscript_place(width, height);
  if (port) port.onmessage = ({ data }) => sound(...data);
  sound(0, 0);
  step();
  return play.state;
}

async function close() {
  const { game, port } = play;
  cancel();
  play = null;
  port?.close();
  call({ call: 'close', game });
  await files.store();
}

// Steps of the game, when it says that it has something to do.

function cancel() {
  clearTimeout(play.timer);
  if (play.frame) cancelAnimationFrame(play.frame);
  play.timer = play.frame = null;
}

function step() {
  if (!play) return;
  cancel();
  const start = performance.now();
  const wait = engine.nscript_step();
  report();
  keep();
  if (wait < 0 || !play) return;
  const rest = wait - (performance.now() - start);
  if (rest <= FRAME && self.requestAnimationFrame) play.frame = requestAnimationFrame(step);
  else play.timer = setTimeout(step, Math.max(0, rest));
}

/** Something was sent to the game. */
function wake() {
  report();
  if (play && !play.frame) {
    clearTimeout(play.timer);
    if (self.requestAnimationFrame) play.frame = requestAnimationFrame(step);
    else play.timer = setTimeout(step, 0);
  }
}

function report() {
  const state = call({ call: 'state', game: play.game });
  if (state.revision === play.revision) return;
  play.revision = state.revision;
  play.state = state;
  postMessage({ state });
}

function keep() {
  files.store().catch((error) => log(`cannot keep files: ${error}`));
}

/** Sends as much sound as is missing. `played` and `gaps` are what the speaker counted. */
function sound(played, gaps) {
  if (!play?.port) return;
  // The gap before the first piece means nothing.
  const now = performance.now();
  if (gaps > play.gaps && played > 0 && now > play.gapAt + SAME_GAP) {
    play.ahead = Math.min(play.ahead * 1.5, MAX_SOUND_AHEAD);
    play.gapAt = now;
  } else {
    play.ahead = Math.max(play.ahead * SHRINK, SOUND_AHEAD);
  }
  play.gaps = gaps;
  const missing = Math.round(play.ahead * play.rate) - (play.sent - played);
  if (missing < 128) return;
  const at = engine.nscript_sound(missing);
  if (!at) return;
  const piece = new Float32Array(engine.memory.buffer, at, 2 * missing).slice();
  play.sent += missing;
  play.port.postMessage(piece, [piece.buffer]);
}

const inputs = {
  touch: (...args) => engine.nscript_touch(...args),
  pointer: (x, y) => engine.nscript_pointer(x, y),
  button: (button) => engine.nscript_button(button),
  key: (code, isDown) => engine.nscript_key(code, isDown),
  place: (width, height) => engine.nscript_place(width, height),
};

const requests = {
  call,
  async change(request) {
    const answer = call(request);
    await files.store();
    return answer;
  },
  addArchive,
  addFolder,
  file: (path) => read(path) ?? null,
  exportSaves(id) {
    call({ call: 'exportSaves', id, path: '/chosen/saves.zip' });
    const data = read('/chosen/saves.zip');
    files.remove('/chosen/saves.zip', false);
    return data;
  },
  async importSaves(id, file) {
    files.put('/chosen/saves', new ChosenFile(file));
    const count = call({ call: 'importSaves', id, path: '/chosen/saves', name: file.name });
    files.remove('/chosen/saves', false);
    await files.store();
    return count;
  },
  open,
  /** A question about the game that is open. */
  ask: (question) => call({ call: question, game: play.game }),
  async pause() {
    if (!play) return;
    cancel();
    call({ call: 'pause', game: play.game });
    report();
    await files.store();
  },
  async resume() {
    if (!play) return;
    await files.check();
    call({ call: 'resume', game: play.game });
    wake();
  },
  close: () => play && close(),
};

/** After an error inside the engine nothing in it can be trusted. */
function died(error) {
  log(error.stack ?? String(error));
  postMessage({ died: String(error.message ?? error) });
}

const isFatal = (error) => error instanceof WebAssembly.RuntimeError || error instanceof RangeError;

const ready = start();
ready.then(() => postMessage({ ready: true }), (error) => {
  postMessage({ ready: false, error: { message: error.message, name: error.name } });
});

self.addEventListener('unhandledrejection', ({ reason }) => isFatal(reason) && died(reason));
self.addEventListener('error', (event) => {
  event.preventDefault();
  died(event.error ?? event);
});

self.onmessage = async ({ data }) => {
  if (data.stop) {
    isStopped = true;
    return;
  }
  if (data.input) {
    if (!play) return;
    inputs[data.input](...data.args);
    wake();
    return;
  }
  if (data.command) {
    if (!play) return;
    call({ ...data.command, game: play.game });
    wake();
    return;
  }
  try {
    await ready;
    postMessage({ id: data.id, answer: await requests[data.request](...data.args) });
  } catch (error) {
    if (isFatal(error)) died(error);
    postMessage({ id: data.id, error: { message: error.message, code: error.code } });
  }
};
