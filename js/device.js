// SPDX-License-Identifier: GPL-2.0-or-later
// What kind of browser and device this is.

const agent = navigator.userAgent;

export const isIos = /iP(hone|ad|od)/.test(agent)
  || (/Macintosh/.test(agent) && navigator.maxTouchPoints > 1);

/** Safari itself: the other iOS browsers cannot put a page on the Home Screen the same way. */
export const isIosSafari = isIos && /Safari\//.test(agent) && !/CriOS|FxiOS|EdgiOS|OPiOS|GSA\//.test(agent);

export const isStandalone = () => navigator.standalone === true
  || matchMedia('(display-mode: standalone)').matches;

export const hasMouse = () => matchMedia('(hover: hover) and (pointer: fine)').matches;

// Safari before 18.4 has the property on iPhones but cannot pick folders.
function folderPicking() {
  if (!('webkitdirectory' in HTMLInputElement.prototype)) return false;
  if (!isIos) return true;
  const found = /Version\/(\d+)\.(\d+)/.exec(agent);
  if (!found) return false;
  const [, major, minor] = found.map(Number);
  return major > 18 || (major === 18 && minor >= 4);
}

export const canPickFolder = folderPicking();
