//! The Lehra Player page (view-lehra) and the mini player.

use iced::widget::{button, canvas, column, container, mouse_area, row, scrollable, slider, text, text_input, Space};
use iced::{Alignment, Element, Length};

use super::draw;
use super::icons::*;
use super::style::*;
use crate::app::{App, Message, Modal};
use crate::catalogue::{self, Role};
use crate::ctx::Page;
use crate::lehra::{self, export, finder, recorder, LtField, Msg, StatusKind};

pub const SEARCH_INPUT: &str = "raag-search";

fn m(msg: Msg) -> Message {
    Message::Lehra(msg)
}

pub fn view(app: &App) -> Element<'_, Message> {
    let l = &app.lehra;
    column![
        now_playing(app),
        finder_view(app),
        selectors(app),
        row![tempo_panel(app), playback_panel(app)].spacing(20),
        tools(app),
        beats(app),
        info_bar(app),
    ]
    .spacing(20)
    .push(Space::new().height(if l.raag.is_some() { 20 } else { 0 }))
    .into()
}

fn elapsed(app: &App) -> f32 {
    app.last_frame.saturating_duration_since(app.started).as_secs_f32()
}

fn now_playing(app: &App) -> Element<'_, Message> {
    let l = &app.lehra;
    let t = elapsed(app);
    let visual = column![
        canvas(draw::Mandala { t, playing: l.is_playing }).width(150).height(150),
        row![
            canvas(draw::Wave { t, playing: l.is_playing }).width(Length::Fill).height(40),
            tip(icon_btn(if app.fullscreen { Icon::Collapse } else { Icon::Expand }, 14.0, Some(Message::ToggleFullscreen)).padding([5, 8]), if app.fullscreen { "Exit full screen" } else { "Full screen" }),
        ]
        .spacing(8)
        .align_y(Alignment::Center)
        .width(190),
    ]
    .spacing(10)
    .align_x(Alignment::Center);

    let badge_color = if l.badge_loading {
        GOLD_LIGHT
    } else if l.is_playing {
        GREEN
    } else {
        SUB
    };
    let mut label_row = row![
        muted("NOW PLAYING"),
        container(text(l.badge.as_str()).font(SEMI).size(11).color(badge_color)).padding([2, 8]).style(outline_style(with_alpha(badge_color, 0.1), with_alpha(badge_color, 0.4), 999.0)),
    ]
    .spacing(10)
    .align_y(Alignment::Center);
    if let Some(key) = l.current_key() {
        let fav = finder::load(&app.ctx.store, finder::FAVOURITES_KEY).contains(&key);
        label_row = label_row.push(
            button(icon(if fav { Icon::Star } else { Icon::StarOutline }, 18.0, GOLD)).padding([0, 4]).style(link_btn(fav)).on_press(m(Msg::ToggleFavourite)),
        );
    }
    let details = match (&l.instrument, &l.taal) {
        (Some(i), Some(tl)) => format!("{i} · {tl}"),
        _ => "Choose instrument, taal & tempo to begin".into(),
    };
    let data = l.taal_data();
    let tags = row![
        tag(l.instrument.clone().unwrap_or_else(|| "—".into()), l.instrument.is_some()),
        tag(l.taal.clone().unwrap_or_else(|| "—".into()), l.taal.is_some()),
        tag(data.map(|d| format!("{} beats", d.beats)).unwrap_or_else(|| "—".into()), data.is_some()),
        tag(if l.raag.is_some() { format!("{} BPM", l.bpm) } else { "—".into() }, l.raag.is_some()),
        tag(l.pitch_tag(), true),
    ]
    .spacing(6)
    .wrap();
    let pitch_opts = opts(lehra::PITCHES.iter().map(|p| (p.0, p.1)));
    let pitch = row![
        sub("Scale (Sa)"),
        select_placeholder(pitch_opts, if l.custom_pitch { "" } else { &l.pitch_preset }, "Custom", |v| m(Msg::Pitch(v))),
        text_input("Hz", &l.fine_tune_text)
            .on_input(|s| m(Msg::FineTune(s)))
            .on_submit(m(Msg::FineTuneSubmit))
            .font(SEMI)
            .size(13)
            .padding([6, 8])
            .width(80)
            .style(input_style),
        muted("Hz"),
    ]
    .spacing(8)
    .align_y(Alignment::Center);
    let mut info = column![
        label_row,
        text(l.raag.clone().unwrap_or_else(|| "Select a Raag".into())).font(DISPLAY_BOLD).size(32).color(TEXT),
        sub(details),
        tags,
        pitch,
    ]
    .spacing(10)
    .width(Length::Fill);
    if l.is_playing {
        if let Some(d) = data {
            let total = d.cycle_length();
            let n = d.matra_in_cycle(l.matra_count.max(1) as i64);
            info = info.push(
                row![muted("MATRA"), text(n.to_string()).font(DISPLAY_BOLD).size(30).color(GOLD), text(format!("/ {total}")).font(SEMI).size(16).color(SUB)]
                    .spacing(8)
                    .align_y(Alignment::Center),
            );
        }
    }
    let mut r = row![visual, info].spacing(28).align_y(Alignment::Center);
    if let Some(d) = data {
        r = r.push(canvas(draw::TaalCircle { taal: d, beat: l.heard_beat(&app.ctx) }).width(220).height(220));
    }
    container(r).padding(24).style(card_gold_style).width(Length::Fill).into()
}

fn finder_view(app: &App) -> Element<'_, Message> {
    let l = &app.lehra;
    let input = text_input("Find a raag, taal or instrument", &l.search)
        .id(SEARCH_INPUT)
        .on_input(|s| m(Msg::Search(s)))
        .on_submit(m(Msg::SearchPick(None)))
        .font(BODY)
        .size(15)
        .padding([10, 14])
        .style(input_style);
    let mut col = column![row![input, if l.search.is_empty() { Element::from(muted("press /")) } else { btn("Clear", m(Msg::SearchClear)).into() }].spacing(10).align_y(Alignment::Center)].spacing(10);
    if !l.search.trim().is_empty() {
        let results = finder::search(&l.search);
        if results.is_empty() {
            col = col.push(sub("No raag, taal or instrument matches."));
        } else {
            let items = results.iter().take(12).enumerate().map(|(i, e)| {
                button(
                    row![
                        text(e.raag.as_str()).font(SEMI).size(14),
                        text(format!("{} · {} · {} beats", e.instrument, e.taal_short, e.beats)).font(BODY).size(12).color(SUB),
                    ]
                    .spacing(12)
                    .align_y(Alignment::Center),
                )
                .padding([7, 12])
                .width(Length::Fill)
                .style(choice_btn(l.search_active == Some(i)))
                .on_press(m(Msg::SearchPick(Some(i))))
                .into()
            });
            col = col.push(container(column(items).spacing(4)).padding(6).style(inset_style));
        }
    }
    let chips = finder::chips(&app.ctx.store);
    if !chips.is_empty() {
        let row_ = row(chips.into_iter().take(10).map(|(e, fav)| {
            button(chip_label(&e.raag, &e.taal_short, fav))
                .padding([5, 12])
                .style(choice_btn(l.current_key().as_deref() == Some(e.key.as_str())))
                .on_press(m(Msg::Chip(e.key.clone())))
                .into()
        }))
        .spacing(6)
        .wrap();
        col = col.push(row_);
    }
    col.into()
}

/// A recent or favourite lehra's chip: a star first when it is a favourite.
fn chip_label<'a>(raag: &str, taal: &str, fav: bool) -> Element<'a, Message> {
    let label = text(format!("{raag} · {taal}")).font(MEDIUM).size(12);
    if fav {
        row![icon(Icon::Star, 11.0, GOLD), label].spacing(6).align_y(Alignment::Center).into()
    } else {
        label.into()
    }
}

fn selector_panel<'a>(title: &'a str, items: Vec<Element<'a, Message>>, empty: &'a str) -> Element<'a, Message> {
    let body: Element<'a, Message> = if items.is_empty() {
        container(muted(empty)).padding([10, 4]).into()
    } else {
        scrollable(column(items).spacing(4).padding(iced::Padding { top: 0.0, right: 10.0, bottom: 0.0, left: 0.0 })).height(260).direction(side_bar()).style(scroll_style).into()
    };
    card(column![panel_title(title), body].spacing(12)).into()
}

fn list_item<'a>(label: String, extra: Option<String>, selected: bool, msg: Message) -> Element<'a, Message> {
    let mut r = row![text(label).font(MEDIUM).size(14).width(Length::Fill)].align_y(Alignment::Center);
    if let Some(e) = extra {
        r = r.push(text(e).font(BODY).size(11).color(SUB));
    }
    button(r).padding([8, 12]).width(Length::Fill).style(choice_btn(selected)).on_press(msg).into()
}

fn selectors(app: &App) -> Element<'_, Message> {
    let l = &app.lehra;
    let instruments: Vec<_> = catalogue::instruments()
        .iter()
        .map(|i| list_item(i.name.clone(), Some(format!("{} taals", i.taals.len())), l.instrument.as_deref() == Some(i.name.as_str()), m(Msg::SelectInstrument(i.name.clone()))))
        .collect();
    let taals: Vec<_> = l
        .instrument
        .as_deref()
        .and_then(catalogue::instrument)
        .map(|i| {
            i.taals
                .iter()
                .map(|t| list_item(t.name.clone(), Some(format!("{}", t.raags.len())), l.taal.as_deref() == Some(t.name.as_str()), m(Msg::SelectTaal(t.name.clone()))))
                .collect()
        })
        .unwrap_or_default();
    let raags: Vec<_> = l
        .taal_data()
        .map(|t| t.raags.iter().map(|r| list_item(r.name.clone(), None, l.raag.as_deref() == Some(r.name.as_str()), m(Msg::SelectRaag(r.name.clone())))).collect())
        .unwrap_or_default();
    row![
        selector_panel("INSTRUMENT", instruments, ""),
        selector_panel("TAAL", taals, "← Select an instrument first"),
        selector_panel("RAAG", raags, "← Select a taal first"),
    ]
    .spacing(16)
    .into()
}

fn step_btn<'a>(glyph: Icon, d: i32) -> Element<'a, Message> {
    mouse_area(container(icon(glyph, 16.0, GOLD)).center(34).style(outline_style(CARD, BORDER_GOLD, 999.0)))
        .on_press(m(Msg::TempoHold(d)))
        .on_release(m(Msg::TempoRelease))
        .on_exit(m(Msg::TempoRelease))
        .interaction(iced::mouse::Interaction::Pointer)
        .into()
}

fn tempo_panel(app: &App) -> Element<'_, Message> {
    let l = &app.lehra;
    let data = l.taal_data();
    let range = data.map(|d| format!("{}–{} BPM", d.min, d.max)).unwrap_or_default();
    let mut c = column![row![panel_title("TEMPO"), spacer(), muted(range)].align_y(Alignment::Center)].spacing(14);
    match data {
        Some(d) if l.raag.is_some() || l.taal.is_some() => {
            let near = l.nearest_tempo();
            c = c.push(row(d.tempos.iter().map(|&tp| choice(tp.to_string(), near == Some(tp) && tp == l.bpm, m(Msg::TempoPreset(tp))).padding([5, 11]).into())).spacing(6).wrap());
            let progress = l.bpm_to_progress(l.bpm as f64);
            c = c.push(
                row![tip(step_btn(Icon::Minus, -1), "Slower (↓)"), slider(0.0..=210.0, progress, |p| m(Msg::TempoSlider(p))).step(1.0).style(slider_style).width(Length::Fill), tip(step_btn(Icon::Plus, 1), "Faster (↑)")]
                    .spacing(12)
                    .align_y(Alignment::Center),
            );
            c = c.push(
                row![
                    text_input("", &l.tempo_text)
                        .on_input(|s| m(Msg::TempoInput(s)))
                        .on_submit(m(Msg::TempoSubmit))
                        .font(DISPLAY_BOLD)
                        .size(30)
                        .padding([2, 6])
                        .width(110)
                        .align_x(Alignment::Center)
                        .style(input_style),
                    text("BPM").font(SEMI).size(14).color(SUB),
                    spacer(),
                    cta("TAP", Some(m(Msg::Tap))),
                ]
                .spacing(10)
                .align_y(Alignment::Center),
            );
        }
        _ => c = c.push(muted("Select instrument → taal → raag")),
    }
    // laya trainer
    let open = app.open.contains("laya");
    let lt = column![
        row![
            field("Start", num_input(&l.lt_start, |s| m(Msg::Lt(LtField::Start, s)), Message::Noop, 64.0)),
            field("Target", num_input(&l.lt_target, |s| m(Msg::Lt(LtField::Target, s)), Message::Noop, 64.0)),
        ]
        .spacing(14),
        row![
            field("Step", num_input(&l.lt_step, |s| m(Msg::Lt(LtField::Step, s)), Message::Noop, 56.0)),
            field("Every", num_input(&l.lt_every, |s| m(Msg::Lt(LtField::Every, s)), Message::Noop, 56.0)),
            sub("cycles"),
        ]
        .spacing(14)
        .align_y(Alignment::Center),
        row![cta(if l.lt_running() { "Stop" } else { "Start" }, Some(m(Msg::LtToggle))), bar(l.lt_bar, GOLD)].spacing(12).align_y(Alignment::Center),
        sub(l.lt_status.as_str()),
    ]
    .spacing(10);
    c = c.push(tool_box("Laya trainer", "ramp the tempo every few cycles", open, Message::ToggleBox("laya"), lt));
    card(c).width(Length::FillPortion(1)).into()
}

/// One of three equal columns, so the switches and drop-downs line up row to row.
fn cell<'a>(e: Element<'a, Message>) -> Element<'a, Message> {
    container(e).width(Length::FillPortion(1)).align_y(Alignment::Center).into()
}

fn playback_panel(app: &App) -> Element<'_, Message> {
    let l = &app.lehra;
    let tanpura = row![
        select(opts(lehra::TANPURA_STYLES), &l.tanpura_style, |v| m(Msg::TanpuraStyle(v))),
        select(opts(lehra::TANPURA_FIRSTS), &l.tanpura_first, |v| m(Msg::TanpuraFirst(v))),
        select(opts(lehra::PACES), &l.tanpura_pace, |v| m(Msg::TanpuraPace(v))),
    ]
    .spacing(6)
    .wrap();
    let levels = column![
        level("Lehra", l.lehra_vol as i32, 0..=100, format!("{}%", l.lehra_vol), |v| m(Msg::LehraVol(v as u32))),
        level("Tanpura", l.tanpura_vol as i32, 0..=100, format!("{}%", l.tanpura_vol), |v| m(Msg::TanpuraVol(v as u32))),
        // the tanpura's options start where the sliders start
        row![Space::new().width(LEVEL_LABEL), tanpura].spacing(LEVEL_GAP),
        level("Metronome", l.metronome_vol as i32, 0..=100, format!("{}%", l.metronome_vol), |v| m(Msg::MetronomeVol(v as u32))),
    ]
    .spacing(12);
    let transport = row![
        tip(round_icon(Icon::Stop, 18.0, 46.0, false, false).on_press(m(Msg::Stop)), "Stop"),
        tip(round_icon(if l.is_playing { Icon::Pause } else { Icon::Play }, 26.0, 64.0, false, true).on_press(m(Msg::TogglePlay)), if l.is_playing { "Pause (Space)" } else { "Play (Space)" }),
        tip(round_icon(Icon::Loop, 20.0, 46.0, l.is_looping, false).on_press(m(Msg::ToggleLoop)), if l.is_looping { "Looping: on" } else { "Loop: off" }),
    ]
    .spacing(18)
    .align_y(Alignment::Center);
    let sounds = opts([("classic", "Classic"), ("beep", "Digital Beep"), ("woodblock", "Woodblock")]);
    let options = column![
        row![
            cell(switch("Metronome", l.metronome, |b| m(Msg::Metronome(b)))),
            cell(select(sounds, l.metronome_sound.key(), |v| m(Msg::MetronomeSound(crate::lehra::sounds::ClickSound::from_key(&v).unwrap_or(crate::lehra::sounds::ClickSound::Classic))))),
            cell(select(opts(lehra::SUBDIVISIONS.iter().map(|s| (s.0, s.1))), &l.subdivision.to_string(), |v| m(Msg::Subdivision(v.parse().unwrap_or(1))))),
        ]
        .spacing(12)
        .align_y(Alignment::Center),
        row![
            cell(switch("Khali/Taali Accents", l.accents, |b| m(Msg::Accents(b)))),
            cell(switch("Count-in", l.count_in, |b| m(Msg::CountIn(b)))),
            cell(switch("Keep Screen Awake", l.wake_lock, |b| m(Msg::WakeLock(b)))),
        ]
        .spacing(12)
        .align_y(Alignment::Center),
        row![btn("Studio FX", Message::OpenModal(Modal::Fx)), btn("Presets", Message::OpenModal(Modal::Presets))].spacing(8),
    ]
    .spacing(14);
    card(column![levels, container(transport).center_x(Length::Fill), options].spacing(18)).width(Length::FillPortion(1)).into()
}

fn tools(app: &App) -> Element<'_, Message> {
    let l = &app.lehra;
    // practice timer
    let pt = column![
        row![
            field("Stop after", num_input(&l.pt_amount, |s| m(Msg::PtAmount(s)), Message::Noop, 64.0)),
            select(opts(lehra::PT_UNITS), &l.pt_unit, |v| m(Msg::PtUnit(v))),
        ]
        .spacing(10)
        .align_y(Alignment::Center),
        bar(l.pt_bar, GOLD),
        sub(l.pt_status.as_str()),
    ]
    .spacing(10);
    column![
        tool_box("Practice timer", "stop on sam after a time or number of cycles", app.open.contains("timer"), Message::ToggleBox("timer"), pt),
        tool_box("Record riyaz", "you + the lehra, kept on this device", app.open.contains("rec"), Message::ToggleBox("rec"), recorder_view(app)),
        tool_box("Export audio", "save the lehra as an MP3 or WAV file", app.open.contains("export"), Message::ToggleBox("export"), export_view(app)),
    ]
    .spacing(10)
    .into()
}

fn recorder_view(app: &App) -> Element<'_, Message> {
    let r = &app.lehra.rec;
    let rm = |msg: recorder::Msg| m(Msg::Rec(msg));
    let recording = r.is_recording();
    let head = row![
        button(if recording { icon_label(Icon::Stop, "Stop", iced::Color::from_rgb8(0xff, 0xb0, 0xa4)) } else { icon_label(Icon::Record, "Record", BG) })
            .padding([8, 18])
            .style(if recording { danger_btn } else { primary_btn })
            .on_press_maybe((!r.is_processing()).then(|| rm(recorder::Msg::Toggle))),
        text(recorder::fmt(r.elapsed)).font(SEMI).size(15).color(if recording { RED } else { SUB }),
        container(bar(r.meter, if r.meter > 0.9 { RED } else { GREEN })).width(160),
    ]
    .spacing(14)
    .align_y(Alignment::Center);
    let mut c = column![head, sub(r.status.as_str())].spacing(12);
    for tk in &r.takes {
        let id = tk.id;
        let playing = r.playing.as_ref().is_some_and(|p| p.id == id);
        let pos = r.position(&app.ctx, id);
        let frac = if tk.secs > 0.0 { (pos / tk.secs) as f32 } else { 0.0 };
        let analysis_label = match tk.analysis_progress() {
            Some(p) => format!("Listening… {p}%"),
            None => "Intonation".into(),
        };
        let mut actions = row![
            text(format!("{} · {}", tk.name, recorder::fmt(tk.secs))).font(SEMI).size(13).width(Length::Fill),
            btn_maybe(analysis_label, tk.analysing.is_none().then(|| rm(recorder::Msg::Intonation(id)))),
        ]
        .spacing(8)
        .align_y(Alignment::Center);
        actions = match &tk.saved {
            Some(_) => actions.push(btn("Show in folder", rm(recorder::Msg::Reveal(id)))),
            None => actions.push(btn_maybe(if tk.saving { "Saving…" } else { "Save MP3" }, (!tk.saving).then(|| rm(recorder::Msg::Save(id))))),
        };
        actions = actions.push(tip(icon_btn(Icon::Close, 12.0, Some(rm(recorder::Msg::Delete(id)))), "Delete this take"));
        let player = row![
            icon_btn(if playing { Icon::Pause } else { Icon::Play }, 13.0, Some(rm(recorder::Msg::Play(id)))),
            slider(0.0..=1.0, frac, move |f| m(Msg::Rec(recorder::Msg::Seek(id, f)))).step(0.001_f32).style(slider_style).width(Length::Fill),
            muted(format!("{} / {}", recorder::fmt(pos), recorder::fmt(tk.secs))),
        ]
        .spacing(10)
        .align_y(Alignment::Center);
        let mut item = column![actions, player].spacing(8);
        if r.confirm_delete == Some(id) {
            item = item.push(
                row![
                    t(format!("Delete {}? It hasn't been saved.", tk.name)),
                    button(text("Delete").size(13)).padding([5, 12]).style(danger_btn).on_press(rm(recorder::Msg::Delete(id))),
                    btn("Keep", rm(recorder::Msg::ConfirmDelete(None))),
                ]
                .spacing(10)
                .align_y(Alignment::Center),
            );
        }
        if let Some(e) = &tk.analysis_error {
            item = item.push(sub(format!("Couldn't analyse this take: {e}")));
        }
        if tk.show_report {
            if let Some(rep) = &tk.analysis {
                item = item.push(report_view(rep));
            }
        }
        c = c.push(container(item).padding(12).style(card_style));
    }
    c.into()
}

fn report_view(rep: &crate::tuner::IntonationReport) -> Element<'_, Message> {
    if rep.held_sec < 1.5 {
        return sub("Not enough clear, held singing to judge. Sing some sustained swaras — and use headphones, so the microphone hears only you.").into();
    }
    let summary = row![
        text(format!("{}%", (rep.in_tune * 100.0).round())).font(SEMI).size(14).color(GREEN),
        sub(format!("of held notes in tune (±20 cents) · on average {} cents from the swar", rep.mean_abs_cents.round())),
    ]
    .spacing(6);
    let legend = row![
        row![dot(GREEN, 8.0), text("in tune").size(12).color(GREEN)].spacing(6).align_y(Alignment::Center),
        row![dot(GOLD, 8.0), text("off").size(12).color(GOLD)].spacing(6).align_y(Alignment::Center),
        row![dot(SUB, 8.0), text("glide (not judged)").size(12).color(SUB)].spacing(6).align_y(Alignment::Center)
    ]
    .spacing(14);
    let swaras = row(rep.swaras.iter().filter(|s| s.sec >= 0.4).take(7).map(|s| {
        let drift = if s.mean_cents.abs() >= 10.0 { if s.mean_cents > 0.0 { " sharp" } else { " flat" } } else { "" };
        let q = if s.qualifier.is_empty() { String::new() } else { format!("{} ", s.qualifier) };
        let sign = if s.mean_cents >= 0.0 { "+" } else { "−" };
        tag(format!("{q}{} {sign}{}¢{drift}", s.name, s.mean_cents.abs().round()), !drift.is_empty())
    }))
    .spacing(6)
    .wrap();
    column![summary, muted(format!("{:.1}s voiced / {:.1}s held", rep.voiced_sec, rep.held_sec)), canvas(draw::Intonation { report: rep }).width(Length::Fill).height(180), legend, swaras].spacing(10).into()
}

fn export_view(app: &App) -> Element<'_, Message> {
    let l = &app.lehra;
    let ex = &l.export;
    let em = |msg: export::Msg| m(Msg::Export(msg));
    let job = l.export_job(&app.ctx);
    let running = ex.is_running();
    let mut c = column![
        sub(ex.describe(job.as_ref())),
        row![
            field("Length", num_input(&ex.amount, |s| m(Msg::Export(export::Msg::Amount(s))), Message::Noop, 70.0)),
            select(opts([("min", "minutes"), ("cycles", "cycles")]), &ex.unit, |v| m(Msg::Export(export::Msg::Unit(v)))),
            select(opts([("mp3", "MP3 · 192 kbps"), ("wav", "WAV · 16-bit lossless")]), &ex.format, |v| m(Msg::Export(export::Msg::Format(v)))),
        ]
        .spacing(10)
        .align_y(Alignment::Center),
        row![
            switch("End on sam", ex.end_sam, |b| m(Msg::Export(export::Msg::EndSam(b)))),
            switch("Tanpura", ex.tanpura, |b| m(Msg::Export(export::Msg::Tanpura(b)))),
            switch("Metronome", ex.metronome, |b| m(Msg::Export(export::Msg::Metronome(b)))),
        ]
        .spacing(18),
        row![cta(if running { "Cancel" } else { "Export" }, (running || job.is_some()).then(|| em(export::Msg::Toggle))), bar(ex.bar, GOLD)].spacing(12).align_y(Alignment::Center),
        sub(ex.status.as_str()),
    ]
    .spacing(12);
    for (i, f) in ex.files.iter().enumerate() {
        c = c.push(
            container(
                row![
                    column![text(f.file.as_str()).font(SEMI).size(13), muted(format!("{} · {}", export::format_duration(f.secs), export::format_bytes(f.bytes as f64)))]
                        .spacing(2)
                        .width(Length::Fill),
                    btn("Open", em(export::Msg::Open(i))),
                    btn("Show in folder", em(export::Msg::Reveal(i))),
                    tip(icon_btn(Icon::Close, 12.0, Some(em(export::Msg::Remove(i)))), "Remove"),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            )
            .padding(10)
            .style(card_style),
        );
    }
    c.into()
}

fn beats(app: &App) -> Element<'_, Message> {
    let l = &app.lehra;
    let mut c = column![muted("BEAT INDICATOR")].spacing(12);
    if let Some(d) = l.taal_data() {
        let cycle = d.cycle();
        let lit = if l.is_playing && l.matra_count > 0 { Some(d.matra_in_cycle(l.matra_count as i64)) } else { None };
        let dots = row(cycle.iter().map(|cm| {
            let on = lit == Some(cm.matra);
            let color = match cm.role {
                Some(Role::Sam) => GOLD,
                Some(Role::Khali) => BLUE,
                Some(Role::Taali) => GOLD_LIGHT,
                None => SUB,
            };
            let size = if cm.role.is_some() { 16.0 } else { 12.0 };
            column![
                text(cm.marker.clone()).font(SEMI).size(11).color(color),
                container(Space::new()).width(size).height(size).style(fill_style(if on { color } else { with_alpha(color, 0.25) }, 999.0)),
            ]
            .spacing(4)
            .align_x(Alignment::Center)
            .width(28)
            .into()
        }))
        .spacing(4)
        .align_y(Alignment::End)
        .wrap();
        c = c.push(dots);
        if cycle.iter().any(|cm| !cm.bol.is_empty()) {
            let theka = row(cycle.iter().map(|cm| {
                let on = lit == Some(cm.matra);
                text(cm.bol.clone()).font(if on { SEMI } else { BODY }).size(13).color(if on { GOLD } else { SUB }).width(Length::Shrink).into()
            }))
            .spacing(14)
            .wrap();
            c = c.push(theka);
        }
    } else {
        c = c.push(muted("Select a taal to see its matras."));
    }
    card(c).into()
}

fn info_bar(app: &App) -> Element<'_, Message> {
    let l = &app.lehra;
    let dot = match l.status_kind {
        StatusKind::Playing => GREEN,
        StatusKind::Loading => GOLD_LIGHT,
        StatusKind::Idle => SUB,
    };
    container(
        row![
            container(Space::new()).width(8).height(8).style(fill_style(dot, 999.0)),
            t(l.status.as_str()).width(Length::Fill),
            button(row![icon(Icon::Keyboard, 14.0, SUB), text("Space play/pause · ↑↓ tempo · all shortcuts").font(BODY).size(12)].spacing(7).align_y(Alignment::Center)).padding([4, 8]).style(link_btn(false)).on_press(Message::OpenModal(Modal::Shortcuts)),
            muted("Indian Classical Lehra Player"),
        ]
        .spacing(12)
        .align_y(Alignment::Center),
    )
    .padding([12, 18])
    .style(inset_style)
    .into()
}

/// The transport within reach when the player has scrolled away, or on another page while it plays.
pub fn mini_player(app: &App) -> Option<Element<'_, Message>> {
    let l = &app.lehra;
    let raag = l.raag.as_ref()?;
    let page = app.ctx.page;
    let on_player = matches!(page, Page::Lehra);
    let show = (on_player && l.scroll_y > 520.0) || (!on_player && l.is_playing && page != Page::Games);
    if !show {
        return None;
    }
    let d = l.taal_data();
    let sub_line = [l.instrument.clone(), l.taal.as_deref().map(|t| catalogue::short_taal(t).to_string()), Some(format!("{} BPM", l.bpm))]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" · ");
    let matra = match d {
        Some(d) if l.is_playing && l.matra_count > 0 => format!("{} / {}", d.matra_in_cycle(l.matra_count as i64), d.cycle_length()),
        _ => String::new(),
    };
    let progress = match (d, l.heard_beat(&app.ctx)) {
        (Some(d), Some(b)) => ((b / d.cycle_length().max(1) as f64).rem_euclid(1.0)) as f32,
        _ => 0.0,
    };
    let info = button(column![text(raag.as_str()).font(SEMI).size(14).color(TEXT), muted(sub_line)].spacing(2))
        .padding([2, 4])
        .style(link_btn(false))
        .on_press(Message::LehraTop);
    Some(
        container(
            column![
                bar(progress, GOLD),
                row![
                    info,
                    spacer(),
                    text(matra).font(SEMI).size(14).color(GOLD),
                    round_icon(Icon::Stop, 14.0, 36.0, false, false).on_press(m(Msg::Stop)),
                    round_icon(if l.is_playing { Icon::Pause } else { Icon::Play }, 17.0, 42.0, false, true).on_press(m(Msg::TogglePlay)),
                ]
                .spacing(14)
                .align_y(Alignment::Center)
                .padding([8, 24]),
            ]
            .spacing(0),
        )
        .width(Length::Fill)
        .style(header_style)
        .into(),
    )
}
