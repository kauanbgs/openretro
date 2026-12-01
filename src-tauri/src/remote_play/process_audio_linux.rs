//! RPCS3 shares no PCM with OpenRetro. Windows captures its process sound by
//! process loopback (process_audio.rs); Linux has no portable equivalent yet,
//! so a phone watching a PS3 game gets the picture without sound.
use axum::body::Bytes;

pub struct ProcessAudio;

impl ProcessAudio {
    pub fn start(_pid: u32) -> Result<Self, &'static str> {
        Err("PS3 game sound is not captured on Linux yet")
    }
    pub fn read(&mut self) -> Result<Option<Bytes>, &'static str> {
        Ok(None)
    }
}
