// SPDX-License-Identifier: GPL-2.0-or-later
// The files that the engine sees, for the worker.
//
// The engine reads and writes without waiting, but the browser's own files can only be opened
// with waiting. So the tree of files is in memory, and the contents are in one of these places:
//
// - The files of a game lie one after the other in a "pack", one large file in the private file
//   system of the page, which is open all the time.
// - Small files, such as saves, are in memory.
// - A file that the player chose is read where it is.
//
// The tree and the small files are kept in a database, with `store`, after each change.

const PACKS = 'packs';
const BLOCK = 4 << 20;

/** Errors of WASI. */
export const E = { badf: 8, exist: 20, inval: 28, io: 29, isdir: 31, noent: 44, nospc: 51, notdir: 54, notempty: 55, rofs: 69 };

export class FileError extends Error {
  constructor(code) {
    super(`file error ${code}`);
    this.code = code;
  }
}

const fail = (code) => {
  throw new FileError(code);
};

const isFull = (error) => error?.name === 'QuotaExceededError';

export class Folder {
  children = new Map();
  time = Date.now();
}

/** A small file. The data can be longer than `size`. */
export class MemoryFile {
  constructor(data = new Uint8Array(0), time = Date.now()) {
    this.data = data;
    this.size = data.length;
    this.time = time;
  }

  read(into, at) {
    const part = this.data.subarray(at, Math.min(this.size, at + into.length));
    into.set(part);
    return part.length;
  }

  write(from, at) {
    const end = at + from.length;
    if (end > this.data.length) {
      const larger = new Uint8Array(Math.max(end, this.data.length * 2));
      larger.set(this.data.subarray(0, this.size));
      this.data = larger;
    }
    this.data.set(from, at);
    this.size = Math.max(this.size, end);
    this.time = Date.now();
  }

  clear() {
    this.size = 0;
    this.data = new Uint8Array(0);
  }

  record() {
    return { data: this.data.slice(0, this.size), time: this.time };
  }
}

/** A file of a game. `parts` are pairs of a place in the pack and a length. */
export class PackedFile {
  constructor(pack, parts = [], time = Date.now()) {
    this.pack = pack;
    this.parts = parts;
    this.size = parts.reduce((sum, [, length]) => sum + length, 0);
    this.time = time;
  }

  read(into, at) {
    let done = 0;
    for (const [start, length] of this.parts) {
      if (at < length) {
        const part = into.subarray(done, done + Math.min(into.length - done, length - at));
        done += this.pack.read(part, start + at);
        at = 0;
        if (done === into.length) break;
      } else {
        at -= length;
      }
    }
    return done;
  }

  write(from, at) {
    // Nothing goes back in a file that is being copied.
    if (at !== this.size) fail(E.io);
    const start = this.pack.append(from);
    const last = this.parts[this.parts.length - 1];
    if (last && last[0] + last[1] === start) last[1] += from.length;
    else this.parts.push([start, from.length]);
    this.size += from.length;
  }

  clear() {
    this.parts = [];
    this.size = 0;
  }

  record() {
    return { pack: this.pack.name, parts: this.parts, time: this.time };
  }
}

/** A file of the player's own, which cannot be written. */
export class ChosenFile {
  constructor(blob) {
    this.blob = blob;
    this.size = blob.size;
    this.time = blob.lastModified ?? Date.now();
    this.start = 0;
    this.block = new Uint8Array(0);
  }

  read(into, at) {
    if (at >= this.size) return 0;
    if (at < this.start || at >= this.start + this.block.length) {
      const blob = this.blob.slice(at, at + Math.max(BLOCK, into.length));
      this.block = new Uint8Array(new FileReaderSync().readAsArrayBuffer(blob));
      this.start = at;
    }
    const part = this.block.subarray(at - this.start, at - this.start + into.length);
    into.set(part);
    return part.length;
  }

  write() {
    fail(E.rofs);
  }

  clear() {
    fail(E.rofs);
  }
}

class Pack {
  constructor(folder, name) {
    this.folder = folder;
    this.name = name;
  }

  async open(create = false) {
    const file = await this.folder.getFileHandle(this.name, { create });
    // The worker before this one may not have let go of the file yet.
    for (let tries = 0; ; tries += 1) {
      try {
        this.handle = await file.createSyncAccessHandle();
        break;
      } catch (error) {
        if (tries === 20) throw error;
        await new Promise((done) => setTimeout(done, 100));
      }
    }
    this.end = this.handle.getSize();
    return this;
  }

  read(into, at) {
    return this.handle.read(into, { at });
  }

  append(from) {
    const start = this.end;
    let done = 0;
    while (done < from.length) {
      const written = this.handle.write(from.subarray(done), { at: start + done });
      if (!written) fail(E.nospc);
      done += written;
    }
    this.end += done;
    return start;
  }

  /** A phone can take open files away while the page is in the background. */
  async check() {
    try {
      this.handle.getSize();
    } catch {
      await this.open();
    }
  }

  async remove() {
    this.handle.close();
    await this.folder.removeEntry(this.name);
  }
}

const settled = (request) => new Promise((done, failed) => {
  request.onsuccess = () => done(request.result);
  request.onerror = () => failed(request.error);
});

export class Files {
  root = new Folder();
  packs = new Map();
  /** Files that are created now go here instead of into memory. */
  target = null;
  /** The last write failed because the browser gives no more room. */
  isFull = false;
  /** The browser could not read a chosen file, for example because it was changed. */
  isUnreadable = false;
  #changed = new Set();
  #storing = Promise.resolve();

  static async open() {
    const files = new Files();
    const request = indexedDB.open('nscript', 1);
    request.onupgradeneeded = () => request.result.createObjectStore('files');
    files.database = await settled(request);
    const top = await navigator.storage.getDirectory();
    files.folder = await top.getDirectoryHandle(PACKS, { create: true });
    await files.#load();
    return files;
  }

  async #load() {
    const store = this.database.transaction('files').objectStore('files');
    const [paths, records] = await Promise.all([settled(store.getAllKeys()), settled(store.getAll())]);
    const names = new Set(records.map((record) => record.pack).filter(Boolean));
    for (const name of names) {
      try {
        this.packs.set(name, await new Pack(this.folder, name).open());
      } catch (error) {
        // The browser deleted it. The game is not in the list then.
        if (error.name !== 'NotFoundError') throw error;
      }
    }
    paths.forEach((path, i) => {
      const { data, pack: name, parts, time } = records[i];
      const pack = this.packs.get(name);
      if (name && !pack) this.#changed.add(path);
      else this.put(path, name ? new PackedFile(pack, parts, time) : new MemoryFile(data, time));
    });
    // What is left of copies that did not end.
    for await (const name of this.folder.keys()) {
      if (!names.has(name)) await this.folder.removeEntry(name).catch(() => {});
    }
    await this.store();
  }

  // Paths are absolute, without `.` and `..`.

  find(path) {
    let node = this.root;
    for (const name of path.split('/')) {
      if (!name) continue;
      if (!(node instanceof Folder)) return null;
      node = node.children.get(name);
      if (!node) return null;
    }
    return node;
  }

  /** The folder of a path, and the last name. */
  #place(path) {
    const end = path.lastIndexOf('/');
    const folder = this.find(path.slice(0, end)) ?? fail(E.noent);
    if (!(folder instanceof Folder)) fail(E.notdir);
    return [folder, path.slice(end + 1)];
  }

  touch(path) {
    this.#changed.add(path);
  }

  /** Puts a file or folder at a path, and makes the folders above it. */
  put(path, node) {
    const names = path.split('/').filter(Boolean);
    const last = names.pop();
    let folder = this.root;
    for (const name of names) {
      let next = folder.children.get(name);
      if (!next) folder.children.set(name, next = new Folder());
      folder = next;
    }
    folder.children.set(last, node);
  }

  create(path) {
    const [folder, name] = this.#place(path);
    const file = this.target ? new PackedFile(this.target) : new MemoryFile();
    folder.children.set(name, file);
    this.touch(path);
    return file;
  }

  makeFolder(path) {
    const [folder, name] = this.#place(path);
    if (folder.children.has(name)) fail(E.exist);
    folder.children.set(name, new Folder());
  }

  remove(path, isFolder) {
    const [folder, name] = this.#place(path);
    const node = folder.children.get(name) ?? fail(E.noent);
    if (node instanceof Folder !== isFolder) fail(isFolder ? E.notdir : E.isdir);
    if (isFolder && node.children.size) fail(E.notempty);
    folder.children.delete(name);
    this.touch(path);
  }

  rename(from, to) {
    const [folder, name] = this.#place(from);
    const node = folder.children.get(name) ?? fail(E.noent);
    const [newFolder, newName] = this.#place(to);
    this.#touchAll(from, node);
    folder.children.delete(name);
    newFolder.children.set(newName, node);
    this.#touchAll(to, node);
  }

  #touchAll(path, node) {
    if (!(node instanceof Folder)) return this.touch(path);
    for (const [name, child] of node.children) this.#touchAll(`${path}/${name}`, child);
  }

  /** Room for a game that is being copied. */
  async newPack() {
    const pack = await new Pack(this.folder, crypto.randomUUID()).open(true);
    this.packs.set(pack.name, pack);
    this.target = pack;
  }

  /** Writes down what has changed, and deletes packs that no file uses. */
  store() {
    if (this.#changed.size) {
      const changed = this.#changed;
      this.#changed = new Set();
      const work = this.#storing.then(() => this.#write(changed));
      // A failed write must not stop the later ones.
      this.#storing = work.catch(() => {});
      return work;
    }
    return this.#storing;
  }

  async #write(changed) {
    for (const pack of this.packs.values()) if (pack === this.target) pack.handle.flush();
    const transaction = this.database.transaction('files', 'readwrite');
    const store = transaction.objectStore('files');
    let mayFree = false;
    for (const path of changed) {
      // Only games and what is known about them are kept, and only when they are whole.
      if (!/^\/(games|data)\//.test(path) || path.includes('/.')) continue;
      const node = this.find(path);
      if (node && !(node instanceof Folder)) {
        store.put(node.record(), path);
      } else {
        store.delete(path);
        mayFree = true;
      }
    }
    await new Promise((done, failed) => {
      transaction.oncomplete = done;
      transaction.onabort = transaction.onerror = () => {
        this.isFull = isFull(transaction.error);
        // Try again with the next change.
        for (const path of changed) this.#changed.add(path);
        failed(transaction.error);
      };
    });
    if (mayFree) await this.removeUnusedPacks();
  }

  async removeUnusedPacks() {
    const used = new Set([this.target]);
    const look = (node) => {
      if (node instanceof PackedFile) used.add(node.pack);
      node.children?.forEach(look);
    };
    look(this.root);
    for (const pack of [...this.packs.values()]) {
      if (used.has(pack)) continue;
      this.packs.delete(pack.name);
      await pack.remove().catch(() => {});
    }
  }

  async check() {
    for (const pack of this.packs.values()) await pack.check();
  }
}
