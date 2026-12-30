package com.ubseds.gs26.wear.core

import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.File

/**
 * The Actions screen's send in app ui/Actions.kt (the same source checks as
 * tests/test_watch_actions_layout.py makes on ActionsView.swift): a disabled
 * button never sends, and a pressable Abort that cannot go out from the
 * watch says "ABORT not sent" and returns before anything is sent.
 */
class ActionsSendOrderTest {
    private fun actionsSource(): String {
        val relative = "app/src/main/kotlin/com/ubseds/gs26/wear/ui/Actions.kt"
        var dir: File? = File("").absoluteFile
        while (dir != null) {
            listOf(File(dir, relative), File(dir, "wear/$relative"), File(dir, "watch/wear/$relative"))
                .firstOrNull { it.isFile }
                ?.let { return it.readText() }
            dir = dir.parentFile
        }
        error("$relative not found from ${File("").absolutePath}")
    }

    @Test
    fun aPressableAbortThatCannotGoOutReturnsBeforeSending() {
        val source = actionsSource()
        val start = source.indexOf("val send: (PageAction) -> Unit = send@")
        assertTrue("send is there", start >= 0)
        val send = source.substring(start, source.indexOf("ctx.link.direct.send(", start) + 1)
        val state = send.indexOf("val state = ctx.state(action)")
        val guard = send.indexOf("if (!state.enabled) return@send")
        val notSent = send.indexOf("state.notSent?.let { reason ->")
        assertTrue("reads the button's state", state >= 0)
        assertTrue("a disabled button never sends", guard > state)
        assertTrue("the notSent branch follows the guard", notSent > guard)
        val branch = send.substring(notSent)
        val result = branch.indexOf("result = abortNotSent(reason)")
        val back = branch.indexOf("return@send")
        assertTrue("it says ABORT not sent", result >= 0)
        assertTrue("then returns", back > result)
        assertTrue("before anything is sent", back < branch.indexOf("sending = true"))
    }
}
