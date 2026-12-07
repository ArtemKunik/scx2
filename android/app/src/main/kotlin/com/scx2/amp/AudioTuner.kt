package com.scx2.amp

import android.content.Context
import android.media.AudioDeviceInfo
import android.media.AudioFormat
import android.media.AudioManager
import android.media.AudioRecord
import android.media.MediaRecorder
import com.scx2.core.PitchAnalysis
import com.scx2.core.PitchAnalyzer
import java.io.Closeable

/**
 * Pitch input for the tuner.
 *
 * The SCX2 has no amp-side tuner (USB PID 0x000e), so the phone listens to the
 * amp's USB audio output the same way the desktop editor does. When the phone
 * does not expose a USB capture input, it falls back to the built-in
 * microphone. PCM stays here; the shared Rust [PitchAnalyzer] produces the
 * note and the six-string row.
 */
class AudioTuner(
    context: Context,
    private val onAnalysis: (PitchAnalysis?) -> Unit,
) : Closeable {

    private val audioManager =
        context.getSystemService(Context.AUDIO_SERVICE) as AudioManager

    private var record: AudioRecord? = null
    private var thread: Thread? = null
    private var analyzer: PitchAnalyzer? = null

    @Volatile
    private var running = false

    /** Device name as the system reports it, e.g. `USB-Audio - SuperChamp X2 Amp`. */
    var source: String = ""
        private set

    /** What the tuner is actually listening to: the amp or the phone. */
    var input: String = ""
        private set

    /** Null on success, or a message for the UI. */
    fun start(): String? {
        close()

        val device = usbInput()
        val minBytes = AudioRecord.getMinBufferSize(
            SAMPLE_RATE,
            AudioFormat.CHANNEL_IN_MONO,
            AudioFormat.ENCODING_PCM_16BIT,
        )
        if (minBytes <= 0) {
            return "This phone has no usable audio input."
        }
        val bufferBytes = maxOf(minBytes, BLOCK_SAMPLES * 2 * 4)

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

        val usingAmp = device != null && recorder.setPreferredDevice(device)
        source = device?.productName?.toString()?.trim()?.ifBlank { null } ?: "Phone microphone"
        input = if (usingAmp || isAmpName(source)) "AMP USB AUDIO" else "PHONE MICROPHONE"

        try {
            recorder.startRecording()
        } catch (error: Exception) {
            recorder.release()
            return "The audio input did not start: ${error.message ?: error.javaClass.simpleName}"
        }

        analyzer = PitchAnalyzer(SAMPLE_RATE.toFloat())
        running = true
        record = recorder
        thread = Thread({ loop(recorder) }, "scx2-tuner").apply {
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
        analyzer = null
        if (recorder != null) {
            runCatching { recorder.stop() }
            runCatching { recorder.release() }
        }
    }

    private fun loop(recorder: AudioRecord) {
        val chunk = ShortArray(BLOCK_SAMPLES)
        val block = FloatArray(BLOCK_SAMPLES)
        while (running) {
            val read = try {
                recorder.read(chunk, 0, chunk.size)
            } catch (_: Exception) {
                -1
            }
            if (read <= 0) continue
            for (index in 0 until read) {
                block[index] = chunk[index] / 32768f
            }
            val analysis = try {
                analyzer?.push(block.copyOf(read).toList())
            } catch (_: Throwable) {
                null
            }
            // `push` returns null when this block did not complete a new
            // analysis window (the 2646-sample hop is longer than one 2048
            // sample block). Forwarding that null cleared the note, strings and
            // level before the next reading arrived, which is the blinking;
            // only a real analysis should update the display.
            if (analysis != null) onAnalysis(analysis)
        }
    }

    private fun usbInput(): AudioDeviceInfo? =
        audioManager.getDevices(AudioManager.GET_DEVICES_INPUTS).firstOrNull {
            it.type == AudioDeviceInfo.TYPE_USB_DEVICE ||
                it.type == AudioDeviceInfo.TYPE_USB_HEADSET
        }

    private fun isAmpName(name: String): Boolean =
        AMP_INPUT_HINTS.any { name.contains(it, ignoreCase = true) }

    companion object {
        /** The amp's USB output runs at 44.1 kHz; the phone mic accepts it too. */
        const val SAMPLE_RATE = 44_100

        /** ~46 ms of PCM per push; the shared tracker does the windowing. */
        const val BLOCK_SAMPLES = 2_048

        /** Same hints the desktop tuner matches on. */
        private val AMP_INPUT_HINTS = listOf(
            "superchamp",
            "super champ",
            "internal aux jack",
            "card=amp",
            "scx2",
        )
    }
}
