//! What a program's own file says of it.
use windows::Win32::Storage::FileSystem::{GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW};
use windows::core::HSTRING;

/// One of the texts in it, such as `ProductName` or `FileDescription`.
pub fn says(path: &str, what: &str) -> Option<String> {
    unsafe {
        let file = HSTRING::from(path);
        let size = GetFileVersionInfoSizeW(&file, None);
        if size == 0 || size > 1024 * 1024 {
            return None;
        }
        let mut data = vec![0u8; size as usize];
        GetFileVersionInfoW(&file, None, size, data.as_mut_ptr().cast()).ok()?;
        let ask = |what: &str| {
            let (mut at, mut long) = (std::ptr::null_mut(), 0);
            (VerQueryValueW(data.as_ptr().cast(), &HSTRING::from(what), &mut at, &mut long).as_bool() && !at.is_null() && long > 0).then_some((at, long))
        };
        let (languages, long) = ask("\\VarFileInfo\\Translation")?;
        if long < 4 {
            return None;
        }
        let language = std::slice::from_raw_parts(languages.cast::<u16>(), 2);
        let (at, long) = ask(&format!("\\StringFileInfo\\{:04x}{:04x}\\{what}", language[0], language[1]))?;
        let text = String::from_utf16_lossy(std::slice::from_raw_parts(at.cast::<u16>(), long as usize));
        let text: String = text.trim_matches(['\0', ' ']).chars().take(100).collect();
        (!text.is_empty()).then_some(text)
    }
}
