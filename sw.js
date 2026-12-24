// SPDX-License-Identifier: GPL-2.0-or-later
// Keeps the page in the browser, so that it opens without a network. scripts/web.sh fills in
// the name of the build and its files. Without that, everything comes from the server.

const BUILD = 'nscript-0f5ee91ab5526d87';
const FILES = ['./', './icons/icon-180.png', './icons/icon-192.png', './icons/icon-512.png', './icons/icon.svg', './icons/maskable-512.png', './icons/maskable.svg', './index.html', './js/add.js', './js/app.js', './js/device.js', './js/dom.js', './js/engine.js', './js/files.js', './js/layout.js', './js/library.js', './js/options.js', './js/play.js', './js/saves.js', './js/settings.js', './js/speaker.js', './js/texts.js', './js/wasi.js', './js/worker.js', './manifest.webmanifest', './style.css', './LICENSE.txt', './nscript.wasm', ];
/** Large files that rarely change. They are kept when they are first used. */
const SHARED = 'shared-1';

const isShared = (url) => new URL(url).pathname.includes('/shared/');

self.addEventListener('install', (event) => {
  if (!BUILD) return;
  // Not from the browser's cache, which can still have the files of an older build.
  const requests = FILES.map((file) => new Request(file, { cache: 'reload' }));
  event.waitUntil(caches.open(BUILD).then((cache) => cache.addAll(requests)));
});

self.addEventListener('activate', (event) => {
  if (!BUILD) return;
  // Other pages of the same address can have caches of their own.
  const isOld = (name) => name.startsWith('nscript-') && name !== BUILD;
  event.waitUntil(caches.keys().then((names) => (
    Promise.all(names.filter(isOld).map((name) => caches.delete(name)))
  )).then(() => clients.claim()));
});

async function answer(request) {
  const cache = await caches.open(isShared(request.url) ? SHARED : BUILD);
  const kept = await cache.match(request, { ignoreSearch: true });
  if (kept) return kept;
  const response = await fetch(request);
  if (response.ok && isShared(request.url)) await cache.put(request, response.clone());
  return response;
}

self.addEventListener('fetch', (event) => {
  const { request } = event;
  if (!BUILD || request.method !== 'GET' || !request.url.startsWith(registration.scope)) return;
  event.respondWith(answer(request));
});
