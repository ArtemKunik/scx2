package com.scx2.amp

import android.app.Application
import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.hardware.usb.UsbDevice
import android.hardware.usb.UsbManager
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.core.content.ContextCompat
import androidx.lifecycle.AndroidViewModel
import com.scx2.core.BlockView
import com.scx2.core.DumpHandle
import com.scx2.core.PitchAnalysis
import com.scx2.core.PresetView
import com.scx2.core.Voice
import com.scx2.core.asHostFrame
import com.scx2.core.bootBanner
import com.scx2.core.bypass
import com.scx2.core.cabinetName
import com.scx2.core.cabinets
import com.scx2.core.classifyNotice
import com.scx2.core.directControlByte
import com.scx2.core.dumpAdd
import com.scx2.core.dumpFromJson
import com.scx2.core.dumpLive
import com.scx2.core.dumpPresets
import com.scx2.core.effectBlock
import com.scx2.core.effectDefaultParams
import com.scx2.core.effectKnobCount
import com.scx2.core.effectModels
import com.scx2.core.effectParamLabels
import com.scx2.core.executeModelChange
import com.scx2.core.handshakeStep1
import com.scx2.core.handshakeStep2
import com.scx2.core.modelName
import com.scx2.core.nameChange
import com.scx2.core.newDump
import com.scx2.core.paramOffset
import com.scx2.core.presetRecall
import com.scx2.core.requestDump
import com.scx2.core.savePreset
import com.scx2.core.voiceIndex
import com.scx2.core.voiceModelId
import com.scx2.core.voices
import kotlin.math.roundToInt

private const val ACTION_USB_PERMISSION = "com.scx2.amp.USB_PERMISSION"
private const val HOST_CONTROL = 0xC3
private const val SELECTOR_AMP = 0x0C
private const val AMP_BLOCK = 5
private const val NAME_BLOCK = 4
private const val VOICE_OFFSET = 44
private const val CABINET_OFFSET = 49
private const val CABINET_PARAM = 0x11
private const val GATE_DEPTH_OFFSET = 41
private const val GATE_THRESHOLD_OFFSET = 47
private const val GATE_DEPTH_PARAM = 0x09
private const val KIND_STOMP = 6
private const val KIND_MOD = 7
private const val KIND_DELAY = 8
private const val KIND_REVERB = 9

/** The report header ends at the model id; below this the bytes are payload. */
private const val PRESET_PAYLOAD_START = 16

/** How long a tuner reading holds when a window comes back without a note. */
private const val TUNER_HOLD_MS = 450L

/**
 * How long a locally changed live-buffer byte outranks the amp's copy while
 * waiting for the amp to echo it back. Matches the desktop editor's
 * `PENDING_TTL`; a report can arrive before the amp has picked up a write.
 */
private const val LIVE_PENDING_TTL_MS = 5_000L

/**
 * Give the amp time to settle after an app write before its own state-change
 * notices are answered with a read-back. The amp announces our writes too.
 */
private const val LOCAL_WRITE_QUIET_MS = 1_000L

/** Coalesce a burst of amp notices into one read-back dump. */
private const val AMP_REFRESH_DELAY_MS = 150L

/**
 * FUSE's NG Thresh is a discrete 0..9 choice. The amp stores it directly at
 * [GATE_THRESHOLD_OFFSET] and does not keep a wider byte, so the dial and the
 * write must both stay inside this range.
 */
const val GATE_THRESHOLD_MAX = 9

/** The five knobs that are also on the amp's front panel, plus Middle. */
data class KnobSpec(val index: Int, val label: String)

val KNOBS = listOf(
    KnobSpec(0, "Volume"),
    KnobSpec(1, "Gain"),
    KnobSpec(4, "Treble"),
    KnobSpec(5, "Middle"),
    KnobSpec(6, "Bass"),
)

val EFFECT_KINDS = linkedMapOf(
    6 to "Stomp",
    7 to "Modulation",
    8 to "Delay",
    9 to "Reverb",
)

enum class Link { Disconnected, PermissionNeeded, Connecting, Connected, Demo, Error }

data class EffectUi(
    val kind: Int,
    val label: String,
    val model: Int,
    val modelName: String?,
    val slot: Int,
    val bypassed: Boolean,
) {
    val loaded: Boolean get() = model != 0
}

/** One model the effect kind can load, including the empty "None" slot. */
data class EffectModelUi(val id: Int, val name: String, val observed: Boolean)

/** One named parameter of the loaded model, in block-offset order from 32. */
data class EffectParamUi(
    val index: Int,
    val label: String,
    val value: Int,
    val default: Int,
)

/**
 * The focused effect editor, mirroring the desktop pedal card.
 *
 * `params` holds the model's named controls; `raw` holds all 32 payload bytes so
 * a model without FUSE labels can still be edited.
 */
data class EffectEditorUi(
    val kind: Int,
    val label: String,
    val model: Int,
    val modelName: String?,
    val slot: Int,
    val bypassed: Boolean,
    val cleanChannel: Boolean,
    val params: List<EffectParamUi>,
    val labels: List<String>,
    val raw: List<Int>,
    val models: List<EffectModelUi>,
)

/**
 * The amp's built-in noise gate, the two controls FUSE puts under the amp.
 *
 * Threshold is FUSE's discrete 0..9 NG Thresh; it is written as part of the amp
 * block, because the amp does not expose it as a single direct-control byte.
 * Depth has its own direct-control index.
 */
data class GateUi(
    val depth: Int = 0,
    val threshold: Int = 0,
)

data class LiveUi(
    val name: String,
    val voiceIndex: Int,
    val voiceName: String,
    val cabinet: Int,
    val cabinetName: String?,
    val knobs: Map<Int, Int>,
    val gate: GateUi,
    val effects: List<EffectUi>,
    val cleanChannel: Boolean,
    val model: Int,
)

data class PresetUi(
    val bank: Int,
    val index: Int,
    val name: String,
)

/**
 * A stored slot and the block payloads the live buffer can be compared with.
 *
 * The report header below [PRESET_PAYLOAD_START] carries bank/slot/index bytes
 * that differ between the stored copy and the live copy, so matching starts at
 * the model id instead.
 */
internal class StoredSlot(
    val bank: Int,
    val index: Int,
    val name: String,
    val blocks: Map<Int, ByteArray>,
)

/**
 * The stored slots whose payload matches the live buffer.
 *
 * Bank 1 (voice presets) keeps the amp and stomp blocks; bank 2 (FX presets)
 * keeps modulation, delay and reverb. The other half lives in the other bank,
 * so it must not prevent a match. A block the stored slot does not carry is
 * ignored rather than treated as a mismatch.
 */
internal fun matchingSlots(
    live: Map<Int, ByteArray>,
    slots: List<StoredSlot>,
    bank: Int,
    ignore: (kind: Int, offset: Int) -> Boolean = { _, _ -> false },
): List<StoredSlot> {
    val kinds = when (bank) {
        1 -> listOf(AMP_BLOCK, KIND_STOMP)
        2 -> listOf(KIND_MOD, KIND_DELAY, KIND_REVERB)
        else -> return emptyList()
    }
    return slots.filter { slot ->
        slot.bank == bank &&
            kinds.any { kind -> slot.blocks[kind] != null } &&
            kinds.all { kind ->
                val stored = slot.blocks[kind] ?: return@all true
                val current = live[kind] ?: return@all false
                stored.samePayload(current, kind, ignore)
            }
    }
}

private fun ByteArray.samePayload(
    other: ByteArray,
    kind: Int,
    ignore: (kind: Int, offset: Int) -> Boolean,
): Boolean {
    if (size != other.size || size <= PRESET_PAYLOAD_START) return false
    for (index in PRESET_PAYLOAD_START until size) {
        if (ignore(kind, index)) continue
        if (this[index] != other[index]) return false
    }
    return true
}

data class VoiceUi(val index: Int, val name: String)

data class CabinetUi(val id: Int, val name: String)

data class StringTuneUi(
    val name: String,
    val active: Boolean,
    val cents: Int,
)

data class TunerUi(
    val on: Boolean = false,
    val note: String = "–",
    val octave: Int = 0,
    val cents: Int = 0,
    val level: Float = 0f,
    /** Device name, e.g. `USB-Audio - SuperChamp X2 Amp`. */
    val source: String = "",
    /** `AMP USB AUDIO` or `PHONE MICROPHONE`. */
    val input: String = "",
    val strings: List<StringTuneUi> = emptyList(),
)

data class AmpUi(
    val link: Link = Link.Disconnected,
    val deviceLabel: String? = null,
    val banner: String? = null,
    val status: String = "Plug the amp into the phone with a USB-C OTG cable.",
    val error: String? = null,
    val live: LiveUi? = null,
    val editor: EffectEditorUi? = null,
    val presets: List<PresetUi> = emptyList(),
    /// The stored Voice-knob and F/X-knob slots the live buffer matches, if any.
    val currentVoice: PresetUi? = null,
    val currentFx: PresetUi? = null,
    val voiceDirty: Boolean = false,
    val fxDirty: Boolean = false,
    val voices: List<VoiceUi> = emptyList(),
    val cabinets: List<CabinetUi> = emptyList(),
    val tuner: TunerUi = TunerUi(),
    val log: List<String> = emptyList(),
)

/**
 * Orchestrates the USB transport and the Rust core.
 *
 * All Rust calls are synchronous; frame construction and parsing happen on the
 * reader thread, and only the resulting immutable view reaches Compose on the
 * main thread.
 */
class AmpViewModel(application: Application) : AndroidViewModel(application) {

    private val app = application
    private val usbManager = AmpUsb.from(app)
    private val main = Handler(Looper.getMainLooper())
    private val usb = AmpUsb(usbManager, ::onReport) { }
    private val audioTuner = AudioTuner(app, ::onPitch)

    var ui by mutableStateOf(AmpUi())
        private set

    @Volatile
    private var dump: DumpHandle? = null
    private val liveRaw = mutableMapOf<Int, ByteArray>()
    private val effectModelsByKind = mutableMapOf<Int, List<EffectModelUi>>()
    private var liveName = "Live buffer"

    /** Stored slots with their payloads, rebuilt from each dump refresh. */
    private var storedSlots: List<StoredSlot> = emptyList()
    private var currentVoice: PresetUi? = null
    private var currentFx: PresetUi? = null
    private var voiceDirty = false
    private var fxDirty = false

    /** One byte the app wrote and the amp has not echoed yet. */
    private data class PendingLive(val value: Int, val at: Long)

    /**
     * Live-buffer bytes the app changed locally, keyed by (block kind, offset).
     *
     * The amp re-streams its live buffer after a write, and an echo can carry
     * the older value. Keeping these bytes authoritative until the amp reports
     * the same value (or [LIVE_PENDING_TTL_MS] runs out) stops the next report
     * from pulling a knob or effect setting back to what the amp had before.
     */
    private val pendingLive = mutableMapOf<Pair<Int, Int>, PendingLive>()
    private var lastRefresh = 0L
    /** Set once a requested dump has reached its end marker. */
    @Volatile
    private var dumpComplete = false
    /** The amp's own state-change echo is ignored until this instant. */
    @Volatile
    private var quietUntil = 0L
    private var refreshPosted = false
    private val ampRefresh = Runnable {
        refreshPosted = false
        val now = SystemClock.elapsedRealtime()
        if (!usb.isOpen || demo || dump == null || !dumpComplete) return@Runnable
        val wait = quietUntil - now
        if (wait > 0) {
            scheduleAmpRefresh(wait)
        } else {
            requestDump(silent = true)
        }
    }
    private var pendingDevice: UsbDevice? = null
    private var demo = false

    // Tuner display state. A reading holds for TUNER_HOLD_MS when a window
    // comes back without a note, and a different note needs two consecutive
    // windows so two neighbouring notes do not flash back and forth.
    private var tunerNoteAt = 0L
    private var tunerCandidateNote: String? = null
    private var tunerCandidateOctave = 0
    private var tunerCandidateCount = 0
    private val tunerStringAt = LongArray(6)
    private val tunerStringCents = IntArray(6)

    private val permissionReceiver = object : BroadcastReceiver() {
        override fun onReceive(context: Context, intent: Intent) {
            if (intent.action != ACTION_USB_PERMISSION) return
            val device = intent.parcelableExtra<UsbDevice>(UsbManager.EXTRA_DEVICE)
                ?: pendingDevice
            val granted = intent.getBooleanExtra(UsbManager.EXTRA_PERMISSION_GRANTED, false)
            pendingDevice = null
            if (granted && device != null) {
                connectDevice(device)
            } else {
                setError("USB permission was denied. Tap Connect to ask again.")
            }
        }
    }

    private val detachReceiver = object : BroadcastReceiver() {
        override fun onReceive(context: Context, intent: Intent) {
            if (intent.action != UsbManager.ACTION_USB_DEVICE_DETACHED) return
            val device = intent.parcelableExtra<UsbDevice>(UsbManager.EXTRA_DEVICE) ?: return
            if (device.vendorId == AmpUsb.VENDOR_ID) {
                disconnect("Amp unplugged.")
            }
        }
    }

    init {
        ContextCompat.registerReceiver(
            app,
            permissionReceiver,
            IntentFilter(ACTION_USB_PERMISSION),
            ContextCompat.RECEIVER_NOT_EXPORTED,
        )
        ContextCompat.registerReceiver(
            app,
            detachReceiver,
            IntentFilter(UsbManager.ACTION_USB_DEVICE_DETACHED),
            ContextCompat.RECEIVER_NOT_EXPORTED,
        )
        ui = ui.copy(
            voices = voices().map { VoiceUi(it.index.toInt(), it.name) },
            cabinets = cabinets().map { CabinetUi(it.id.toInt(), it.name) },
        )
        refreshDevice()
    }

    // ---------------------------------------------------------------------
    // device lifecycle
    // ---------------------------------------------------------------------

    fun refreshDevice() {
        val device = usb.findAmp()
        val label = device?.let {
            val name = it.productName?.takeIf(String::isNotBlank) ?: "Fender Super Champ X2"
            "$name  [%04x:%04x]".format(it.vendorId, it.productId)
        }
        ui = ui.copy(deviceLabel = label)
        if (device != null && !usb.isOpen && usb.hasPermission(device) && ui.link != Link.Connecting) {
            connectDevice(device)
        }
    }

    fun connect() {
        val device = usb.findAmp()
        if (device == null) {
            setError("No Super Champ X2 found. Check the USB-C OTG cable and that the amp is powered on.")
            return
        }
        if (!usb.hasPermission(device)) {
            pendingDevice = device
            ui = ui.copy(link = Link.PermissionNeeded, status = "Waiting for USB permission…", error = null)
            requestPermission(device)
            return
        }
        connectDevice(device)
    }

    private fun requestPermission(device: UsbDevice) {
        val flags = PendingIntent.FLAG_UPDATE_CURRENT or
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) PendingIntent.FLAG_MUTABLE else 0
        val intent = Intent(ACTION_USB_PERMISSION).setPackage(app.packageName)
        val pending = PendingIntent.getBroadcast(app, 0, intent, flags)
        usbManager.requestPermission(device, pending)
    }

    private fun connectDevice(device: UsbDevice) {
        demo = false
        ui = ui.copy(link = Link.Connecting, status = "Opening the amp's HID interface…", error = null)
        val failure = usb.open(device)
        if (failure != null) {
            ui = ui.copy(link = Link.Error, error = failure, status = "Could not open the amp.")
            return
        }
        liveRaw.clear()
        pendingLive.clear()
        liveName = "Live buffer"
        storedSlots = emptyList()
        currentVoice = null
        currentFx = null
        voiceDirty = false
        fxDirty = false
        dumpComplete = false
        quietUntil = 0L
        main.removeCallbacks(ampRefresh)
        refreshPosted = false
        Thread({
            val first = usb.write(handshakeStep1())
            Thread.sleep(140)
            val second = usb.write(handshakeStep2())
            Thread.sleep(140)
            dump = newDump()
            val asked = usb.write(requestDump())
            main.post {
                if (!first || !second || !asked) {
                    ui = ui.copy(
                        link = Link.Error,
                        error = "The amp did not accept the handshake.",
                        status = "Connection failed.",
                    )
                    return@post
                }
                ui = ui.copy(
                    link = Link.Connected,
                    status = "Reading the amp's preset memory…",
                    error = null,
                )
                log("Handshake sent; dump requested.")
            }
        }, "scx2-handshake").start()
    }

    fun disconnect(reason: String = "Disconnected.") {
        audioTuner.close()
        usb.close()
        dump = null
        liveRaw.clear()
        pendingLive.clear()
        storedSlots = emptyList()
        currentVoice = null
        currentFx = null
        voiceDirty = false
        fxDirty = false
        demo = false
        dumpComplete = false
        quietUntil = 0L
        main.removeCallbacks(ampRefresh)
        refreshPosted = false
        ui = ui.copy(
            link = Link.Disconnected,
            status = reason,
            live = null,
            editor = null,
            presets = emptyList(),
            currentVoice = null,
            currentFx = null,
            voiceDirty = false,
            fxDirty = false,
            tuner = TunerUi(),
        )
    }

    fun openDemo() {
        disconnect()
        val text = runCatching {
            app.assets.open("demo.json").bufferedReader().use { it.readText() }
        }.getOrNull()
        if (text == null) {
            setError("The demo backup is missing from the APK assets.")
            return
        }
        val loaded = runCatching { dumpFromJson(text) }.getOrNull()
        if (loaded == null) {
            setError("Could not parse the demo backup.")
            return
        }
        dump = loaded
        demo = true
        dumpComplete = true
        ui = ui.copy(
            link = Link.Demo,
            status = "Demo backup loaded. Edits are local only.",
            error = null,
        )
        refreshFromDump()
    }

    // ---------------------------------------------------------------------
    // reports and dumps
    // ---------------------------------------------------------------------

    private fun onReport(raw: ByteArray) {
        val current = dump ?: return
        if (dumpAdd(current, raw)) dumpComplete = true

        val banner = bootBanner(raw)
        if (banner != null) {
            main.post { ui = ui.copy(banner = banner.trim()) }
        }

        val notice = classifyNotice(raw)
        if (notice != null) {
            val kind = notice.kind
            if (dumpComplete) {
                when {
                    kind == "amp_param" -> main.post { applyAmpParamNotice(notice) }
                    noticeRefreshesAmp(kind) -> main.post { scheduleAmpRefresh() }
                }
            }
            if (kind != "summary" && kind != "ack") {
                main.post { log(describeNotice(notice)) }
            }
        }

        val now = SystemClock.elapsedRealtime()
        if (now - lastRefresh >= 150) {
            lastRefresh = now
            main.post { refreshFromDump() }
        }
    }

    /**
     * Ask the amp for the state it just announced. A voice change on the front
     * panel arrives as a state-change or selector-knob notice without the new
     * block, so the live buffer has to be read back.
     */
    private fun scheduleAmpRefresh(delay: Long = AMP_REFRESH_DELAY_MS) {
        if (refreshPosted) return
        refreshPosted = true
        main.postDelayed(ampRefresh, delay)
    }

    /** Follow a front-panel amp parameter report, or re-read if it has no byte. */
    private fun applyAmpParamNotice(notice: com.scx2.core.Notice) {
        val index = notice.index?.toInt() ?: return
        val value = notice.value?.toInt() ?: return
        val offset = paramOffset(index.toUByte())?.toInt()
        if (offset == null) {
            // Voice is reported with a direct-control index but lives in the
            // model and voice bytes; read the block back instead of guessing.
            scheduleAmpRefresh()
            return
        }
        val raw = liveRaw[AMP_BLOCK] ?: return
        val key = AMP_BLOCK to offset
        val pending = pendingLive[key]
        if (pending != null && pending.value != value &&
            SystemClock.elapsedRealtime() - pending.at < LIVE_PENDING_TTL_MS
        ) {
            return
        }
        pendingLive.remove(key)
        if ((raw[offset].toInt() and 0xFF) == value) return
        raw[offset] = value.toByte()
        publishLive()
    }

    private fun refreshFromDump() {
        val current = dump ?: return
        dumpLive(current)?.let { applyLive(it) }
        val views = dumpPresets(current)
            .sortedWith(compareBy({ it.bank.toInt() }, { it.index.toInt() }))
        storedSlots = views.map { view ->
            StoredSlot(
                bank = view.bank.toInt(),
                index = view.index.toInt(),
                name = view.name,
                blocks = view.blocks.associate { it.kind.toInt() to it.raw },
            )
        }
        val presets = views.map {
            PresetUi(
                bank = it.bank.toInt(),
                index = it.index.toInt(),
                name = it.name.ifBlank { "(unnamed ${it.index.toInt()})" },
            )
        }
        ui = ui.copy(presets = presets)
        // publishLive() re-runs updateCurrentPresets() for the fresh payload.
        publishLive()
        if (ui.status.startsWith("Reading") && presets.isNotEmpty()) {
            ui = ui.copy(status = "Connected. ${presets.size} presets loaded.")
        }
    }

    /**
     * Work out which stored Voice/F/X slots the live buffer is on.
     *
     * The amp does not tell us the front-panel detent, so the live payload is
     * compared with every stored slot. A unique match is the current preset;
     * when the player edits the sound there is no match, but the last matched
     * slot is kept so the instant-save button still targets the right preset.
     */
    private fun updateCurrentPresets() {
        val clean = ui.live?.cleanChannel == true
        val exactVoiceMatches = matchingSlots(liveRaw, storedSlots, 1)
            .filter { if (clean) it.index == 16 else it.index in 0..15 }
        // A live buffer that was loaded from a slot and then changed only at
        // the speaker no longer matches it exactly. If exactly one stored slot
        // agrees on everything else, that is still the slot being edited:
        // keep it as the Save current target instead of losing the target.
        val cabinetOnlyVoice = if (!clean && exactVoiceMatches.isEmpty()) {
            matchingSlots(liveRaw, storedSlots, 1) { kind, offset ->
                kind == AMP_BLOCK && offset == CABINET_OFFSET
            }
                .filter { it.index in 0..15 }
                .singleOrNull()
        } else {
            null
        }
        val voiceMatches = cabinetOnlyVoice?.let { listOf(it) } ?: exactVoiceMatches
        val fxMatches = matchingSlots(liveRaw, storedSlots, 2)
            .filter { it.index in 0..15 }

        currentVoice = if (clean && voiceMatches.isEmpty()) {
            null
        } else {
            chooseCurrent(currentVoice, voiceMatches, bank = 1, lastIndex = if (clean) 16 else 15)
        }
        currentFx = chooseCurrent(currentFx, fxMatches, bank = 2, lastIndex = 15)
        val voiceStillMatches = voiceMatches.any {
            it.bank == currentVoice?.bank && it.index == currentVoice?.index
        }
        voiceDirty = currentVoice != null && (cabinetOnlyVoice != null || !voiceStillMatches)
        fxDirty = currentFx != null && fxMatches.none {
            it.bank == currentFx?.bank && it.index == currentFx?.index
        }
        publishCurrentPresets()
    }

    private fun chooseCurrent(
        previous: PresetUi?,
        matches: List<StoredSlot>,
        bank: Int,
        lastIndex: Int,
    ): PresetUi? {
        if (matches.isNotEmpty()) {
            return matches.firstOrNull { it.index == previous?.index }?.toUi()
                ?: matches.first().toUi()
        }
        return previous?.takeIf { it.bank == bank && it.index in 0..lastIndex }
    }

    private fun StoredSlot.toUi(): PresetUi =
        PresetUi(bank, index, name.ifBlank { "(unnamed $index)" })

    private fun publishCurrentPresets() {
        ui = ui.copy(
            currentVoice = currentVoice,
            currentFx = currentFx,
            voiceDirty = voiceDirty,
            fxDirty = fxDirty,
        )
    }

    private fun markCurrent(bank: Int, index: Int, name: String) {
        val preset = PresetUi(bank, index, name.ifBlank { "(unnamed $index)" })
        when (bank) {
            1 -> {
                currentVoice = preset
                voiceDirty = false
            }
            2 -> {
                currentFx = preset
                fxDirty = false
            }
        }
        publishCurrentPresets()
    }

    private fun applyLive(live: PresetView) {
        val now = SystemClock.elapsedRealtime()
        // A write the amp has had long enough to accept is no longer protected:
        // if its copy still differs, the amp's value is the truth again.
        pendingLive.entries.removeAll { now - it.value.at >= LIVE_PENDING_TTL_MS }

        val active = pendingLive.mapValues { it.value.value }
        val confirmed = mutableListOf<Pair<Int, Int>>()
        liveName = live.name.ifBlank { "Live buffer" }
        liveRaw.clear()
        for (block in live.blocks) {
            val kind = block.kind.toInt()
            // Overlay every byte this app wrote but the amp has not echoed back
            // (or has echoed with an older value). Without this the periodic
            // live reports revert a knob or effect setting mid-edit.
            val (raw, done) = mergePendingBytes(
                kind = kind,
                incoming = block.raw,
                pending = active,
            )
            confirmed += done
            liveRaw[kind] = raw.copyOf(AmpUsb.REPORT_SIZE)
        }
        // Anything the amp now reports byte-for-byte is confirmed; stop
        // protecting it so the next front-panel move is followed again.
        confirmed.forEach { pendingLive.remove(it) }
    }

    /** Keep one byte the app just wrote from being pulled back by the amp. */
    private fun rememberLiveEdit(kind: Int, offset: Int, value: Int) {
        pendingLive[kind to offset] = PendingLive(
            value = value and 0xFF,
            at = SystemClock.elapsedRealtime(),
        )
    }

    /**
     * Protect the payload of a block the app just wrote as a whole. Offsets
     * below the model id are the report header and are the amp's to rewrite.
     */
    private fun rememberLiveBlock(kind: Int) {
        val raw = liveRaw[kind] ?: return
        for (offset in 16 until raw.size) {
            rememberLiveEdit(kind, offset, raw[offset].toInt())
        }
    }

    private fun publishLive() {
        val amp = liveRaw[AMP_BLOCK] ?: return
        val model = readU16(amp, 16)
        val voice = amp[VOICE_OFFSET].toInt() and 0xFF
        val voiceName = voiceModelName(voice, model)
        val cabinet = amp[CABINET_OFFSET].toInt() and 0xFF
        val knobs = KNOBS.associate { it.index to (amp[32 + it.index].toInt() and 0xFF) }
        val gate = GateUi(
            depth = amp[GATE_DEPTH_OFFSET].toInt() and 0xFF,
            threshold = amp[GATE_THRESHOLD_OFFSET].toInt() and 0xFF,
        )
        val effects = EFFECT_KINDS.map { (kind, label) ->
            val raw = liveRaw[kind]
            val effectModel = raw?.let { readU16(it, 16) } ?: 0
            EffectUi(
                kind = kind,
                label = label,
                model = effectModel,
                modelName = if (effectModel != 0) {
                    modelName(kind.toUByte(), effectModel.toUShort())
                } else {
                    null
                },
                slot = raw?.get(18)?.toInt()?.and(0xFF) ?: 0,
                bypassed = raw?.get(22)?.toInt()?.let { it != 0 } ?: false,
            )
        }
        ui = ui.copy(
            live = LiveUi(
                name = liveName,
                voiceIndex = voice,
                voiceName = voiceName,
                cabinet = cabinet,
                cabinetName = cabinetName(cabinet.toUByte()),
                knobs = knobs,
                gate = gate,
                effects = effects,
                cleanChannel = model == 0x00EB,
                model = model,
            ),
        )
        refreshEditor()
        // A local edit (voice, cabinet, knob, effect) changes liveRaw without
        // an amp report arriving. Re-run the match here so the current-preset
        // panel and Save current notice the edit immediately instead of
        // waiting for the next dump.
        updateCurrentPresets()
    }

    // ---------------------------------------------------------------------
    // effect editing
    // ---------------------------------------------------------------------

    /** Open the focused editor for one of the four effect slots. */
    fun openEffectEditor(kind: Int) {
        if (ui.live == null) return
        ui = ui.copy(editor = buildEffectEditor(kind))
    }

    fun closeEffectEditor() {
        ui = ui.copy(editor = null)
    }

    /** Change one named parameter, or one raw payload byte by `index` 0..31. */
    fun setEffectParam(index: Int, value: Int) {
        val editor = ui.editor ?: return
        val raw = liveRaw[editor.kind] ?: return
        if (index !in 0..31 || editor.model == 0) return
        val clamped = value.coerceIn(0, 255)
        val offset = 32 + index
        if ((raw[offset].toInt() and 0xFF) == clamped) return
        raw[offset] = clamped.toByte()
        rememberLiveEdit(editor.kind, offset, clamped)
        sendEffectBlock(editor.kind)
        publishLive()
    }

    /** Load a model into the open effect slot, replacing its parameters. */
    fun setEffectModel(model: Int) {
        val editor = ui.editor ?: return
        if (editor.kind == KIND_STOMP && model != 0 && ui.live?.cleanChannel == true) {
            setError("The Clean Channel is analogue: switch to a Channel 2 voice on the amp first.")
            return
        }
        val current = liveRaw[editor.kind] ?: ByteArray(0)
        val next = effectBlock(editor.kind.toUByte(), model.toUShort(), current)
        if (next.isEmpty()) {
            setError("The amp's model table does not know that effect.")
            return
        }
        liveRaw[editor.kind] = next.copyOf(AmpUsb.REPORT_SIZE)
        rememberLiveBlock(editor.kind)
        sendEffectBlock(editor.kind)
        publishLive()
        val name = effectModelName(editor.kind, model) ?: "empty"
        log("${editor.label} → $name")
    }

    /** Restore the loaded model's factory parameter defaults. */
    fun resetEffect() {
        val editor = ui.editor ?: return
        if (editor.model == 0) return
        val raw = liveRaw[editor.kind] ?: return
        val next = effectBlock(editor.kind.toUByte(), editor.model.toUShort(), raw)
        if (next.isEmpty()) return
        liveRaw[editor.kind] = next.copyOf(AmpUsb.REPORT_SIZE)
        rememberLiveBlock(editor.kind)
        sendEffectBlock(editor.kind)
        publishLive()
        log("Reset ${editor.label.lowercase()} parameters to defaults")
    }

    private fun refreshEditor() {
        val kind = ui.editor?.kind ?: return
        ui = ui.copy(editor = buildEffectEditor(kind))
    }

    private fun buildEffectEditor(kind: Int): EffectEditorUi? {
        val label = EFFECT_KINDS[kind] ?: return null
        val raw = liveRaw[kind]
        val model = raw?.let { readU16(it, 16) } ?: 0
        val labels = effectParamLabels(kind.toUByte(), model.toUShort())
        val count = effectKnobCount(kind.toUByte(), model.toUShort())
            .toInt()
            .coerceAtMost(labels.size)
        val defaults = effectDefaultParams(kind.toUByte(), model.toUShort())
        val params = (0 until count).map { index ->
            EffectParamUi(
                index = index,
                label = labels.getOrElse(index) { "" },
                value = raw?.getOrNull(32 + index)?.toInt()?.and(0xFF)
                    ?: defaults.getOrElse(index) { 0.toByte() }.toInt().and(0xFF),
                default = defaults.getOrElse(index) { 0.toByte() }.toInt().and(0xFF),
            )
        }
        val rawParams = (0 until 32).map { index ->
            raw?.getOrNull(32 + index)?.toInt()?.and(0xFF) ?: 0
        }
        return EffectEditorUi(
            kind = kind,
            label = label,
            model = model,
            modelName = if (model != 0) effectModelName(kind, model) else null,
            slot = raw?.get(18)?.toInt()?.and(0xFF) ?: 0,
            bypassed = raw?.get(22)?.toInt()?.let { it != 0 } ?: false,
            cleanChannel = ui.live?.cleanChannel == true,
            params = params,
            labels = labels,
            raw = rawParams,
            models = effectModelsByKind.getOrPut(kind) {
                effectModels(kind.toUByte()).map {
                    EffectModelUi(it.id.toInt(), it.name, it.observed)
                }
            },
        )
    }

    private fun effectModelName(kind: Int, model: Int): String? =
        if (model == 0) null else modelName(kind.toUByte(), model.toUShort())

    private fun sendEffectBlock(kind: Int): Boolean {
        val raw = liveRaw[kind] ?: return false
        // Hold only the bytes of the block that was sent. Pinning the amp block
        // too made the panel ignore the amp's own voice and knob moves for the
        // whole pending lifetime after any effect edit.
        val sent = sendToAmp(asHostFrame(raw, HOST_CONTROL.toUByte()))
        if (sent) usb.write(executeModelChange())
        return sent
    }

    private fun voiceModelName(index: Int, model: Int): String {
        if (model == 0x00EB) return "Clean Channel"
        val known = voiceIndex(model.toUShort())?.toInt()
        val effective = known ?: index
        val name = voiceName(effective) ?: "Voice ${effective + 1}"
        return name
    }

    private fun voiceName(index: Int): String? =
        voices().firstOrNull { it.index.toInt() == index }?.name

    private fun describeNotice(notice: com.scx2.core.Notice): String = when (notice.kind) {
        "amp_param" -> "Amp parameter ${notice.index?.toInt() ?: 0} → ${notice.value?.toInt() ?: 0}"
        "effect_param" -> "Effect parameter ${notice.index?.toInt() ?: 0} → ${notice.value?.toInt() ?: 0}"
        "knob" -> "Front-panel knob ${notice.index?.toInt() ?: 0} → ${notice.value?.toInt() ?: 0}"
        "state_changed" -> "Amp state changed"
        else -> notice.kind
    }

    // ---------------------------------------------------------------------
    // live edits
    // ---------------------------------------------------------------------

    fun setAmpParam(index: Int, value: Int) {
        val amp = liveRaw[AMP_BLOCK] ?: return
        if (ui.live?.cleanChannel == true) {
            setError("The Clean Channel is analogue: switch to a Channel 2 voice on the amp first.")
            return
        }
        val clamped = value.coerceIn(0, 255)
        amp[32 + index] = clamped.toByte()
        rememberLiveEdit(AMP_BLOCK, 32 + index, clamped)
        val model = readU16(amp, 16)
        val sent = sendToAmp(
            directControlByte(
                model = model.toUShort(),
                index = index.toUByte(),
                selector = SELECTOR_AMP.toUByte(),
                value = clamped.toUByte(),
            ),
        )
        if (!sent && !demo) log("Amp not connected; ${KNOBS.firstOrNull { it.index == index }?.label ?: "knob"} changed locally.")
        publishLive()
    }

    /** FUSE's NG Depth; the amp exposes it at direct-control index 0x09. */
    fun setGateDepth(value: Int) {
        setAmpParam(GATE_DEPTH_PARAM, value)
    }

    /**
     * FUSE's NG Thresh. The amp stores it at offset 47 and does not expose a
     * single direct-control byte for it, so it goes out with the amp block.
     */
    fun setGateThreshold(value: Int) {
        val amp = liveRaw[AMP_BLOCK] ?: return
        if (ui.live?.cleanChannel == true) {
            setError("The Clean Channel is analogue: switch to a Channel 2 voice on the amp first.")
            return
        }
        val clamped = value.coerceIn(0, GATE_THRESHOLD_MAX)
        if ((amp[GATE_THRESHOLD_OFFSET].toInt() and 0xFF) == clamped) return
        amp[GATE_THRESHOLD_OFFSET] = clamped.toByte()
        rememberLiveEdit(AMP_BLOCK, GATE_THRESHOLD_OFFSET, clamped)
        val sent = sendToAmp(asHostFrame(amp, HOST_CONTROL.toUByte()))
        if (sent) usb.write(executeModelChange())
        publishLive()
        log(
            "Noise gate threshold → $clamped" +
                if (sent) "" else " (dry run without an amp)",
        )
    }

    fun setVoice(index: Int) {
        val amp = liveRaw[AMP_BLOCK] ?: return
        if (ui.live?.cleanChannel == true) {
            setError("Press Channel on the amp to leave the analogue Clean Channel before changing voice.")
            return
        }
        val model = voiceModelId(index.toUByte()).toInt()
        amp[VOICE_OFFSET] = index.toByte()
        amp[VOICE_OFFSET + 1] = index.toByte()
        amp[VOICE_OFFSET + 2] = index.toByte()
        amp[16] = (model and 0xFF).toByte()
        amp[17] = ((model shr 8) and 0xFF).toByte()
        for (offset in 16..17) rememberLiveEdit(AMP_BLOCK, offset, amp[offset].toInt())
        for (offset in VOICE_OFFSET..VOICE_OFFSET + 2) {
            rememberLiveEdit(AMP_BLOCK, offset, amp[offset].toInt())
        }
        val sent = sendToAmp(asHostFrame(amp, HOST_CONTROL.toUByte()))
        usb.write(executeModelChange())
        publishLive()
        log(
            "Voice → ${voiceName(index) ?: "index $index"}" +
                if (sent) "" else " (dry run without an amp)",
        )
    }

    fun setCabinet(id: Int) {
        val amp = liveRaw[AMP_BLOCK] ?: return
        if (ui.live?.cleanChannel == true) {
            setError("The Clean Channel is analogue: switch to a Channel 2 voice on the amp first.")
            return
        }
        val cabinet = id.coerceIn(0, 0x0c)
        if ((amp[CABINET_OFFSET].toInt() and 0xFF) == cabinet) return
        amp[CABINET_OFFSET] = cabinet.toByte()
        rememberLiveEdit(AMP_BLOCK, CABINET_OFFSET, cabinet)
        val model = readU16(amp, 16)
        val sent = sendToAmp(
            directControlByte(
                model = model.toUShort(),
                index = CABINET_PARAM.toUByte(),
                selector = SELECTOR_AMP.toUByte(),
                value = cabinet.toUByte(),
            ),
        )
        publishLive()
        log(
            "Speaker → ${cabinetName(cabinet.toUByte()) ?: "id $cabinet"}" +
                if (sent) "" else " (dry run without an amp)",
        )
    }

    fun setBypass(kind: Int, bypassed: Boolean) {
        val raw = liveRaw[kind] ?: return
        if ((raw[16].toInt() and 0xFF) == 0 && (raw[17].toInt() and 0xFF) == 0) return
        raw[22] = if (bypassed) 1 else 0
        rememberLiveEdit(kind, 22, raw[22].toInt())
        if (kind == KIND_REVERB) {
            // FUSE's fast frame is verified for the reverb family only.
            val slot = raw[18].toInt() and 0xFF
            sendToAmp(bypass(kind.toUByte(), slot.toUByte(), bypassed))
        } else {
            // Stomp, modulation and delay keep bypass inside the block write,
            // exactly like the desktop editor.
            sendEffectBlock(kind)
        }
        publishLive()
    }

    /**
     * Switch the amp to a preset by copying its blocks into the live buffer.
     *
     * The SCX2 has no host recall, so a preset switch sends the slot's blocks
     * retargeted to bank 0, exactly like the desktop editor's `load_preset`.
     * Only the blocks the slot reports are copied: an amp slot keeps its mod,
     * delay and reverb to itself, so those stay as they are on the amp.
     */
    fun loadPreset(bank: Int, index: Int) {
        val current = dump ?: return
        if (liveRaw[AMP_BLOCK] == null) {
            setError("There is no live buffer to load into. Connect the amp or open the demo backup.")
            return
        }
        val recall = runCatching {
            presetRecall(current, bank.toUByte(), index.toUByte())
        }.getOrNull()
        if (recall == null || recall.blocks.isEmpty()) {
            setError("That slot has nothing to copy into the live buffer.")
            return
        }
        val name = recall.name.ifBlank { "Live buffer" }
        for (block in recall.blocks) {
            liveRaw[block.kind.toInt()] = block.raw.copyOf(AmpUsb.REPORT_SIZE)
            rememberLiveBlock(block.kind.toInt())
        }
        liveName = name
        markCurrent(bank, index, name)
        var sent = false
        for (block in recall.blocks) {
            val raw = liveRaw[block.kind.toInt()] ?: continue
            val written = sendToAmp(asHostFrame(raw, HOST_CONTROL.toUByte()))
            if (written) usb.write(executeModelChange())
            sent = sent || written
        }
        publishLive()
        val applied = recall.blocks.joinToString(", ") { it.kindLabel }
        val keptEffects = if (recall.keepsEffects) {
            " (the amp does not report the slot's effects)"
        } else {
            ""
        }
        ui = ui.copy(
            error = null,
            status = "Loaded “$name” into the live buffer: $applied$keptEffects",
        )
        log(
            "Loaded \"$name\" into the live buffer: $applied" +
                if (sent) "" else " (dry run without an amp)",
        )
    }

    /**
     * Rename a stored slot without touching its sound.
     *
     * The amp answers a name frame and stores the new name; the reply is also
     * written into the local dump so the list updates even in demo mode.
     */
    fun renamePreset(bank: Int, index: Int, name: String) {
        val trimmed = name.trim().take(32)
        if (trimmed.isEmpty()) {
            setError("Give the preset a name first.")
            return
        }
        val raw = nameChange(bank.toUByte(), index.toUByte(), trimmed)
        val sent = sendToAmp(asHostFrame(raw, HOST_CONTROL.toUByte()))
        if (sent) usb.write(executeModelChange())
        dump?.let {
            dumpAdd(it, raw)
            refreshFromDump()
        }
        if (currentVoice?.bank == bank && currentVoice?.index == index) {
            currentVoice = currentVoice?.copy(name = trimmed)
        }
        if (currentFx?.bank == bank && currentFx?.index == index) {
            currentFx = currentFx?.copy(name = trimmed)
        }
        publishCurrentPresets()
        ui = ui.copy(
            error = null,
            status = if (sent) {
                "Slot $index renamed to \"$trimmed\"."
            } else {
                "Renamed \"$trimmed\" locally (dry run without an amp)."
            },
        )
        log(
            "Renamed bank $bank slot $index to \"$trimmed\"" +
                if (sent) "" else " (dry run without an amp)",
        )
        if (sent) main.postDelayed({ requestDumpNow() }, 500)
    }

    fun store(bank: Int, index: Int, name: String) {
        if (name.isBlank()) {
            setError("Give the preset a name first.")
            return
        }
        val trimmed = name.trim().take(32)
        if (trimmed.isEmpty()) {
            setError("The amp stores at most 32 bytes of ASCII.")
            return
        }
        val sent = writeStore(bank, index, trimmed)
        markCurrent(bank, index, trimmed)
        ui = ui.copy(
            status = if (sent) {
                "Saving “$trimmed” to bank $bank, slot $index…"
            } else {
                "Save is a dry run: no amp is connected."
            },
        )
        if (sent) {
            main.postDelayed({ requestDumpNow() }, 700)
        }
    }

    /**
     * One-tap save of the live buffer back to the preset(s) the amp is on.
     *
     * The SCX2 stores a whole sound as two independent knob positions: a voice
     * slot (amp/stomp) and an FX slot (mod/delay/reverb). When both are known,
     * both are written; the names stay exactly as they were stored.
     */
    fun saveCurrent() {
        val live = ui.live ?: run {
            setError("There is no live buffer to save.")
            return
        }
        val voice = currentVoice
        val fx = currentFx
        if (voice == null && fx == null) {
            setError("The amp has not reported a stored preset for this sound. Pick a slot with Save live.")
            return
        }
        val voiceTarget = voice?.takeIf { voiceDirty }
        val fxTarget = fx?.takeIf { fxDirty }
        if (voiceTarget == null && fxTarget == null) {
            ui = ui.copy(status = "The live buffer already matches the current preset.")
            return
        }
        if (live.cleanChannel && voiceTarget != null && voiceTarget.index != 16) {
            setError("Channel 1 saves to the Clean Channel slot. Use Save live to choose it.")
            return
        }

        val targets = mutableListOf<String>()
        var sent = false
        voiceTarget?.let { preset ->
            val name = storedName(preset)
            sent = writeStore(preset.bank, preset.index, name) || sent
            markCurrent(preset.bank, preset.index, name)
            targets += "voice ${preset.index + 1} “$name”"
        }
        fxTarget?.let { preset ->
            val name = storedName(preset)
            sent = writeStore(preset.bank, preset.index, name) || sent
            markCurrent(preset.bank, preset.index, name)
            targets += "FX ${preset.index + 1} “$name”"
        }
        ui = ui.copy(
            status = if (sent) {
                "Saved the live buffer to ${targets.joinToString(" and ")}…"
            } else {
                "Save is a dry run: no amp is connected."
            },
        )
        if (sent) {
            main.postDelayed({ requestDumpNow() }, 700)
        }
    }

    private fun writeStore(bank: Int, index: Int, name: String): Boolean =
        sendToAmp(savePreset(bank.toUByte(), index.toUByte(), name))

    /** Keep a stored name; only an unnamed slot borrows the live buffer's name. */
    private fun storedName(preset: PresetUi): String {
        if (!preset.name.startsWith("(unnamed")) return preset.name
        return liveName.takeIf { it.isNotBlank() && it != "Live buffer" }
            ?: "Preset ${preset.index + 1}"
    }

    fun requestDumpNow() {
        if (!usb.isOpen) {
            setError("Connect the amp before refreshing its memory.")
            return
        }
        requestDump(silent = false)
    }

    private fun requestDump(silent: Boolean) {
        if (!usb.isOpen) return
        dumpComplete = false
        dump = newDump()
        if (!silent) ui = ui.copy(status = "Reading the amp's preset memory…")
        usb.write(requestDump())
    }

    /** Send an app-initiated write and start the quiet window around its echo. */
    private fun sendToAmp(frame: ByteArray): Boolean {
        val sent = usb.write(frame)
        if (sent) {
            quietUntil = maxOf(
                quietUntil,
                SystemClock.elapsedRealtime() + LOCAL_WRITE_QUIET_MS,
            )
        }
        return sent
    }

    // ---------------------------------------------------------------------
    // tuner
    // ---------------------------------------------------------------------

    fun setTuner(on: Boolean) {
        tunerNoteAt = 0L
        tunerCandidateNote = null
        tunerCandidateCount = 0
        tunerStringAt.fill(0L)
        tunerStringCents.fill(0)
        if (!on) {
            audioTuner.close()
            ui = ui.copy(tuner = TunerUi())
            return
        }
        val failure = audioTuner.start()
        if (failure != null) {
            setError(failure)
            return
        }
        ui = ui.copy(
            tuner = TunerUi(
                on = true,
                source = audioTuner.source,
                input = audioTuner.input,
            ),
            error = null,
            status = "Tuner listening on ${audioTuner.input.lowercase()}.",
        )
    }

    /** Release the microphone when the app leaves the foreground. */
    fun stopTuner() {
        if (ui.tuner.on) setTuner(false)
    }

    private fun onPitch(analysis: PitchAnalysis?) {
        main.post { applyTuner(analysis) }
    }

    private fun applyTuner(analysis: PitchAnalysis?) {
        val current = ui.tuner
        if (!current.on || analysis == null) return
        val now = SystemClock.elapsedRealtime()
        val strings = analysis.strings.mapIndexed { index, string ->
            val cents = string.cents.roundToInt()
            if (string.active) {
                tunerStringAt[index] = now
                tunerStringCents[index] = cents
                StringTuneUi(name = string.name, active = true, cents = cents)
            } else if (index < tunerStringAt.size && now - tunerStringAt[index] <= TUNER_HOLD_MS) {
                // Hold the last value so a quiet window does not blink the chip.
                StringTuneUi(name = string.name, active = true, cents = tunerStringCents[index])
            } else {
                StringTuneUi(name = string.name, active = false, cents = 0)
            }
        }

        val reading = analysis.reading
        if (reading == null) {
            val hold = current.note != "–" && now - tunerNoteAt <= TUNER_HOLD_MS
            ui = ui.copy(
                tuner = current.copy(
                    note = if (hold) current.note else "–",
                    octave = if (hold) current.octave else 0,
                    cents = if (hold) current.cents else 0,
                    // The window still has a level even when YIN found no
                    // note, so the meter keeps moving while a chord decays.
                    level = analysis.level,
                    strings = strings,
                ),
            )
            return
        }

        val sameNote = reading.note == current.note && reading.octave == current.octave
        if (!sameNote && current.note != "–") {
            if (tunerCandidateNote == reading.note && tunerCandidateOctave == reading.octave) {
                tunerCandidateCount += 1
            } else {
                tunerCandidateNote = reading.note
                tunerCandidateOctave = reading.octave
                tunerCandidateCount = 1
            }
            if (tunerCandidateCount < 2) {
                // Keep the note on screen for one more window; refresh the
                // level and the string row so the tuner still feels live.
                ui = ui.copy(tuner = current.copy(level = analysis.level, strings = strings))
                return
            }
        }
        tunerCandidateNote = null
        tunerCandidateCount = 0
        tunerNoteAt = now
        val cents = if (sameNote) {
            (current.cents * 0.4f + reading.cents * 0.6f).roundToInt()
        } else {
            reading.cents.roundToInt()
        }
        ui = ui.copy(
            tuner = current.copy(
                note = reading.note,
                octave = reading.octave,
                cents = cents.coerceIn(-50, 50),
                level = analysis.level,
                strings = strings,
            ),
        )
    }

    // ---------------------------------------------------------------------
    // helpers
    // ---------------------------------------------------------------------

    private fun readU16(bytes: ByteArray, offset: Int): Int =
        (bytes[offset].toInt() and 0xFF) or ((bytes[offset + 1].toInt() and 0xFF) shl 8)

    private fun setError(message: String) {
        ui = ui.copy(error = message, status = message)
        log(message)
    }

    private fun log(line: String) {
        ui = ui.copy(log = (listOf(line) + ui.log).take(40))
    }

    override fun onCleared() {
        audioTuner.close()
        usb.close()
        runCatching { app.unregisterReceiver(permissionReceiver) }
        runCatching { app.unregisterReceiver(detachReceiver) }
        super.onCleared()
    }

    companion object {
        fun knobTenths(value: Int): String = "%.1f".format(value / 25.5f)
    }
}

/**
 * Fold locally written bytes over one live block report.
 *
 * A pending byte wins while the amp reports anything else, because the report
 * may be an echo of the pre-write buffer. A byte the amp already reports
 * identically is confirmed and returned so the caller can stop protecting it.
 *
 * Pure so the merge can be tested without USB or the Android clock.
 */
internal fun mergePendingBytes(
    kind: Int,
    incoming: ByteArray,
    pending: Map<Pair<Int, Int>, Int>,
): Pair<ByteArray, List<Pair<Int, Int>>> {
    val raw = incoming.copyOf()
    val confirmed = mutableListOf<Pair<Int, Int>>()
    pending.forEach { (key, value) ->
        if (key.first != kind || key.second !in raw.indices) return@forEach
        if ((raw[key.second].toInt() and 0xFF) == (value and 0xFF)) {
            confirmed += key
        } else {
            raw[key.second] = value.toByte()
        }
    }
    return raw to confirmed
}

/** Whether an amp notice means live state changed and has to be read back. */
internal fun noticeRefreshesAmp(kind: String): Boolean = when (kind) {
    "state_changed", "knob", "effect_param" -> true
    else -> false
}

private inline fun <reified T : android.os.Parcelable> Intent.parcelableExtra(name: String): T? =
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
        getParcelableExtra(name, T::class.java)
    } else {
        @Suppress("DEPRECATION")
        getParcelableExtra(name) as? T
    }
