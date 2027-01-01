fn main() {
    // Named here, each of these needs a permission in capabilities/ to be called at all.
    let commands = tauri_build::AppManifest::new().commands(&["call", "pick_files", "paste_files", "paste_picture", "open_link", "take_link", "notify", "notify_room", "in_voice", "key_helper", "in_sight", "calls_quiet", "pop_out", "stop_sharing", "hide_bar", "capture_pick", "capture_open", "capture_show", "download_show"]);
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(commands)).expect("the app's configuration is good");
}
