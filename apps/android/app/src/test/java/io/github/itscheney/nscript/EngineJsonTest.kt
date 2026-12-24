// SPDX-License-Identifier: GPL-2.0-or-later
package io.github.itscheney.nscript

import io.github.itscheney.nscript.add.safeName
import io.github.itscheney.nscript.engine.EngineException
import io.github.itscheney.nscript.engine.Game
import io.github.itscheney.nscript.engine.PlayState
import io.github.itscheney.nscript.engine.Stage
import io.github.itscheney.nscript.engine.answerOf
import io.github.itscheney.nscript.engine.request
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertThrows
import org.junit.Test

class EngineJsonTest {
    @Test
    fun gamesWithAndWithoutInfo() {
        val games = Game.list(
            JSONArray(
                """[{"id":"a","title":"A","encoding":"GBK","width":640,"height":480,"archives":1,
                "hasFont":false,"bytes":5,"error":null,"saves":2,"continuedAt":7,"cover":null,"lastPicture":"/p"},
                {"id":"b","error":"broken","saves":0,"continuedAt":null,"cover":null,"lastPicture":null}]""",
            ),
        )
        assertEquals("A", games[0].title)
        assertEquals(7L, games[0].continuedAt)
        assertNull(games[0].error)
        assertNull(games[0].cover)
        assertNull(games[1].info)
        assertEquals("b", games[1].title)
        assertEquals("broken", games[1].error)
    }

    @Test
    fun stateOfAGame() {
        val state = PlayState.of(
            JSONObject(
                """{"revision":3,"stage":"playing","title":"","width":640,"height":480,"page":"x",
                "finishedPages":0,"waitsFor":"click","isAutomatic":true,"isSkipping":false,
                "menuIsOpen":false,"message":null}""",
            ),
        )
        assertEquals(Stage.Playing, state.stage)
        assertNull(state.message)
    }

    @Test
    fun answersAndRequests() {
        assertEquals(1, answerOf("""{"ok":1}"""))
        assertThrows(EngineException::class.java) { answerOf("""{"error":"no"}""") }
        assertEquals("""{"call":"x"}""", request("x", "a" to null).toString())
    }

    @Test
    fun namesFromOtherAppsStayInTheirFolder() {
        assertNull(safeName(".."))
        assertNull(safeName("a/b"))
        assertEquals("0.txt", safeName("0.txt"))
    }
}
