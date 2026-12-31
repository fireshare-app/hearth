//! Names for folders and files. A game's name comes from a store's files or a server, and a
//! folder is made of it, so it can never lead anywhere else.
use std::path::{Path, PathBuf};

const MOST: usize = 80;
/// Where recordings of the full screen go.
pub const DESKTOP: &str = "Desktop";

/// The name as Windows takes it for a folder or a file.
pub fn safe(name: &str) -> String {
    let mut out = String::new();
    for c in name.chars() {
        match c {
            // Colons are in many a title, and read best as a dash.
            ':' => out.push_str(" -"),
            '<' | '>' | '"' | '/' | '\\' | '|' | '?' | '*' => out.push(' '),
            // Marks that change the direction of text can make one name look like another.
            c if c.is_control() || matches!(c, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}' | '\u{feff}') => {}
            '™' | '®' | '©' => {}
            c => out.push(c),
        }
    }
    let words = out.split_whitespace().collect::<Vec<_>>().join(" ");
    let cut: String = words.chars().take(MOST).collect();
    let name = cut.trim_matches([' ', '.']).to_string();
    let first = name.split('.').next().unwrap_or("").trim().to_ascii_uppercase();
    let numbered = |p: &str| first.strip_prefix(p).is_some_and(|n| matches!(n.chars().collect::<Vec<_>>()[..], ['0'..='9' | '¹' | '²' | '³']));
    if name.is_empty() {
        "Game".into()
    } else if ["CON", "PRN", "AUX", "NUL", "CONIN$", "CONOUT$"].contains(&first.as_str()) || numbered("COM") || numbered("LPT") {
        format!("{name} (game)")
    } else {
        name
    }
}

/// Whether a file goes by when it was made, such as `2026-12-28 20-02-14` or a second one of it.
pub fn is_stamp(name: &str) -> bool {
    let form = |c: char| if c.is_ascii_digit() { '0' } else { c };
    let shape: String = name.chars().take(19).map(form).collect();
    let rest: String = name.chars().skip(19).collect();
    shape == "0000-00-00 00-00-00" && (rest.is_empty() || rest.strip_prefix(" (").and_then(|r| r.strip_suffix(')')).is_some_and(|n| n.parse::<u32>().is_ok()))
}

/// A place for a file that isn't there yet.
pub fn free(folder: &Path, name: &str, extension: &str) -> PathBuf {
    let end = if extension.is_empty() { String::new() } else { format!(".{extension}") };
    let place = |n: u32| folder.join(if n < 2 { format!("{name}{end}") } else { format!("{name} ({n}){end}") });
    (1..).map(place).find(|p| !p.exists()).unwrap_or_else(|| place(1))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_stay_names() {
        for (name, want) in [
            ("Path of Exile 2", "Path of Exile 2"), (r"..\..\x", "x"), ("../../etc", "etc"), ("...", "Game"), ("", "Game"), (" . ", "Game"), ("CON", "CON (game)"), ("nul.txt", "nul.txt (game)"),
            ("com1", "com1 (game)"), ("Comet", "Comet"), ("Warhammer 40,000: Darktide", "Warhammer 40,000 - Darktide"), ("Sid Meier's Civilization® VI", "Sid Meier's Civilization VI"),
            ("Trailing. . .", "Trailing"), ("C:\\Windows\\System32", "C - Windows System32"), ("a\u{202e}gpj.exe\0\n", "agpj.exe"), ("原神", "原神"), ("what?*<>|\"", "what"),
        ] {
            assert_eq!(safe(name), want, "{name:?}");
            let path = Path::new("root").join(safe(name));
            assert_eq!(path.components().count(), 2, "{name:?}");
        }
        assert_eq!(safe(&"é".repeat(500)).chars().count(), MOST);
        assert!(!safe(&format!("{} .", "a".repeat(79))).ends_with([' ', '.']));
    }

    #[test]
    fn named_by_when() {
        assert!(is_stamp("2026-12-28 20-02-14") && is_stamp("2026-12-28 20-02-14 (2)"));
        assert!(!is_stamp("2026-12-28 20-02-14 boss") && !is_stamp("2026-12-28") && !is_stamp("Boss down, one flask left"));
    }

    #[test]
    fn a_second_file_of_that_name() {
        let folder = std::env::temp_dir().join(format!("fireshare-names-{:x}", rand::random::<u64>()));
        std::fs::create_dir_all(&folder).unwrap();
        for want in ["a.mp4", "a (2).mp4", "a (3).mp4"] {
            let place = free(&folder, "a", "mp4");
            assert_eq!(place, folder.join(want));
            std::fs::write(place, "").unwrap();
        }
        std::fs::remove_dir_all(folder).unwrap();
    }
}
