//! Both sides over a real pipe, with keys that are only said to be down.
#![cfg(windows)]
use fireshare_keys::link::{Link, Shared, State};
use fireshare_keys::{Heard, VERSION, Watch, pipe, place, serve};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

type Down = Arc<Mutex<Vec<u16>>>;

fn name(of: &str) -> String {
    format!(r"\\.\pipe\hearth-keys-test-{}-{of}", std::process::id())
}

fn helper(name: &str, down: &Down) -> std::thread::JoinHandle<std::io::Result<()>> {
    let (name, down) = (name.to_string(), down.clone());
    std::thread::spawn(move || serve::serve(&name, &place::me().unwrap(), Duration::from_secs(5), |k| down.lock().unwrap().contains(&k)))
}

/// All that is heard, until something is or the time is over.
fn wait(link: &mut Link, shared: &Shared, watch: &Watch, most: u64) -> Vec<Heard> {
    let begun = Instant::now();
    while begun.elapsed() < Duration::from_millis(most) {
        if let Some(heard) = link.follow(shared, watch).filter(|h| !h.is_empty()) {
            return heard;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    vec![]
}

const F8: (bool, bool, bool, u16) = (false, false, false, 0x77);
const V: (bool, bool, bool, u16) = (false, false, false, 0x56);

#[test]
fn a_key_is_heard() {
    let (name, down, shared) = (name("heard"), Down::default(), Shared::default());
    let mut link = Link::to(name.clone(), Some(std::env::current_exe().unwrap()), || {});
    let set = |keys: &[u16]| *down.lock().unwrap() = keys.to_vec();
    // Nobody wants it: nothing is started or asked.
    assert!(link.follow(&shared, &Watch::default()).is_none() && shared.state() == State::Off);
    let helper = helper(&name, &down);
    shared.want(true);
    set(&[0x77]);
    let watch = Watch { keys: vec![F8, V], talk: 0 };
    assert_eq!(wait(&mut link, &shared, &watch, 600), [], "it was held before");
    assert_eq!(shared.state(), State::On);
    set(&[]);
    wait(&mut link, &shared, &watch, 100);
    set(&[0x77, 0x56]);
    assert_eq!(wait(&mut link, &shared, &watch, 2000), [Heard::Pressed(F8)]);
    // Held, and a letter that was asked for all the same.
    assert_eq!(wait(&mut link, &shared, &watch, 150), []);
    let talk = Watch { keys: vec![F8], talk: 0x05 };
    assert_eq!(wait(&mut link, &shared, &talk, 150), []);
    set(&[0x05]);
    assert_eq!(wait(&mut link, &shared, &talk, 2000), [Heard::Talk(true)]);
    // The call ends with the key held.
    assert_eq!(wait(&mut link, &shared, &watch, 2000), [Heard::Talk(false)]);
    shared.want(false);
    assert!(link.follow(&shared, &watch).is_none());
    assert!(helper.join().unwrap().is_err(), "it goes on without the app");
    assert_eq!(shared.state(), State::Off);
}

#[test]
fn another_version_and_another_program() {
    let (name, shared) = (name("old"), Shared::default());
    let other = { let name = name.clone(); std::thread::spawn(move || {
        let mut app = pipe::listen(&name, &place::me().unwrap(), Duration::from_secs(5)).unwrap();
        app.say(&Heard::Hello(VERSION + 1)).unwrap();
        while app.heard::<Watch>().is_ok() { std::thread::sleep(Duration::from_millis(5)) }
    }) };
    let mut link = Link::to(name, None, || {});
    shared.want(true);
    wait(&mut link, &shared, &Watch::default(), 400);
    assert_eq!(shared.state(), State::Old);
    other.join().unwrap();

    let (name, down) = (self::name("else"), Down::default());
    let it = helper(&name, &down);
    let refused = loop {
        match pipe::open(&name, Some(r"C:\Program Files\Hearth\hearth-keys.exe".as_ref())) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => std::thread::sleep(Duration::from_millis(5)),
            Err(e) => break e.kind(),
            Ok(_) => panic!("it isn't that program"),
        }
    };
    assert_eq!(refused, std::io::ErrorKind::PermissionDenied);
    drop(it);
}

#[test]
fn nobody_is_there() {
    static STARTS: AtomicUsize = AtomicUsize::new(0);
    let (name, shared) = (name("none"), Shared::default());
    let mut link = Link::to(name.clone(), None, || { STARTS.fetch_add(1, Ordering::Relaxed); });
    shared.want(true);
    wait(&mut link, &shared, &Watch::default(), 3300);
    assert_eq!((shared.state(), STARTS.load(Ordering::Relaxed)), (State::Starting, 2));
    // And the helper by itself ends too.
    assert!(pipe::listen(&name, &place::me().unwrap(), Duration::from_millis(50)).is_err());
}

#[test]
fn what_is_too_long() {
    let name = name("long");
    let it = { let name = name.clone(); std::thread::spawn(move || serve::serve(&name, &place::me().unwrap(), Duration::from_secs(5), |_| false)) };
    let mut app = loop { match pipe::open(&name, None) { Ok(p) => break p, Err(_) => std::thread::sleep(Duration::from_millis(5)) } };
    let _ = app.say(&"x".repeat(9000));
    assert!(it.join().unwrap().is_err());
}
