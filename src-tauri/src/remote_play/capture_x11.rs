//! Linux counterpart of capture.rs: copies OpenRetro's window (or the game
//! embedded in it) through X11 and streams it while the runtime shares no
//! frames: OpenRetro's own screens between games, and RPCS3.
use std::{
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        Arc,
    },
    time::{Duration, Instant},
};

const MAX_WIDTH: u32 = 960;
const MAX_HEIGHT: u32 = 540;
const QUALITY: u8 = 72;
/// GetImage copies the whole window each time; 30 frames a second keeps it
/// to a few percent of a core.
const FRAME_INTERVAL: Duration = Duration::from_millis(33);

fn fit(width: u32, height: u32, party: bool) -> (u32, u32) {
    let (max_width, max_height) = if party {
        super::video::encoder_limit()
    } else {
        (MAX_WIDTH, MAX_HEIGHT)
    };
    let scale = (max_width as f64 / width as f64)
        .min(max_height as f64 / height as f64)
        .min(1.0);
    (
        ((width as f64 * scale).round() as u32).max(1),
        ((height as f64 * scale).round() as u32).max(1),
    )
}

/// Nearest-neighbour samples of a B, G, R, X frame, written as R, G, B (and
/// X when `channels` is 4).
fn downscale(bgrx: &[u8], (width, height): (u32, u32), (w, h): (u32, u32), channels: usize, out: &mut Vec<u8>) {
    out.reserve(w as usize * h as usize * channels);
    let pitch = width as usize * 4;
    for y in 0..h {
        let row = (y as u64 * height as u64 / h as u64) as usize * pitch;
        for x in 0..w {
            let at = row + (x as u64 * width as u64 / w as u64) as usize * 4;
            out.extend_from_slice(&[bgrx[at + 2], bgrx[at + 1], bgrx[at]]);
            if channels == 4 {
                out.push(255);
            }
        }
    }
}

pub struct VideoCapture(Arc<AtomicBool>);

impl VideoCapture {
    pub fn start(app: tauri::AppHandle, frames: super::video::Video, shared: Arc<AtomicU64>) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let flag = stop.clone();
        std::thread::spawn(move || {
            let (mut screen, mut rgb) = (Vec::new(), Vec::new());
            while !flag.load(Ordering::Acquire) {
                let started = Instant::now();
                let gap = frames.encoder_gap().unwrap_or(FRAME_INTERVAL).max(FRAME_INTERVAL);
                // The runtime's own frames take over as soon as they arrive.
                let quiet = super::frames::now_ms().saturating_sub(shared.load(Ordering::Acquire)) >= 500;
                if frames.receiver_count() > 0 && quiet {
                    if let Some((width, height)) = crate::in_game::capture_screen(&app, &mut screen) {
                        let (w, h) = fit(width, height, frames.encoder_active());
                        let sent = if frames.takes_raw(w, h) {
                            let mut packet = super::video::raw_packet(super::video::RGBX, w, h);
                            downscale(&screen, (width, height), (w, h), 4, &mut packet);
                            frames.publish_packet(packet, QUALITY)
                        } else {
                            rgb.clear();
                            downscale(&screen, (width, height), (w, h), 3, &mut rgb);
                            frames.publish(&rgb, w, h, QUALITY)
                        };
                        if let Err(e) = sent {
                            log::warn!("Phone play screen frame dropped: {e}");
                        }
                    }
                }
                std::thread::sleep(gap.saturating_sub(started.elapsed()));
            }
        });
        Self(stop)
    }
}

impl Drop for VideoCapture {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Release);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn downscale_swaps_bgrx_to_rgb() {
        let frame = [1, 2, 3, 0, 4, 5, 6, 0];
        let mut out = Vec::new();
        downscale(&frame, (2, 1), (2, 1), 3, &mut out);
        assert_eq!(out, [3, 2, 1, 6, 5, 4]);
        out.clear();
        downscale(&frame, (2, 1), (1, 1), 4, &mut out);
        assert_eq!(out, [3, 2, 1, 255]);
        assert_eq!(fit(1920, 1080, false), (960, 540));
    }
}
