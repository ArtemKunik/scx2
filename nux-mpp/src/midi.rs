use anyhow::{bail, Context, Result};
use midir::{Ignore, MidiInput, MidiInputConnection, MidiOutput, MidiOutputConnection};
use std::sync::mpsc::{self, Receiver};

pub struct Midi {
    pub input: MidiInputConnection<()>,
    pub output: MidiOutputConnection,
    pub rx: Receiver<Vec<u8>>,
    pub input_name: String,
    pub output_name: String,
}

pub fn list_ports() -> Result<()> {
    let input = MidiInput::new("nux-mpp-ports")?;
    let output = MidiOutput::new("nux-mpp-ports")?;
    println!("MIDI inputs:");
    for (i, port) in input.ports().iter().enumerate() {
        println!("  [{}] {}", i, input.port_name(port).unwrap_or_default());
    }
    println!("MIDI outputs:");
    for (i, port) in output.ports().iter().enumerate() {
        println!("  [{}] {}", i, output.port_name(port).unwrap_or_default());
    }
    Ok(())
}

pub fn connect(port_substr: &str) -> Result<Midi> {
    let needle = port_substr.to_ascii_lowercase();
    let mut input = MidiInput::new("nux-mpp-read")?;
    input.ignore(Ignore::Time | Ignore::ActiveSense); // do not ignore SysEx
    let output = MidiOutput::new("nux-mpp-write")?;

    let in_port = input
        .ports()
        .into_iter()
        .find(|p| {
            input
                .port_name(p)
                .map(|n| n.to_ascii_lowercase().contains(&needle))
                .unwrap_or(false)
        })
        .with_context(|| format!("no MIDI input port matching {:?}", port_substr))?;
    let out_port = output
        .ports()
        .into_iter()
        .find(|p| {
            output
                .port_name(p)
                .map(|n| n.to_ascii_lowercase().contains(&needle))
                .unwrap_or(false)
        })
        .with_context(|| format!("no MIDI output port matching {:?}", port_substr))?;

    let input_name = input.port_name(&in_port)?;
    let output_name = output.port_name(&out_port)?;
    let (tx, rx) = mpsc::channel();
    let input_conn = input
        .connect(
            &in_port,
            "nux-mpp-read",
            move |_stamp, message, _| {
                let _ = tx.send(message.to_vec());
            },
            (),
        )
        .map_err(|e| anyhow::anyhow!("connect MIDI input: {e}"))?;
    let output_conn = output
        .connect(&out_port, "nux-mpp-write")
        .map_err(|e| anyhow::anyhow!("connect MIDI output: {e}"))?;

    Ok(Midi {
        input: input_conn,
        output: output_conn,
        rx,
        input_name,
        output_name,
    })
}

impl Midi {
    pub fn drain(&mut self) {
        while self.rx.try_recv().is_ok() {}
    }

    pub fn send(&mut self, bytes: &[u8]) -> Result<()> {
        if bytes.is_empty() {
            bail!("refusing to send an empty MIDI message");
        }
        self.output.send(bytes).context("send MIDI message")
    }
}
