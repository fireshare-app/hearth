//! What the helper does all the while: it looks at the keys it was told, and says which was pressed.
use crate::{Heard, Keyed, VERSION, Watch, pipe, pressed};
use std::io::Result;
use std::time::Duration;

/// Until the app is gone, or never came.
pub fn serve(name: &str, sid: &str, until: Duration, down: impl Fn(u16) -> bool) -> Result<()> {
    let mut app = pipe::listen(name, sid, until)?;
    app.say(&Heard::Hello(VERSION))?;
    let (mut keys, mut talk): (Vec<(Keyed, Keyed)>, u16) = (vec![], 0);
    let (mut was, mut talking) = (Vec::new(), false);
    loop {
        for next in app.heard::<Watch>()? {
            let next = next.allowed();
            // One that is held already wasn't pressed for this.
            was.extend(next.keys.iter().map(|k| k.3).filter(|k| !keys.iter().any(|old| old.0.3 == *k) && down(*k)));
            keys = next.keys.into_iter().map(|k| (k, k)).collect();
            talk = next.talk;
        }
        if let Some(k) = pressed(&keys, &mut was, &down) {
            app.say(&Heard::Pressed(k))?;
        }
        let is = talk != 0 && down(talk);
        if is != talking {
            talking = is;
            app.say(&Heard::Talk(is))?;
        }
        std::thread::sleep(Duration::from_millis(if talk != 0 { 10 } else if !keys.is_empty() { 20 } else { 200 }));
    }
}
