//! Smart Keyboard application entry point.
//!
//! Stage 1: a minimal Tauri app with a single window. System modules
//! (input_listener, layout, detector, ...) are added in later stages.

pub fn run() {
    tauri::Builder::default()
        .run(tauri::generate_context!())
        .expect("error while running Smart Keyboard");
}
