// SPDX-License-Identifier: GPL-2.0-or-later
// The part of WASI, the system interface of WebAssembly, that the engine uses.

import { ChosenFile, E, FileError, Folder } from './files.js';

const KIND = { folder: 3, file: 4, terminal: 2 };
const ALL_RIGHTS = 0x1fffffffn;
const CREATE = 1;
const DIRECTORY = 2;
const EXCLUSIVE = 4;
const TRUNCATE = 8;
const APPEND = 1;

const encoder = new TextEncoder();
const decoder = new TextDecoder();

/** Makes a path plain. Like a real system, it does not go above the root. */
function plain(path) {
  const names = [];
  for (const name of path.split('/')) {
    if (name === '..') names.pop();
    else if (name && name !== '.') names.push(name);
  }
  return `/${names.join('/')}`;
}

/** `log` gets the lines that the engine writes for people. `memory` gives its memory. */
export function wasi(files, memory, log) {
  const open = new Map([[3, { node: files.root, path: '/' }]]);
  let line = '';

  const view = () => new DataView(memory().buffer);
  const bytes = (at, length) => new Uint8Array(memory().buffer, at, length);
  const get = (fd) => open.get(fd) ?? raise(E.badf);
  const raise = (code) => {
    throw new FileError(code);
  };
  const path = (fd, at, length) => plain(`${get(fd).path}/${decoder.decode(bytes(at, length))}`);

  function pieces(at, count) {
    const data = view();
    return Array.from({ length: count }, (_, i) => (
      bytes(data.getUint32(at + 8 * i, true), data.getUint32(at + 8 * i + 4, true))));
  }

  function writeStat(at, node) {
    const data = view();
    bytes(at, 64).fill(0);
    data.setUint8(at + 16, node instanceof Folder ? KIND.folder : KIND.file);
    data.setBigUint64(at + 24, 1n, true);
    data.setBigUint64(at + 32, BigInt(node.size ?? 0), true);
    const time = BigInt(Math.floor(node.time)) * 1000000n;
    for (const place of [40, 48, 56]) data.setBigUint64(at + place, time, true);
  }

  function writeText(fd, texts) {
    if (fd > 2) return false;
    line += texts.map((text) => decoder.decode(text)).join('');
    const lines = line.split('\n');
    line = lines.pop();
    lines.forEach(log);
    return true;
  }

  const calls = {
    args_get: () => 0,
    args_sizes_get(count, size) {
      view().setUint32(count, 0, true);
      view().setUint32(size, 0, true);
    },
    environ_get: () => 0,
    environ_sizes_get(count, size) {
      view().setUint32(count, 0, true);
      view().setUint32(size, 0, true);
    },
    random_get(at, length) {
      const all = bytes(at, length);
      for (let i = 0; i < length; i += 65536) crypto.getRandomValues(all.subarray(i, i + 65536));
    },
    clock_time_get(clock, _precision, at) {
      const time = clock === 0 ? Date.now() : performance.now();
      view().setBigUint64(at, BigInt(Math.floor(time * 1000)) * 1000n, true);
    },
    sched_yield: () => 0,
    proc_exit(code) {
      throw new Error(`exit ${code}`);
    },

    fd_close(fd) {
      if (fd <= 2) return;
      get(fd);
      open.delete(fd);
    },
    fd_renumber(from, to) {
      open.set(to, get(from));
      open.delete(from);
    },
    fd_sync: () => 0,
    fd_datasync: () => 0,
    fd_fdstat_get(fd, at) {
      const data = view();
      bytes(at, 24).fill(0);
      if (fd <= 2) {
        data.setUint8(at, KIND.terminal);
      } else {
        const { node, flags } = get(fd);
        data.setUint8(at, node instanceof Folder ? KIND.folder : KIND.file);
        data.setUint16(at + 2, flags ?? 0, true);
      }
      data.setBigUint64(at + 8, ALL_RIGHTS, true);
      data.setBigUint64(at + 16, ALL_RIGHTS, true);
    },
    fd_fdstat_set_flags(fd, flags) {
      get(fd).flags = flags;
    },
    fd_filestat_get(fd, at) {
      writeStat(at, get(fd).node);
    },
    fd_prestat_get(fd, at) {
      if (fd !== 3) raise(E.badf);
      view().setUint32(at, 0, true);
      view().setUint32(at + 4, 1, true);
    },
    fd_prestat_dir_name(_fd, at) {
      bytes(at, 1)[0] = 0x2f;
    },
    fd_read(fd, at, count, result) {
      const file = get(fd);
      if (file.node instanceof Folder) raise(E.isdir);
      let done = 0;
      for (const piece of pieces(at, count)) {
        const read = piece.length ? file.node.read(piece, file.at) : 0;
        file.at += read;
        done += read;
        if (read < piece.length) break;
      }
      view().setUint32(result, done, true);
    },
    fd_write(fd, at, count, result) {
      const texts = pieces(at, count);
      const done = texts.reduce((sum, piece) => sum + piece.length, 0);
      if (!writeText(fd, texts)) {
        const file = get(fd);
        for (const piece of texts) {
          if (!piece.length) continue;
          if (file.flags & APPEND) file.at = file.node.size;
          file.node.write(piece, file.at);
          file.at += piece.length;
        }
        files.touch(file.path);
      }
      view().setUint32(result, done, true);
    },
    fd_seek(fd, offset, from, result) {
      const file = get(fd);
      const base = [0, file.at, file.node.size][from];
      const at = base + Number(offset);
      if (!(at >= 0)) raise(E.inval);
      file.at = at;
      view().setBigUint64(result, BigInt(at), true);
    },
    fd_readdir(fd, at, length, cookie, result) {
      const folder = get(fd);
      // The names stay as they were at the start, while files come and go.
      if (cookie === 0n || !folder.names) folder.names = [...folder.node.children];
      let done = 0;
      const out = bytes(at, length);
      for (let i = Number(cookie); i < folder.names.length && done < length; i += 1) {
        const [name, node] = folder.names[i];
        const text = encoder.encode(name);
        const entry = new Uint8Array(24 + text.length);
        const data = new DataView(entry.buffer);
        data.setBigUint64(0, BigInt(i + 1), true);
        data.setUint32(16, text.length, true);
        data.setUint8(20, node instanceof Folder ? KIND.folder : KIND.file);
        entry.set(text, 24);
        const part = entry.subarray(0, length - done);
        out.set(part, done);
        done += part.length;
      }
      view().setUint32(result, done, true);
    },

    path_open(fd, _lookup, at, length, how, _rights, _inheriting, flags, result) {
      const name = path(fd, at, length);
      let node = files.find(name);
      if (!node) {
        if (!(how & CREATE)) raise(E.noent);
        node = files.create(name);
      } else {
        if (how & EXCLUSIVE) raise(E.exist);
        if (how & DIRECTORY && !(node instanceof Folder)) raise(E.notdir);
        if (how & TRUNCATE) {
          if (node instanceof ChosenFile) raise(E.rofs);
          // A new file, so that a large one does not stay in its pack.
          node = files.create(name);
        }
      }
      let number = 4;
      while (open.has(number)) number += 1;
      open.set(number, { node, path: name, at: 0, flags });
      view().setUint32(result, number, true);
    },
    path_filestat_get(fd, _flags, at, length, result) {
      writeStat(result, files.find(path(fd, at, length)) ?? raise(E.noent));
    },
    path_create_directory: (fd, at, length) => files.makeFolder(path(fd, at, length)),
    path_remove_directory: (fd, at, length) => files.remove(path(fd, at, length), true),
    path_unlink_file: (fd, at, length) => files.remove(path(fd, at, length), false),
    path_rename(fd, at, length, newFd, newAt, newLength) {
      files.rename(path(fd, at, length), path(newFd, newAt, newLength));
    },
  };

  const guarded = {};
  for (const [name, call] of Object.entries(calls)) {
    guarded[name] = (...args) => {
      try {
        return call(...args) ?? 0;
      } catch (error) {
        if (error instanceof FileError) {
          if (error.code === E.nospc) files.isFull = true;
          return error.code;
        }
        if (error.name === 'QuotaExceededError') {
          files.isFull = true;
          return E.nospc;
        }
        if (name === 'proc_exit') throw error;
        if (error.name === 'NotReadableError') files.isUnreadable = true;
        log(`${name}: ${error}`);
        return E.io;
      }
    };
  }
  return guarded;
}
