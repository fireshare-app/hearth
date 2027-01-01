fn main() {
    #[cfg(windows)]
    {
        let mut about = tauri_winres::WindowsResource::new();
        about.set_icon("../../src-tauri/icons/icon.ico");
        for (what, text) in [("ProductName", "Hearth"), ("FileDescription", "Hearth key helper"), ("OriginalFilename", "hearth-keys.exe")] {
            about.set(what, text);
        }
        about.compile_for(&["hearth-keys"]).expect("Windows' resource compiler is there");
    }
}
