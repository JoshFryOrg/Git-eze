//! Windows: Media Foundation's Media Engine, part of Windows itself, in frame-server mode (no
//! window of its own). It decodes with the codecs Windows has and plays the sound; each new
//! picture is copied into a WIC bitmap and read out as BGRA.

use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_WICPixelFormat32bppBGRA, IWICBitmap, IWICImagingFactory,
    WICBitmapCacheOnLoad,
};
use windows::Win32::Media::MediaFoundation::{
    CLSID_MFMediaEngineClassFactory, IMFAttributes, IMFMediaEngine, IMFMediaEngineClassFactory,
    IMFMediaEngineNotify, IMFMediaEngineNotify_Impl, MF_MEDIA_ENGINE_CALLBACK,
    MF_MEDIA_ENGINE_EVENT_ERROR, MF_MEDIA_ENGINE_VIDEO_OUTPUT_FORMAT, MF_VERSION,
    MFCreateAttributes, MFSTARTUP_FULL, MFShutdown, MFStartup,
};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize,
};
use windows::core::{BSTR, Interface, implement};

use super::{Backend, Frame};

/// Records the engine's error event; the engine calls it on its own threads.
#[implement(IMFMediaEngineNotify)]
struct Notify {
    failed: Arc<Mutex<bool>>,
}

impl IMFMediaEngineNotify_Impl for Notify_Impl {
    fn EventNotify(&self, event: u32, _param1: usize, _param2: u32) -> windows::core::Result<()> {
        if event == MF_MEDIA_ENGINE_EVENT_ERROR.0 as u32 {
            *self.failed.lock().expect("engine error flag") = true;
        }
        Ok(())
    }
}

struct MediaEngine {
    engine: IMFMediaEngine,
    wic: IWICImagingFactory,
    bitmap: Option<(u32, u32, IWICBitmap)>,
    failed: Arc<Mutex<bool>>,
    last: Option<i64>,
    /// Declared last, so it drops after every COM object above.
    _started: Started,
}

/// Media Foundation and COM started on this thread; stopped when dropped.
struct Started;

impl Drop for Started {
    fn drop(&mut self) {
        // SAFETY: pairs the `MFStartup` and `CoInitializeEx` that made this value.
        unsafe {
            let _ = MFShutdown();
            CoUninitialize();
        }
    }
}

pub(super) fn open(path: &Path) -> Result<Box<dyn Backend>, String> {
    let text = |e: windows::core::Error| e.message().to_string();
    // SAFETY: COM and Media Foundation are started for this thread before any call that needs
    // them, and stopped in `Drop` after the engine is shut down.
    unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED)
            .ok()
            .map_err(text)?;
        if let Err(e) = MFStartup(MF_VERSION, MFSTARTUP_FULL) {
            CoUninitialize();
            return Err(text(e));
        }
        let started = Started;
        let failed = Arc::new(Mutex::new(false));
        let notify: IMFMediaEngineNotify = Notify {
            failed: failed.clone(),
        }
        .into();
        let mut attrs: Option<IMFAttributes> = None;
        MFCreateAttributes(&mut attrs, 2).map_err(text)?;
        let attrs = attrs.ok_or("no attributes")?;
        attrs
            .SetUnknown(&MF_MEDIA_ENGINE_CALLBACK, &notify)
            .map_err(text)?;
        attrs
            .SetUINT32(
                &MF_MEDIA_ENGINE_VIDEO_OUTPUT_FORMAT,
                DXGI_FORMAT_B8G8R8A8_UNORM.0 as u32,
            )
            .map_err(text)?;
        let factory: IMFMediaEngineClassFactory =
            CoCreateInstance(&CLSID_MFMediaEngineClassFactory, None, CLSCTX_INPROC_SERVER)
                .map_err(text)?;
        let engine = factory.CreateInstance(0, &attrs).map_err(text)?;
        let wic: IWICImagingFactory =
            CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).map_err(text)?;
        engine
            .SetSource(&BSTR::from(path.to_string_lossy().as_ref()))
            .map_err(text)?;
        Ok(Box::new(MediaEngine {
            engine,
            wic,
            bitmap: None,
            failed,
            last: None,
            _started: started,
        }))
    }
}

impl Backend for MediaEngine {
    fn play(&mut self) {
        // SAFETY: the engine is alive and used only on this thread.
        let _ = unsafe { self.engine.Play() };
    }

    fn pause(&mut self) {
        // SAFETY: as above.
        let _ = unsafe { self.engine.Pause() };
    }

    fn seek(&mut self, to: Duration) {
        // SAFETY: as above.
        let _ = unsafe { self.engine.SetCurrentTime(to.as_secs_f64()) };
        self.last = None;
    }

    fn set_muted(&mut self, muted: bool) {
        // SAFETY: as above.
        let _ = unsafe { self.engine.SetMuted(muted) };
    }

    fn position(&mut self) -> Duration {
        // SAFETY: as above.
        secs(unsafe { self.engine.GetCurrentTime() }).unwrap_or_default()
    }

    fn duration(&mut self) -> Option<Duration> {
        // SAFETY: as above.
        secs(unsafe { self.engine.GetDuration() })
    }

    fn ended(&mut self) -> bool {
        // SAFETY: as above.
        unsafe { self.engine.IsEnded() }.as_bool()
    }

    fn error(&mut self) -> Option<String> {
        if !*self.failed.lock().expect("engine error flag") {
            return None;
        }
        // SAFETY: as above.
        let code = unsafe { self.engine.GetError() }
            .ok()
            .map(|e| unsafe { e.GetErrorCode() });
        Some(match code {
            Some(c) => format!("Windows could not play this video (Media Foundation error {c})"),
            None => "Windows could not play this video".into(),
        })
    }

    fn frame(&mut self) -> Option<Frame> {
        // SAFETY: the engine and WIC factory are alive and used only on this thread; the
        // bitmap is made at the video's size before the engine writes into it.
        unsafe {
            let pts = self.engine.OnVideoStreamTick().ok()?;
            if pts < 0 || self.last == Some(pts) {
                return None;
            }
            let (mut w, mut h) = (0u32, 0u32);
            self.engine
                .GetNativeVideoSize(Some(&mut w), Some(&mut h))
                .ok()?;
            if w == 0 || h == 0 {
                return None;
            }
            if self.bitmap.as_ref().is_none_or(|b| (b.0, b.1) != (w, h)) {
                let b = self
                    .wic
                    .CreateBitmap(w, h, &GUID_WICPixelFormat32bppBGRA, WICBitmapCacheOnLoad)
                    .ok()?;
                self.bitmap = Some((w, h, b));
            }
            let (_, _, bitmap) = self.bitmap.as_ref()?;
            let rect = RECT {
                left: 0,
                top: 0,
                right: w as i32,
                bottom: h as i32,
            };
            self.engine
                .TransferVideoFrame(
                    &bitmap.cast::<windows::core::IUnknown>().ok()?,
                    None,
                    &rect,
                    None,
                )
                .ok()?;
            self.last = Some(pts);
            let stride = w as usize * 4;
            let mut bgra = vec![0u8; stride * h as usize];
            bitmap
                .CopyPixels(std::ptr::null(), stride as u32, &mut bgra)
                .ok()?;
            // The engine leaves alpha unset; gpui would draw it see-through.
            for px in bgra.as_chunks_mut::<4>().0 {
                px[3] = 255;
            }
            Some(Frame {
                width: w,
                height: h,
                bgra,
            })
        }
    }
}

impl Drop for MediaEngine {
    fn drop(&mut self) {
        // SAFETY: the engine is alive; Media Foundation stops later, with `_started`.
        let _ = unsafe { self.engine.Shutdown() };
    }
}

/// Seconds from the engine (NaN or infinite until it knows) as a duration.
fn secs(s: f64) -> Option<Duration> {
    (s.is_finite() && s >= 0.).then(|| Duration::from_secs_f64(s))
}
