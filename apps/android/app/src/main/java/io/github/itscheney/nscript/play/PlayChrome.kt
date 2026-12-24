// SPDX-License-Identifier: GPL-2.0-or-later
package io.github.itscheney.nscript.play

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.absoluteOffset
import androidx.compose.foundation.layout.absolutePadding
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.requiredSize
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.MoreHoriz
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.AbsoluteAlignment
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import io.github.itscheney.nscript.R

private fun isOn(control: Control, session: PlaySession) = when (control) {
    Control.Auto -> session.state.isAutomatic
    Control.Skip -> session.state.isSkipping
    else -> false
}

/** The surface at its place. */
@Composable
fun BoxScope.Picture(session: PlaySession, place: Box) {
    val size = with(LocalDensity.current) { place.width.toDp() to place.height.toDp() }
    GameSurface(
        session,
        Modifier
            .align(AbsoluteAlignment.TopLeft)
            .absoluteOffset { IntOffset(place.left, place.top) }
            .requiredSize(size.first, size.second),
    )
}

/** Upright: the text to read below the picture, the buttons at the bottom. */
@Composable
fun PortraitControls(
    session: PlaySession,
    showText: Boolean,
    textSize: Int,
    below: Int,
    onButtonsHeight: (Int) -> Unit,
    press: (Control) -> Unit,
) {
    Column(Modifier.fillMaxSize()) {
        Spacer(Modifier.height(with(LocalDensity.current) { below.toDp() }))
        if (showText) {
            TextPanel(session.state.page, textSize, session::next, Modifier.weight(1f))
        } else {
            Spacer(Modifier.weight(1f))
        }
        Column(Modifier.onSizeChanged { onButtonsHeight(it.height) }) {
            HorizontalDivider(color = PlayLine)
            Row(
                Modifier.fillMaxWidth().navigationBarsPadding().padding(horizontal = 8.dp, vertical = 8.dp),
                horizontalArrangement = Arrangement.spacedBy(4.dp),
            ) {
                for (control in listOf(Control.Games, Control.Auto, Control.Skip, Control.Older, Control.Menu)) {
                    ControlButton(control, isOn(control, session), { press(control) }, Modifier.weight(1f))
                }
            }
        }
    }
}

/** The text of the screen again, large enough to read. A tap goes on. */
@Composable
private fun TextPanel(page: String, size: Int, onNext: () -> Unit, modifier: Modifier) {
    val scroll = rememberScrollState()
    LaunchedEffect(page) { scroll.scrollTo(scroll.maxValue) }
    BoxWithConstraints(
        modifier.fillMaxWidth().clickable(
            interactionSource = remember { MutableInteractionSource() },
            indication = null,
            onClickLabel = stringResource(R.string.next_text),
            onClick = onNext,
        ),
    ) {
        Box(
            Modifier.fillMaxWidth().verticalScroll(scroll).heightIn(min = maxHeight),
            contentAlignment = Alignment.BottomStart,
        ) {
            Text(
                page,
                Modifier.padding(horizontal = 22.dp, vertical = 16.dp),
                color = Color.White,
                fontSize = size.sp,
                lineHeight = (size * 1.6f).sp,
            )
        }
    }
}

/** Sideways: the picture in the middle, the buttons in the black bars or behind a handle. */
@Composable
fun BoxScope.LandscapeControls(
    session: PlaySession,
    layout: Landscape,
    cutoutLeft: Int,
    cutoutRight: Int,
    press: (Control) -> Unit,
) {
    var isOpen by remember { mutableStateOf(false) }
    val density = LocalDensity.current
    fun dp(pixels: Int) = with(density) { pixels.toDp() }

    if (!layout.isOverlaid) {
        val bar = dp(layout.picture.left)
        // Keep clear of the camera where the bar is wide enough for that.
        fun inset(cutout: Int) = if (bar - dp(cutout) >= 76.dp) dp(cutout) else 0.dp
        if (layout.left.isNotEmpty()) {
            SideColumn(
                layout.left, session, press,
                Modifier.align(AbsoluteAlignment.CenterLeft).absolutePadding(left = inset(cutoutLeft)).width(bar - inset(cutoutLeft)),
            )
        }
        if (layout.right.isNotEmpty()) {
            SideColumn(
                layout.right, session, press,
                Modifier.align(AbsoluteAlignment.CenterRight).absolutePadding(right = inset(cutoutRight)).width(bar - inset(cutoutRight)),
            )
        }
        return
    }

    val handleAtStart = layout.right.isEmpty()
    if (!isOpen) {
        val label = stringResource(R.string.show_controls)
        IconButton(
            onClick = { isOpen = true },
            modifier = Modifier
                .align(if (handleAtStart) AbsoluteAlignment.TopLeft else AbsoluteAlignment.TopRight)
                .safeDrawingPadding()
                .padding(8.dp),
        ) {
            Icon(
                Icons.Outlined.MoreHoriz,
                label,
                Modifier.background(Color.Black.copy(alpha = 0.45f), CircleShape)
                    .padding(8.dp),
                tint = Color.White,
            )
        }
        return
    }
    BackHandler { isOpen = false }
    Box(
        Modifier.fillMaxSize().background(Color.Black.copy(alpha = 0.25f)).clickable(
            interactionSource = remember { MutableInteractionSource() },
            indication = null,
            onClickLabel = stringResource(R.string.close),
        ) { isOpen = false },
    )
    val pressAndClose: (Control) -> Unit = {
        isOpen = false
        press(it)
    }
    val shade = Modifier.background(Color.Black.copy(alpha = 0.7f))
    if (layout.left.isNotEmpty()) {
        SideColumn(
            layout.left, session, pressAndClose,
            Modifier.align(AbsoluteAlignment.CenterLeft).then(shade).absolutePadding(left = dp(cutoutLeft)).width(88.dp),
        )
    }
    if (layout.right.isNotEmpty()) {
        SideColumn(
            layout.right, session, pressAndClose,
            Modifier.align(AbsoluteAlignment.CenterRight).then(shade).absolutePadding(right = dp(cutoutRight)).width(88.dp),
        )
    }
}

/** Buttons spread from top to bottom, which scroll if large text does not fit. */
@Composable
private fun SideColumn(
    controls: List<Control>,
    session: PlaySession,
    press: (Control) -> Unit,
    modifier: Modifier,
) {
    BoxWithConstraints(modifier.fillMaxHeight()) {
        Column(
            Modifier.fillMaxWidth().verticalScroll(rememberScrollState()).heightIn(min = maxHeight)
                .padding(vertical = 8.dp),
            verticalArrangement = Arrangement.SpaceBetween,
            horizontalAlignment = Alignment.CenterHorizontally,
        ) {
            for (control in controls) {
                ControlButton(
                    control,
                    isOn(control, session),
                    { press(control) },
                    Modifier.widthIn(max = 84.dp).fillMaxWidth(),
                )
            }
        }
    }
}
