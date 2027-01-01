//! Stands in for a screen where there is no Windows: a picture that changes colour. For
//! trying OBS and the server together on another system; the app only ships for Windows.
use crate::obs::{Data, Obs, c};
use fireshare_share::protocol::{Device, Heard, Record, Screen, Source, Start, Window};
use std::ffi::c_void;
use std::ptr::null_mut;
use std::sync::atomic::{AtomicPtr, AtomicU32, Ordering};

static SOURCE: AtomicPtr<c_void> = AtomicPtr::new(null_mut());
static TICKS: AtomicU32 = AtomicU32::new(0);

pub fn prepare() {}

pub fn list() -> (Vec<Window>, Vec<Screen>) {
    (vec![], vec![Screen { id: "test".into(), name: "Test picture".into(), width: 1280, height: 720, primary: true }])
}

pub fn preview(_source: &Source) -> Option<String> {
    None
}

pub fn icon(_handle: i64) -> Option<String> {
    None
}

pub fn size(_source: &Source) -> Option<(u32, u32)> {
    Some((1280, 720))
}

pub fn adapter(_source: &Source) -> u32 {
    0
}

pub fn white(_source: &Source) -> Option<f32> {
    None
}

pub fn is_hdr(_source: &Source) -> bool {
    std::env::var_os("FIRESHARE_TEST_HDR").is_some()
}

pub fn still_there(_source: &Source) -> bool {
    // FIRESHARE_TEST_CLOSES names a file: the picked window "closes" when it is gone.
    std::env::var_os("FIRESHARE_TEST_CLOSES").is_none_or(|f| std::path::Path::new(&f).exists())
}

fn colour(obs: &Obs, n: u32) -> Data<'_> {
    let v = n.wrapping_mul(0x0004_0A1D) & 0x00FF_FFFF;
    Data::new(obs).int("color", (0xFF00_0000 | v) as i64).int("width", 1280).int("height", 720)
}

pub fn picture(obs: &Obs, _start: &Start, _force_sdr: bool) -> Option<*mut c_void> {
    let p = unsafe { (obs.obs_source_create)(c("color_source_v3").as_ptr(), c("picture").as_ptr(), colour(obs, 1).ptr(), null_mut()) };
    SOURCE.store(p, Ordering::Relaxed);
    (!p.is_null()).then_some(p)
}

pub fn tick(obs: &Obs, _start: &Start) {
    let n = TICKS.fetch_add(1, Ordering::Relaxed);
    unsafe { (obs.obs_source_update)(SOURCE.load(Ordering::Relaxed), colour(obs, n).ptr()) };
}

pub fn programs(_start: &Start) -> Vec<u32> {
    vec![]
}

pub fn sound(_obs: &Obs, _pid: u32, _start: &Start) -> Option<*mut c_void> {
    None
}

/// What was asked for: nothing here listens to it.
pub type Listen = Heard;

pub fn recorded(obs: &Obs, _source: &Source, _cursor: bool, _hdr: bool) -> Option<*mut c_void> {
    let p = unsafe { (obs.obs_source_create)(c("color_source_v3").as_ptr(), c("picture").as_ptr(), colour(obs, 7).ptr(), null_mut()) };
    (!p.is_null()).then_some(p)
}

pub fn inside(source: &Source) -> Option<(u32, u32)> {
    size(source)
}

pub fn window_of(_pid: u32) -> Option<Source> {
    None
}

pub fn screen_of(source: &Source) -> Option<Source> {
    Some(source.clone())
}

pub fn fills_screen(_pid: u32) -> bool {
    false
}

pub fn runs(_pid: u32) -> bool {
    true
}

pub fn after_the_rest() {}

pub fn in_front(_pid: u32) -> bool {
    true
}

pub fn front_on(_source: &Source) -> Option<u32> {
    None
}

pub fn has_the_screen() -> bool {
    false
}

pub fn devices() -> (Vec<Device>, Vec<Device>, bool) {
    (vec![], vec![], true)
}

pub fn listen_to(_heard: &Heard, _record: &Record, _everything: bool) -> Vec<Listen> {
    vec![]
}

pub fn hear(_obs: &Obs, _what: &Listen) -> Option<*mut c_void> {
    None
}

pub fn hurry() {}
