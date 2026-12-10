#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
#[cfg(windows)]
mod media;
mod assets;
mod audio;
mod carnatic;
mod catalogue;
mod ctx;
mod dsp;
mod games;
mod lehra;
mod notation;
mod notation_pdf;
mod riyaz;
mod share;
mod store;
mod synth;
mod tuner;
mod tuner_ui;
mod ui;

fn main() -> iced::Result {
    let window = iced::window::Settings {
        size: iced::Size::new(1280.0, 860.0),
        min_size: Some(iced::Size::new(980.0, 640.0)),
        icon: iced::window::icon::from_file_data(include_bytes!("../icons/icon.png"), None).ok(),
        exit_on_close_request: false,
        ..Default::default()
    };
    iced::application(app::App::boot, app::App::update, app::App::view)
        .title(app::App::title)
        .subscription(app::App::subscription)
        .theme(|_: &app::App| ui::style::theme())
        .font(include_bytes!("../fonts/Outfit-Regular.ttf").as_slice())
        .font(include_bytes!("../fonts/Outfit-Medium.ttf").as_slice())
        .font(include_bytes!("../fonts/Outfit-SemiBold.ttf").as_slice())
        .font(include_bytes!("../fonts/Outfit-Bold.ttf").as_slice())
        .font(include_bytes!("../fonts/Cinzel-SemiBold.ttf").as_slice())
        .font(include_bytes!("../fonts/Cinzel-Bold.ttf").as_slice())
        .font(include_bytes!("../fonts/NotoSansDevanagari-Regular.ttf").as_slice())
        .font(include_bytes!("../fonts/NotoSansDevanagari-SemiBold.ttf").as_slice())
        .default_font(ui::style::BODY)
        .window(window)
        .run()
}
