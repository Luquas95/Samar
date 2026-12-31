package io.github.luquas95.samar.sync

import io.github.luquas95.samar.core.CalDavCheck
import io.github.luquas95.samar.core.CalDavCollection
import io.github.luquas95.samar.core.CalDavConflict
import io.github.luquas95.samar.core.CalDavEarlier
import io.github.luquas95.samar.core.CalDavHeld
import io.github.luquas95.samar.core.CalDavLogin
import io.github.luquas95.samar.core.CalDavReport
import io.github.luquas95.samar.core.CalDavRequest
import io.github.luquas95.samar.core.CoreJson
import java.time.LocalDateTime
import kotlinx.serialization.builtins.ListSerializer
import kotlinx.serialization.builtins.nullable
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.jsonObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class CalDavLogicTest {
    private val config = CalDavConfig(url = " https://git.example.ts.net/dav/ukoly/ ", user = " user@user.abc ", intervalMinutes = 30)

    @Test
    fun requestSerializesWithTheKeysOfTheCore() {
        val request =
            buildCalDavRequest(
                config = config,
                password = "heslo",
                trigger = SyncTrigger.MANUAL,
                approveFirst = true,
                confirmedDeletes = listOf("/cal/a.ics"),
                now = LocalDateTime.of(2026, 12, 17, 8, 30, 0),
            )
        val json = CoreJson.parseToJsonElement(CoreJson.encodeToString(CalDavRequest.serializer(), request)).jsonObject
        assertEquals(
            JsonObject(
                mapOf(
                    "url" to JsonPrimitive("https://git.example.ts.net/dav/ukoly/"),
                    "user" to JsonPrimitive("user@user.abc"),
                    "password" to JsonPrimitive("heslo"),
                    "allowHttp" to JsonPrimitive(false),
                    "confirmedDeletes" to JsonArray(listOf(JsonPrimitive("/cal/a.ics"))),
                    "firstApproved" to JsonPrimitive(true),
                    "dryRun" to JsonPrimitive(false),
                    "now" to JsonPrimitive("2026-12-17T08:30:00"),
                ),
            ),
            json,
        )
    }

    @Test
    fun loginSerializesWithTheKeysOfTheCore() {
        val login = loginOf(config.copy(allowHttp = true), "heslo")
        val json = CoreJson.parseToJsonElement(CoreJson.encodeToString(CalDavLogin.serializer(), login)).jsonObject
        assertEquals(setOf("url", "user", "password", "allowHttp"), json.keys)
        assertEquals(JsonPrimitive("https://git.example.ts.net/dav/ukoly/"), json["url"])
        assertEquals(JsonPrimitive("user@user.abc"), json["user"])
        assertEquals(JsonPrimitive(true), json["allowHttp"])
    }

    @Test
    fun reportOfTheCoreIsRead() {
        val json =
            """{"dryRun":false,"firstRun":true,"uploaded":3,"changedRemote":1,"deletedRemote":2,"addedLocal":4,
            "changedLocal":5,"cancelledLocal":6,
            "conflicts":[{"summary":"Nákup","field":"termín","kept":"2027-01-05","dropped":"2027-01-06","noteWon":true}],
            "heldDeletes":[{"href":"/cal/a.ics","summary":"Zavolat","local":true}],
            "errors":["Položku se nepodařilo nahrát."],"neznamePole":1}"""
        assertEquals(
            CalDavReport(
                dryRun = false,
                firstRun = true,
                uploaded = 3,
                changedRemote = 1,
                deletedRemote = 2,
                addedLocal = 4,
                changedLocal = 5,
                cancelledLocal = 6,
                conflicts = listOf(CalDavConflict("Nákup", "termín", "2027-01-05", "2027-01-06", noteWon = true)),
                heldDeletes = listOf(CalDavHeld("/cal/a.ics", "Zavolat", local = true)),
                errors = listOf("Položku se nepodařilo nahrát."),
            ),
            CoreJson.decodeFromString(CalDavReport.serializer(), json),
        )
    }

    @Test
    fun otherAnswersOfTheCoreAreRead() {
        assertEquals(
            listOf(CalDavCollection("https://git.example.ts.net/dav/ukoly/", "Úkoly")),
            CoreJson.decodeFromString(
                ListSerializer(CalDavCollection.serializer()),
                """[{"url":"https://git.example.ts.net/dav/ukoly/","name":"Úkoly"}]""",
            ),
        )
        assertEquals(
            CalDavCheck(ok = false, kind = "bad-login", message = "Server odmítl uživatele nebo heslo."),
            CoreJson.decodeFromString(
                CalDavCheck.serializer(),
                """{"ok":false,"kind":"bad-login","message":"Server odmítl uživatele nebo heslo."}""",
            ),
        )
        val earlier = CalDavEarlier.serializer().nullable
        assertNull(CoreJson.decodeFromString(earlier, "null"))
        assertEquals(
            CalDavEarlier(atMillis = 1797496200000, held = 2, cancels = true),
            CoreJson.decodeFromString(earlier, """{"atMillis":1797496200000,"held":2,"cancels":true}"""),
        )
    }

    @Test
    fun connectionIsValidatedLikeOnTheDesktop() {
        val good = CalDavConfig(url = "https://git.example.ts.net/dav/", user = "User")
        assertTrue(validateCalDav(good, hasPassword = true).isEmpty())
        assertEquals(
            listOf(CalDavProblem.NO_URL, CalDavProblem.NO_USER, CalDavProblem.NO_PASSWORD),
            validateCalDav(CalDavConfig(), hasPassword = false),
        )
        assertEquals(listOf(CalDavProblem.BAD_URL), validateCalDav(good.copy(url = "git.example.ts.net"), true))
        assertEquals(listOf(CalDavProblem.BAD_URL), validateCalDav(good.copy(url = "https://"), true))
        val http = good.copy(url = "http://git.example.ts.net/dav/")
        assertEquals(listOf(CalDavProblem.HTTP_NOT_ALLOWED), validateCalDav(http, true))
        assertTrue(validateCalDav(http.copy(allowHttp = true), true).isEmpty())
    }

    @Test
    fun backgroundDoesNotRunUntilTheFirstSyncIsApproved() {
        val approved = config.copy(firstApproved = true)
        assertFalse("první běh není schválený", backgroundAllowed(config, hasPassword = true, moduleOn = true))
        assertNull(backgroundMinutes(config, hasPassword = true, moduleOn = true))
        assertTrue(backgroundAllowed(approved, hasPassword = true, moduleOn = true))
        assertEquals(30L, backgroundMinutes(approved, hasPassword = true, moduleOn = true))
        assertFalse("vypnutý modul", backgroundAllowed(approved, hasPassword = true, moduleOn = false))
        assertFalse("chybí heslo", backgroundAllowed(approved, hasPassword = false, moduleOn = true))
        assertFalse("jen ručně", backgroundAllowed(approved.copy(intervalMinutes = 0), hasPassword = true, moduleOn = true))
        assertFalse("odpojeno", backgroundAllowed(null, hasPassword = true, moduleOn = true))
        // Nejkratší období WorkManageru je 15 minut.
        assertEquals(15L, backgroundMinutes(approved.copy(intervalMinutes = 5), hasPassword = true, moduleOn = true))
    }

    @Test
    fun approvalFollowsTheRun() {
        val approved = config.copy(firstApproved = true)
        assertFalse(approvedAfter(config, CalDavReport(dryRun = true, firstRun = true)))
        assertFalse("plán po ztrátě stavu potvrzení zruší", approvedAfter(approved, CalDavReport(dryRun = true, firstRun = true)))
        assertTrue("potvrzený první běh", approvedAfter(config, CalDavReport(firstRun = true)))
        assertTrue("kalendář už synchronizovaný odjinud", approvedAfter(config, CalDavReport()))
        assertTrue(approvedAfter(approved, CalDavReport()))
    }

    @Test
    fun onlyRealRunsThatTouchedNotesReindex() {
        assertFalse(changedNotes(CalDavReport(uploaded = 2, changedRemote = 1, deletedRemote = 1)))
        assertTrue(changedNotes(CalDavReport(addedLocal = 1)))
        assertTrue(changedNotes(CalDavReport(changedLocal = 1)))
        assertTrue(changedNotes(CalDavReport(cancelledLocal = 1)))
        assertFalse(changedNotes(CalDavReport(dryRun = true, addedLocal = 1)))
    }

    @Test
    fun storedPasswordBelongsToOneServerAndUser() {
        val saved = CalDavConfig(url = "https://git.example.ts.net/dav/", user = "User")
        assertTrue(samePasswordOwner(saved, saved.copy(url = "https://GIT.example.ts.net/dav/calendars/ukoly/")))
        assertFalse(samePasswordOwner(saved, saved.copy(url = "https://dav.example.ts.net/dav/")))
        assertFalse(samePasswordOwner(saved, saved.copy(url = "https://git.example.ts.net:8443/dav/")))
        assertFalse(samePasswordOwner(saved, saved.copy(url = "http://git.example.ts.net/dav/")))
        assertFalse(samePasswordOwner(saved, saved.copy(user = "user@user.abc")))
        assertTrue(sameCalendar(saved, saved.copy(url = "https://git.example.ts.net/dav")))
        assertFalse(sameCalendar(saved, saved.copy(url = "https://git.example.ts.net/dav/ukoly/")))
    }

    @Test
    fun everyVaultHasItsOwnPeriodicWork() {
        assertEquals("samar-caldav-periodic:/storage/emulated/0/projekty", CalDavScheduler.workName("/storage/emulated/0/projekty"))
        assertTrue(CalDavScheduler.workName("a") != CalDavScheduler.workName("b"))
        assertTrue(CalDavScheduler.workName("a") != SyncScheduler.PERIODIC_WORK)
    }
}
