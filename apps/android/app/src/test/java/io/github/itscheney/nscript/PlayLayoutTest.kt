// SPDX-License-Identifier: GPL-2.0-or-later
package io.github.itscheney.nscript

import io.github.itscheney.nscript.play.Box
import io.github.itscheney.nscript.play.ButtonSide
import io.github.itscheney.nscript.play.Control
import io.github.itscheney.nscript.play.fit
import io.github.itscheney.nscript.play.landscape
import io.github.itscheney.nscript.play.portrait
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class PlayLayoutTest {
    @Test
    fun pictureKeepsItsShapeInTheMiddle() {
        assertEquals(Box(0, 135, 1080, 810), fit(1080, 1080, 640, 480))
        assertEquals(Box(400, 0, 1600, 1200), fit(2400, 1200, 640, 480))
    }

    @Test
    fun uprightPictureIsAtTheTopOrInTheMiddle() {
        assertEquals(Box(0, 100, 1080, 810), portrait(1080, 2400, 100, 200, 640, 480, hasText = true))
        assertEquals(Box(0, 745, 1080, 810), portrait(1080, 2400, 100, 200, 640, 480, hasText = false))
    }

    @Test
    fun cameraSideGetsTheTwoButtons() {
        val left = landscape(844, 390, 640, 480, 76, ButtonSide.Both, cameraIsRight = false)
        assertEquals(listOf(Control.Games, Control.Menu), left.left)
        assertFalse(left.isOverlaid)
        val right = landscape(844, 390, 640, 480, 76, ButtonSide.Both, cameraIsRight = true)
        assertEquals(listOf(Control.Games, Control.Menu), right.right)
        assertEquals(4, right.left.size)
    }

    @Test
    fun oneSideHoldsAllButtons() {
        val layout = landscape(844, 390, 640, 480, 76, ButtonSide.Right, cameraIsRight = false)
        assertTrue(layout.left.isEmpty())
        assertEquals(Control.entries.size, layout.right.size)
    }

    @Test
    fun narrowBarsPutTheButtonsOverThePicture() {
        assertTrue(landscape(1920, 1080, 1280, 720, 200, ButtonSide.Both, false).isOverlaid)
    }
}
