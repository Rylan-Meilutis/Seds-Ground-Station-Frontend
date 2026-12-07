package com.ubseds.gs26.wear.core

import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.jsonArray
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.File

/**
 * Every label the station can put on the watch's Actions tab is whole on
 * the smallest round Wear OS faces (and the larger ones): each section's
 * header title, with its "n/m" part and the tab's " · i/count" indicator,
 * on one line of the header ([ActionsTabLayout.titleScale], at most shrunk
 * to [ActionsTabLayout.TITLE_MINIMUM_SCALE], never cut with an ellipsis), and
 * each button's name on at most two lines of the button's text width
 * ([ActionTileText.layout], at most shrunk to
 * [ActionTileMetrics.MINIMUM_SCALE], never cut).
 *
 * Width model (conservative, a little wide for Roboto): per-character
 * advances in em of the semibold system font, [ActionTileMetrics.estimatedWidth]:
 * i I l j . , : ; ' | ! and space 0.28; f t r J ( ) - / 0.40; m w 0.86;
 * M W 0.94; other capitals 0.68; digits 0.62; everything else 0.58.
 *
 * The labels come from the GroundStation26 contract fixture
 * `watch/action-labels.json` (every mode's watch-eligible actions and every
 * section label), so a label added or lengthened at the station fails here.
 * The pages are built from all of them at once, more than any one mode
 * serves, so the page counts in the titles are an upper bound. Same checks
 * as WatchCore `ActionLabelFitTests.swift`.
 */
class ActionLabelFitTest {
    private val fixture: JsonObject by lazy { Json.parseToJsonElement(fixtureFile().readText()).jsonObject }

    private fun fixtureFile(): File {
        System.getProperty("gs26.actionLabels")?.let { File(it) }?.takeIf { it.isFile }?.let { return it }
        var dir: File? = File("").absoluteFile
        while (dir != null) {
            File(dir, "tests/fixtures/backend-contract/watch/action-labels.json").takeIf { it.isFile }?.let { return it }
            dir = dir.parentFile
        }
        error("tests/fixtures/backend-contract/watch/action-labels.json not found from ${File("").absolutePath}")
    }

    private val sectionLabels: Map<String, String> by lazy {
        fixture["section_labels"]!!.jsonArray.associate {
            it.jsonObject["section"]!!.jsonPrimitive.content to it.jsonObject["label"]!!.jsonPrimitive.content
        }
    }

    /** Every action, grouped by section (Safety first), as one long Actions tab. */
    private val actions: List<PageAction> by lazy {
        val all = fixture["actions"]!!.jsonArray.map { it.jsonObject }.map {
            val section = it["section"]!!.jsonPrimitive.content
            PageAction(
                cmd = it["cmd"]!!.jsonPrimitive.content,
                label = it["label"]!!.jsonPrimitive.content,
                abort = it["cmd"]!!.jsonPrimitive.content == "Abort",
                section = sectionLabels[section] ?: error("no label for section $section"),
            )
        }
        val order = sectionLabels.values.toList()
        all.sortedBy { order.indexOf(it.section) }
    }

    /** The smallest supported round face, then the larger ones the layout tests cover. */
    private val sizes = listOf(192.0, 200.0, 213.0, 227.0)

    @Test
    fun theFixtureHasTheStationsLabels() {
        assertEquals("Safety / Abort", sectionLabels["safety"])
        assertEquals("Launch", sectionLabels["sequences"])
        assertEquals("FC", sectionLabels["flight_computer"])
        assertEquals(9, sectionLabels.size)
        assertTrue(actions.size >= 20)
        assertTrue(actions.any { it.abort })
    }

    @Test
    fun everyHeaderTitleIsWholeOnOneLine() {
        for (size in sizes) {
            val area = ActionsTabLayout.area(size)
            val pages = actionGridPages(actions, area)
            // Sections with no watch action (Testing, Other) as a lone last screen.
            val shown = pages.mapNotNull { it.section }.toSet()
            val extra = sectionLabels.values.filter { it !in shown }.map {
                ActionGridPage(id = pages.size - 1, section = it, actions = emptyList(), part = 1, parts = 1, shape = area.shape)
            }
            assertTrue(shown.size >= 7 && pages.size > shown.size)
            for (page in pages + extra) {
                val title = ActionsTabLayout.screenTitle(page, pages.size)
                val scale = ActionsTabLayout.titleScale(title, size)
                assertNotNull("\"$title\" is cut on a $size dp face (room ${ActionsTabLayout.titleRoom(size)} dp)", scale)
            }
        }
    }

    @Test
    fun everyButtonNameIsWholeOnAtMostTwoLines() {
        for (size in sizes) {
            val area = ActionsTabLayout.area(size)
            val shape = area.shape
            val lines = minOf(ActionGridArea.WRAP_LINES, area.lines(shape))
            assertEquals(2, lines)
            val room = area.textWidth(shape)
            for (action in actions) {
                val text = ActionTileText.layout(action.label, room, lines)
                assertTrue("\"${action.label}\" is cut on a $size dp face ($room dp, $lines lines)", !text.truncated)
                assertTrue(text.scale >= ActionTileMetrics.MINIMUM_SCALE - 1e-9)
            }
        }
    }

    @Test
    fun theCheckCatchesALabelThatIsTooLong() {
        val size = sizes.first()
        assertEquals(null, ActionsTabLayout.titleScale("Sequences & launch 2/2 · 11/11", size))
        val area = ActionsTabLayout.area(size)
        assertTrue(ActionTileText.layout("Supercalifragilisticexpialidocious", area.textWidth(area.shape), 2).truncated)
    }
}
