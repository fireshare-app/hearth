//! The few dozen functions of OBS's engine (libobs) that a share or a recording uses, found in
//! the library when it is opened. OBS is downloaded the first time (see the app's `runtime`),
//! so nothing here is linked against it.
//!
//! Signatures are those of OBS 33.0.3's headers. The version is checked when it's opened: a
//! library with other ones would be undefined behaviour, not an error.
use std::ffi::{CStr, CString, c_char, c_int, c_void};
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};
use std::sync::OnceLock;

pub const VERSION: &str = "33.0.3";

#[repr(C)]
pub struct VideoInfo {
    pub graphics_module: *const c_char,
    pub fps_num: u32,
    pub fps_den: u32,
    pub base_width: u32,
    pub base_height: u32,
    pub output_width: u32,
    pub output_height: u32,
    pub output_format: c_int,
    pub adapter: u32,
    pub gpu_conversion: bool,
    pub colorspace: c_int,
    pub range: c_int,
    pub scale_type: c_int,
}
pub const FORMAT_NV12: c_int = 2;
pub const FORMAT_P010: c_int = 18;
pub const COLORSPACE_709: c_int = 2;
pub const COLORSPACE_2100_PQ: c_int = 4;
pub const RANGE_PARTIAL: c_int = 1;
pub const SCALE_BICUBIC: c_int = 2;

#[repr(C)]
pub struct AudioInfo {
    pub samples_per_sec: u32,
    pub speakers: c_int,
}

#[repr(C)]
pub struct Vec2 {
    pub x: f32,
    pub y: f32,
}

/// What OBS hands out: only ever passed back to it.
type P = *mut c_void;
type S = *const c_char;
type SignalFn = unsafe extern "C" fn(data: P, calldata: P);
type RenderedFn = unsafe extern "C" fn(param: P);
type LogFn = unsafe extern "C" fn(level: c_int, format: S, args: P, param: P);

macro_rules! library {
    ($($name:ident: fn($($arg:ty),*) $(-> $ret:ty)?;)*) => {
        // One of them only the test picture uses, which isn't there on Windows.
        #[allow(dead_code)]
        pub struct Obs {
            $(pub $name: unsafe extern "C" fn($($arg),*) $(-> $ret)?,)*
            _library: libloading::Library,
        }
        impl Obs {
            unsafe fn load(library: libloading::Library) -> Result<Obs, String> {
                unsafe {
                    Ok(Obs {
                        $($name: *library.get(concat!(stringify!($name), "\0").as_bytes())
                            .map_err(|_| format!("OBS has no {}", stringify!($name)))?,)*
                        _library: library,
                    })
                }
            }
        }
    };
}

library! {
    obs_get_version_string: fn() -> S;
    obs_startup: fn(S, S, P) -> bool;
    obs_add_data_path: fn(S);
    obs_hotkey_enable_background_press: fn(bool);
    obs_reset_video: fn(*mut VideoInfo) -> c_int;
    obs_reset_audio: fn(*const AudioInfo) -> bool;
    obs_get_video: fn() -> P;
    obs_set_video_levels: fn(f32, f32);
    obs_get_audio: fn() -> P;
    obs_open_module: fn(*mut P, S, S) -> c_int;
    obs_init_module: fn(P) -> bool;
    obs_post_load_modules: fn();
    obs_enum_encoder_types: fn(usize, *mut S) -> bool;
    obs_data_create: fn() -> P;
    obs_data_release: fn(P);
    obs_data_set_string: fn(P, S, S);
    obs_data_set_int: fn(P, S, i64);
    obs_data_set_bool: fn(P, S, bool);
    obs_source_create: fn(S, S, P, P) -> P;
    obs_source_release: fn(P);
    obs_source_update: fn(P, P);
    obs_source_get_width: fn(P) -> u32;
    obs_source_get_height: fn(P) -> u32;
    obs_source_inc_showing: fn(P);
    obs_source_dec_showing: fn(P);
    obs_source_video_render: fn(P);
    obs_scene_create: fn(S) -> P;
    obs_scene_get_source: fn(P) -> P;
    obs_scene_add: fn(P, P) -> P;
    obs_sceneitem_remove: fn(P);
    obs_sceneitem_set_visible: fn(P, bool) -> bool;
    obs_source_set_volume: fn(P, f32);
    obs_source_set_audio_mixers: fn(P, u32);
    obs_source_filter_add: fn(P, P);
    obs_sceneitem_set_bounds_type: fn(P, c_int);
    obs_sceneitem_set_bounds: fn(P, *const Vec2);
    obs_set_output_source: fn(u32, P);
    obs_video_encoder_create: fn(S, S, P, P) -> P;
    obs_audio_encoder_create: fn(S, S, P, usize, P) -> P;
    obs_encoder_set_video: fn(P, P);
    obs_encoder_set_audio: fn(P, P);
    obs_encoder_update: fn(P, P);
    obs_encoder_release: fn(P);
    obs_service_create: fn(S, S, P, P) -> P;
    obs_service_release: fn(P);
    obs_output_create: fn(S, S, P, P) -> P;
    obs_output_release: fn(P);
    obs_output_set_video_encoder: fn(P, P);
    obs_output_set_audio_encoder: fn(P, P, usize);
    obs_output_set_service: fn(P, P);
    obs_output_set_reconnect_settings: fn(P, c_int, c_int);
    obs_output_get_signal_handler: fn(P) -> P;
    obs_output_start: fn(P) -> bool;
    obs_output_stop: fn(P);
    obs_output_force_stop: fn(P);
    obs_output_active: fn(P) -> bool;
    obs_output_get_last_error: fn(P) -> S;
    obs_output_get_total_bytes: fn(P) -> u64;
    obs_output_get_total_frames: fn(P) -> c_int;
    obs_output_get_frames_dropped: fn(P) -> c_int;
    obs_output_get_proc_handler: fn(P) -> P;
    proc_handler_call: fn(P, S, *mut CallData) -> bool;
    calldata_get_string: fn(*const CallData, S, *mut S) -> bool;
    obs_get_total_frames: fn() -> u32;
    obs_get_lagged_frames: fn() -> u32;
    video_output_get_skipped_frames: fn(P) -> u32;
    obs_enter_graphics: fn();
    obs_leave_graphics: fn();
    obs_add_main_rendered_callback: fn(RenderedFn, P);
    obs_remove_main_rendered_callback: fn(RenderedFn, P);
    obs_render_main_texture: fn();
    gs_texrender_create: fn(c_int, c_int) -> P;
    gs_texrender_destroy: fn(P);
    gs_texrender_reset: fn(P);
    gs_texrender_begin: fn(P, u32, u32) -> bool;
    gs_texrender_begin_with_color_space: fn(P, u32, u32, c_int) -> bool;
    gs_texrender_end: fn(P);
    gs_texrender_get_texture: fn(P) -> P;
    gs_ortho: fn(f32, f32, f32, f32, f32, f32);
    gs_clear: fn(u32, *const [f32; 4], f32, u8);
    gs_stagesurface_create: fn(u32, u32, c_int) -> P;
    gs_stagesurface_destroy: fn(P);
    gs_stagesurface_map: fn(P, *mut *mut u8, *mut u32) -> bool;
    gs_stagesurface_unmap: fn(P);
    gs_stage_texture: fn(P, P);
    signal_handler_connect: fn(P, S, SignalFn, P);
    calldata_get_data: fn(P, S, *mut c_void, usize) -> bool;
    base_set_log_handler: fn(LogFn, P);
}

/// What goes in and out of a call by name, with room of our own for it: OBS's own way of
/// making more frees it with a function that is only in its headers.
#[repr(C)]
pub struct CallData {
    stack: *mut u8,
    size: usize,
    capacity: usize,
    fixed: bool,
}

impl Obs {
    /// Calls one of the commands an output has, and gives back the text it answers with.
    pub fn command(&self, output: P, name: &str, answer: Option<&str>) -> Option<String> {
        let mut room = vec![0u8; 4096];
        let mut data = CallData { stack: room.as_mut_ptr(), size: size_of::<usize>(), capacity: room.len(), fixed: true };
        unsafe {
            if !(self.proc_handler_call)((self.obs_output_get_proc_handler)(output), c(name).as_ptr(), &mut data) {
                return None;
            }
            let mut found: S = null();
            (answer.is_some_and(|a| (self.calldata_get_string)(&data, c(a).as_ptr(), &mut found)) && !found.is_null()).then(|| text(found))
        }
    }
}

pub fn c(text: &str) -> CString {
    CString::new(text.replace('\0', "")).expect("no NUL left")
}

pub fn text(p: S) -> String {
    if p.is_null() { String::new() } else { unsafe { CStr::from_ptr(p) }.to_string_lossy().into_owned() }
}

/// Settings for one of OBS's objects.
pub struct Data<'a>(&'a Obs, P);

impl<'a> Data<'a> {
    pub fn new(obs: &'a Obs) -> Self {
        Data(obs, unsafe { (obs.obs_data_create)() })
    }
    pub fn str(self, key: &str, value: &str) -> Self {
        unsafe { (self.0.obs_data_set_string)(self.1, c(key).as_ptr(), c(value).as_ptr()) };
        self
    }
    pub fn int(self, key: &str, value: i64) -> Self {
        unsafe { (self.0.obs_data_set_int)(self.1, c(key).as_ptr(), value) };
        self
    }
    pub fn bool(self, key: &str, value: bool) -> Self {
        unsafe { (self.0.obs_data_set_bool)(self.1, c(key).as_ptr(), value) };
        self
    }
    pub fn ptr(&self) -> P {
        self.1
    }
}

impl Drop for Data<'_> {
    fn drop(&mut self) {
        unsafe { (self.0.obs_data_release)(self.1) }
    }
}

/// Where OBS keeps its parts.
pub struct Layout {
    pub library: PathBuf,
    pub graphics: PathBuf,
    pub data: PathBuf,
    root: PathBuf,
}

impl Layout {
    /// `root` holds `bin/64bit`, `core` and `data`, as OBS's own archive does.
    #[cfg(not(target_os = "macos"))]
    pub fn new(root: &Path) -> Layout {
        let bin = root.join("bin").join("64bit");
        Layout { library: bin.join("obs.dll"), graphics: bin.join("libobs-d3d11.dll"), data: root.join("data").join("libobs"), root: root.into() }
    }
    #[cfg(not(target_os = "macos"))]
    fn module(&self, name: &str) -> (PathBuf, PathBuf) {
        let folder = self.root.join("core").join(name);
        (folder.join(format!("{name}.dll")), folder.join("data"))
    }

    /// For trying the helper on a Mac, with `root` an unpacked OBS.app. Not part of the app.
    #[cfg(target_os = "macos")]
    pub fn new(root: &Path) -> Layout {
        let f = root.join("Contents/Frameworks");
        Layout {
            library: f.join("libobs.framework/Versions/A/libobs"),
            graphics: f.join("libobs-opengl.dylib"),
            data: f.join("libobs.framework/Versions/A/Resources"),
            root: root.into(),
        }
    }
    #[cfg(target_os = "macos")]
    fn module(&self, name: &str) -> (PathBuf, PathBuf) {
        let folder = self.root.join(format!("Contents/PlugIns/{name}.plugin/Contents"));
        (folder.join("MacOS").join(name), folder.join("Resources"))
    }
}

static OBS: OnceLock<Obs> = OnceLock::new();

/// Open OBS's library. Once a process: it isn't made to be started again.
pub fn open(layout: &Layout) -> Result<&'static Obs, String> {
    if let Some(obs) = OBS.get() {
        return Ok(obs);
    }
    let obs = unsafe { Obs::load(library(&layout.library)?)? };
    let version = text(unsafe { (obs.obs_get_version_string)() });
    if version.split(['-', ' ']).next() != Some(VERSION) {
        return Err(format!("OBS is {version}, and {VERSION} is needed"));
    }
    unsafe { (obs.base_set_log_handler)(log, null_mut()) };
    Ok(OBS.get_or_init(|| obs))
}

#[cfg(windows)]
unsafe fn library(path: &Path) -> Result<libloading::Library, String> {
    use libloading::os::windows::{LOAD_LIBRARY_SEARCH_DEFAULT_DIRS, LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR, Library};
    // By its full path, and what it needs from its own folder or Windows' only: never from
    // the current folder or PATH, where another program could leave one.
    unsafe { Library::load_with_flags(path, LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_DEFAULT_DIRS) }
        .map(Into::into)
        .map_err(|e| format!("OBS could not be opened: {e}"))
}

#[cfg(not(windows))]
unsafe fn library(path: &Path) -> Result<libloading::Library, String> {
    unsafe { libloading::Library::new(path) }.map_err(|e| format!("OBS could not be opened: {e}"))
}

impl Obs {
    /// Load the plugins named, and no others. True for each that is there and works.
    pub fn load_modules(&self, layout: &Layout, names: &[&str]) -> Vec<bool> {
        let done = names.iter().map(|name| {
            let (path, data) = layout.module(name);
            let mut module: P = null_mut();
            unsafe {
                (self.obs_open_module)(&mut module, c(&slashes(&path)).as_ptr(), c(&slashes(&data)).as_ptr()) == 0
                    && (self.obs_init_module)(module)
            }
        }).collect();
        unsafe { (self.obs_post_load_modules)() };
        done
    }

    pub fn encoders(&self) -> Vec<String> {
        let mut out = Vec::new();
        let mut id: S = null();
        while unsafe { (self.obs_enum_encoder_types)(out.len(), &mut id) } {
            out.push(text(id));
        }
        out
    }
}

/// OBS takes forward slashes everywhere.
pub fn slashes(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

/// Set to keep the share's token out of OBS's log.
pub static SECRET: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());

unsafe extern "C" {
    #[cfg(not(windows))]
    fn vsnprintf(buffer: *mut c_char, size: usize, format: S, args: P) -> c_int;
    #[cfg(windows)]
    fn __stdio_common_vsprintf(options: u64, buffer: *mut c_char, size: usize, format: S, locale: P, args: P) -> c_int;
}

unsafe extern "C" fn log(level: c_int, format: S, args: P, _param: P) {
    // 100 error, 200 warning, 300 info, 400 debug.
    if level > 300 {
        return;
    }
    let mut buffer = [0u8; 2048];
    let end = buffer.len() - 1;
    unsafe {
        #[cfg(not(windows))]
        vsnprintf(buffer.as_mut_ptr().cast(), end, format, args);
        // 2: ends the text even when it doesn't fit, as C99 says.
        #[cfg(windows)]
        __stdio_common_vsprintf(2, buffer.as_mut_ptr().cast(), end, format, null_mut(), args);
    }
    let mut line = CStr::from_bytes_until_nul(&buffer).map(|t| t.to_string_lossy().into_owned()).unwrap_or_default();
    if let Ok(secret) = SECRET.lock() && !secret.is_empty() {
        line = line.replace(secret.as_str(), "[token]");
    }
    crate::say(&fireshare_share::protocol::Event::Log { text: line });
}
