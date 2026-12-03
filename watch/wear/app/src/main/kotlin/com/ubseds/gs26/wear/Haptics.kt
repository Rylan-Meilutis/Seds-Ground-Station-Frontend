package com.ubseds.gs26.wear

import android.content.Context
import android.os.Build
import android.os.VibrationEffect
import android.os.Vibrator
import android.os.VibratorManager

/**
 * Short taps for the action buttons and the layout editor, like the Apple
 * Watch's (`WKInterfaceDevice.play`): a click on send, then success,
 * failure or "retry" (outcome unknown) on the station's answer.
 */
object Haptics {
    enum class Kind { CLICK, SUCCESS, FAILURE, RETRY, TICK }

    fun play(context: Context, kind: Kind) {
        val vibrator = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
            context.getSystemService(VibratorManager::class.java)?.defaultVibrator
        } else {
            @Suppress("DEPRECATION") context.getSystemService(Vibrator::class.java)
        } ?: return
        val effect = when (kind) {
            Kind.CLICK -> VibrationEffect.createPredefined(VibrationEffect.EFFECT_CLICK)
            Kind.TICK -> VibrationEffect.createPredefined(VibrationEffect.EFFECT_TICK)
            Kind.SUCCESS -> VibrationEffect.createPredefined(VibrationEffect.EFFECT_DOUBLE_CLICK)
            Kind.FAILURE -> VibrationEffect.createWaveform(longArrayOf(0, 60, 80, 60, 80, 60), -1)
            Kind.RETRY -> VibrationEffect.createPredefined(VibrationEffect.EFFECT_HEAVY_CLICK)
        }
        val _ = runCatching { vibrator.vibrate(effect) }
    }
}
