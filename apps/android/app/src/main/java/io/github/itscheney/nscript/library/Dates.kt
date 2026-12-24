// SPDX-License-Identifier: GPL-2.0-or-later
package io.github.itscheney.nscript.library

import android.content.Context
import android.text.format.DateFormat
import io.github.itscheney.nscript.R
import java.time.Instant
import java.time.LocalDate
import java.time.ZoneId
import java.time.format.DateTimeFormatter
import java.util.Date

private fun day(millis: Long): LocalDate = Instant.ofEpochMilli(millis).atZone(ZoneId.systemDefault()).toLocalDate()

private fun time(context: Context, millis: Long): String = DateFormat.getTimeFormat(context).format(Date(millis))

/** "12 Dec", in the order of the user's language, with the year if it is another one. */
private fun date(date: LocalDate): String {
    val skeleton = if (date.year == LocalDate.now().year) "dMMM" else "dMMMy"
    val locale = java.util.Locale.getDefault()
    return date.format(DateTimeFormatter.ofPattern(DateFormat.getBestDateTimePattern(locale, skeleton), locale))
}

/** When a game in the grid was last played. */
fun lastPlayed(context: Context, millis: Long?): String {
    if (millis == null) return context.getString(R.string.not_started)
    val day = day(millis)
    return when (day) {
        LocalDate.now() -> context.getString(R.string.today)
        LocalDate.now().minusDays(1) -> context.getString(R.string.yesterday)
        else -> date(day)
    }
}

/** The line under the game that can be continued. */
fun stoppedAt(context: Context, millis: Long): String {
    val day = day(millis)
    return when (day) {
        LocalDate.now() -> context.getString(R.string.stopped_at, time(context, millis))
        LocalDate.now().minusDays(1) -> context.getString(R.string.stopped_yesterday)
        else -> context.getString(R.string.stopped_on, date(day))
    }
}

/** Day and time of a save. */
fun savedAt(context: Context, millis: Long): String {
    val day = day(millis)
    val time = time(context, millis)
    return when (day) {
        LocalDate.now() -> context.getString(R.string.today_at, time)
        LocalDate.now().minusDays(1) -> context.getString(R.string.yesterday_at, time)
        else -> context.getString(R.string.date_at, date(day), time)
    }
}
