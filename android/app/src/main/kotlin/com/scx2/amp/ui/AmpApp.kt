package com.scx2.amp.ui

import android.Manifest
import android.content.pm.PackageManager
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectVerticalDragGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import androidx.core.content.ContextCompat
import com.scx2.amp.AmpUi
import com.scx2.amp.AmpViewModel
import com.scx2.amp.EffectEditorUi
import com.scx2.amp.EffectModelUi
import com.scx2.amp.EffectUi
import com.scx2.amp.GATE_THRESHOLD_MAX
import com.scx2.amp.KNOBS
import com.scx2.amp.Link
import com.scx2.amp.LiveUi
import com.scx2.amp.PresetUi
import com.scx2.amp.StringTuneUi
import com.scx2.amp.TunerUi
import kotlin.math.roundToInt

private val tabs = listOf("Live", "Presets", "Tuner", "Connect")

@Composable
fun AmpApp(vm: AmpViewModel) {
    val ui = vm.ui
    var tab by rememberSaveable { mutableIntStateOf(0) }

    // targetSdk 35 is edge-to-edge; the stage owns the whole window, so the
    // insets pad the content instead of tinting the bars.
    Column(Modifier.fillMaxSize().background(Scx2.Stage).safeDrawingPadding()) {
        Header(ui)
        TabBar(tab) { next ->
            // Listening is a foreground action: leaving the tuner releases the
            // microphone instead of recording behind another screen.
            if (next != 2 && ui.tuner.on) vm.setTuner(false)
            tab = next
        }
        Hairline()
        ui.error?.let { ErrorLine(it) }
        Box(Modifier.weight(1f)) {
            when (tab) {
                0 -> LiveScreen(ui, vm)
                1 -> PresetsScreen(ui, vm) { tab = 0 }
                2 -> TunerScreen(ui, vm)
                else -> ConnectScreen(ui, vm)
            }
        }
    }
}

// ---------------------------------------------------------------------------
// chrome
// ---------------------------------------------------------------------------

@Composable
private fun Header(ui: AmpUi) {
    Row(
        Modifier.fillMaxWidth().padding(start = 16.dp, end = 16.dp, top = 14.dp, bottom = 12.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text(
            "SCX2",
            fontFamily = PlexSans,
            fontWeight = FontWeight.SemiBold,
            fontSize = 18.sp,
            letterSpacing = 2.8.sp,
            color = Scx2.Text,
        )
        Box(Modifier.padding(horizontal = 12.dp).width(1.dp).height(22.dp).background(Scx2.Hairline))
        Column(Modifier.weight(1f)) {
            Text(
                ui.live?.name ?: headerTitle(ui.link),
                style = MaterialTheme.typography.titleMedium,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
            Text(
                headerDetail(ui),
                style = MaterialTheme.typography.labelSmall,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
        }
        Spacer(Modifier.width(10.dp))
        Lamp(ui.link)
    }
}

private fun headerTitle(link: Link): String = when (link) {
    Link.Connected -> "Live buffer"
    Link.Demo -> "Demo backup"
    Link.Connecting -> "Connecting"
    Link.PermissionNeeded -> "Waiting for USB"
    Link.Error -> "Connection problem"
    Link.Disconnected -> "No amp"
}

private fun headerDetail(ui: AmpUi): String = when (ui.link) {
    Link.Connected -> ui.live?.let { "${it.voiceName} · voice ${it.voiceIndex + 1}" } ?: "connected"
    Link.Demo -> "edits stay on the phone"
    Link.Connecting -> "handshake and dump"
    Link.PermissionNeeded -> "allow USB access"
    Link.Error -> "check the cable"
    Link.Disconnected -> "plug in a USB-C OTG cable"
}

@Composable
private fun Lamp(link: Link) {
    val color = when (link) {
        Link.Connected, Link.Demo -> Scx2.Amber
        Link.Connecting, Link.PermissionNeeded -> Scx2.TextSecondary
        Link.Error -> Scx2.Red
        Link.Disconnected -> Scx2.TextTertiary
    }
    Row(verticalAlignment = Alignment.CenterVertically) {
        Box(Modifier.size(7.dp).clip(androidx.compose.foundation.shape.CircleShape).background(color))
        Spacer(Modifier.width(6.dp))
        Text(
            when (link) {
                Link.Connected -> "ONLINE"
                Link.Demo -> "DEMO"
                Link.Connecting, Link.PermissionNeeded -> "WAIT"
                Link.Error -> "ERROR"
                Link.Disconnected -> "OFFLINE"
            },
            style = MaterialTheme.typography.labelSmall,
            color = if (link == Link.Error) Scx2.Red else Scx2.TextTertiary,
        )
    }
}

@Composable
private fun TabBar(selected: Int, onSelect: (Int) -> Unit) {
    Row(Modifier.fillMaxWidth().padding(horizontal = 16.dp)) {
        tabs.forEachIndexed { index, label ->
            val active = index == selected
            Column(
                Modifier
                    .clickable { onSelect(index) }
                    .padding(end = 24.dp, top = 4.dp),
            ) {
                Text(
                    label.uppercase(),
                    style = MaterialTheme.typography.labelMedium,
                    color = if (active) Scx2.Amber else Scx2.TextTertiary,
                )
                Spacer(Modifier.height(4.dp))
                Box(
                    Modifier
                        .width(if (label.length > 6) 52.dp else 34.dp)
                        .height(2.dp)
                        .background(if (active) Scx2.Amber else Color.Transparent),
                )
            }
        }
    }
}

@Composable
private fun ErrorLine(message: String) {
    Row(
        Modifier.fillMaxWidth().background(Scx2.Raised).padding(horizontal = 16.dp, vertical = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Box(Modifier.size(5.dp).background(Scx2.Red))
        Spacer(Modifier.width(8.dp))
        Text(message, style = MaterialTheme.typography.bodySmall, color = Scx2.Red)
    }
}

@Composable
private fun Hairline(color: Color = Scx2.Hairline) {
    Box(Modifier.fillMaxWidth().height(1.dp).background(color))
}

// ---------------------------------------------------------------------------
// building blocks
// ---------------------------------------------------------------------------

@Composable
private fun Panel(
    modifier: Modifier = Modifier,
    content: @Composable ColumnScope.() -> Unit,
) {
    Column(
        modifier
            .fillMaxWidth()
            .background(Scx2.Raised)
            .border(1.dp, Scx2.Hairline)
            .padding(14.dp),
        content = content,
    )
}

@Composable
private fun Caps(text: String, color: Color = Scx2.TextTertiary) {
    Text(text.uppercase(), style = MaterialTheme.typography.labelMedium, color = color)
}

@Composable
private fun Mono(text: String, color: Color = Scx2.Text, size: Int = 12, weight: FontWeight = FontWeight.Normal) {
    Text(
        text,
        fontFamily = PlexMono,
        fontSize = size.sp,
        fontWeight = weight,
        color = color,
    )
}

@Composable
private fun AmberButton(text: String, enabled: Boolean = true, onClick: () -> Unit) {
    Box(
        Modifier
            .background(if (enabled) Scx2.Amber else Scx2.Hairline)
            .clickable(enabled = enabled, onClick = onClick)
            .padding(horizontal = 14.dp, vertical = 9.dp),
        contentAlignment = Alignment.Center,
    ) {
        Text(
            text,
            style = MaterialTheme.typography.labelMedium,
            letterSpacing = 1.2.sp,
            color = if (enabled) Scx2.Stage else Scx2.TextTertiary,
        )
    }
}

@Composable
private fun GhostButton(text: String, enabled: Boolean = true, onClick: () -> Unit) {
    Box(
        Modifier
            .border(1.dp, if (enabled) Scx2.Hairline else Scx2.HairlineSoft)
            .clickable(enabled = enabled, onClick = onClick)
            .padding(horizontal = 14.dp, vertical = 9.dp),
        contentAlignment = Alignment.Center,
    ) {
        Text(
            text,
            style = MaterialTheme.typography.labelMedium,
            letterSpacing = 1.2.sp,
            color = if (enabled) Scx2.TextSecondary else Scx2.TextTertiary,
        )
    }
}

@Composable
private fun KeyValue(label: String, value: String, mono: Boolean = false) {
    Row(Modifier.fillMaxWidth().padding(vertical = 3.dp), verticalAlignment = Alignment.Top) {
        Text(
            label.uppercase(),
            Modifier.width(92.dp),
            style = MaterialTheme.typography.labelSmall,
        )
        if (mono) {
            Mono(value, color = Scx2.TextSecondary, size = 11)
        } else {
            Text(value, style = MaterialTheme.typography.bodySmall, color = Scx2.Text)
        }
    }
}

@Composable
private fun ScxDialog(
    onDismiss: () -> Unit,
    content: @Composable ColumnScope.() -> Unit,
) {
    val maxHeight = (LocalConfiguration.current.screenHeightDp * 0.86f).dp
    Dialog(
        onDismissRequest = onDismiss,
        properties = DialogProperties(usePlatformDefaultWidth = false),
    ) {
        // The stage dims and the dialog becomes the one object in the light.
        Box(
            Modifier.fillMaxSize().background(Color.Black.copy(alpha = 0.62f)),
            contentAlignment = Alignment.Center,
        ) {
            Column(
                Modifier
                    .padding(20.dp)
                    .widthIn(max = 360.dp)
                    .heightIn(max = maxHeight)
                    .background(Scx2.Raised)
                    .border(1.dp, Scx2.Hairline)
                    .padding(18.dp),
                content = content,
            )
        }
    }
}

// ---------------------------------------------------------------------------
// live
// ---------------------------------------------------------------------------

@Composable
private fun LiveScreen(ui: AmpUi, vm: AmpViewModel) {
    val live = ui.live
    if (live == null) {
        EmptyState(
            "No live buffer",
            "Connect the amp, or open the demo backup, to read the sound in the amp.",
        )
        return
    }

    var ampOpen by remember { mutableStateOf(false) }
    var saveOpen by remember { mutableStateOf(false) }

    Column(
        Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(14.dp),
        verticalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        LiveTitle(live)
        CurrentPresetBar(ui, vm) { saveOpen = true }
        FrontPanel(live, vm)
        NoiseGatePanel(live, vm)
        Cabinet(live) { ampOpen = true }
        SectionRow("Signal chain", "${live.effects.count { it.loaded }} of 4 loaded")
        live.effects.chunked(2).forEach { row ->
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                row.forEach { effect ->
                    EffectBay(effect, Modifier.weight(1f), vm)
                }
                if (row.size == 1) Spacer(Modifier.weight(1f))
            }
        }
        Text(
            "Tap an effect to open its model and parameter controls, the same knobs the desktop editor shows.",
            style = MaterialTheme.typography.bodySmall,
            color = Scx2.TextTertiary,
        )
    }

    if (ampOpen) {
        AmpPickerDialog(
            ui = ui,
            live = live,
            onDismiss = { ampOpen = false },
            onPickVoice = { vm.setVoice(it) },
            onPickCabinet = { vm.setCabinet(it) },
        )
    }
    if (saveOpen) SaveDialog(ui, vm) { saveOpen = false }
    ui.editor?.let { editor ->
        EffectEditorDialog(editor, vm) { vm.closeEffectEditor() }
    }
}

@Composable
private fun LiveTitle(live: LiveUi) {
    Column {
        Text(live.name, style = MaterialTheme.typography.titleLarge, maxLines = 1, overflow = TextOverflow.Ellipsis)
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            Mono(live.voiceName, color = Scx2.TextSecondary)
            Mono("0x%04x".format(live.model), color = Scx2.TextTertiary)
        }
        if (live.cleanChannel) {
            Spacer(Modifier.height(6.dp))
            Text(
                "Channel 1 is the analogue clean channel: the amp ignores voice and knob writes. " +
                    "Press Channel on the amp to use a Channel 2 voice.",
                style = MaterialTheme.typography.bodySmall,
                color = Scx2.Red,
            )
        }
    }
}

@Composable
private fun CurrentPresetBar(ui: AmpUi, vm: AmpViewModel, onSaveLive: () -> Unit) {
    val voice = ui.currentVoice
    val fx = ui.currentFx
    val ready = (voice != null && ui.voiceDirty) || (fx != null && ui.fxDirty)
    val known = voice != null || fx != null
    val canSaveLive = ui.live != null

    Panel {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Column(Modifier.weight(1f)) {
                Caps("Current preset")
                Spacer(Modifier.height(4.dp))
                Text(
                    voice?.name?.ifBlank { "(unnamed)" } ?: "Live buffer (not stored)",
                    style = MaterialTheme.typography.titleMedium,
                    color = if (ui.voiceDirty) Scx2.Amber else Scx2.Text,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
                if (voice != null) {
                    Mono(
                        if (voice.index == 16) {
                            "Clean Channel · channel 1" +
                                if (ui.voiceDirty) " · edited" else " · stored"
                        } else {
                            "Voice ${voice.index + 1} / 16" +
                                if (ui.voiceDirty) " · edited" else " · stored"
                        },
                        color = Scx2.TextTertiary,
                        size = 10,
                    )
                }
                if (fx != null) {
                    Spacer(Modifier.height(4.dp))
                    Text(
                        "FX ${fx.index + 1} / 16 · ${fx.name}" +
                            if (ui.fxDirty) " · edited" else "",
                        style = MaterialTheme.typography.bodySmall,
                        color = if (ui.fxDirty) Scx2.Amber else Scx2.TextSecondary,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                }
            }
            Spacer(Modifier.width(10.dp))
            // When nothing is dirty but the live buffer exists, there is still
            // one useful action: store it in a slot the person chooses. That
            // keeps the main screen from being a dead end when the Voice half
            // does not match a stored preset (for example after a speaker
            // change made before this app saw the preset).
            AmberButton(
                if (ready) "Save current" else "Save live…",
                enabled = ready || canSaveLive,
            ) {
                if (ready) vm.saveCurrent() else onSaveLive()
            }
        }
        if (!ready) {
            Spacer(Modifier.height(6.dp))
            Text(
                when {
                    !canSaveLive -> "There is no live buffer to save."
                    !known -> "No stored preset matches this live buffer. Save it to a slot."
                    voice == null -> "The Voice half is not matched to a slot. Save it to one."
                    else -> "No unsaved changes in the live buffer. Save live stores it in a slot."
                },
                style = MaterialTheme.typography.bodySmall,
                color = Scx2.TextTertiary,
            )
        }
    }
}

@Composable
private fun FrontPanel(live: LiveUi, vm: AmpViewModel) {
    Panel {
        Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
            Caps("Front panel")
            Spacer(Modifier.weight(1f))
            Mono("LIVE", color = Scx2.Amber, size = 9, weight = FontWeight.Medium)
        }
        Spacer(Modifier.height(12.dp))
        KNOBS.chunked(3).forEach { row ->
            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.Center) {
                if (row.size < 3) Spacer(Modifier.weight(1f))
                row.forEach { knob ->
                    Dial(
                        label = knob.label,
                        value = live.knobs[knob.index] ?: 128,
                        onChange = { vm.setAmpParam(knob.index, it) },
                    )
                }
                if (row.size < 3) Spacer(Modifier.weight(1f))
            }
            Spacer(Modifier.height(10.dp))
        }
    }
}

@Composable
private fun NoiseGatePanel(live: LiveUi, vm: AmpViewModel) {
    Panel {
        Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
            Caps("Noise gate")
            Spacer(Modifier.weight(1f))
            Mono("BUILT-IN", color = Scx2.TextTertiary, size = 9, weight = FontWeight.Medium)
        }
        Spacer(Modifier.height(10.dp))
        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.Center) {
            Dial("Threshold", live.gate.threshold, max = GATE_THRESHOLD_MAX) { vm.setGateThreshold(it) }
            Dial("Depth", live.gate.depth) { vm.setGateDepth(it) }
        }
        Spacer(Modifier.height(4.dp))
        Text(
            if (live.cleanChannel) {
                "The Clean Channel is analogue; the gate is only available on a Channel 2 voice."
            } else {
                "FUSE's built-in gate: Threshold sets when it opens, Depth sets how hard it clamps."
            },
            style = MaterialTheme.typography.bodySmall,
            color = if (live.cleanChannel) Scx2.Red else Scx2.TextTertiary,
        )
    }
}

@Composable
private fun Dial(label: String, value: Int, max: Int = 255, onChange: (Int) -> Unit) {
    val fraction = value.coerceIn(0, max) / max.toFloat()
    val current by rememberUpdatedState(value)

    Column(horizontalAlignment = Alignment.CenterHorizontally, modifier = Modifier.width(84.dp)) {
        Canvas(
            Modifier
                .size(62.dp)
                .pointerInput(Unit) {
                    detectVerticalDragGestures { change, dragAmount ->
                        change.consume()
                        val next = (current - dragAmount / 2.5f).roundToInt().coerceIn(0, max)
                        if (next != current) onChange(next)
                    }
                },
        ) {
            val stroke = 1.5.dp.toPx()
            val center = Offset(size.width / 2f, size.height / 2f)
            val radius = size.minDimension / 2f - 5.dp.toPx()
            val start = 135f
            val sweep = 270f

            drawArc(
                color = Scx2.Hairline,
                startAngle = start,
                sweepAngle = sweep,
                useCenter = false,
                topLeft = Offset(center.x - radius, center.y - radius),
                size = Size(radius * 2f, radius * 2f),
                style = Stroke(width = stroke),
            )
            drawArc(
                color = Scx2.Amber,
                startAngle = start,
                sweepAngle = sweep * fraction,
                useCenter = false,
                topLeft = Offset(center.x - radius, center.y - radius),
                size = Size(radius * 2f, radius * 2f),
                style = Stroke(width = stroke),
            )
            // The tick ring is the silkscreen; it does not move.
            for (index in 0..10) {
                val angle = Math.toRadians((start + sweep * index / 10f).toDouble())
                val inner = radius - 5.dp.toPx()
                val outer = radius - 1.dp.toPx()
                drawLine(
                    color = Scx2.Hairline,
                    start = Offset(
                        center.x + (inner * Math.cos(angle)).toFloat(),
                        center.y + (inner * Math.sin(angle)).toFloat(),
                    ),
                    end = Offset(
                        center.x + (outer * Math.cos(angle)).toFloat(),
                        center.y + (outer * Math.sin(angle)).toFloat(),
                    ),
                    strokeWidth = 1f,
                )
            }
            val pointer = Math.toRadians((start + sweep * fraction).toDouble())
            drawLine(
                color = Scx2.Text,
                start = center,
                end = Offset(
                    center.x + ((radius - 8.dp.toPx()) * Math.cos(pointer)).toFloat(),
                    center.y + ((radius - 8.dp.toPx()) * Math.sin(pointer)).toFloat(),
                ),
                strokeWidth = 2.dp.toPx(),
            )
            drawCircle(Scx2.TextSecondary, radius = 1.6.dp.toPx(), center = center)
        }
        Spacer(Modifier.height(4.dp))
        Caps(label)
        Mono(AmpViewModel.knobTenths(value), color = Scx2.Text, size = 13, weight = FontWeight.Medium)
    }
}

@Composable
private fun Cabinet(live: LiveUi, onVoice: () -> Unit) {
    Box(
        Modifier
            .fillMaxWidth()
            .height(184.dp)
            .background(Scx2.Grille)
            .border(1.dp, Scx2.Hairline),
        contentAlignment = Alignment.Center,
    ) {
        Canvas(Modifier.fillMaxSize()) {
            val center = Offset(size.width / 2f, size.height * 0.42f)
            for (ring in 1..3) {
                drawCircle(
                    color = Scx2.GrilleDark,
                    radius = size.minDimension * (0.14f + ring * 0.07f),
                    center = center,
                    style = Stroke(width = 1.dp.toPx()),
                )
            }
        }
        Column(horizontalAlignment = Alignment.CenterHorizontally) {
            Text(
                "SUPER CHAMP X2",
                style = MaterialTheme.typography.labelSmall,
                letterSpacing = 3.sp,
                color = Scx2.TextTertiary,
            )
            Spacer(Modifier.height(78.dp))
            Column(
                Modifier
                    .border(1.dp, Scx2.Hairline)
                    .background(Scx2.Raised.copy(alpha = 0.92f))
                    .clickable(onClick = onVoice)
                    .padding(horizontal = 18.dp, vertical = 7.dp),
                horizontalAlignment = Alignment.CenterHorizontally,
            ) {
                Text(
                    live.voiceName,
                    style = MaterialTheme.typography.labelMedium,
                    letterSpacing = 1.8.sp,
                    color = Scx2.Amber,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
                Text(
                    live.cabinetName ?: "No speaker",
                    style = MaterialTheme.typography.labelSmall,
                    color = Scx2.TextSecondary,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
                Text(
                    "CHANGE VOICE & SPEAKER",
                    style = MaterialTheme.typography.labelSmall,
                    color = Scx2.TextTertiary,
                )
            }
        }
    }
}

@Composable
private fun EffectBay(effect: EffectUi, modifier: Modifier = Modifier, vm: AmpViewModel) {
    Column(
        modifier
            .background(Scx2.Raised)
            .border(1.dp, Scx2.Hairline)
            .clickable { vm.openEffectEditor(effect.kind) }
            .padding(10.dp),
    ) {
        Row {
            Caps(effect.label)
            Spacer(Modifier.weight(1f))
            Text(
                "%02d".format(effect.slot + 1),
                fontFamily = PlexMono,
                fontSize = 18.sp,
                color = Scx2.TextTertiary.copy(alpha = 0.45f),
            )
        }
        Spacer(Modifier.height(6.dp))
        Text(
            effect.modelName ?: "Empty",
            style = if (effect.loaded) MaterialTheme.typography.titleMedium else MaterialTheme.typography.bodyMedium,
            color = if (effect.loaded) Scx2.Text else Scx2.TextTertiary,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
        Spacer(Modifier.height(4.dp))
        Row(verticalAlignment = Alignment.CenterVertically) {
            Box(
                Modifier
                    .size(4.dp)
                    .background(
                        when {
                            !effect.loaded -> Scx2.TextTertiary
                            effect.bypassed -> Scx2.TextSecondary
                            else -> Scx2.Amber
                        },
                    ),
            )
            Spacer(Modifier.width(5.dp))
            Text(
                when {
                    !effect.loaded -> "EMPTY · TAP TO LOAD"
                    effect.bypassed -> "BYPASSED · TAP TO EDIT"
                    else -> "ON · TAP TO EDIT"
                },
                style = MaterialTheme.typography.labelSmall,
                color = if (effect.loaded && !effect.bypassed) Scx2.Amber else Scx2.TextTertiary,
            )
        }
    }
}

@Composable
private fun AmpPickerDialog(
    ui: AmpUi,
    live: LiveUi,
    onDismiss: () -> Unit,
    onPickVoice: (Int) -> Unit,
    onPickCabinet: (Int) -> Unit,
) {
    ScxDialog(onDismiss) {
        Caps("Amp")
        Spacer(Modifier.height(6.dp))
        Text("Choose the voice and the speaker", style = MaterialTheme.typography.titleMedium)
        Spacer(Modifier.height(12.dp))
        LazyColumn(Modifier.heightIn(max = 430.dp)) {
            item {
                Caps("Amp voice")
                Spacer(Modifier.height(4.dp))
            }
            items(ui.voices, key = { "voice-${it.index}" }) { voice ->
                val selected = voice.index == live.voiceIndex
                Row(
                    Modifier
                        .fillMaxWidth()
                        .clickable { onPickVoice(voice.index) }
                        .drawBehind {
                            if (selected) drawRect(Scx2.Amber, size = Size(2.dp.toPx(), size.height))
                        }
                        .padding(start = 10.dp, top = 8.dp, bottom = 8.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Mono("%02d".format(voice.index + 1), color = Scx2.TextTertiary, size = 11)
                    Spacer(Modifier.width(10.dp))
                    Text(
                        voice.name,
                        style = MaterialTheme.typography.bodyLarge,
                        color = if (selected) Scx2.Amber else Scx2.Text,
                    )
                }
            }
            item {
                Spacer(Modifier.height(12.dp))
                Hairline()
                Spacer(Modifier.height(10.dp))
                Caps("Speaker")
                Spacer(Modifier.height(4.dp))
            }
            items(ui.cabinets, key = { "cabinet-${it.id}" }) { cabinet ->
                val selected = cabinet.id == live.cabinet
                Row(
                    Modifier
                        .fillMaxWidth()
                        .clickable { onPickCabinet(cabinet.id) }
                        .drawBehind {
                            if (selected) drawRect(Scx2.Amber, size = Size(2.dp.toPx(), size.height))
                        }
                        .padding(start = 10.dp, top = 8.dp, bottom = 8.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Mono("%02d".format(cabinet.id), color = Scx2.TextTertiary, size = 11)
                    Spacer(Modifier.width(10.dp))
                    Text(
                        cabinet.name,
                        style = MaterialTheme.typography.bodyLarge,
                        color = if (selected) Scx2.Amber else Scx2.Text,
                    )
                }
            }
        }
        Spacer(Modifier.height(10.dp))
        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.End) {
            GhostButton("Done", onClick = onDismiss)
        }
    }
}

// ---------------------------------------------------------------------------
// effect editor
// ---------------------------------------------------------------------------

private const val STOMP_KIND = 6

@Composable
private fun EffectEditorDialog(
    editor: EffectEditorUi,
    vm: AmpViewModel,
    onDismiss: () -> Unit,
) {
    var showModels by remember { mutableStateOf(editor.model == 0) }
    var showRaw by remember { mutableStateOf(false) }

    ScxDialog(onDismiss) {
        Column(Modifier.fillMaxWidth().verticalScroll(rememberScrollState())) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Column(Modifier.weight(1f)) {
                    Caps(editor.label)
                    Spacer(Modifier.height(4.dp))
                    Text(
                        editor.modelName ?: "No effect loaded",
                        style = MaterialTheme.typography.titleLarge,
                        maxLines = 2,
                        overflow = TextOverflow.Ellipsis,
                    )
                    Spacer(Modifier.height(3.dp))
                    Mono(
                        "slot %02d · %s".format(
                            editor.slot + 1,
                            if (editor.bypassed) "bypassed" else "on",
                        ),
                        color = Scx2.TextSecondary,
                        size = 10,
                    )
                }
                Spacer(Modifier.width(10.dp))
                EffectPower(editor.bypassed, enabled = editor.model != 0) {
                    vm.setBypass(editor.kind, !editor.bypassed)
                }
            }

            Spacer(Modifier.height(8.dp))
            Text(
                when {
                    editor.cleanChannel && editor.kind == STOMP_KIND ->
                        "The Clean Channel is analogue. Switch to a Channel 2 voice to load stompboxes."
                    editor.model == 0 -> "Pick a model to put an effect in this slot."
                    editor.bypassed -> "Bypassed — the model and its settings are kept."
                    else -> "Turn a control; every change goes to the amp's live buffer."
                },
                style = MaterialTheme.typography.bodySmall,
                color = when {
                    editor.cleanChannel && editor.kind == STOMP_KIND -> Scx2.Red
                    editor.bypassed || editor.model == 0 -> Scx2.TextTertiary
                    else -> Scx2.TextSecondary
                },
            )
            Spacer(Modifier.height(12.dp))
            Hairline()
            Spacer(Modifier.height(12.dp))

            if (showModels) {
                Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                    Caps("Choose an effect")
                    Spacer(Modifier.weight(1f))
                    if (editor.model != 0) {
                        GhostButton("Back to controls") { showModels = false }
                    }
                }
                Spacer(Modifier.height(6.dp))
                Text(
                    "SCX2 marks the models seen in the bundled capture.",
                    style = MaterialTheme.typography.bodySmall,
                    color = Scx2.TextTertiary,
                )
                Spacer(Modifier.height(8.dp))
                editor.models.forEach { model ->
                    EffectModelRow(model, selected = model.id == editor.model) {
                        vm.setEffectModel(model.id)
                        showModels = false
                    }
                }
            } else {
                Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                    Caps("Controls")
                    Spacer(Modifier.weight(1f))
                    GhostButton("Change effect…") { showModels = true }
                }
                Spacer(Modifier.height(10.dp))

                if (editor.params.isEmpty()) {
                    Text(
                        "This model does not expose named controls. Open the 32 bytes below to edit it.",
                        style = MaterialTheme.typography.bodySmall,
                        color = Scx2.TextTertiary,
                    )
                } else {
                    val columns = if (LocalConfiguration.current.screenWidthDp >= 360) 3 else 2
                    editor.params.chunked(columns).forEach { row ->
                        Row(
                            Modifier.fillMaxWidth(),
                            horizontalArrangement = Arrangement.Center,
                        ) {
                            row.forEach { param ->
                                Dial(
                                    label = param.label,
                                    value = param.value,
                                    onChange = { vm.setEffectParam(param.index, it) },
                                )
                            }
                        }
                        Spacer(Modifier.height(8.dp))
                    }
                }

                Spacer(Modifier.height(4.dp))
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    if (editor.model != 0) {
                        GhostButton("Reset defaults") { vm.resetEffect() }
                        GhostButton("Remove") {
                            vm.setEffectModel(0)
                            onDismiss()
                        }
                    }
                }

                Spacer(Modifier.height(14.dp))
                Hairline()
                Spacer(Modifier.height(8.dp))
                Row(
                    Modifier.fillMaxWidth().clickable { showRaw = !showRaw },
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Caps("All 32 bytes")
                    Spacer(Modifier.weight(1f))
                    Mono(if (showRaw) "HIDE" else "SHOW", color = Scx2.Amber, size = 9)
                }
                if (showRaw) {
                    Spacer(Modifier.height(8.dp))
                    (0 until 32).chunked(4).forEach { row ->
                        Row(
                            Modifier.fillMaxWidth(),
                            horizontalArrangement = Arrangement.spacedBy(4.dp),
                        ) {
                            row.forEach { index ->
                                RawParamCell(
                                    index = index,
                                    value = editor.raw.getOrElse(index) { 0 },
                                    label = editor.labels.getOrElse(index) { "" },
                                    modifier = Modifier.weight(1f),
                                    onChange = { vm.setEffectParam(index, it) },
                                )
                            }
                            repeat(4 - row.size) { Spacer(Modifier.weight(1f)) }
                        }
                        Spacer(Modifier.height(4.dp))
                    }
                }
            }

            Spacer(Modifier.height(16.dp))
            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.End) {
                GhostButton("Done", onClick = onDismiss)
            }
        }
    }
}

@Composable
private fun EffectPower(bypassed: Boolean, enabled: Boolean, onClick: () -> Unit) {
    Box(
        Modifier
            .background(if (!bypassed) Scx2.Amber.copy(alpha = 0.16f) else Color.Transparent)
            .border(1.dp, if (!bypassed) Scx2.Amber else Scx2.Hairline)
            .clickable(enabled = enabled, onClick = onClick)
            .padding(horizontal = 10.dp, vertical = 7.dp),
        contentAlignment = Alignment.Center,
    ) {
        Text(
            if (bypassed) "BYPASSED" else "ON",
            style = MaterialTheme.typography.labelSmall,
            color = when {
                !enabled -> Scx2.TextTertiary
                bypassed -> Scx2.TextSecondary
                else -> Scx2.Amber
            },
        )
    }
}

@Composable
private fun EffectModelRow(model: EffectModelUi, selected: Boolean, onClick: () -> Unit) {
    Row(
        Modifier
            .fillMaxWidth()
            .clickable(onClick = onClick)
            .drawBehind {
                if (selected) drawRect(Scx2.Amber, size = Size(2.dp.toPx(), size.height))
            }
            .padding(start = 10.dp, top = 7.dp, bottom = 7.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Mono("0x%04x".format(model.id), color = Scx2.TextTertiary, size = 9)
        Spacer(Modifier.width(10.dp))
        Text(
            model.name,
            style = MaterialTheme.typography.bodyLarge,
            color = if (selected) Scx2.Amber else Scx2.Text,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
        Spacer(Modifier.weight(1f))
        if (model.observed) {
            Text("SCX2", style = MaterialTheme.typography.labelSmall, color = Scx2.TextTertiary)
        }
    }
}

@Composable
private fun RawParamCell(
    index: Int,
    value: Int,
    label: String,
    modifier: Modifier = Modifier,
    onChange: (Int) -> Unit,
) {
    val current by rememberUpdatedState(value)
    Column(
        modifier
            .background(Scx2.Rail)
            .border(1.dp, Scx2.Hairline)
            .pointerInput(index) {
                detectVerticalDragGestures { change, dragAmount ->
                    change.consume()
                    val next = (current - dragAmount / 2.5f).roundToInt().coerceIn(0, 255)
                    if (next != current) onChange(next)
                }
            }
            .padding(horizontal = 5.dp, vertical = 4.dp),
    ) {
        Mono("%02d".format(32 + index), color = Scx2.TextTertiary, size = 8)
        Mono(AmpViewModel.knobTenths(value), color = Scx2.Text, size = 11)
        if (label.isNotBlank()) {
            Text(
                label.uppercase(),
                style = MaterialTheme.typography.labelSmall,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
        }
    }
}

// ---------------------------------------------------------------------------
// presets
// ---------------------------------------------------------------------------

@Composable
private fun PresetsScreen(ui: AmpUi, vm: AmpViewModel, onOpenLive: () -> Unit) {
    var saveOpen by remember { mutableStateOf(false) }
    var detail by remember { mutableStateOf<PresetUi?>(null) }
    var rename by remember { mutableStateOf<PresetUi?>(null) }

    Column(Modifier.fillMaxSize()) {
        Row(
            Modifier.fillMaxWidth().padding(horizontal = 14.dp, vertical = 12.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Column(Modifier.weight(1f)) {
                Caps("Store")
                Text("${ui.presets.size} presets", style = MaterialTheme.typography.titleMedium)
            }
            GhostButton("Refresh", onClick = { vm.requestDumpNow() })
            Spacer(Modifier.width(8.dp))
            AmberButton("Save live", enabled = ui.live != null) { saveOpen = true }
        }
        Hairline()

        if (ui.presets.isEmpty()) {
            EmptyState(
                "No presets read yet",
                "Connect the amp, or open the demo backup from the Connect tab.",
            )
        } else {
            LazyColumn(
                Modifier.fillMaxSize(),
                contentPadding = androidx.compose.foundation.layout.PaddingValues(vertical = 6.dp),
            ) {
                listOf(1, 2).forEach { bank ->
                    item(key = "bank-$bank") {
                        Row(Modifier.fillMaxWidth().padding(horizontal = 14.dp, vertical = 10.dp)) {
                            Caps(if (bank == 1) "Amp presets" else "FX presets")
                            Spacer(Modifier.weight(1f))
                            Mono(
                                "%02d".format(ui.presets.count { it.bank == bank }),
                                color = Scx2.TextTertiary,
                                size = 10,
                            )
                        }
                    }
                    items(
                        ui.presets.filter { it.bank == bank },
                        key = { "$bank-${it.index}" },
                    ) { preset ->
                        val current = listOfNotNull(ui.currentVoice, ui.currentFx)
                            .any { it.bank == preset.bank && it.index == preset.index }
                        PresetRow(
                            preset = preset,
                            selected = detail == preset,
                            current = current,
                        ) { detail = preset }
                    }
                }
            }
        }
    }

    if (saveOpen) SaveDialog(ui, vm) { saveOpen = false }
    detail?.let { preset ->
        PresetDialog(
            preset = preset,
            canLoad = ui.live != null,
            onLoad = {
                vm.loadPreset(preset.bank, preset.index)
                detail = null
                onOpenLive()
            },
            onRename = {
                rename = preset
                detail = null
            },
        ) { detail = null }
    }
    rename?.let { preset ->
        RenameDialog(preset, vm) { rename = null }
    }
}

@Composable
private fun PresetRow(
    preset: PresetUi,
    selected: Boolean,
    current: Boolean,
    onClick: () -> Unit,
) {
    Row(
        Modifier
            .fillMaxWidth()
            .background(if (selected || current) Scx2.Raised else Color.Transparent)
            .drawBehind {
                if (selected || current) drawRect(Scx2.Amber, size = Size(2.dp.toPx(), size.height))
            }
            .clickable(onClick = onClick)
            .padding(horizontal = 14.dp, vertical = 10.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Mono("%02d".format(preset.index), color = Scx2.TextTertiary, size = 11)
        Spacer(Modifier.width(12.dp))
        Text(
            preset.name.ifBlank { "(unnamed)" },
            style = MaterialTheme.typography.titleMedium,
            color = if (selected || current) Scx2.Text else Scx2.TextSecondary,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
            modifier = Modifier.weight(1f),
        )
        if (current) {
            Spacer(Modifier.width(8.dp))
            Mono("NOW", color = Scx2.Amber, size = 9, weight = FontWeight.Medium)
        }
    }
}

@Composable
private fun PresetDialog(
    preset: PresetUi,
    canLoad: Boolean,
    onLoad: () -> Unit,
    onRename: () -> Unit,
    onDismiss: () -> Unit,
) {
    ScxDialog(onDismiss) {
        Caps(if (preset.bank == 1) "Amp preset" else "FX preset")
        Spacer(Modifier.height(6.dp))
        Text(preset.name.ifBlank { "(unnamed)" }, style = MaterialTheme.typography.titleLarge)
        Spacer(Modifier.height(8.dp))
        Mono(
            "bank %d · slot %02d".format(preset.bank, preset.index),
            color = Scx2.TextSecondary,
            size = 11,
        )
        Spacer(Modifier.height(14.dp))
        Text(
            "Load copies this slot into the amp's live buffer, exactly like the desktop " +
                "editor. The stored slot is not changed; the Live tab then lets you edit the " +
                "knobs and effects before saving back.",
            style = MaterialTheme.typography.bodySmall,
        )
        if (!canLoad) {
            Spacer(Modifier.height(8.dp))
            Text(
                "Connect the amp, or open the demo backup, before loading a preset.",
                style = MaterialTheme.typography.bodySmall,
                color = Scx2.TextTertiary,
            )
        }
        Spacer(Modifier.height(16.dp))
        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.End) {
            GhostButton("Rename…", onClick = onRename)
            Spacer(Modifier.weight(1f))
            GhostButton("Close", onClick = onDismiss)
            Spacer(Modifier.width(8.dp))
            AmberButton("Load to Live", enabled = canLoad, onClick = onLoad)
        }
    }
}

@Composable
private fun RenameDialog(preset: PresetUi, vm: AmpViewModel, onDismiss: () -> Unit) {
    var name by remember(preset) { mutableStateOf(preset.name) }

    ScxDialog(onDismiss) {
        Caps(if (preset.bank == 1) "Rename amp preset" else "Rename FX preset")
        Spacer(Modifier.height(6.dp))
        Text(
            "bank %d · slot %02d".format(preset.bank, preset.index),
            style = MaterialTheme.typography.titleMedium,
            color = Scx2.TextSecondary,
        )
        Spacer(Modifier.height(14.dp))
        Caps("Name")
        BasicTextField(
            value = name,
            onValueChange = { if (it.length <= 32) name = it },
            singleLine = true,
            textStyle = MaterialTheme.typography.titleMedium.copy(color = Scx2.Text),
            cursorBrush = SolidColor(Scx2.Amber),
            keyboardOptions = KeyboardOptions(capitalization = KeyboardCapitalization.Words),
            modifier = Modifier.fillMaxWidth(),
            decorationBox = { inner ->
                Column {
                    Box(Modifier.fillMaxWidth().height(32.dp), contentAlignment = Alignment.CenterStart) {
                        if (name.isEmpty()) {
                            Text("Preset name", style = MaterialTheme.typography.bodyMedium, color = Scx2.TextTertiary)
                        }
                        inner()
                    }
                    Hairline()
                }
            },
        )
        Spacer(Modifier.height(8.dp))
        Text(
            "The name is stored in the slot; the sound is not touched.",
            style = MaterialTheme.typography.bodySmall,
            color = Scx2.TextTertiary,
        )
        Spacer(Modifier.height(16.dp))
        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.End) {
            GhostButton("Cancel", onClick = onDismiss)
            Spacer(Modifier.width(8.dp))
            AmberButton("Rename", enabled = name.isNotBlank()) {
                vm.renamePreset(preset.bank, preset.index, name)
                onDismiss()
            }
        }
    }
}

/**
 * The name the save dialog shows for a slot.
 *
 * Until the person edits the field, an occupied slot keeps the name it already
 * has: saving the live buffer over a preset must not silently rename it to the
 * live buffer's name. Empty slots fall back to the live name.
 */
internal fun saveNameFor(
    presets: List<PresetUi>,
    bank: Int,
    index: Int,
    fallback: String,
): String = presets.firstOrNull { it.bank == bank && it.index == index }
    ?.name
    ?.takeIf { it.isNotBlank() }
    ?: fallback

@Composable
private fun SaveDialog(ui: AmpUi, vm: AmpViewModel, onDismiss: () -> Unit) {
    val fallback = ui.live?.name?.takeIf { it != "Live buffer" } ?: "My preset"
    var name by remember { mutableStateOf(saveNameFor(ui.presets, 1, 1, fallback)) }
    var nameTouched by remember { mutableStateOf(false) }
    var bank by remember { mutableIntStateOf(1) }
    var slot by remember { mutableIntStateOf(1) }
    val slots = if (bank == 1) 0..16 else 0..15

    // Follow the picked slot while the field is untouched, so tapping an
    // existing preset shows the name that is already stored there.
    fun choose(nextBank: Int, nextSlot: Int) {
        bank = nextBank
        slot = nextSlot
        if (!nameTouched) name = saveNameFor(ui.presets, nextBank, nextSlot, fallback)
    }

    ScxDialog(onDismiss) {
        Caps("Save live buffer")
        Spacer(Modifier.height(6.dp))
        Text("Writes the live buffer into a stored slot.", style = MaterialTheme.typography.titleMedium)
        Spacer(Modifier.height(14.dp))

        Caps("Name")
        BasicTextField(
            value = name,
            onValueChange = {
                if (it.length <= 32) {
                    name = it
                    nameTouched = true
                }
            },
            singleLine = true,
            textStyle = MaterialTheme.typography.titleMedium.copy(color = Scx2.Text),
            cursorBrush = SolidColor(Scx2.Amber),
            keyboardOptions = KeyboardOptions(capitalization = KeyboardCapitalization.Words),
            modifier = Modifier.fillMaxWidth(),
            decorationBox = { inner ->
                Column {
                    Box(Modifier.fillMaxWidth().height(32.dp), contentAlignment = Alignment.CenterStart) {
                        if (name.isEmpty()) {
                            Text("Preset name", style = MaterialTheme.typography.bodyMedium, color = Scx2.TextTertiary)
                        }
                        inner()
                    }
                    Hairline()
                }
            },
        )

        Spacer(Modifier.height(14.dp))
        Caps("Bank")
        Spacer(Modifier.height(6.dp))
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            BankChoice("Amp voice", bank == 1) { choose(1, 1) }
            BankChoice("FX", bank == 2) { choose(2, 0) }
        }

        Spacer(Modifier.height(12.dp))
        Caps("Slot")
        LazyColumn(Modifier.heightIn(max = 220.dp)) {
            items(slots.toList()) { index ->
                val existing = ui.presets.firstOrNull { it.bank == bank && it.index == index }?.name
                Row(
                    Modifier
                        .fillMaxWidth()
                        .clickable { choose(bank, index) }
                        .drawBehind {
                            if (slot == index) {
                                drawRect(Scx2.Amber, size = Size(2.dp.toPx(), size.height))
                            }
                        }
                        .padding(start = 10.dp, top = 7.dp, bottom = 7.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Mono("%02d".format(index), color = Scx2.TextTertiary, size = 11)
                    Spacer(Modifier.width(10.dp))
                    Text(
                        existing ?: "(empty)",
                        style = MaterialTheme.typography.bodyMedium,
                        color = if (slot == index) Scx2.Amber else Scx2.TextSecondary,
                    )
                }
            }
        }

        Spacer(Modifier.height(16.dp))
        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.End) {
            GhostButton("Cancel", onClick = onDismiss)
            Spacer(Modifier.width(8.dp))
            AmberButton("Save to amp", enabled = name.isNotBlank()) {
                vm.store(bank, slot, name)
                onDismiss()
            }
        }
    }
}

@Composable
private fun BankChoice(text: String, selected: Boolean, onClick: () -> Unit) {
    Box(
        Modifier
            .border(1.dp, if (selected) Scx2.Amber else Scx2.Hairline)
            .clickable(onClick = onClick)
            .padding(horizontal = 12.dp, vertical = 7.dp),
    ) {
        Text(
            text.uppercase(),
            style = MaterialTheme.typography.labelSmall,
            color = if (selected) Scx2.Amber else Scx2.TextTertiary,
        )
    }
}

// ---------------------------------------------------------------------------
// tuner
// ---------------------------------------------------------------------------

@Composable
private fun TunerScreen(ui: AmpUi, vm: AmpViewModel) {
    val context = LocalContext.current
    val tuner = ui.tuner
    var denied by remember { mutableStateOf(false) }

    val permission = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { granted ->
        denied = !granted
        if (granted) vm.setTuner(true)
    }

    fun toggle() {
        if (tuner.on) {
            vm.setTuner(false)
            return
        }
        val granted = ContextCompat.checkSelfPermission(context, Manifest.permission.RECORD_AUDIO) ==
            PackageManager.PERMISSION_GRANTED
        if (granted) {
            vm.setTuner(true)
        } else {
            denied = false
            permission.launch(Manifest.permission.RECORD_AUDIO)
        }
    }

    Column(
        Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(14.dp),
        verticalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        Panel {
            Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                Caps("Tuner")
                Spacer(Modifier.weight(1f))
                Text(
                    if (tuner.on) "LISTENING" else "OFF",
                    style = MaterialTheme.typography.labelSmall,
                    color = if (tuner.on) Scx2.Amber else Scx2.TextTertiary,
                )
            }
            Spacer(Modifier.height(12.dp))
            Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                Caps("Input")
                Spacer(Modifier.width(10.dp))
                Box(
                    Modifier
                        .size(5.dp)
                        .background(
                            when {
                                !tuner.on -> Scx2.TextTertiary
                                tuner.input == "AMP USB AUDIO" -> Scx2.InTune
                                else -> Scx2.Amber
                            },
                        ),
                )
                Spacer(Modifier.width(8.dp))
                Text(
                    when {
                        !tuner.on -> "not listening"
                        tuner.input.isNotBlank() -> tuner.input.lowercase()
                            .replaceFirstChar { it.uppercase() }
                        else -> "picking an input"
                    },
                    style = MaterialTheme.typography.titleMedium,
                    color = if (tuner.on) Scx2.Text else Scx2.TextTertiary,
                )
            }
            Spacer(Modifier.height(2.dp))
            Mono(
                tuner.source.ifBlank { "Amp USB output when present, then the phone microphone" },
                color = Scx2.TextTertiary,
                size = 10,
            )

            Spacer(Modifier.height(16.dp))
            StringRow(tuner.strings, tuner.on)

            Spacer(Modifier.height(14.dp))
            Text(
                noteLabel(tuner),
                style = MaterialTheme.typography.displayLarge,
                color = if (tuner.on && tuner.note != "–") Scx2.Text else Scx2.TextTertiary,
                textAlign = TextAlign.Center,
                modifier = Modifier.fillMaxWidth(),
            )
            Text(
                when {
                    !tuner.on -> "START LISTENING TO TUNE"
                    tuner.note == "–" -> "PLAY A STRING"
                    kotlin.math.abs(tuner.cents) <= 5 -> "IN TUNE"
                    tuner.cents < 0 -> "${tuner.cents} CENTS · FLAT"
                    else -> "+${tuner.cents} CENTS · SHARP"
                },
                style = MaterialTheme.typography.labelMedium,
                color = if (tuner.on && tuner.note != "–" && kotlin.math.abs(tuner.cents) <= 5) {
                    Scx2.Amber
                } else {
                    Scx2.TextTertiary
                },
                textAlign = TextAlign.Center,
                modifier = Modifier.fillMaxWidth(),
            )

            Spacer(Modifier.height(18.dp))
            CentsMeter(if (tuner.on) tuner.cents else 0, tuner.on && tuner.note != "–")
            Spacer(Modifier.height(6.dp))
            Row(Modifier.fillMaxWidth()) {
                Caps("Flat")
                Spacer(Modifier.weight(1f))
                Caps("In tune")
                Spacer(Modifier.weight(1f))
                Caps("Sharp")
            }

            Spacer(Modifier.height(18.dp))
            Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                LevelMeter(tuner.level.takeIf { tuner.on } ?: 0f)
                Spacer(Modifier.width(12.dp))
                AmberButton(if (tuner.on) "Stop" else "Start") { toggle() }
            }
            if (denied) {
                Spacer(Modifier.height(8.dp))
                Text(
                    "Microphone access is off. Allow it in Settings, or use the amp's USB audio input.",
                    style = MaterialTheme.typography.bodySmall,
                    color = Scx2.Red,
                )
            }
        }

        Text(
            "The Super Champ X2 has no tuner of its own. This reads pitch from the amp's USB " +
                "audio output, the same input the desktop editor uses; without USB capture it " +
                "falls back to the phone microphone.",
            style = MaterialTheme.typography.bodySmall,
            color = Scx2.TextTertiary,
        )
    }
}

/// The desktop's six-string row: every open string at once, each with its own
/// cents ruler. Inactive strings stay quiet instead of guessing.
@Composable
private fun StringRow(strings: List<StringTuneUi>, listening: Boolean) {
    val readings = if (strings.size == STRING_NAMES.size) {
        strings
    } else {
        STRING_NAMES.map { StringTuneUi(name = it, active = false, cents = 0) }
    }

    Row(
        Modifier.fillMaxWidth(),
        horizontalArrangement = Arrangement.spacedBy(4.dp),
    ) {
        readings.forEachIndexed { index, string ->
            val inTune = string.active && kotlin.math.abs(string.cents) <= 5
            val edge = when {
                inTune -> Scx2.InTune
                string.active -> Scx2.Amber.copy(alpha = 0.55f)
                else -> Scx2.Hairline
            }
            Column(
                Modifier
                    .weight(1f)
                    .height(54.dp)
                    .background(
                        when {
                            !string.active -> Color.Transparent
                            inTune -> Scx2.InTuneDim
                            else -> Scx2.Raised
                        },
                    )
                    .border(1.dp, edge)
                    .padding(horizontal = 5.dp, vertical = 5.dp),
            ) {
                Row(verticalAlignment = Alignment.Bottom) {
                    Text(
                        STRING_NAMES[index].take(1),
                        fontFamily = PlexSans,
                        fontWeight = FontWeight.SemiBold,
                        fontSize = 16.sp,
                        color = if (string.active) Scx2.Text else Scx2.TextTertiary,
                    )
                    Spacer(Modifier.width(1.dp))
                    Mono(
                        STRING_NAMES[index].drop(1),
                        color = Scx2.TextTertiary,
                        size = 8,
                    )
                }
                if (string.active) {
                    Mono(
                        "%+d".format(string.cents),
                        color = if (inTune) Scx2.InTune else Scx2.Amber,
                        size = 9,
                        weight = FontWeight.Medium,
                    )
                }
                Spacer(Modifier.weight(1f))
                val cents = if (string.active) string.cents.coerceIn(-50, 50) else 0
                Canvas(Modifier.fillMaxWidth().height(7.dp)) {
                    val middle = size.width / 2f
                    drawLine(
                        color = Scx2.Hairline,
                        start = Offset(0f, size.height - 1.dp.toPx()),
                        end = Offset(size.width, size.height - 1.dp.toPx()),
                        strokeWidth = 1f,
                    )
                    drawLine(
                        color = Scx2.Hairline,
                        start = Offset(middle, size.height - 3.dp.toPx()),
                        end = Offset(middle, size.height),
                        strokeWidth = 1f,
                    )
                    if (string.active) {
                        val x = middle + (size.width / 2f - 2.dp.toPx()) * cents / 50f
                        drawLine(
                            color = if (inTune) Scx2.InTune else Scx2.Amber,
                            start = Offset(x, 0f),
                            end = Offset(x, size.height),
                            strokeWidth = 1.5.dp.toPx(),
                        )
                    }
                }
            }
        }
    }
    if (listening && readings.none { it.active }) {
        Spacer(Modifier.height(6.dp))
        Text(
            "Strum all six, or play one string — the row follows what is ringing.",
            style = MaterialTheme.typography.bodySmall,
            color = Scx2.TextTertiary,
        )
    }
}

private val STRING_NAMES = listOf("E2", "A2", "D3", "G3", "B3", "E4")

private fun noteLabel(tuner: TunerUi): String =
    if (tuner.on && tuner.note != "–") "${tuner.note}${tuner.octave}" else "–"

@Composable
private fun CentsMeter(cents: Int, active: Boolean) {
    val clamped = cents.coerceIn(-50, 50)
    Canvas(Modifier.fillMaxWidth().height(38.dp)) {
        val middle = size.width / 2f
        val half = size.width / 2f - 10.dp.toPx()
        for (index in -10..10) {
            val x = middle + half * index / 10f
            val tall = index == 0 || index % 5 == 0
            drawLine(
                color = if (index == 0) Scx2.Amber else Scx2.Hairline,
                start = Offset(x, if (tall) 6.dp.toPx() else 14.dp.toPx()),
                end = Offset(x, size.height),
                strokeWidth = if (index == 0) 1.5f else 1f,
            )
        }
        if (active) {
            val x = middle + half * clamped / 50f
            drawLine(
                color = if (kotlin.math.abs(clamped) <= 5) Scx2.Amber else Scx2.Text,
                start = Offset(x, 0f),
                end = Offset(x, size.height),
                strokeWidth = 2.dp.toPx(),
            )
        }
    }
}

@Composable
private fun LevelMeter(level: Float) {
    val filled = (level * 8f).coerceIn(0.02f, 1f)
    Column(Modifier.width(120.dp)) {
        Caps("Signal")
        Spacer(Modifier.height(4.dp))
        Box(Modifier.fillMaxWidth().height(3.dp).background(Scx2.Hairline)) {
            Box(Modifier.fillMaxWidth(filled).height(3.dp).background(Scx2.Amber))
        }
    }
}

// ---------------------------------------------------------------------------
// connect
// ---------------------------------------------------------------------------

@Composable
private fun ConnectScreen(ui: AmpUi, vm: AmpViewModel) {
    Column(
        Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(14.dp),
        verticalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        Panel {
            Caps("USB-C to the amp")
            Spacer(Modifier.height(10.dp))
            KeyValue("Device", ui.deviceLabel ?: "not found")
            KeyValue("Firmware", ui.banner ?: "reported during handshake")
            KeyValue("Version", com.scx2.amp.BuildConfig.VERSION_NAME)
            KeyValue("Status", ui.status)
            Spacer(Modifier.height(12.dp))
            Text(
                "Use a data-capable OTG cable. The phone is the USB host and claims the amp's " +
                    "HID interface; the amp must be powered on.",
                style = MaterialTheme.typography.bodySmall,
                color = Scx2.TextTertiary,
            )
            Spacer(Modifier.height(14.dp))
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                AmberButton(
                    if (ui.link == Link.PermissionNeeded) "Allow USB" else "Connect",
                    enabled = ui.link != Link.Connecting && ui.link != Link.Connected,
                ) { vm.connect() }
                if (ui.link == Link.Connected || ui.link == Link.Demo) {
                    GhostButton("Disconnect") { vm.disconnect() }
                }
                GhostButton("Demo backup") { vm.openDemo() }
            }
        }

        if (ui.log.isNotEmpty()) {
            Panel {
                Caps("Activity")
                Spacer(Modifier.height(8.dp))
                ui.log.take(12).forEach { line ->
                    Mono(line, color = Scx2.TextSecondary, size = 10)
                    Spacer(Modifier.height(2.dp))
                }
            }
        }

        Text(
            "Connecting only reads the amp. Live edits go to the amp's live buffer; saving writes " +
                "one stored slot.",
            style = MaterialTheme.typography.bodySmall,
            color = Scx2.TextTertiary,
        )
    }
}

// ---------------------------------------------------------------------------

@Composable
private fun SectionRow(title: String, detail: String) {
    Row(Modifier.fillMaxWidth().padding(top = 6.dp)) {
        Caps(title)
        Spacer(Modifier.weight(1f))
        Mono(detail, color = Scx2.TextTertiary, size = 9)
    }
}

@Composable
private fun EmptyState(title: String, body: String) {
    Column(
        Modifier.fillMaxSize().padding(32.dp),
        verticalArrangement = Arrangement.Center,
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Text(title, style = MaterialTheme.typography.titleLarge, textAlign = TextAlign.Center)
        Spacer(Modifier.height(8.dp))
        Text(
            body,
            style = MaterialTheme.typography.bodyMedium,
            color = Scx2.TextTertiary,
            textAlign = TextAlign.Center,
        )
    }
}
