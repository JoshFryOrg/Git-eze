//! macOS: AVFoundation, part of macOS itself. An `AVPlayer` decodes with the codecs macOS has
//! and plays the sound; an `AVPlayerItemVideoOutput` hands over each new picture as a BGRA
//! pixel buffer. AVFoundation's player belongs to the main thread, so the player's thread asks
//! the main queue to run each call (`exec_sync`); the UI never waits on the player's thread, so
//! the two cannot block each other.

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use dispatch2::DispatchQueue;
use objc2::rc::{Retained, autoreleasepool};
use objc2::runtime::AnyObject;
use objc2::{AnyThread as _, MainThreadMarker};
use objc2_av_foundation::{AVPlayer, AVPlayerItemStatus, AVPlayerItemVideoOutput};
use objc2_core_foundation::CFString;
use objc2_core_media::CMTime;
use objc2_core_video::{
    CVPixelBufferGetBaseAddress, CVPixelBufferGetBytesPerRow, CVPixelBufferGetHeight,
    CVPixelBufferGetWidth, CVPixelBufferLockBaseAddress, CVPixelBufferLockFlags,
    CVPixelBufferUnlockBaseAddress, kCVPixelBufferPixelFormatTypeKey, kCVPixelFormatType_32BGRA,
};
use objc2_foundation::{NSDictionary, NSNumber, NSString, NSURL};

use super::{Backend, Frame};

/// The player and its picture output, touched only inside `on_main`.
struct Objects {
    player: Retained<AVPlayer>,
    output: Retained<AVPlayerItemVideoOutput>,
}

// SAFETY: `Objects` moves between threads only to be used on the main thread (`on_main`).
unsafe impl Send for Objects {}
// SAFETY: as above.
unsafe impl Sync for Objects {}

struct Av {
    objects: Arc<Objects>,
}

/// Runs `f` on the main thread and returns its answer. Never called from the main thread.
fn on_main<T: Send>(f: impl FnOnce(MainThreadMarker) -> T + Send) -> T {
    let mut out = None;
    DispatchQueue::main().exec_sync(|| {
        let mtm = MainThreadMarker::new().expect("the main queue runs on the main thread");
        out = Some(autoreleasepool(|_| f(mtm)));
    });
    out.expect("the main queue ran the call")
}

pub(super) fn open(path: &Path) -> Result<Box<dyn Backend>, String> {
    let abs = std::path::absolute(path).map_err(|e| e.to_string())?;
    let text = abs.to_string_lossy().into_owned();
    let objects = on_main(move |mtm| {
        // SAFETY: AVFoundation's classes are used as their headers declare, on the main
        // thread; the dictionary's key is CoreVideo's CFString, toll-free bridged to NSString.
        unsafe {
            let url = NSURL::fileURLWithPath(&NSString::from_str(&text));
            let player = AVPlayer::playerWithURL(&url, mtm);
            let item = player.currentItem()?;
            let key: &NSString =
                &*(kCVPixelBufferPixelFormatTypeKey as *const CFString).cast::<NSString>();
            let format = NSNumber::new_u32(kCVPixelFormatType_32BGRA);
            let attrs: Retained<NSDictionary<NSString, AnyObject>> =
                NSDictionary::from_slices(&[key], &[&*format as &AnyObject]);
            let output = AVPlayerItemVideoOutput::initWithPixelBufferAttributes(
                AVPlayerItemVideoOutput::alloc(),
                Some(&attrs),
            );
            item.addOutput(&output);
            Some(Objects { player, output })
        }
    })
    .ok_or("macOS could not open this video")?;
    Ok(Box::new(Av {
        objects: Arc::new(objects),
    }))
}

fn seconds(t: CMTime) -> Option<Duration> {
    // SAFETY: a plain value conversion.
    let s = unsafe { t.seconds() };
    (s.is_finite() && s >= 0.).then(|| Duration::from_secs_f64(s))
}

impl Av {
    /// Runs `f` with the objects on the main thread.
    fn with<T: Send>(&self, f: impl FnOnce(&Objects) -> T + Send) -> T {
        let o = self.objects.clone();
        on_main(move |_| f(&o))
    }
}

impl Backend for Av {
    fn play(&mut self) {
        // SAFETY: on the main thread, with live objects (`with`).
        self.with(|o| unsafe { o.player.play() });
    }

    fn pause(&mut self) {
        // SAFETY: as above.
        self.with(|o| unsafe { o.player.pause() });
    }

    fn seek(&mut self, to: Duration) {
        // SAFETY: as above.
        self.with(move |o| unsafe {
            o.player
                .seekToTime(CMTime::with_seconds(to.as_secs_f64(), 600))
        });
    }

    fn set_muted(&mut self, muted: bool) {
        // SAFETY: as above.
        self.with(move |o| unsafe { o.player.setMuted(muted) });
    }

    fn position(&mut self) -> Duration {
        // SAFETY: as above.
        self.with(|o| seconds(unsafe { o.player.currentTime() }))
            .unwrap_or_default()
    }

    fn duration(&mut self) -> Option<Duration> {
        // SAFETY: as above.
        self.with(|o| {
            unsafe { o.player.currentItem() }.and_then(|i| seconds(unsafe { i.duration() }))
        })
    }

    fn ended(&mut self) -> bool {
        match self.duration() {
            Some(d) => self.position() >= d,
            None => false,
        }
    }

    fn error(&mut self) -> Option<String> {
        // SAFETY: as above.
        self.with(|o| unsafe {
            let item = o.player.currentItem()?;
            (item.status() == AVPlayerItemStatus::Failed).then(|| {
                item.error()
                    .map(|e| e.localizedDescription().to_string())
                    .unwrap_or_else(|| "macOS could not play this video".into())
            })
        })
    }

    fn frame(&mut self) -> Option<Frame> {
        // SAFETY: as above; the pixel buffer is locked for reading while its rows are copied.
        self.with(|o| unsafe {
            let item = o.player.currentItem()?;
            let now = item.currentTime();
            if !o.output.hasNewPixelBufferForItemTime(now) {
                return None;
            }
            let pb = o
                .output
                .copyPixelBufferForItemTime_itemTimeForDisplay(now, std::ptr::null_mut())?;
            CVPixelBufferLockBaseAddress(&pb, CVPixelBufferLockFlags::ReadOnly);
            let (w, h) = (CVPixelBufferGetWidth(&pb), CVPixelBufferGetHeight(&pb));
            let stride = CVPixelBufferGetBytesPerRow(&pb);
            let base = CVPixelBufferGetBaseAddress(&pb) as *const u8;
            let f = (!base.is_null()).then(|| {
                let data = std::slice::from_raw_parts(base, stride * h);
                Frame::from_rows(w as u32, h as u32, stride, data)
            });
            CVPixelBufferUnlockBaseAddress(&pb, CVPixelBufferLockFlags::ReadOnly);
            f.flatten()
        })
    }
}

impl Drop for Av {
    fn drop(&mut self) {
        // SAFETY: as above; stops the sound before the player goes.
        self.with(|o| unsafe { o.player.pause() });
    }
}
