package com.scx2.amp

import android.content.Context
import android.media.AudioDeviceInfo
import android.media.AudioFormat
import android.media.AudioManager
import android.media.AudioRecord
import android.media.MediaRecorder
import com.scx2.core.PitchReading
import com.scx2.core.pitchEstimate
import com.scx2.core.pitchWindow
import java.io.Closeable

/**
 * Pitch input for the tuner.
 *
 * The SCX2 has no amp-side tuner (USB PID 0x000e), so the phone listens to the
 * amp's USB audio output the same way the desktop editor does. When the phone
 * does not expose a USB capture input, it falls back to the built-in
 * microphone. PCM stays here; the pitch estimate is Rust (`pitch_estimate`).
 */
class AudioTuner(
    context: Context,
    private val onReading: (PitchReading?) -> Unit,
) : Closeable {

    private val audioManager =
        context.getSystemService(Context.AUDIO_SERVICE) as AudioManager

    private var record: AudioRecord? = null
    private var thread: Thread? = null

    @Volatile
    private var running = false

    /** Human-readable name of the input actually opened. */
    var source: String = ""
        private set

    /** Null on success, or a message for the UI. */
    fun start(): String? {
        close()

        val minBytes = AudioRecord.getMinBufferSize(
            SAMPLE_RATE,
            AudioFormat.CHANNEL_IN_MONO,
            AudioFormat.ENCODING_PCM_16BIT,
        )
        if (minBytes <= 0) {
            return "This phone has no usable audio input."
        }
        val window = pitchWindow(SAMPLE_RATE.toFloat()).toInt().coerceAtLeast(2048)
        val bufferBytes = maxOf(minBytes, window * 2 * 2)

        val recorder = try {
            AudioRecord(
                MediaRecorder.AudioSource.MIC,
                SAMPLE_RATE,
                AudioFormat.CHANNEL_IN_MONO,
                AudioFormat.ENCODING_PCM_16BIT,
                bufferBytes,
            )
        } catch (error: Exception) {
            return "Could not open the audio input: ${error.message ?: error.javaClass.simpleName}"
        }
        if (recorder.state != AudioRecord.STATE_INITIALIZED) {
            recorder.release()
            return "The audio input is busy or unavailable."
        }

        val usb = usbInput()
        if (usb != null && recorder.setPreferredDevice(usb)) {
            source = usb.productName?.toString()?.trim()?.ifBlank { null } ?: "USB audio"
        } else {
            source = "Phone microphone"
        }

        try {
            recorder.startRecording()
        } catch (error: Exception) {
            recorder.release()
            return "The audio input did not start: ${error.message ?: error.javaClass.simpleName}"
        }

        running = true
        record = recorder
        thread = Thread({ loop(recorder, window) }, "scx2-tuner").apply {
            isDaemon = true
            start()
        }
        return null
    }

    override fun close() {
        running = false
        thread?.interrupt()
        thread = null
        val recorder = record
        record = null
        if (recorder != null) {
            runCatching { recorder.stop() }
            runCatching { recorder.release() }
        }
    }

    private fun loop(recorder: AudioRecord, window: Int) {
        val chunk = ShortArray(window)
        // Two windows of history, so a short read never leaves us without a
        // full analysis window.
        val history = FloatArray(window * 2)
        var filled = 0
        var fresh = 0
        val hop = (window / 2).coerceAtLeast(1)
        while (running) {
            val read = try {
                recorder.read(chunk, 0, chunk.size)
            } catch (_: Exception) {
                -1
            }
            if (read <= 0) continue

            if (filled + read > history.size) {
                val keep = history.size - read
                history.copyInto(history, 0, filled - keep, filled)
                filled = keep
            }
            for (index in 0 until read) {
                history[filled + index] = chunk[index] / 32768f
            }
            filled += read
            fresh += read

            // One estimate per half window; analysing every short read would
            // spend all of the thread on YIN.
            if (filled >= window && fresh >= hop) {
                fresh = 0
                val slice = history.copyOfRange(filled - window, filled)
                val reading = try {
                    pitchEstimate(slice.toList(), SAMPLE_RATE.toFloat())
                } catch (_: Throwable) {
                    null
                }
                onReading(reading)
            }
        }
    }

    private fun usbInput(): AudioDeviceInfo? =
        audioManager.getDevices(AudioManager.GET_DEVICES_INPUTS).firstOrNull {
            it.type == AudioDeviceInfo.TYPE_USB_DEVICE ||
                it.type == AudioDeviceInfo.TYPE_USB_HEADSET
        }

    companion object {
        /** The amp's USB output runs at 44.1 kHz; the phone mic accepts it too. */
        const val SAMPLE_RATE = 44_100
    }
}
