// SPDX-License-Identifier: GPL-2.0-or-later
package io.github.itscheney.nscript.play

/** A place on the screen in pixels. */
data class Box(val left: Int, val top: Int, val width: Int, val height: Int)

/** Where the buttons are when the phone is held sideways. */
enum class ButtonSide { Both, Left, Right }

enum class Control { Games, Menu, Auto, Skip, Older, Hide }

data class Landscape(
    val picture: Box,
    /** The buttons at each side, from the top. */
    val left: List<Control>,
    val right: List<Control>,
    /** The black bars are too narrow, so the buttons open over the picture. */
    val isOverlaid: Boolean,
)

/** The largest place with the shape of the game in the middle of an area. */
fun fit(areaWidth: Int, areaHeight: Int, gameWidth: Int, gameHeight: Int): Box {
    if (gameWidth <= 0 || gameHeight <= 0) return Box(0, 0, areaWidth, areaHeight)
    var width = areaWidth
    var height = (areaWidth.toLong() * gameHeight / gameWidth).toInt()
    if (height > areaHeight) {
        height = areaHeight
        width = (areaHeight.toLong() * gameWidth / gameHeight).toInt()
    }
    return Box((areaWidth - width) / 2, (areaHeight - height) / 2, width, height)
}

/**
 * Upright, the picture is at the top of the room between the status bar and the buttons, or in
 * its middle if there is no text to put under it.
 */
fun portrait(
    width: Int,
    height: Int,
    top: Int,
    buttons: Int,
    gameWidth: Int,
    gameHeight: Int,
    hasText: Boolean,
): Box {
    val fitted = fit(width, (height - top - buttons).coerceAtLeast(1), gameWidth, gameHeight)
    return fitted.copy(top = top + if (hasText) 0 else fitted.top)
}

/**
 * The picture fills the height in the middle and the buttons go beside it. With buttons at both
 * sides, the side of the camera gets the group of two, which leaves its middle free.
 */
fun landscape(
    width: Int,
    height: Int,
    gameWidth: Int,
    gameHeight: Int,
    minBar: Int,
    side: ButtonSide,
    cameraIsRight: Boolean,
): Landscape {
    val picture = fit(width, height, gameWidth, gameHeight)
    val pair = listOf(Control.Games, Control.Menu)
    val four = listOf(Control.Auto, Control.Skip, Control.Older, Control.Hide)
    val all = listOf(Control.Games) + four + Control.Menu
    val (left, right) = when (side) {
        ButtonSide.Left -> all to emptyList()
        ButtonSide.Right -> emptyList<Control>() to all
        ButtonSide.Both -> if (cameraIsRight) four to pair else pair to four
    }
    return Landscape(picture, left, right, picture.left < minBar)
}
