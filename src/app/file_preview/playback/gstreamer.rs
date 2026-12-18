//! Linux (and other Unix but macOS): GStreamer, the media framework desktop Linux ships. It is
//! loaded at run time (`libloading`), so the app starts on a system without it and only the
//! player says it is missing. `playbin` decodes with the plug-ins the system has and plays the
//! sound; pictures come out of an `appsink` as BGRA.

use std::ffi::{CString, c_char, c_int, c_void};
use std::path::Path;
use std::time::Duration;

use libloading::Library;

use super::{Backend, Frame};

type Ptr = *mut c_void;
const GST_STATE_NULL: c_int = 1;
const GST_STATE_PAUSED: c_int = 3;
const GST_STATE_PLAYING: c_int = 4;
const GST_FORMAT_TIME: c_int = 3;
/// `GST_SEEK_FLAG_FLUSH | GST_SEEK_FLAG_ACCURATE`.
const SEEK_FLAGS: c_int = 1 | 2;
const GST_MESSAGE_EOS: c_int = 1;
const GST_MESSAGE_ERROR: c_int = 2;
const GST_MAP_READ: c_int = 1;

/// `GstMapInfo`, as `gst/gstmemory.h` lays it out.
#[repr(C)]
struct MapInfo {
    memory: Ptr,
    flags: c_int,
    data: *mut u8,
    size: usize,
    maxsize: usize,
    user_data: [Ptr; 4],
    reserved: [Ptr; 4],
}

/// The GStreamer functions the player calls, looked up once.
struct Api {
    _gst: Library,
    _app: Library,
    _gobject: Library,
    factory_make: unsafe extern "C" fn(*const c_char, *const c_char) -> Ptr,
    object_ref: unsafe extern "C" fn(Ptr) -> Ptr,
    g_object_set: unsafe extern "C" fn(Ptr, *const c_char, ...),
    parse_launch: unsafe extern "C" fn(*const c_char, *mut Ptr) -> Ptr,
    set_state: unsafe extern "C" fn(Ptr, c_int) -> c_int,
    query_position: unsafe extern "C" fn(Ptr, c_int, *mut i64) -> c_int,
    query_duration: unsafe extern "C" fn(Ptr, c_int, *mut i64) -> c_int,
    seek_simple: unsafe extern "C" fn(Ptr, c_int, c_int, i64) -> c_int,
    get_bus: unsafe extern "C" fn(Ptr) -> Ptr,
    pop_filtered: unsafe extern "C" fn(Ptr, c_int) -> Ptr,
    object_unref: unsafe extern "C" fn(Ptr),
    mini_object_unref: unsafe extern "C" fn(Ptr),
    try_pull_sample: unsafe extern "C" fn(Ptr, u64) -> Ptr,
    sample_get_buffer: unsafe extern "C" fn(Ptr) -> Ptr,
    sample_get_caps: unsafe extern "C" fn(Ptr) -> Ptr,
    caps_get_structure: unsafe extern "C" fn(Ptr, u32) -> Ptr,
    structure_get_int: unsafe extern "C" fn(Ptr, *const c_char, *mut c_int) -> c_int,
    buffer_map: unsafe extern "C" fn(Ptr, *mut MapInfo, c_int) -> c_int,
    buffer_unmap: unsafe extern "C" fn(Ptr, *mut MapInfo),
    set_object_arg: unsafe extern "C" fn(Ptr, *const c_char, *const c_char),
}

impl Api {
    fn load() -> Result<Api, String> {
        // SAFETY: the libraries are GStreamer 1.x's own, and each symbol is given the
        // signature its header declares.
        unsafe {
            let gst = Library::new("libgstreamer-1.0.so.0").map_err(|_| missing())?;
            let app = Library::new("libgstapp-1.0.so.0").map_err(|_| missing())?;
            let gobject = Library::new("libgobject-2.0.so.0").map_err(|_| missing())?;
            let init: libloading::Symbol<
                unsafe extern "C" fn(*mut c_int, *mut c_void, *mut Ptr) -> c_int,
            > = gst.get(b"gst_init_check\0").map_err(|e| e.to_string())?;
            if init(
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            ) == 0
            {
                return Err(missing());
            }
            macro_rules! f {
                ($lib:expr, $name:literal) => {
                    *$lib
                        .get(concat!($name, "\0").as_bytes())
                        .map_err(|e| e.to_string())?
                };
            }
            Ok(Api {
                factory_make: f!(gst, "gst_element_factory_make"),
                object_ref: f!(gst, "gst_object_ref"),
                g_object_set: f!(gobject, "g_object_set"),
                parse_launch: f!(gst, "gst_parse_launch"),
                set_state: f!(gst, "gst_element_set_state"),
                query_position: f!(gst, "gst_element_query_position"),
                query_duration: f!(gst, "gst_element_query_duration"),
                seek_simple: f!(gst, "gst_element_seek_simple"),
                get_bus: f!(gst, "gst_element_get_bus"),
                pop_filtered: f!(gst, "gst_bus_pop_filtered"),
                object_unref: f!(gst, "gst_object_unref"),
                mini_object_unref: f!(gst, "gst_mini_object_unref"),
                try_pull_sample: f!(app, "gst_app_sink_try_pull_sample"),
                sample_get_buffer: f!(gst, "gst_sample_get_buffer"),
                sample_get_caps: f!(gst, "gst_sample_get_caps"),
                caps_get_structure: f!(gst, "gst_caps_get_structure"),
                structure_get_int: f!(gst, "gst_structure_get_int"),
                buffer_map: f!(gst, "gst_buffer_map"),
                buffer_unmap: f!(gst, "gst_buffer_unmap"),
                set_object_arg: f!(gst, "gst_util_set_object_arg"),
                _gst: gst,
                _app: app,
                _gobject: gobject,
            })
        }
    }
}

fn missing() -> String {
    "GStreamer is not installed, so videos cannot play here (install gstreamer1.0-plugins-good)"
        .into()
}

/// The `playbin` description for `path`. Pure.
pub(super) fn pipeline(path: &Path) -> Result<String, String> {
    let abs = std::path::absolute(path).map_err(|e| e.to_string())?;
    let mut uri = String::from("file://");
    for b in abs.to_string_lossy().bytes() {
        if b.is_ascii_alphanumeric() || b"/-_.~".contains(&b) {
            uri.push(b as char);
        } else {
            uri.push_str(&format!("%{b:02X}"));
        }
    }
    Ok(format!("playbin uri=\"{uri}\""))
}

struct Gst {
    api: Api,
    pipeline: Ptr,
    sink: Ptr,
    bus: Ptr,
    ended: bool,
    error: Option<String>,
}

pub(super) fn open(path: &Path) -> Result<Box<dyn Backend>, String> {
    let api = Api::load()?;
    let desc = CString::new(pipeline(path)?).map_err(|e| e.to_string())?;
    // SAFETY: GStreamer was initialised in `Api::load`; every object made here is released in
    // `Drop`.
    unsafe {
        let mut err: Ptr = std::ptr::null_mut();
        let pipeline = (api.parse_launch)(desc.as_ptr(), &mut err);
        if pipeline.is_null() {
            return Err("GStreamer has no playbin (install gstreamer1.0-plugins-base)".into());
        }
        // playbin adds its video sink to itself only once it starts, so the app makes the
        // sink, keeps a reference, and hands it over.
        let sink = (api.factory_make)(c"appsink".as_ptr(), c"gitezesink".as_ptr());
        if sink.is_null() {
            (api.object_unref)(pipeline);
            return Err("GStreamer has no appsink (install gstreamer1.0-plugins-base)".into());
        }
        (api.object_ref)(sink);
        for (k, v) in [
            (c"caps", c"video/x-raw,format=BGRA"),
            (c"max-buffers", c"2"),
            (c"drop", c"true"),
            (c"sync", c"true"),
        ] {
            (api.set_object_arg)(sink, k.as_ptr(), v.as_ptr());
        }
        (api.g_object_set)(
            pipeline,
            c"video-sink".as_ptr(),
            sink,
            std::ptr::null::<c_char>(),
        );
        let bus = (api.get_bus)(pipeline);
        if bus.is_null() {
            (api.object_unref)(sink);
            (api.object_unref)(pipeline);
            return Err("GStreamer gave the player no message bus".into());
        }
        (api.set_state)(pipeline, GST_STATE_PAUSED);
        Ok(Box::new(Gst {
            api,
            pipeline,
            sink,
            bus,
            ended: false,
            error: None,
        }))
    }
}

impl Gst {
    fn time(&self, f: unsafe extern "C" fn(Ptr, c_int, *mut i64) -> c_int) -> Option<Duration> {
        let mut ns = -1i64;
        // SAFETY: the pipeline is alive.
        let ok = unsafe { f(self.pipeline, GST_FORMAT_TIME, &mut ns) } != 0;
        (ok && ns >= 0).then(|| Duration::from_nanos(ns as u64))
    }

    /// Reads the bus for the end or an error.
    fn read_bus(&mut self) {
        // SAFETY: the bus is alive; each message popped is released.
        unsafe {
            let eos = (self.api.pop_filtered)(self.bus, GST_MESSAGE_EOS);
            if !eos.is_null() {
                self.ended = true;
                (self.api.mini_object_unref)(eos);
            }
            let err = (self.api.pop_filtered)(self.bus, GST_MESSAGE_ERROR);
            if !err.is_null() {
                self.error = Some(
                    "GStreamer could not play this video (a plug-in for its format may be missing)"
                        .into(),
                );
                (self.api.mini_object_unref)(err);
            }
        }
    }
}

impl Backend for Gst {
    fn play(&mut self) {
        // SAFETY: the pipeline is alive.
        unsafe { (self.api.set_state)(self.pipeline, GST_STATE_PLAYING) };
    }

    fn pause(&mut self) {
        // SAFETY: as above.
        unsafe { (self.api.set_state)(self.pipeline, GST_STATE_PAUSED) };
    }

    fn seek(&mut self, to: Duration) {
        // SAFETY: as above.
        unsafe {
            (self.api.seek_simple)(
                self.pipeline,
                GST_FORMAT_TIME,
                SEEK_FLAGS,
                to.as_nanos() as i64,
            )
        };
        self.ended = false;
    }

    fn set_muted(&mut self, muted: bool) {
        let value = if muted { c"true" } else { c"false" };
        // SAFETY: `gst_util_set_object_arg` sets playbin's `mute` from its text form.
        unsafe { (self.api.set_object_arg)(self.pipeline, c"mute".as_ptr(), value.as_ptr()) };
    }

    fn position(&mut self) -> Duration {
        self.time(self.api.query_position).unwrap_or_default()
    }

    fn duration(&mut self) -> Option<Duration> {
        self.time(self.api.query_duration)
    }

    fn ended(&mut self) -> bool {
        self.read_bus();
        self.ended
    }

    fn error(&mut self) -> Option<String> {
        self.read_bus();
        self.error.clone()
    }

    fn frame(&mut self) -> Option<Frame> {
        // SAFETY: the sample, its buffer and caps are GStreamer's; the buffer is mapped for
        // reading only while copied, and the sample is released after.
        unsafe {
            let sample = (self.api.try_pull_sample)(self.sink, 0);
            if sample.is_null() {
                return None;
            }
            let frame = (|| {
                let caps = (self.api.sample_get_caps)(sample);
                let st = (!caps.is_null())
                    .then(|| (self.api.caps_get_structure)(caps, 0))
                    .filter(|s| !s.is_null())?;
                let (mut w, mut h) = (0, 0);
                (self.api.structure_get_int)(st, c"width".as_ptr(), &mut w);
                (self.api.structure_get_int)(st, c"height".as_ptr(), &mut h);
                let buf = (self.api.sample_get_buffer)(sample);
                if buf.is_null() || w <= 0 || h <= 0 {
                    return None;
                }
                let mut map: MapInfo = std::mem::zeroed();
                if (self.api.buffer_map)(buf, &mut map, GST_MAP_READ) == 0 {
                    return None;
                }
                let data = std::slice::from_raw_parts(map.data, map.size);
                // BGRA rows are four-byte aligned already, so the stride is the row.
                let f = Frame::from_rows(w as u32, h as u32, w as usize * 4, data);
                (self.api.buffer_unmap)(buf, &mut map);
                f
            })();
            (self.api.mini_object_unref)(sample);
            frame
        }
    }
}

impl Drop for Gst {
    fn drop(&mut self) {
        // SAFETY: the pipeline is stopped before the references taken in `open` are released.
        unsafe {
            (self.api.set_state)(self.pipeline, GST_STATE_NULL);
            (self.api.object_unref)(self.bus);
            (self.api.object_unref)(self.sink);
            (self.api.object_unref)(self.pipeline);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_file_becomes_a_quoted_uri() {
        let p = pipeline(Path::new("/tmp/my clip \"1\".mp4")).unwrap();
        assert_eq!(p, "playbin uri=\"file:///tmp/my%20clip%20%221%22.mp4\"");
    }
}
