//! Frames from the game window via Windows Graphics Capture, cropped to the
//! item panel. The same API OBS uses: no input, no hooks, no memory.

use crate::layout::Rect;
use crate::profile::GameProfile;
use image::RgbaImage;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use thiserror::Error;
use windows_capture::{
    capture::{Context, GraphicsCaptureApiHandler},
    frame::Frame,
    graphics_capture_api::InternalCaptureControl,
    settings::{
        ColorFormat, CursorCaptureSettings, DirtyRegionSettings, DrawBorderSettings,
        MinimumUpdateIntervalSettings, SecondaryWindowSettings, Settings,
    },
    window::Window,
};

const STOP_POLL: Duration = Duration::from_millis(50);

#[derive(Debug, Error)]
pub enum CaptureError {
    #[error("game window not found (looking for a title containing {0:?})")]
    WindowNotFound(&'static str),
    #[error("game window is {0}x{1}; v1 supports {2}x{3} borderless only")]
    UnsupportedSize(i32, i32, i32, i32),
    #[error("capture failed: {0}")]
    Failed(String),
}

/// Receives one panel crop per sample.
pub type PanelSink = Box<dyn FnMut(RgbaImage) + Send>;

struct Flags {
    stop: Arc<AtomicBool>,
    panel: Rect,
    on_panel: PanelSink,
}

struct Handler {
    stop: Arc<AtomicBool>,
    panel: Rect,
    on_panel: PanelSink,
    scratch: Vec<u8>,
    warned_size: bool,
}

impl GraphicsCaptureApiHandler for Handler {
    type Flags = Flags;
    type Error = Box<dyn std::error::Error + Send + Sync>;

    fn new(ctx: Context<Self::Flags>) -> Result<Self, Self::Error> {
        Ok(Self {
            stop: ctx.flags.stop,
            panel: ctx.flags.panel,
            on_panel: ctx.flags.on_panel,
            scratch: Vec::new(),
            warned_size: false,
        })
    }

    fn on_frame_arrived(
        &mut self,
        frame: &mut Frame<'_>,
        control: InternalCaptureControl,
    ) -> Result<(), Self::Error> {
        if self.stop.load(Ordering::Relaxed) {
            control.stop();
            return Ok(());
        }
        let p = self.panel;
        if frame.width() < p.x + p.w || frame.height() < p.y + p.h {
            if !self.warned_size {
                log::warn!(
                    "frame is {}x{}, smaller than the panel needs; has the game been resized?",
                    frame.width(),
                    frame.height()
                );
                self.warned_size = true;
            }
            return Ok(());
        }
        let panel = {
            let fb = frame.buffer_crop(p.x, p.y, p.x + p.w, p.y + p.h)?;
            let bytes = fb.as_nopadding_buffer(&mut self.scratch);
            RgbaImage::from_raw(p.w, p.h, bytes.to_vec())
        };
        match panel {
            Some(img) => (self.on_panel)(img),
            None => log::error!("panel buffer had the wrong length"),
        }
        Ok(())
    }

    fn on_closed(&mut self) -> Result<(), Self::Error> {
        log::info!("game window closed");
        Ok(())
    }
}

/// Blocks until `stop` is set or the game window closes. Every sample of the
/// panel region (at most one per `interval`) goes to `on_panel`.
///
/// The capture runs on its own thread and is halted through
/// `CaptureControl::stop`, so a stop request takes effect within one poll
/// even if the game has stopped delivering frames.
pub fn run_capture(
    profile: &GameProfile,
    stop: Arc<AtomicBool>,
    interval: Duration,
    on_panel: PanelSink,
) -> Result<(), CaptureError> {
    let window = Window::from_contains_name(profile.window_title)
        .map_err(|_| CaptureError::WindowNotFound(profile.window_title))?;
    let failed = |e: windows_capture::window::Error| CaptureError::Failed(e.to_string());
    let size = (window.width().map_err(failed)?, window.height().map_err(failed)?);
    let want = profile.supported_size;
    if size != want {
        return Err(CaptureError::UnsupportedSize(size.0, size.1, want.0, want.1));
    }
    log::info!("capturing {:?} ({}x{})", window.title().unwrap_or_default(), size.0, size.1);
    let settings = Settings::new(
        window,
        CursorCaptureSettings::WithoutCursor,
        DrawBorderSettings::WithoutBorder,
        SecondaryWindowSettings::Default,
        MinimumUpdateIntervalSettings::Custom(interval),
        DirtyRegionSettings::Default,
        ColorFormat::Rgba8,
        Flags { stop: Arc::clone(&stop), panel: profile.panel, on_panel },
    );
    let control = Handler::start_free_threaded(settings)
        .map_err(|e| CaptureError::Failed(format!("{e:?}")))?;
    while !stop.load(Ordering::Relaxed) && !control.is_finished() {
        std::thread::sleep(STOP_POLL);
    }
    if control.is_finished() {
        // Window closed (or the capture thread failed); surface which.
        control.wait().map_err(|e| CaptureError::Failed(format!("{e:?}")))
    } else {
        control.stop().map_err(|e| CaptureError::Failed(format!("{e:?}")))
    }
}
