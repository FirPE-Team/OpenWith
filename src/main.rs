#![windows_subsystem = "windows"]

mod app;
mod icon;
mod launch;
mod registry;

use app::{Message, OpenWithApp};
use iced::{window, Size, Subscription};
use rust_i18n::set_locale;
use sys_locale::get_locale;

rust_i18n::i18n!("locales");

fn app_theme(_: &OpenWithApp) -> iced::Theme {
    iced::Theme::Light
}

fn app_subscription(state: &OpenWithApp) -> Subscription<Message> {
    state.subscription()
}

fn main() {
    let args: Vec<String> = std::env::args().collect();

    let file_path = if args.len() >= 2 {
        args[1].clone()
    } else {
        #[cfg(debug_assertions)]
        {
            eprintln!("Usage: OpenWith.exe <file_path>");
            std::process::exit(1);
        }
        #[cfg(not(debug_assertions))]
        std::process::exit(1);
    };

    // 设置国际化
    let system_locale = get_locale().unwrap_or("en".into());
    match system_locale.as_str() {
        "zh-CN" => set_locale("zh-CN"),
        "zh-TW" => set_locale("zh-TW"),
        _ => set_locale("en"),
    }

    let extension = std::path::Path::new(&file_path)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase();

    iced::application(
        move || OpenWithApp::new(file_path.clone(), extension.clone()),
        OpenWithApp::update,
        OpenWithApp::view,
    )
    .title(|state: &OpenWithApp| state.title())
    .subscription(app_subscription)
    .window(window::Settings {
        level: window::Level::AlwaysOnTop,
        position: window::Position::Centered,
        size: Size::new(450.0, 380.0),
        resizable: false,
        decorations: false,
        transparent: false,
        ..Default::default()
    })
    .theme(app_theme)
    .run()
    .unwrap();
}
