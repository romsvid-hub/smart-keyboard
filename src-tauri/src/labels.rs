//! The few strings the Rust side shows (tray menu, window titles).
//! Everything else is translated in the frontend (src/lib/i18n).

use crate::settings::Language;

pub struct Labels {
    pub settings: &'static str,
    pub intro: &'static str,
    pub onboarding_title: &'static str,
    pub pause: &'static str,
    pub resume: &'static str,
    pub quit: &'static str,
    pub tooltip_active: &'static str,
    pub tooltip_paused: &'static str,
    pub settings_title: &'static str,
    pub symbols_title: &'static str,
}

pub fn for_language(lang: Language) -> Labels {
    match lang {
        Language::Uk => Labels {
            settings: "Налаштування…",
            intro: "Знайомство з програмою…",
            onboarding_title: "Ласкаво просимо",
            pause: "Пауза",
            resume: "Відновити",
            quit: "Вийти",
            tooltip_active: "Smart Keyboard",
            tooltip_paused: "Smart Keyboard (пауза)",
            settings_title: "Налаштування",
            symbols_title: "Символи",
        },
        Language::En => Labels {
            settings: "Settings…",
            intro: "Getting started…",
            onboarding_title: "Welcome",
            pause: "Pause",
            resume: "Resume",
            quit: "Quit",
            tooltip_active: "Smart Keyboard",
            tooltip_paused: "Smart Keyboard (paused)",
            settings_title: "Settings",
            symbols_title: "Symbols",
        },
    }
}
