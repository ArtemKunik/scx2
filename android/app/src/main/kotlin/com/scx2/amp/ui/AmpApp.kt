package com.scx2.amp.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.List
import androidx.compose.material.icons.filled.Build
import androidx.compose.material.icons.filled.Home
import androidx.compose.material.icons.filled.Refresh
import androidx.compose.material.icons.filled.Settings
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.FilterChip
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.NavigationBar
import androidx.compose.material3.NavigationBarItem
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.RadioButton
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Slider
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TopAppBar
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import com.scx2.amp.AmpUi
import com.scx2.amp.AmpViewModel
import com.scx2.amp.EffectUi
import com.scx2.amp.KNOBS
import com.scx2.amp.Link
import com.scx2.amp.LiveUi
import com.scx2.amp.PresetUi
import kotlin.math.roundToInt

private val tabs = listOf(
    "Connect" to Icons.Default.Settings,
    "Live" to Icons.Default.Home,
    "Presets" to Icons.AutoMirrored.Filled.List,
    "Tuner" to Icons.Default.Build,
)

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun AmpApp(vm: AmpViewModel) {
    val ui = vm.ui
    var tab by rememberSaveable { mutableIntStateOf(0) }

    Scaffold(
        topBar = {
            TopAppBar(
                title = {
                    Column {
                        Text("Super Champ X2", fontWeight = FontWeight.SemiBold)
                        Text(
                            text = when (ui.link) {
                                Link.Connected -> ui.live?.name ?: "Connected"
                                Link.Demo -> "Demo backup"
                                Link.Connecting -> "Connecting…"
                                Link.PermissionNeeded -> "Waiting for permission"
                                Link.Error -> "Connection problem"
                                Link.Disconnected -> "Not connected"
                            },
                            style = MaterialTheme.typography.labelMedium,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                        )
                    }
                },
                actions = {
                    LinkBadge(ui.link)
                    Spacer(Modifier.width(12.dp))
                },
            )
        },
        bottomBar = {
            NavigationBar {
                tabs.forEachIndexed { index, (label, icon) ->
                    NavigationBarItem(
                        selected = tab == index,
                        onClick = { tab = index },
                        icon = { Icon(icon, contentDescription = label) },
                        label = { Text(label) },
                    )
                }
            }
        },
    ) { inner ->
        Column(Modifier.padding(inner).fillMaxSize()) {
            ui.error?.let { ErrorBanner(it) }
            Box(Modifier.weight(1f)) {
                when (tab) {
                    0 -> ConnectScreen(ui, vm)
                    1 -> LiveScreen(ui, vm)
                    2 -> PresetsScreen(ui, vm)
                    else -> TunerScreen(ui, vm)
                }
            }
        }
    }
}

@Composable
private fun ErrorBanner(message: String) {
    Card(
        modifier = Modifier.fillMaxWidth().padding(horizontal = 12.dp, vertical = 6.dp),
        colors = CardDefaults.cardColors(containerColor = MaterialTheme.colorScheme.errorContainer),
    ) {
        Text(
            message,
            modifier = Modifier.padding(12.dp),
            color = MaterialTheme.colorScheme.onErrorContainer,
            style = MaterialTheme.typography.bodySmall,
        )
    }
}

@Composable
private fun LinkBadge(link: Link) {
    val (text, color) = when (link) {
        Link.Connected -> "ONLINE" to Color(0xFF69F0AE)
        Link.Demo -> "DEMO" to Color(0xFFFFD54F)
        Link.Connecting, Link.PermissionNeeded -> "WAIT" to Color(0xFFFFB74D)
        Link.Error -> "ERROR" to Color(0xFFFF8A80)
        Link.Disconnected -> "OFFLINE" to Color(0xFF9E9E9E)
    }
    Row(verticalAlignment = Alignment.CenterVertically) {
        Box(
            Modifier
                .width(8.dp)
                .height(8.dp)
                .background(color, RoundedCornerShape(4.dp)),
        )
        Spacer(Modifier.width(6.dp))
        Text(text, style = MaterialTheme.typography.labelSmall)
    }
}

// ---------------------------------------------------------------------------
// Connect
// ---------------------------------------------------------------------------

@Composable
private fun ConnectScreen(ui: AmpUi, vm: AmpViewModel) {
    Column(
        Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(16.dp),
        verticalArrangement = Arrangement.spacedBy(14.dp),
    ) {
        Card(Modifier.fillMaxWidth()) {
            Column(Modifier.padding(18.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Text("USB-C to the amp", style = MaterialTheme.typography.titleLarge)
                Text(
                    "Use a data-capable USB-C OTG cable. The amp must be powered on; " +
                        "the phone acts as the USB host and claims the amp's HID interface.",
                    style = MaterialTheme.typography.bodyMedium,
                )
                HorizontalDivider()
                LabeledLine("Device", ui.deviceLabel ?: "not found")
                LabeledLine("Firmware", ui.banner ?: "reported during handshake")
                LabeledLine("Status", ui.status)
            }
        }

        Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            Button(
                onClick = { vm.connect() },
                enabled = ui.link != Link.Connecting && ui.link != Link.Connected,
                modifier = Modifier.weight(1f),
            ) {
                Text(if (ui.link == Link.PermissionNeeded) "Allow USB" else "Connect")
            }
            if (ui.link == Link.Connected || ui.link == Link.Demo) {
                OutlinedButton(onClick = { vm.disconnect() }, modifier = Modifier.weight(1f)) {
                    Text("Disconnect")
                }
            }
        }

        OutlinedButton(onClick = { vm.openDemo() }, modifier = Modifier.fillMaxWidth()) {
            Text("Open demo backup (no amp)")
        }

        if (ui.log.isNotEmpty()) {
            Card(Modifier.fillMaxWidth()) {
                Column(Modifier.padding(14.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                    Text("Activity", style = MaterialTheme.typography.titleSmall)
                    ui.log.take(14).forEach {
                        Text(
                            it,
                            style = MaterialTheme.typography.bodySmall,
                            fontFamily = FontFamily.Monospace,
                        )
                    }
                }
            }
        }

        Text(
            "Read-only until you act: connecting only reads the amp. Live edits go to the amp's " +
                "live buffer; saving writes one stored slot.",
            style = MaterialTheme.typography.bodySmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
    }
}

@Composable
private fun LabeledLine(label: String, value: String) {
    Row(Modifier.fillMaxWidth()) {
        Text(
            label,
            modifier = Modifier.width(76.dp),
            style = MaterialTheme.typography.labelMedium,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
        Text(value, style = MaterialTheme.typography.bodySmall)
    }
}

// ---------------------------------------------------------------------------
// Live
// ---------------------------------------------------------------------------

@Composable
private fun LiveScreen(ui: AmpUi, vm: AmpViewModel) {
    val live = ui.live
    if (live == null) {
        EmptyState(
            title = "No live buffer yet",
            body = "Connect the amp (or open the demo backup) to read the current sound.",
        )
        return
    }

    LazyColumn(
        Modifier.fillMaxSize(),
        contentPadding = androidx.compose.foundation.layout.PaddingValues(16.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        item { LiveHeader(live) }
        item { AmpKnobs(live, vm) }
        item { VoiceCard(live, ui, vm) }
        item {
            Text("Effects", style = MaterialTheme.typography.titleMedium, modifier = Modifier.padding(top = 4.dp))
        }
        items(live.effects, key = { it.kind }) { effect ->
            EffectCard(effect, vm)
        }
        item {
            Text(
                "Bypass uses FUSE's fast frame. Effects that are not loaded show “Empty”.",
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
        }
    }
}

@Composable
private fun LiveHeader(live: LiveUi) {
    Card(Modifier.fillMaxWidth()) {
        Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
            Text(live.name, style = MaterialTheme.typography.titleLarge)
            Text(
                "${live.voiceName}  ·  voice ${live.voiceIndex + 1}  ·  model 0x%04x".format(live.model),
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
            if (live.cleanChannel) {
                Text(
                    "Channel 1 is the analogue clean channel. The amp ignores voice and knob " +
                        "writes here; press Channel on the amp to use a Channel 2 voice.",
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.error,
                )
            }
        }
    }
}

@Composable
private fun AmpKnobs(live: LiveUi, vm: AmpViewModel) {
    Card(Modifier.fillMaxWidth()) {
        Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
            Text("Front panel", style = MaterialTheme.typography.titleMedium)
            KNOBS.forEach { knob ->
                val value = live.knobs[knob.index] ?: 128
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Text(knob.label, Modifier.width(74.dp), style = MaterialTheme.typography.bodyMedium)
                    Slider(
                        value = value.toFloat(),
                        onValueChange = { vm.setAmpParam(knob.index, it.roundToInt()) },
                        valueRange = 0f..255f,
                        modifier = Modifier.weight(1f),
                    )
                    Text(
                        AmpViewModel.knobTenths(value),
                        Modifier.width(42.dp),
                        textAlign = TextAlign.End,
                        style = MaterialTheme.typography.bodyMedium,
                    )
                }
            }
            Text(
                "Shown 0–10 like the panel; the frame carries the full 0–255 byte.",
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
        }
    }
}

@Composable
private fun VoiceCard(live: LiveUi, ui: AmpUi, vm: AmpViewModel) {
    var open by remember { mutableStateOf(false) }
    Card(
        Modifier.fillMaxWidth().clickable { open = true },
    ) {
        Row(
            Modifier.padding(16.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Column(Modifier.weight(1f)) {
                Text("Voice", style = MaterialTheme.typography.labelMedium)
                Text(live.voiceName, style = MaterialTheme.typography.titleMedium)
            }
            Text("Change", style = MaterialTheme.typography.labelLarge)
        }
    }

    if (open) {
        AlertDialog(
            onDismissRequest = { open = false },
            title = { Text("Choose an amp voice") },
            text = {
                LazyColumn(Modifier.heightIn(max = 420.dp)) {
                    items(ui.voices, key = { it.index }) { voice ->
                        Row(
                            Modifier
                                .fillMaxWidth()
                                .clickable {
                                    vm.setVoice(voice.index)
                                    open = false
                                }
                                .padding(vertical = 6.dp),
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            RadioButton(
                                selected = voice.index == live.voiceIndex,
                                onClick = {
                                    vm.setVoice(voice.index)
                                    open = false
                                },
                            )
                            Text(voice.name, style = MaterialTheme.typography.bodyLarge)
                        }
                    }
                }
            },
            confirmButton = {
                TextButton(onClick = { open = false }) { Text("Close") }
            },
        )
    }
}

@Composable
private fun EffectCard(effect: EffectUi, vm: AmpViewModel) {
    Card(Modifier.fillMaxWidth()) {
        Row(
            Modifier.padding(14.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Column(Modifier.weight(1f)) {
                Text(effect.label, style = MaterialTheme.typography.labelMedium)
                Text(
                    effect.modelName ?: "Empty",
                    style = MaterialTheme.typography.titleMedium,
                    fontWeight = if (effect.loaded) FontWeight.Normal else FontWeight.Light,
                )
                Text(
                    "slot ${effect.slot + 1}  ·  ${if (effect.bypassed) "bypassed" else "active"}",
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
            Switch(
                checked = !effect.bypassed,
                onCheckedChange = { vm.setBypass(effect.kind, !it) },
                enabled = effect.loaded,
            )
        }
    }
}

// ---------------------------------------------------------------------------
// Presets
// ---------------------------------------------------------------------------

@Composable
private fun PresetsScreen(ui: AmpUi, vm: AmpViewModel) {
    var saveOpen by remember { mutableStateOf(false) }
    var detail by remember { mutableStateOf<PresetUi?>(null) }

    Column(Modifier.fillMaxSize()) {
        Row(
            Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 8.dp),
            horizontalArrangement = Arrangement.spacedBy(8.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Text("Stored presets", style = MaterialTheme.typography.titleMedium, modifier = Modifier.weight(1f))
            OutlinedButton(onClick = { vm.requestDumpNow() }) {
                Icon(Icons.Default.Refresh, contentDescription = null)
                Spacer(Modifier.width(4.dp))
                Text("Refresh")
            }
            Button(onClick = { saveOpen = true }, enabled = ui.live != null) {
                Text("Save live…")
            }
        }

        if (ui.presets.isEmpty()) {
            EmptyState(
                title = "No amp presets",
                body = "Connect the amp, or open the demo backup from the Connect tab.",
            )
            return@Column
        }

        LazyColumn(
            Modifier.fillMaxSize(),
            contentPadding = androidx.compose.foundation.layout.PaddingValues(horizontal = 16.dp, vertical = 8.dp),
            verticalArrangement = Arrangement.spacedBy(6.dp),
        ) {
            listOf(1, 2).forEach { bank ->
                item(key = "bank-$bank") {
                    Text(
                        if (bank == 1) "Amp presets (bank 1)" else "FX presets (bank 2)",
                        style = MaterialTheme.typography.titleSmall,
                        modifier = Modifier.padding(top = 8.dp),
                    )
                }
                items(ui.presets.filter { it.bank == bank }, key = { "$bank-${it.index}" }) { preset ->
                    PresetRow(preset) { detail = preset }
                }
            }
        }
    }

    if (saveOpen) {
        SaveDialog(ui, vm) { saveOpen = false }
    }
    detail?.let { preset ->
        PresetDetailDialog(preset, onDismiss = { detail = null })
    }
}

@Composable
private fun PresetRow(preset: PresetUi, onClick: () -> Unit) {
    Card(Modifier.fillMaxWidth().clickable(onClick = onClick)) {
        Row(Modifier.padding(horizontal = 14.dp, vertical = 10.dp), verticalAlignment = Alignment.CenterVertically) {
            Text("%02d".format(preset.index), Modifier.width(36.dp), fontFamily = FontFamily.Monospace)
            Text(preset.name, style = MaterialTheme.typography.bodyLarge)
        }
    }
}

@Composable
private fun PresetDetailDialog(preset: PresetUi, onDismiss: () -> Unit) {
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(preset.name) },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
                Text(
                    if (preset.bank == 1) "Amp preset · bank 1 · slot ${preset.index}"
                    else "FX preset · bank 2 · slot ${preset.index}",
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
                Text(
                    "The slot stores only the blocks its bank owns. Use the Live tab to edit " +
                        "the current sound; recall from the amp's front-panel knob.",
                    style = MaterialTheme.typography.bodySmall,
                )
            }
        },
        confirmButton = { TextButton(onClick = onDismiss) { Text("Close") } },
    )
}

@Composable
private fun SaveDialog(ui: AmpUi, vm: AmpViewModel, onDismiss: () -> Unit) {
    var name by remember { mutableStateOf(ui.live?.name?.takeIf { it != "Live buffer" } ?: "My preset") }
    var bank by remember { mutableIntStateOf(1) }
    var slot by remember { mutableIntStateOf(1) }
    val slots = if (bank == 1) 0..16 else 0..15

    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text("Save live buffer to the amp") },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                OutlinedTextField(
                    value = name,
                    onValueChange = { if (it.length <= 32) name = it },
                    label = { Text("Name (32 bytes)") },
                    singleLine = true,
                    keyboardOptions = KeyboardOptions(capitalization = KeyboardCapitalization.Words),
                )
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    FilterChip(
                        selected = bank == 1,
                        onClick = { bank = 1; slot = 1 },
                        label = { Text("Amp voice") },
                    )
                    FilterChip(
                        selected = bank == 2,
                        onClick = { bank = 2; slot = 0 },
                        label = { Text("FX") },
                    )
                }
                Text("Slot", style = MaterialTheme.typography.labelMedium)
                LazyColumn(Modifier.heightIn(max = 230.dp)) {
                    items(slots.toList()) { index ->
                        val existing = ui.presets.firstOrNull { it.bank == bank && it.index == index }?.name
                        Row(
                            Modifier
                                .fillMaxWidth()
                                .clickable { slot = index }
                                .padding(vertical = 6.dp),
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            RadioButton(selected = slot == index, onClick = { slot = index })
                            Text("%02d".format(index), Modifier.width(34.dp), fontFamily = FontFamily.Monospace)
                            Text(
                                existing ?: "(empty)",
                                style = MaterialTheme.typography.bodyMedium,
                                color = if (existing == null) MaterialTheme.colorScheme.onSurfaceVariant
                                else MaterialTheme.colorScheme.onSurface,
                            )
                        }
                    }
                }
            }
        },
        confirmButton = {
            TextButton(
                onClick = {
                    vm.store(bank, slot, name)
                    onDismiss()
                },
                enabled = name.isNotBlank(),
            ) { Text("Save") }
        },
        dismissButton = { TextButton(onClick = onDismiss) { Text("Cancel") } },
    )
}

// ---------------------------------------------------------------------------
// Tuner
// ---------------------------------------------------------------------------

@Composable
private fun TunerScreen(ui: AmpUi, vm: AmpViewModel) {
    val tuner = ui.tuner
    Column(
        Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(16.dp),
        verticalArrangement = Arrangement.spacedBy(14.dp),
    ) {
        Card(Modifier.fillMaxWidth()) {
            Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Column(Modifier.weight(1f)) {
                        Text("Amp tuner", style = MaterialTheme.typography.titleMedium)
                        Text(
                            "Uses the amp's own tuner and mute, not the phone microphone.",
                            style = MaterialTheme.typography.bodySmall,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                        )
                    }
                    Switch(checked = tuner.on, onCheckedChange = { vm.setTuner(it) })
                }
                HorizontalDivider()
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Text("Mute the amp", Modifier.weight(1f))
                    Switch(
                        checked = tuner.mute,
                        onCheckedChange = { vm.setTunerMute(it) },
                        enabled = tuner.on,
                    )
                }
            }
        }

        Card(Modifier.fillMaxWidth()) {
            Column(
                Modifier.fillMaxWidth().padding(24.dp),
                horizontalAlignment = Alignment.CenterHorizontally,
                verticalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                Text(
                    if (tuner.on) tuner.note else "–",
                    style = MaterialTheme.typography.displayLarge,
                    fontWeight = FontWeight.Light,
                )
                Text(
                    if (tuner.on) "%+d cents".format(tuner.cents) else "Tuner off",
                    style = MaterialTheme.typography.titleMedium,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
                LinearProgressIndicator(
                    progress = { ((tuner.cents.coerceIn(-50, 50) + 50) / 100f) },
                    modifier = Modifier.fillMaxWidth().height(8.dp),
                )
                Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween) {
                    Text("♭ flat", style = MaterialTheme.typography.labelSmall)
                    Text("in tune", style = MaterialTheme.typography.labelSmall)
                    Text("sharp ♯", style = MaterialTheme.typography.labelSmall)
                }
            }
        }

        Text(
            "Note and cents come from the amp's TunerInfoMessage. Turning the tuner off sends " +
                "on = false and mute = false, so the amp is never left silent.",
            style = MaterialTheme.typography.bodySmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
    }
}

// ---------------------------------------------------------------------------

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
            textAlign = TextAlign.Center,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
    }
}
