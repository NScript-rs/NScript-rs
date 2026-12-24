// SPDX-License-Identifier: GPL-2.0-or-later
// Where the picture and the buttons go, as in the Android app (play/PlayLayout.kt).

/** The narrowest black bar that holds a column of buttons. */
export const MIN_BAR = 76;

/** The largest place with the shape of the game in the middle of an area. */
export function fit(areaWidth, areaHeight, gameWidth, gameHeight) {
  if (gameWidth <= 0 || gameHeight <= 0) return { left: 0, top: 0, width: areaWidth, height: areaHeight };
  let width = areaWidth;
  let height = Math.floor((areaWidth * gameHeight) / gameWidth);
  if (height > areaHeight) {
    height = areaHeight;
    width = Math.floor((areaHeight * gameWidth) / gameHeight);
  }
  return { left: Math.floor((areaWidth - width) / 2), top: Math.floor((areaHeight - height) / 2), width, height };
}

/**
 * Upright, the picture is at the top of the room above the buttons, or in its middle if there
 * is no text to put under it.
 */
export function portrait(width, height, top, buttons, gameWidth, gameHeight, hasText) {
  const fitted = fit(width, Math.max(1, height - top - buttons), gameWidth, gameHeight);
  return { ...fitted, top: top + (hasText ? 0 : fitted.top) };
}

/**
 * The picture fills the height in the middle and the buttons go beside it. With buttons at both
 * sides, the side of the camera gets the group of two, which leaves its middle free.
 */
export function landscape(width, height, gameWidth, gameHeight, side, cameraIsRight) {
  const picture = fit(width, height, gameWidth, gameHeight);
  const pair = ['games', 'menu'];
  const four = ['auto', 'skip', 'older', 'hide'];
  const all = ['games', ...four, 'menu'];
  let [left, right] = cameraIsRight ? [four, pair] : [pair, four];
  if (side === 'left') [left, right] = [all, []];
  if (side === 'right') [left, right] = [[], all];
  return { picture, left, right, isOverlaid: picture.left < MIN_BAR };
}
