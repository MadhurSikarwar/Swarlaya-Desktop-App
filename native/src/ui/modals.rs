//! What each modal shows: (title, body, wide).

use iced::widget::{button, canvas, column, container, row, text, text_input};
use iced::{Alignment, Element, Length};

use super::draw;
use super::style::*;
use crate::app::{App, Message, Modal};
use crate::lehra::{self, preset_summary, Lehra};
use crate::notation::{self, load_library};
use crate::riyaz;
use crate::tuner_ui::{self, Closeness};

pub fn content(app: &App, m: Modal) -> (&'static str, Element<'_, Message>, bool) {
    match m {
        Modal::Shortcuts => ("Keyboard Shortcuts", shortcuts(), false),
        Modal::Presets => ("Presets", presets(app), false),
        Modal::Fx => ("Studio Effects", fx(app), false),
        Modal::Tuner => ("Swar Tuner", tuner(app), false),
        Modal::Stats => ("Riyaz Tracker", stats(app), false),
        Modal::NotationHelp => ("Notation Studio Guide", notation_help(), true),
        Modal::NotationLibrary => ("Compositions", library(app), false),
        Modal::About => ("About Swaralaya", about(), false),
        Modal::QuitConfirm => ("Unsaved recordings", quit(app), false),
    }
}

fn kbd<'a>(k: &'a str) -> Element<'a, Message> {
    container(text(k).font(SEMI).size(12).color(TEXT)).padding([2, 8]).style(outline_style(HOVER, BORDER_GOLD, 6.0)).into()
}

fn shortcut_row<'a>(keys: &[&'a str], what: &'a str) -> Element<'a, Message> {
    row![row(keys.iter().map(|k| kbd(k))).spacing(4).width(170), t(what)].spacing(12).align_y(Alignment::Center).into()
}

fn shortcuts<'a>() -> Element<'a, Message> {
    column![
        panel_title("LEHRA PLAYER"),
        shortcut_row(&["Space"], "Play / pause"),
        shortcut_row(&["S"], "Stop"),
        shortcut_row(&["↑", "↓"], "Tempo ± 1 BPM — with Shift, ± 5"),
        shortcut_row(&["T"], "Tap tempo"),
        shortcut_row(&["L"], "Loop on / off"),
        shortcut_row(&["M"], "Metronome on / off"),
        shortcut_row(&["R"], "Record riyaz on / off"),
        shortcut_row(&["F"], "Fullscreen"),
        shortcut_row(&["/"], "Find a raag"),
        shortcut_row(&["?"], "This list"),
        panel_title("CARNATIC"),
        shortcut_row(&["Space", "T"], "Talam start / stop"),
        shortcut_row(&["D"], "Drone start / stop"),
        shortcut_row(&["↑", "↓"], "Talam tempo"),
        panel_title("NOTATION"),
        shortcut_row(&["Ctrl", "Z"], "Undo"),
        shortcut_row(&["Ctrl", "Y"], "Redo"),
        shortcut_row(&["Ctrl", "S"], "Save in your library"),
        shortcut_row(&["Enter"], "Next cell"),
        panel_title("EVERYWHERE"),
        shortcut_row(&["F11"], "Fullscreen"),
        shortcut_row(&["Esc"], "Close a dialog or leave fullscreen"),
        muted("They work whenever you aren't typing in a field."),
    ]
    .spacing(10)
    .into()
}

fn presets(app: &App) -> Element<'_, Message> {
    let l = &app.lehra;
    let lm = |msg: lehra::Msg| Message::Lehra(msg);
    let name_ok = !l.preset_name.trim().is_empty();
    let mut c = column![
        sub("Saves the instrument, taal, raag, tempo, Sa, volumes, effects and metronome options. Your last setup is also restored automatically."),
        row![
            input("Name, e.g. Morning riyaz", &l.preset_name, |s| Message::Lehra(lehra::Msg::PresetName(s))).on_submit(lm(lehra::Msg::PresetSave)).width(Length::Fill),
            btn_maybe("Save current", name_ok.then(|| lm(lehra::Msg::PresetSave))),
        ]
        .spacing(8),
    ]
    .spacing(14);
    let list = Lehra::presets(&app.ctx);
    if list.is_empty() {
        c = c.push(muted("No presets yet."));
    }
    for (name, s) in list {
        let confirming = l.preset_confirm.as_deref() == Some(name.as_str());
        let mut item = row![
            column![text(name.clone()).font(SEMI).size(14).color(TEXT), muted(preset_summary(&s))].spacing(2).width(Length::Fill),
            btn("Apply", lm(lehra::Msg::PresetApply(name.clone()))),
        ]
        .spacing(8)
        .align_y(Alignment::Center);
        item = if confirming {
            item.push(button(text("Delete").size(13)).padding([6, 12]).style(danger_btn).on_press(lm(lehra::Msg::PresetDelete(name.clone()))))
                .push(btn("Keep", lm(lehra::Msg::PresetDeleteConfirm(None))))
        } else {
            item.push(button(text("×").size(15)).padding([4, 10]).style(ghost_btn).on_press(lm(lehra::Msg::PresetDeleteConfirm(Some(name.clone())))))
        };
        c = c.push(container(item).padding([8, 12]).style(card_style));
    }
    c = c.push(panel_title("SHARE"));
    c = c.push(
        row![
            btn("Copy share code", lm(lehra::Msg::ShareCopy)),
            text_input("A code for your current setup appears here", &l.share_code).font(BODY).size(12).padding([7, 10]).style(input_style),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
    );
    c = c.push(
        row![
            input("Paste a setup code or link", &l.share_input, |s| Message::Lehra(lehra::Msg::ShareInput(s))).on_submit(lm(lehra::Msg::ShareOpen)).width(Length::Fill),
            btn_maybe("Open", (!l.share_input.trim().is_empty()).then(|| lm(lehra::Msg::ShareOpen))),
        ]
        .spacing(8),
    );
    if !l.share_status.is_empty() {
        c = c.push(sub(l.share_status.as_str()));
    }
    c.into()
}

fn fx(app: &App) -> Element<'_, Message> {
    let l = &app.lehra;
    let db = |v: i32| if v > 0 { format!("+{v}dB") } else { format!("{v}dB") };
    column![
        level("Bass", l.fx_bass, -12..=12, db(l.fx_bass), |v| Message::Lehra(lehra::Msg::FxBass(v))),
        level("Treble", l.fx_treble, -12..=12, db(l.fx_treble), |v| Message::Lehra(lehra::Msg::FxTreble(v))),
        level("Reverb", l.fx_reverb as i32, 0..=100, format!("{}%", l.fx_reverb), |v| Message::Lehra(lehra::Msg::FxReverb(v as u32))),
        muted("The effects apply to the lehra and the tanpura, and to exported audio."),
        switch("Lock-screen controls (Windows)", l.media_output, |on| Message::Lehra(lehra::Msg::MediaOutput(on))),
    ]
    .spacing(16)
    .into()
}

fn tuner(app: &App) -> Element<'_, Message> {
    let tu = &app.tuner;
    let tm = |msg: tuner_ui::Msg| Message::Tuner(msg);
    let r = tu.reading.clone().unwrap_or_default();
    let color = match r.closeness {
        Some(Closeness::Good) => GREEN,
        Some(Closeness::Near) => GOLD_LIGHT,
        Some(Closeness::Far) => RED,
        None => MUTED,
    };
    let heard = tu.reading.is_some() && r.closeness.is_some();
    let display = column![
        text(r.octave.clone()).font(MEDIUM).size(13).color(SUB),
        text(if r.swar.is_empty() { "—".to_string() } else { r.swar.clone() }).font(DISPLAY_BOLD).size(56).color(if heard { color } else { TEXT }),
        text(r.qualifier.clone()).font(MEDIUM).size(14).color(SUB),
        canvas(draw::Gauge { needle: heard.then_some(r.needle), color }).width(Length::Fill).height(70),
        row![text(r.cents_text.clone()).font(SEMI).size(14).color(color), text(r.hz_text.clone()).font(BODY).size(13).color(SUB)].spacing(10),
    ]
    .spacing(6)
    .align_x(Alignment::Center);
    column![
        container(display).padding(16).width(Length::Fill).center_x(Length::Fill).style(inset_style),
        row![
            row![sub("Sa ="), text(format!("{:.2}", tu.sa)).font(SEMI).size(14).color(GOLD), sub("Hz")].spacing(6).align_y(Alignment::Center),
            spacer(),
            select(opts([("just", "Just intonation"), ("et", "Equal temperament")]), if tu.just { "just" } else { "et" }, move |v| Message::Tuner(tuner_ui::Msg::Intonation(v))),
        ]
        .align_y(Alignment::Center),
        row![cta(if tu.is_listening() { "Stop microphone" } else { "Start microphone" }, Some(tm(tuner_ui::Msg::ToggleMic))), sub(tu.status.as_str())].spacing(12).align_y(Alignment::Center),
        muted("Use headphones while the lehra plays so the tuner hears only you. The microphone is only analysed here — never played back, recorded or sent anywhere."),
    ]
    .spacing(14)
    .into()
}

fn stats(app: &App) -> Element<'_, Message> {
    let running = app.lehra.running_seconds();
    let s = riyaz::summary(&app.ctx.store, running);
    let week = riyaz::last_week(&app.ctx.store, running);
    let goal = s.goal_secs.max(60);
    let min_today = (s.today as f64 / 60.0).round() as u64;
    let goal_min = goal / 60;
    let goal_text = if s.today >= goal { format!("Goal met: {min_today} / {goal_min} min") } else { format!("{min_today} / {goal_min} min today") };
    let streak = if s.streak > 0 { format!("{} day{}", s.streak, if s.streak == 1 { "" } else { "s" }) } else { "—".into() };
    let tile = |v: String, l: &'static str| -> Element<'_, Message> {
        container(column![text(v).font(DISPLAY).size(20).color(GOLD), muted(l)].spacing(2).align_x(Alignment::Center))
            .padding([10, 8])
            .width(Length::Fill)
            .center_x(Length::Fill)
            .style(inset_style)
            .into()
    };
    let mut c = column![
        canvas(draw::WeekChart { days: week.into_iter().map(|(short, _, secs, today)| (short, secs, today)).collect(), goal_secs: goal }).width(Length::Fill).height(180),
        row![sub("Total today:"), text(riyaz::format_practice(s.today)).font(SEMI).size(14).color(GOLD)].spacing(6),
        row![tile(riyaz::format_practice(s.week), "Last 7 days"), tile(riyaz::format_practice(s.total), "All time"), tile(s.days.to_string(), "Days practised")].spacing(8),
    ]
    .spacing(14);
    if s.total == 0 {
        c = c.push(muted("Nothing logged yet — time is counted whenever a lehra is playing."));
    }
    c = c.push(
        container(
            column![
                row![
                    sub("Daily goal"),
                    num_input(&app.goal_text, Message::GoalInput, Message::GoalSubmit, 64.0),
                    sub("min"),
                    btn_maybe("Set", (app.goal_text.parse::<u32>().ok() != Some(riyaz::goal_minutes(&app.ctx.store))).then_some(Message::GoalSubmit)),
                    spacer(),
                    sub("Streak:"),
                    text(streak).font(SEMI).size(14).color(GOLD),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
                bar(s.today as f32 / goal as f32, if s.today >= goal { GREEN } else { GOLD }),
                sub(goal_text),
            ]
            .spacing(10),
        )
        .padding(14)
        .style(inset_style),
    );
    c.into()
}

fn notation_help<'a>() -> Element<'a, Message> {
    let h = |s: &'a str| text(s).font(SEMI).size(15).color(GOLD);
    let li = |s: &'a str| row![text("•").color(GOLD), t(s)].spacing(8);
    column![
        h("1. Adding compositions"),
        t("Click any cell in the grid to select it. Once selected, you can:"),
        li("Type directly using your keyboard (Enter moves to the next cell)."),
        li("Click items in the Palette to insert them."),
        li("Use the Templates drop-down in the toolbar to load a sample composition."),
        h("2. Formatting (vocal & tabla)"),
        t("Select a cell and use the formatting buttons in the toolbar to apply the standard notation marks:"),
        li("Mandra / Taar: a dot below or above the note."),
        li("Komal / Tivra: an underline or a vertical line."),
        li("The last button clears the mark."),
        h("3. Playback"),
        t("Press the play button to hear a synthesized playback of your notation. It reads exactly what you've typed, in the selected language and with its marks, at the Lehra player's tempo and Sa."),
        container(cta("Got it", Some(Message::CloseModal))).align_right(Length::Fill),
    ]
    .spacing(10)
    .into()
}

fn library(app: &App) -> Element<'_, Message> {
    let n = &app.notation;
    let nm = |msg: notation::Msg| Message::Notation(msg);
    let name_ok = !n.save_name.trim().is_empty();
    let mut c = column![row![
        input("Name", &n.save_name, |s| Message::Notation(notation::Msg::SaveName(s))).on_submit(nm(notation::Msg::Save)).width(Length::Fill),
        btn_maybe("Save in library", name_ok.then(|| nm(notation::Msg::Save))),
    ]
    .spacing(8)]
    .spacing(12);
    let list = load_library(&app.ctx);
    if list.is_empty() {
        c = c.push(muted("No saved compositions yet."));
    }
    for (i, e) in list.iter().enumerate() {
        let when = chrono::DateTime::from_timestamp_millis(e.saved).map(|d| d.with_timezone(&chrono::Local).format("%-d %b %Y, %H:%M").to_string()).unwrap_or_default();
        let confirming = n.confirm_delete.as_deref() == Some(e.name.as_str());
        let mut item = row![
            column![text(e.name.clone()).font(SEMI).size(14).color(TEXT), muted(when)].spacing(2).width(Length::Fill),
            btn("Open", nm(notation::Msg::Open(i))),
        ]
        .spacing(8)
        .align_y(Alignment::Center);
        item = if confirming {
            item.push(button(text("Delete").size(13)).padding([6, 12]).style(danger_btn).on_press(nm(notation::Msg::Delete(e.name.clone()))))
                .push(btn("Keep", nm(notation::Msg::ConfirmDelete(None))))
        } else {
            item.push(button(text("×").size(15)).padding([4, 10]).style(ghost_btn).on_press(nm(notation::Msg::Delete(e.name.clone()))))
        };
        c = c.push(container(item).padding([8, 12]).style(card_style));
    }
    c = c.push(row![btn("Export .json", nm(notation::Msg::ExportJson)), btn("Import .json", nm(notation::Msg::ImportJson)), btn("Copy share code", nm(notation::Msg::Share))].spacing(8).wrap());
    if !n.share_code.is_empty() {
        c = c.push(text_input("", &n.share_code).font(BODY).size(12).padding([7, 10]).style(input_style));
    }
    c = c.push(
        row![
            input("Paste a composition code or link", &n.share_input, |s| Message::Notation(notation::Msg::ShareInput(s))).on_submit(nm(notation::Msg::OpenShared)).width(Length::Fill),
            btn_maybe("Open", (!n.share_input.trim().is_empty()).then(|| nm(notation::Msg::OpenShared))),
        ]
        .spacing(8),
    );
    if !n.library_status.is_empty() {
        c = c.push(sub(n.library_status.as_str()));
    }
    c.push(muted("Saved compositions stay on this computer. A share code carries the whole composition inside it — nothing is uploaded.")).into()
}

fn about<'a>() -> Element<'a, Message> {
    column![
        text("Swaralaya").font(DISPLAY_BOLD).size(26).color(GOLD),
        sub(concat!("Version ", env!("CARGO_PKG_VERSION"), " · native desktop edition")),
        t("Free practice tools for Indian classical music: lehra player, tanpura, Carnatic shruti box and talam keeper, swar tuner, notation editor and riyaz games. Everything runs on this computer, offline."),
        row![
            btn("Swaralaya on GitHub", Message::OpenUrl("https://github.com/MadhurSikarwar/Swarlaya-Music")),
            btn("Desktop app", Message::OpenUrl("https://github.com/MadhurSikarwar/Swarlaya-Desktop-App")),
            btn("Report a problem", Message::OpenUrl("https://github.com/MadhurSikarwar/Swarlaya-Desktop-App/issues")),
        ]
        .spacing(8)
        .wrap(),
    ]
    .spacing(14)
    .into()
}

fn quit(app: &App) -> Element<'_, Message> {
    let n = app.lehra.rec.unsaved();
    column![
        t(format!("You have {n} recording{} that {} been saved. {} lost if you quit now.", if n == 1 { "" } else { "s" }, if n == 1 { "hasn't" } else { "haven't" }, if n == 1 { "It will be" } else { "They will be" })),
        row![
            spacer(),
            btn("Keep them", Message::Quit(false)),
            button(text("Quit anyway").font(SEMI).size(13)).padding([8, 16]).style(danger_btn).on_press(Message::Quit(true)),
        ]
        .spacing(10),
    ]
    .spacing(18)
    .into()
}
