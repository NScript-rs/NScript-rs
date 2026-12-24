// SPDX-License-Identifier: GPL-2.0-or-later
package io.github.itscheney.nscript.play

import android.annotation.SuppressLint
import android.content.Context
import android.os.Build
import android.view.MotionEvent
import android.view.SurfaceHolder
import android.view.SurfaceView
import androidx.compose.runtime.Composable
import androidx.compose.runtime.key
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.viewinterop.AndroidView
import io.github.itscheney.nscript.R

private const val DOWN = 0
private const val MOVE = 1
private const val UP = 2
private const val CANCEL = 3

/** The surface on which the engine draws, and which takes the touches of the game. */
@Composable
fun GameSurface(session: PlaySession, modifier: Modifier) {
    val description = stringResource(R.string.game_picture)
    key(session) {
        AndroidView(
            factory = { GameView(it, session) },
            update = { it.contentDescription = description },
            modifier = modifier,
        )
    }
}

@SuppressLint("ViewConstructor")
private class GameView(context: Context, private val session: PlaySession) :
    SurfaceView(context),
    SurfaceHolder.Callback {

    init {
        holder.addCallback(this)
        // What a screen reader does with a double tap.
        setOnClickListener { session.next() }
    }

    override fun surfaceCreated(holder: SurfaceHolder) = Unit

    override fun surfaceChanged(holder: SurfaceHolder, format: Int, width: Int, height: Int) {
        session.showOn(holder.surface, width, height, resources.displayMetrics.density)
    }

    override fun surfaceDestroyed(holder: SurfaceHolder) = session.takeSurface()

    /** Every finger goes to the engine, which tells taps, holds and swipes apart. */
    @SuppressLint("ClickableViewAccessibility")
    override fun onTouchEvent(event: MotionEvent): Boolean {
        fun send(phase: Int, index: Int) =
            session.touch(phase, event.getPointerId(index), event.getX(index), event.getY(index))

        when (event.actionMasked) {
            MotionEvent.ACTION_DOWN, MotionEvent.ACTION_POINTER_DOWN -> send(DOWN, event.actionIndex)
            MotionEvent.ACTION_UP, MotionEvent.ACTION_POINTER_UP -> {
                val isCancelled = Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU &&
                    event.flags and MotionEvent.FLAG_CANCELED != 0
                send(if (isCancelled) CANCEL else UP, event.actionIndex)
            }
            MotionEvent.ACTION_MOVE -> repeat(event.pointerCount) { send(MOVE, it) }
            MotionEvent.ACTION_CANCEL -> repeat(event.pointerCount) { send(CANCEL, it) }
        }
        return true
    }
}
