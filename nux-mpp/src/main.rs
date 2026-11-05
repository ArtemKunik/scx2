use anyhow::{Context, Result};
use nux_mpp::{dfu, dump, ir, midi, preset, protocol};
use clap::{Parser, Subcommand};
use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::PathBuf;
use std::time::{Duration, Instant};

#[derive(Parser)]
#[command(
    name = "nux-mpp",
    about = "Read-only probe for the NUX Mighty Plug Pro + NUX DFU container inspector"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// List MIDI input/output ports.
    Ports,
    /// Inspect a NUX DFU firmware image (no device required).
    Fwinfo {
        file: PathBuf,
        /// Write the concatenated 512-byte page payload and a page map.
        #[arg(long)]
        extract: Option<PathBuf>,
    },
    /// Print every MIDI message the device sends (no writes).
    Monitor {
        /// Case-insensitive substring of the MIDI port name.
        #[arg(long, default_value = "nux")]
        port: String,
        #[arg(long, default_value_t = 5)]
        seconds: u64,
        /// Optional JSONL log path.
        #[arg(long)]
        out: Option<PathBuf>,
    },
    /// Send read-only requests and log the replies.
    Probe {
        #[arg(long, default_value = "nux")]
        port: String,
        #[arg(long, default_value_t = 5)]
        seconds: u64,
        #[arg(long, default_value_t = 120)]
        delay_ms: u64,
        #[arg(long)]
        out: Option<PathBuf>,
    },
    /// Read presets, system state, effect order and IR names into JSON.
    Dump {
        #[arg(long, default_value = "nux")]
        port: String,
        #[arg(long, default_value_t = 4)]
        seconds: u64,
        #[arg(long, default_value = "nux-dump.json")]
        out: PathBuf,
    },
    /// Read, replay, commit or rename presets.
    Preset {
        #[command(subcommand)]
        cmd: PresetCmd,
    },
    /// Convert and inspect user impulse responses.
    Ir {
        #[command(subcommand)]
        cmd: IrCmd,
    },
}

#[derive(Subcommand)]
enum PresetCmd {
    /// Read a slot and print its decoded blocks.
    Show {
        slot: u8,
        #[arg(long, default_value = "nux")]
        port: String,
    },
    /// Replay a stored slot into the live buffer (optionally commit it).
    Apply {
        slot: u8,
        /// Commit the live buffer to this slot after replaying.
        #[arg(long)]
        commit: Option<u8>,
        /// Actually send. Without this it is a dry run.
        #[arg(long)]
        yes: bool,
        #[arg(long, default_value = "nux")]
        port: String,
    },
    /// Write the live buffer into a flash slot. Destructive.
    Commit {
        slot: u8,
        #[arg(long)]
        yes: bool,
        #[arg(long, default_value = "nux")]
        port: String,
    },
    /// Set a preset name (16 ASCII bytes, NUL padded).
    Rename {
        slot: u8,
        name: String,
        #[arg(long)]
        yes: bool,
        #[arg(long, default_value = "nux")]
        port: String,
    },
    /// Export a slot's raw 128-byte payload to JSON.
    Export {
        slot: u8,
        out: PathBuf,
        #[arg(long, default_value = "nux")]
        port: String,
    },
    /// Back up all seven preset payloads to one JSON file.
    Backup {
        #[arg(long, default_value = "nux-presets.json")]
        out: PathBuf,
        #[arg(long, default_value = "nux")]
        port: String,
    },
    /// Replay a payload from a backup/export file into a slot.
    Restore {
        file: PathBuf,
        /// Slot to restore. Required when the file contains a full backup.
        #[arg(long)]
        slot: Option<u8>,
        /// Commit to flash after replaying.
        #[arg(long)]
        commit: bool,
        /// Audition through the live buffer (CC replay) instead of writing the
        /// slot directly with 0x0B SET.
        #[arg(long)]
        live: bool,
        #[arg(long)]
        yes: bool,
        #[arg(long, default_value = "nux")]
        port: String,
    },
    /// Print the current live-buffer payload.
    Current {
        #[arg(long, default_value = "nux")]
        port: String,
    },
    /// Select a preset slot (MIDI program change).
    Select {
        slot: u8,
        #[arg(long)]
        yes: bool,
        #[arg(long, default_value = "nux")]
        port: String,
    },
    /// Send one control change into the live buffer (non-destructive).
    Cc {
        cc: u8,
        value: u8,
        #[arg(long)]
        yes: bool,
        #[arg(long, default_value = "nux")]
        port: String,
    },
    /// Send a full 128-byte payload with 0x0B SET (experimental write path).
    Raw {
        slot: u8,
        /// Replace the 16-byte name field before sending.
        #[arg(long)]
        name: Option<String>,
        #[arg(long)]
        yes: bool,
        #[arg(long, default_value = "nux")]
        port: String,
    },
}

#[derive(Subcommand)]
enum IrCmd {
    /// Print WAV format/length.
    Info { file: PathBuf },
    /// Convert any WAV to a 2048-sample, 48 kHz, 32-bit float NUX IR.
    Convert {
        file: PathBuf,
        #[arg(short, long)]
        out: Option<PathBuf>,
        /// Reverse the samples (some NUX IR paths expect this).
        #[arg(long)]
        reverse: bool,
        /// Sample count to produce (the editor uploads 2048).
        #[arg(long, default_value_t = ir::IR_SAMPLES)]
        samples: usize,
    },
    /// Upload a WAV directly to a user IR slot. Destructive, no read-back.
    Upload {
        file: PathBuf,
        /// 0-based device slot, 34..=53 (1-based 35..=54).
        slot: u8,
        #[arg(long)]
        yes: bool,
        #[arg(long, default_value = "nux")]
        port: String,
    },
    /// Read the 20 user-IR name slots.
    Slots {
        #[arg(long, default_value = "nux")]
        port: String,
    },
    /// Try to read an IR slot's data (read-only).
    Read {
        slot: u8,
        #[arg(long, default_value_t = 2)]
        dir: u8,
        #[arg(long, default_value = "nux")]
        port: String,
    },
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    match cli.command {
        Command::Ports => midi::list_ports(),
        Command::Fwinfo { file, extract } => {
            let fw = dfu::NuxDfu::parse(&file)?;
            print!("{}", fw.summary());
            if let Some(dir) = extract {
                let payload = fw.extract_payload(&dir)?;
                println!("\nwrote {}", payload.display());
                println!("wrote {}", dir.join("pages.csv").display());
            }
            Ok(())
        }
        Command::Monitor {
            port,
            seconds,
            out,
        } => run_monitor(&port, seconds, out),
        Command::Probe {
            port,
            seconds,
            delay_ms,
            out,
        } => run_probe(&port, seconds, delay_ms, out),
        Command::Dump {
            port,
            seconds,
            out,
        } => {
            let value = dump::capture(&port, seconds)?;
            let text = serde_json::to_string_pretty(&value)?;
            std::fs::write(&out, text)?;
            println!("wrote {}", out.display());
            Ok(())
        }
        Command::Preset { cmd } => run_preset(cmd),
        Command::Ir { cmd } => run_ir(cmd),
    }
}

fn run_preset(cmd: PresetCmd) -> Result<()> {
    match cmd {
        PresetCmd::Show { slot, port } => {
            let mut m = midi::connect(&port)?;
            let payload = preset::read_preset(&mut m, slot)?;
            print!("{}", preset::summary(&payload));
            println!("raw        {}", protocol::hex(&payload));
            Ok(())
        }
        PresetCmd::Apply {
            slot,
            commit,
            yes,
            port,
        } => {
            let mut m = midi::connect(&port)?;
            let payload = preset::read_preset(&mut m, slot)?;
            println!("source slot {}: {}", slot, preset::name_of(&payload));
            print!("{}", preset::summary(&payload));
            let frames = preset::frames_for_payload(&payload)?;
            println!("replay frames: {}", frames.len());
            for f in frames.iter().take(12) {
                println!("  {}", preset::describe_frame(f));
            }
            if frames.len() > 12 {
                println!("  ... and {} more", frames.len() - 12);
            }
            if !yes {
                println!("\ndry run: nothing sent. Re-run with --yes to apply to the live buffer.");
                return Ok(());
            }
            let sent = preset::apply(&mut m, &payload)?;
            println!("\napplied {} frames to the live buffer", sent);
            if let Some(target) = commit {
                preset::commit(&mut m, target)?;
                println!("committed live buffer to slot {}", target);
            }
            match preset::read_current(&mut m) {
                Ok(cur) => {
                    println!("\nlive buffer now:");
                    print!("{}", preset::summary(&cur));
                }
                Err(e) => println!("(could not read live buffer back: {e})"),
            }
            Ok(())
        }
        PresetCmd::Commit { slot, yes, port } => {
            let mut m = midi::connect(&port)?;
            let frame = protocol::sysex_pro(protocol::Msg::SpecCmd as u8, protocol::Dir::Set as u8, &[0x30, slot]);
            println!("commit slot {} with {}", slot, protocol::hex(&frame));
            if !yes {
                println!("dry run: nothing sent. Re-run with --yes to write flash.");
                return Ok(());
            }
            preset::commit(&mut m, slot)?;
            println!("committed live buffer to slot {}", slot);
            Ok(())
        }
        PresetCmd::Rename {
            slot,
            name,
            yes,
            port,
        } => {
            let mut m = midi::connect(&port)?;
            println!("rename slot {} -> {:?} (full 0x0B SET, includes payload)", slot, name);
            if !yes {
                println!("dry run: nothing sent. Re-run with --yes to send.");
                return Ok(());
            }
            preset::rename(&mut m, slot, &name)?;
            std::thread::sleep(Duration::from_millis(300));
            match preset::read_preset(&mut m, slot) {
                Ok(p) => println!("slot {} now: {:?}", slot, preset::name_of(&p)),
                Err(e) => println!("(could not read slot back: {e})"),
            }
            Ok(())
        }
        PresetCmd::Export { slot, out, port } => {
            let mut m = midi::connect(&port)?;
            let payload = preset::read_preset(&mut m, slot)?;
            let value = serde_json::json!({
                "slot": slot,
                "name": preset::name_of(&payload),
                "payload_hex": protocol::hex(&payload),
            });
            std::fs::write(&out, serde_json::to_string_pretty(&value)?)?;
            println!("wrote {}", out.display());
            Ok(())
        }
        PresetCmd::Backup { out, port } => {
            let mut m = midi::connect(&port)?;
            let mut presets = Vec::new();
            for slot in 0..7u8 {
                let payload = preset::read_preset(&mut m, slot)?;
                presets.push(serde_json::json!({
                    "slot": slot,
                    "name": preset::name_of(&payload),
                    "payload_hex": protocol::hex(&payload),
                }));
            }
            let value = serde_json::json!({
                "device": "NUX Mighty Plug Pro (NMP-03)",
                "presets": presets,
            });
            std::fs::write(&out, serde_json::to_string_pretty(&value)?)?;
            println!("wrote {} ({} presets)", out.display(), 7);
            Ok(())
        }
        PresetCmd::Restore {
            file,
            slot,
            commit,
            live,
            yes,
            port,
        } => {
            let text = std::fs::read_to_string(&file)
                .with_context(|| format!("read {}", file.display()))?;
            let value: serde_json::Value = serde_json::from_str(&text)?;
            let (payload, target) = preset::load_restore(&value, slot)?;
            let mut m = midi::connect(&port)?;
            println!("restore {} -> slot {}", file.display(), target);
            print!("{}", preset::summary(&payload));
            if live {
                let frames = preset::frames_for_payload(&payload)?;
                println!("live replay frames: {}", frames.len());
                if !yes {
                    println!("dry run: nothing sent. Re-run with --yes to apply.");
                    return Ok(());
                }
                let n = preset::apply(&mut m, &payload)?;
                println!("applied {} frames to the live buffer", n);
                if commit {
                    preset::commit(&mut m, target)?;
                    println!("committed live buffer to slot {}", target);
                }
            } else {
                println!("full 0x0B SET to slot {} (includes name)", target);
                if !yes {
                    println!("dry run: nothing sent. Re-run with --yes to write the slot.");
                    return Ok(());
                }
                preset::write_full(&mut m, target, &payload)?;
                println!("wrote slot {}", target);
            }
            match preset::read_preset(&mut m, target) {
                Ok(p) => println!("slot {} now: {:?}", target, preset::name_of(&p)),
                Err(e) => println!("(could not read slot back: {e})"),
            }
            Ok(())
        }
        PresetCmd::Current { port } => {
            let mut m = midi::connect(&port)?;
            let payload = preset::read_current(&mut m)?;
            print!("{}", preset::summary(&payload));
            println!("raw        {}", protocol::hex(&payload));
            Ok(())
        }
        PresetCmd::Select { slot, yes, port } => {
            if slot > 6 {
                anyhow::bail!("slot {} out of range (0-6)", slot);
            }
            let frame = vec![0xC0, slot];
            println!("select slot {} with {}", slot, protocol::hex(&frame));
            if !yes {
                println!("dry run: nothing sent. Re-run with --yes to switch.");
                return Ok(());
            }
            let mut m = midi::connect(&port)?;
            m.send(&frame)?;
            println!("selected slot {}", slot);
            Ok(())
        }
        PresetCmd::Cc {
            cc,
            value,
            yes,
            port,
        } => {
            let frame = preset::cc(cc, value);
            println!("send {} (live buffer only)", preset::describe_frame(&frame));
            if !yes {
                println!("dry run: nothing sent. Re-run with --yes to send.");
                return Ok(());
            }
            let mut m = midi::connect(&port)?;
            m.send(&frame)?;
            std::thread::sleep(Duration::from_millis(250));
            if let Ok(cur) = preset::read_current(&mut m) {
                println!("live payload: {}", protocol::hex(&cur));
            }
            Ok(())
        }
        PresetCmd::Raw {
            slot,
            name,
            yes,
            port,
        } => {
            let mut m = midi::connect(&port)?;
            let mut payload = preset::read_preset(&mut m, slot)?;
            if let Some(name) = &name {
                let mut bytes = name.as_bytes().to_vec();
                bytes.truncate(preset::NAME_LEN);
                bytes.resize(preset::NAME_LEN, 0);
                payload[preset::NAME_OFF..preset::NAME_OFF + preset::NAME_LEN].copy_from_slice(&bytes);
            }
            let mut data = vec![slot];
            data.extend_from_slice(&payload);
            let frame = protocol::sysex_pro(protocol::Msg::Preset as u8, protocol::Dir::Set as u8, &data);
            println!("0x0B SET slot {} ({} bytes)", slot, frame.len());
            println!("frame {}", protocol::hex(&frame[..frame.len().min(32)]));
            if !yes {
                println!("dry run: nothing sent. Re-run with --yes to send the full payload.");
                return Ok(());
            }
            m.drain();
            m.send(&frame)?;
            std::thread::sleep(Duration::from_millis(700));
            println!("slot {} now: {:?}", slot, preset::name_of(&preset::read_preset(&mut m, slot)?));
            Ok(())
        }
    }
}

fn run_ir(cmd: IrCmd) -> Result<()> {
    match cmd {
        IrCmd::Info { file } => {
            println!("{}", ir::info(&file)?);
            Ok(())
        }
        IrCmd::Convert {
            file,
            out,
            reverse,
            samples,
        } => {
            let out = out.unwrap_or_else(|| file.with_extension("nux.wav"));
            ir::convert(&file, &out, reverse, samples)?;
            println!("wrote {}", out.display());
            println!("wrote {}", out.with_extension("f32").display());
            Ok(())
        }
        IrCmd::Upload {
            file,
            slot,
            yes,
            port,
        } => {
            let samples = ir::load_mono_48k(&file, ir::IR_SAMPLES)?;
            let rms = (samples.iter().map(|s| s * s).sum::<f32>() / samples.len() as f32).sqrt();
            println!(
                "upload {} -> IR slot {} (1-based {}), {} samples, RMS {:.4}",
                file.display(),
                slot,
                slot + 1,
                samples.len(),
                rms
            );
            println!("WARNING: this permanently overwrites the slot; the device has no IR read-back.");
            if !yes {
                println!(
                    "dry run: would send {} CABDATA chunks of 205 bytes. Re-run with --yes to upload.",
                    ir::IR_SAMPLES / ir::CHUNK_SAMPLES
                );
                return Ok(());
            }
            let mut m = midi::connect(&port)?;
            let chunks = ir::upload(&mut m, slot, &samples, false)?;
            println!("uploaded {} chunks", chunks);
            if let Ok(names) = preset::read_ir_names(&mut m, slot, 1) {
                if let Some((_, data)) = names.first() {
                    let name = preset::decode_ir_name(data);
                    println!(
                        "slot {} name now: {:?}",
                        slot,
                        name.as_deref().unwrap_or("<undecoded>")
                    );
                }
            }
            Ok(())
        }
        IrCmd::Slots { port } => {
            let mut m = midi::connect(&port)?;
            let names = preset::read_ir_names(&mut m, 34, 20)?;
            for (index, data) in names {
                let decoded = preset::decode_ir_name(&data);
                // The reply ends [.., has_ir, 0x77]; the reference app's
                // index assumes one extra leading byte.
                let has_ir = data.len() >= 2 && data[data.len() - 2] != 0;
                println!(
                    "IR {:>2} (1-based {:>2})  has_ir={}  name={}  raw={}",
                    index,
                    index + 1,
                    has_ir,
                    decoded.as_deref().unwrap_or("<undecoded>"),
                    protocol::hex(&data)
                );
            }
            Ok(())
        }
        IrCmd::Read { slot, dir, port } => {
            let mut m = midi::connect(&port)?;
            m.drain();
            let frame = protocol::sysex_pro(protocol::Msg::CabData as u8, dir, &[slot]);
            println!("request {}", protocol::hex(&frame));
            m.send(&frame)?;
            let deadline = Instant::now() + Duration::from_secs(2);
            let mut count = 0;
            while Instant::now() < deadline {
                match m.rx.recv_timeout(Duration::from_millis(150)) {
                    Ok(msg) => {
                        count += 1;
                        println!(
                            "IN len={} {}",
                            msg.len(),
                            protocol::hex(&msg[..msg.len().min(48)])
                        );
                    }
                    Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
                    Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
                }
            }
            println!("{} message(s)", count);
            Ok(())
        }
    }
}

struct Log {
    start: Instant,
    file: Option<BufWriter<File>>,
}

impl Log {
    fn new(path: Option<PathBuf>) -> Result<Self> {
        let file = match path {
            Some(p) => Some(BufWriter::new(
                File::create(&p).with_context(|| format!("create {}", p.display()))?,
            )),
            None => None,
        };
        Ok(Self {
            start: Instant::now(),
            file,
        })
    }

    fn write(&mut self, dir: &str, bytes: &[u8], desc: &str) -> Result<()> {
        if let Some(f) = self.file.as_mut() {
            let line = serde_json::json!({
                "t_ms": self.start.elapsed().as_millis() as u64,
                "dir": dir,
                "hex": protocol::hex(bytes),
                "desc": desc,
            });
            writeln!(f, "{}", line)?;
            f.flush()?;
        }
        Ok(())
    }
}

fn run_monitor(port: &str, seconds: u64, out: Option<PathBuf>) -> Result<()> {
    let mut m = midi::connect(port)?;
    println!("input : {}", m.input_name);
    println!("output: {}", m.output_name);
    println!("listening for {}s (no messages sent)\n", seconds);
    let mut log = Log::new(out)?;
    let deadline = Instant::now() + Duration::from_secs(seconds);
    let mut count = 0usize;
    while Instant::now() < deadline {
        match m.rx.recv_timeout(Duration::from_millis(200)) {
            Ok(msg) => {
                let desc = protocol::describe(&msg);
                println!("IN  {}", desc);
                log.write("in", &msg, &desc)?;
                count += 1;
            }
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
        }
    }
    // Keep the connections alive until the loop ends.
    let _ = &mut m.input;
    println!("\n{} message(s) logged", count);
    Ok(())
}

fn run_probe(port: &str, seconds: u64, delay_ms: u64, out: Option<PathBuf>) -> Result<()> {
    let mut m = midi::connect(port)?;
    println!("input : {}", m.input_name);
    println!("output: {}", m.output_name);
    println!("read-only probe; sending {} request(s)\n", protocol::probe_requests().len());
    let mut log = Log::new(out)?;
    let mut sent = 0usize;
    let mut received = 0usize;

    for (name, frame) in protocol::probe_requests() {
        let desc = format!("request: {}", name);
        println!("OUT {}", desc);
        println!("    {}", protocol::hex(&frame));
        m.send(&frame)?;
        log.write("out", &frame, &desc)?;
        sent += 1;
        std::thread::sleep(Duration::from_millis(delay_ms));
    }

    println!("\ncollecting replies for {}s...\n", seconds);
    let deadline = Instant::now() + Duration::from_secs(seconds);
    while Instant::now() < deadline {
        match m.rx.recv_timeout(Duration::from_millis(200)) {
            Ok(msg) => {
                let desc = protocol::describe(&msg);
                println!("IN  {}", desc);
                log.write("in", &msg, &desc)?;
                received += 1;
            }
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
        }
    }

    let _ = &mut m.input;
    println!("\nsent {} request(s), received {} message(s)", sent, received);
    if received == 0 {
        println!(
            "No replies. Check that the MPP is powered on, not in DFU mode, and that its\n\
             USB MIDI port name contains {:?}. Try `nux-mpp ports`.",
            port
        );
    }
    Ok(())
}
