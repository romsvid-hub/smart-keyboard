//! Windows: PlaySound from memory. The buffer must outlive asynchronous
//! playback, so one buffer per volume level is kept for the whole run.

use std::collections::HashMap;
use std::sync::Mutex;

use ::windows::core::PCWSTR;
use ::windows::Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_MEMORY, SND_NODEFAULT};

static BUFFERS: Mutex<Option<HashMap<u8, &'static [u8]>>> = Mutex::new(None);

pub fn play(level: f32) {
    let key = (level * 100.0).round() as u8;
    let mut guard = BUFFERS.lock().expect("sound lock poisoned");
    let map = guard.get_or_insert_with(HashMap::new);
    let wav: &'static [u8] = map
        .entry(key)
        .or_insert_with(|| Box::leak(super::tone_wav(0.6 * level as f64).into_boxed_slice()));
    // SAFETY: SND_MEMORY reads the WAV from a buffer that is never freed.
    unsafe {
        let _ = PlaySoundW(
            PCWSTR(wav.as_ptr() as *const u16),
            None,
            SND_MEMORY | SND_ASYNC | SND_NODEFAULT,
        );
    }
}
