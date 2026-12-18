//! macOS: NSSound from the generated WAV, created once on the main thread.

use std::cell::RefCell;

use objc2::rc::Retained;
use objc2::AllocAnyThread;
use objc2_app_kit::NSSound;
use objc2_foundation::NSData;

thread_local! {
    static SOUND: RefCell<Option<Retained<NSSound>>> = const { RefCell::new(None) };
}

pub fn play(level: f32) {
    SOUND.with(|cell| {
        let mut cell = cell.borrow_mut();
        if cell.is_none() {
            let data = NSData::with_bytes(&super::tone_wav(0.6));
            *cell = NSSound::initWithData(NSSound::alloc(), &data);
        }
        if let Some(sound) = cell.as_ref() {
            sound.stop();
            sound.setVolume(level);
            sound.play();
        }
    });
}
