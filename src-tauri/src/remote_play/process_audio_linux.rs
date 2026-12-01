//! RPCS3 shares no PCM with OpenRetro. On Windows its process sound is taken
//! by process loopback (process_audio.rs). On Linux, while phones or Party
//! guests may listen, OpenRetro starts RPCS3 on a sound output of its own
//! (`GameSink`, a PulseAudio null sink, also served by PipeWire's pulse
//! server) that plays on to the PC's speakers through a loopback, and records
//! only that output. Calls, notifications and other apps never reach it.
use axum::body::Bytes;
use std::{
    io::Read,
    process::{Child, Command, Stdio},
    sync::mpsc,
};

const RATE: u32 = 48_000;
const FRAME_BYTES: usize = 4;
/// The sink's name, also what RPCS3 gets as PULSE_SINK. One game runs at a time.
pub const SINK: &str = "openretro_game";

fn pactl(args: &[&str]) -> Option<String> {
    let output = Command::new("pactl").args(args).stderr(Stdio::null()).output().ok()?;
    output.status.success().then(|| String::from_utf8_lossy(&output.stdout).trim().to_string())
}

/// The game's own output for one session; removed when this drops.
pub struct GameSink {
    modules: Vec<String>,
}

impl GameSink {
    /// Creates the output and its loopback to the PC's speakers. None when the
    /// desktop has no PulseAudio-compatible server or pactl.
    pub fn create() -> Option<Self> {
        let sink = pactl(&[
            "load-module",
            "module-null-sink",
            &format!("sink_name={SINK}"),
            "sink_properties=device.description=OpenRetro",
            &format!("rate={RATE}"),
            "channels=2",
        ])?;
        let mut guard = Self { modules: vec![sink] };
        match pactl(&[
            "load-module",
            "module-loopback",
            &format!("source={SINK}.monitor"),
            "latency_msec=30",
        ]) {
            Some(loopback) => guard.modules.push(loopback),
            // Without it the PC would play in silence: better not to route at all.
            None => return None,
        }
        Some(guard)
    }
}

impl Drop for GameSink {
    fn drop(&mut self) {
        for module in self.modules.iter().rev() {
            let _ = pactl(&["unload-module", module]);
        }
    }
}

pub struct ProcessAudio {
    recorder: Child,
    chunks: mpsc::Receiver<Vec<u8>>,
    /// Bytes of a frame split between two reads.
    pending: Vec<u8>,
}

impl ProcessAudio {
    /// Records the game's output. `pid` is RPCS3's, which plays into it.
    pub fn start(_pid: u32) -> Result<Self, String> {
        if pactl(&["list", "short", "sinks"]).is_none_or(|sinks| !sinks.contains(SINK)) {
            return Err("RPCS3 was started without OpenRetro's sound output".into());
        }
        let mut recorder = Command::new("parec")
            .args([
                &format!("--device={SINK}.monitor"),
                "--raw",
                "--format=s16le",
                &format!("--rate={RATE}"),
                "--channels=2",
                "--latency-msec=20",
            ])
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("parec is unavailable: {e}"))?;
        let mut stdout = recorder.stdout.take().ok_or("parec has no output")?;
        let (sender, chunks) = mpsc::channel();
        std::thread::spawn(move || {
            let mut buffer = vec![0u8; 3840];
            while let Ok(count) = stdout.read(&mut buffer) {
                if count == 0 || sender.send(buffer[..count].to_vec()).is_err() {
                    break;
                }
            }
        });
        Ok(Self { recorder, chunks, pending: Vec::new() })
    }

    /// What the game played since the last read, as one sound packet in the
    /// runtime's format (tag, rate, interleaved stereo i16), or None.
    pub fn read(&mut self) -> Result<Option<Bytes>, String> {
        let mut packet = vec![super::audio::AUDIO];
        packet.extend_from_slice(&RATE.to_le_bytes());
        packet.append(&mut self.pending);
        loop {
            match self.chunks.try_recv() {
                Ok(chunk) => packet.extend_from_slice(&chunk),
                Err(mpsc::TryRecvError::Empty) => break,
                Err(mpsc::TryRecvError::Disconnected) => return Err("parec stopped".into()),
            }
        }
        // Whole frames only; a split frame waits for the next read.
        let whole = 5 + (packet.len() - 5) / FRAME_BYTES * FRAME_BYTES;
        self.pending = packet.split_off(whole);
        Ok((packet.len() > 5).then(|| Bytes::from(packet)))
    }
}

impl Drop for ProcessAudio {
    fn drop(&mut self) {
        let _ = self.recorder.kill();
        let _ = self.recorder.wait();
    }
}
