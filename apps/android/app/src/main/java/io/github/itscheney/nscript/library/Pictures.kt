// SPDX-License-Identifier: GPL-2.0-or-later
package io.github.itscheney.nscript.library

import android.graphics.BitmapFactory
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.produceState
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import java.io.File

private val tileColors = listOf(
    Color(0xFF1F4A3A),
    Color(0xFF1B2350),
    Color(0xFF6A1F33),
    Color(0xFF3E5566),
    Color(0xFF5A3E66),
    Color(0xFF6B4A1F),
)

/** The picture of a game from a file, or a coloured tile with its title while there is none. */
@Composable
fun GamePicture(path: String?, title: String, modifier: Modifier = Modifier) {
    // The engine writes new pictures to the same file, so its time is part of the key.
    val time = path?.let { File(it).lastModified() }
    val picture by produceState<ImageBitmap?>(null, path, time) {
        value = path?.let { withContext(Dispatchers.IO) { BitmapFactory.decodeFile(it)?.asImageBitmap() } }
    }
    val bitmap = picture
    if (bitmap != null) {
        Image(bitmap, null, modifier, contentScale = ContentScale.Crop)
    } else {
        Box(modifier.background(tileColors[title.hashCode().mod(tileColors.size)]), Alignment.Center) {
            Text(
                title,
                Modifier.padding(10.dp),
                color = Color.White,
                style = MaterialTheme.typography.titleMedium,
                fontWeight = FontWeight.Bold,
                textAlign = TextAlign.Center,
                maxLines = 3,
                overflow = TextOverflow.Ellipsis,
            )
        }
    }
}
