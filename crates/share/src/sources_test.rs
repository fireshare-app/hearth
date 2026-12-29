//! Stands in for a screen where there is no Windows: a picture that changes colour. For
//! trying OBS and the server together on another system; the app only ships for Windows.
use crate::obs::{Data, Obs, c};
use fireshare_share::protocol::{Screen, Source, Start, Window};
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

pub fn size(_source: &Source) -> Option<(u32, u32)> {
    Some((1280, 720))
}

pub fn adapter(_source: &Source) -> u32 {
    0
}

pub fn white(_source: &Source) -> Option<f32> {
    None
}

pub fn still_there(_source: &Source) -> bool {
    // FIRESHARE_TEST_CLOSES names a file: the picked window "closes" when it is gone.
    std::env::var_os("FIRESHARE_TEST_CLOSES").is_none_or(|f| std::path::Path::new(&f).exists())
}

fn colour(obs: &Obs, n: u32) -> Data<'_> {
    let v = n.wrapping_mul(0x0004_0A1D) & 0x00FF_FFFF;
    Data::new(obs).int("color", (0xFF00_0000 | v) as i64).int("width", 1280).int("height", 720)
}

pub fn picture(obs: &Obs, _start: &Start) -> Option<*mut c_void> {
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
