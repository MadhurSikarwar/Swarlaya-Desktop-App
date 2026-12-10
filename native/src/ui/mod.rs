//! The views: the header, the page, the footer, toasts, the mini player and
//! the modal on top.

mod carnatic;
mod draw;
mod games;
mod home;
mod lehra;
mod modals;
mod notation;
pub mod style;

use iced::widget::{button, column, container, mouse_area, opaque, row, scrollable, stack, text, Space};
use iced::{Alignment, Element, Length, Padding};

use crate::app::{App, Message, Modal};
use crate::ctx::{Page, ToastKind};
use style::*;

pub const PAGE_SCROLL: &str = "page-scroll";
pub const LEHRA_SEARCH: &str = lehra::SEARCH_INPUT;
const MAX_WIDTH: f32 = 1180.0;

pub fn view(app: &App) -> Element<'_, Message> {
    let page: Element<'_, Message> = match app.ctx.page {
        Page::Home => home::home(app),
        Page::Hindustani => home::hindustani(),
        Page::Lehra => lehra::view(app),
        Page::Carnatic => carnatic::view(app),
        Page::Notation => notation::view(app),
        Page::Games => games::view(app),
        Page::Progress => home::progress(app),
    };
    let body = column![
        container(page).max_width(MAX_WIDTH).padding(Padding { top: 28.0, right: 24.0, bottom: 40.0, left: 24.0 }),
        footer(),
    ]
    .align_x(Alignment::Center)
    .width(Length::Fill);
    let scroll = scrollable(body)
        .id(PAGE_SCROLL)
        .on_scroll(|v| Message::Lehra(crate::lehra::Msg::Scrolled(v.absolute_offset().y)))
        .height(Length::Fill)
        .width(Length::Fill);

    let mut main = column![header(app), scroll];
    if let Some(mini) = lehra::mini_player(app) {
        main = main.push(mini);
    }
    let base = container(main).width(Length::Fill).height(Length::Fill).style(fill_style(BG, 0.0));

    let mut layers = stack![base];
    if !app.ctx.toasts.is_empty() {
        layers = layers.push(toasts(app));
    }
    if let Some(m) = app.modal {
        layers = layers.push(modal_layer(app, m));
    }
    layers.into()
}

fn header(app: &App) -> Element<'_, Message> {
    let page = app.ctx.page;
    let logo = button(
        row![
            text("◎").size(26).color(GOLD),
            column![text("Swaralaya").font(DISPLAY_BOLD).size(19).color(TEXT), text("Indian Classical Practice").font(BODY).size(10).color(SUB)].spacing(0),
        ]
        .spacing(10)
        .align_y(Alignment::Center),
    )
    .padding(4)
    .style(link_btn(false))
    .on_press(Message::Nav(Page::Home));
    let nav = |label: &'static str, target: Page, also: Option<Page>| {
        let active = page == target || also == Some(page);
        button(text(label).font(MEDIUM).size(14)).padding([7, 14]).style(nav_btn(active)).on_press(Message::Nav(target))
    };
    let right = row![
        button(text("Tuner").font(MEDIUM).size(13)).padding([7, 14]).style(ghost_btn).on_press(Message::OpenModal(Modal::Tuner)),
        button(text("Progress").font(MEDIUM).size(13)).padding([7, 14]).style(if page == Page::Progress { primary_btn } else { ghost_btn }).on_press(Message::Nav(Page::Progress)),
        button(text(if app.fullscreen { "⤡" } else { "⤢" }).size(15)).padding([5, 10]).style(ghost_btn).on_press(Message::ToggleFullscreen),
    ]
    .spacing(8)
    .align_y(Alignment::Center);
    container(
        row![
            logo,
            spacer(),
            row![
                nav("Lehra Player", Page::Lehra, Some(Page::Hindustani)),
                nav("Carnatic", Page::Carnatic, None),
                nav("Notation", Page::Notation, None),
                nav("Games", Page::Games, None),
            ]
            .spacing(4),
            spacer(),
            right,
        ]
        .align_y(Alignment::Center)
        .padding([10, 24]),
    )
    .width(Length::Fill)
    .style(header_style)
    .into()
}

fn footer<'a>() -> Element<'a, Message> {
    let link = |label: &'static str, p: Page| button(text(label).font(BODY).size(13)).padding([2, 0]).style(link_btn(false)).on_press(Message::Nav(p));
    let group = |title: &'static str, links: Vec<Element<'a, Message>>| column![text(title).font(SEMI).size(12).color(TEXT), column(links).spacing(4)].spacing(8);
    container(
        column![
            row![
                group("Daily riyaz", vec![link("Lehra Player", Page::Lehra).into(), link("Carnatic Shruti & Talam", Page::Carnatic).into(), link("Riyaz Games", Page::Games).into()]),
                group("Compose", vec![link("Notation Editor", Page::Notation).into()]),
                group("Explore", vec![link("Hindustani tools", Page::Hindustani).into(), link("Your Progress", Page::Progress).into(), link("Home", Page::Home).into()]),
            ]
            .spacing(64),
            row![
                muted("Swaralaya — free practice tools for Indian classical music."),
                spacer(),
                button(text("About").font(BODY).size(12)).padding([2, 0]).style(link_btn(false)).on_press(Message::OpenModal(Modal::About)),
            ]
            .align_y(Alignment::Center),
        ]
        .spacing(28)
        .max_width(MAX_WIDTH),
    )
    .padding([32, 24])
    .width(Length::Fill)
    .center_x(Length::Fill)
    .style(|_| iced::widget::container::Style {
        border: iced::Border { color: BORDER, width: 1.0, radius: 0.0.into() },
        background: Some(iced::Background::Color(iced::Color::from_rgba8(255, 255, 255, 0.015))),
        ..Default::default()
    })
    .into()
}

fn toasts(app: &App) -> Element<'_, Message> {
    let items = app.ctx.toasts.iter().map(|t| {
        let color = match t.kind {
            ToastKind::Info => GOLD,
            ToastKind::Success => GREEN,
            ToastKind::Error => RED,
        };
        let close = button(text("×").size(16)).padding([0, 6]).style(link_btn(false)).on_press(Message::DismissToast(t.id));
        container(row![text(t.text.as_str()).font(BODY).size(13).color(TEXT).width(Length::Fill), close].spacing(10).align_y(Alignment::Center))
            .padding([10, 14])
            .width(380)
            .style(toast_style(color))
            .into()
    });
    container(column(items).spacing(8).align_x(Alignment::End))
        .width(Length::Fill)
        .height(Length::Fill)
        .align_x(Alignment::End)
        .align_y(Alignment::End)
        .padding(Padding { top: 0.0, right: 20.0, bottom: 84.0, left: 0.0 })
        .into()
}

fn modal_layer(app: &App, m: Modal) -> Element<'_, Message> {
    let (title, body, wide): (&str, Element<'_, Message>, bool) = modals::content(app, m);
    let close = button(text("×").size(22)).padding([0, 8]).style(link_btn(false)).on_press(Message::CloseModal);
    let card = container(
        column![row![panel_title(title).size(16), spacer(), close].align_y(Alignment::Center), scrollable(body).height(Length::Shrink)]
            .spacing(16),
    )
    .padding(24)
    .max_width(if wide { 760.0 } else { 520.0 })
    .max_height(760)
    .style(modal_style);
    // a click on the backdrop closes the modal; the card itself swallows clicks
    let backdrop = mouse_area(container(Space::new()).width(Length::Fill).height(Length::Fill).style(backdrop_style)).on_press(if m == Modal::QuitConfirm {
        Message::Quit(false)
    } else {
        Message::CloseModal
    });
    stack![backdrop, container(opaque(card)).center(Length::Fill).padding(24)].into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::Store;

    /// Every page and modal builds, empty and with something selected.
    #[test]
    fn every_view_builds() {
        let (mut app, _) = App::with_store(Store::memory());
        let pages = [Page::Home, Page::Hindustani, Page::Lehra, Page::Carnatic, Page::Notation, Page::Games, Page::Progress];
        let modals = [
            Modal::Shortcuts,
            Modal::Presets,
            Modal::Fx,
            Modal::Tuner,
            Modal::Stats,
            Modal::NotationHelp,
            Modal::NotationLibrary,
            Modal::About,
            Modal::QuitConfirm,
        ];
        let check = |app: &App| {
            for m in modals {
                let _ = modals::content(app, m);
            }
            let _ = view(app);
        };
        for p in pages {
            app.ctx.page = p;
            check(&app);
        }
        // with a lehra selected, every collapsible section open and the finder searching
        let _ = app.lehra.select_by_names(&mut app.ctx, "Sitar", Some("Teentaal (16 beats)"), Some("Bhimpalasi"), None);
        for b in ["laya", "timer", "rec", "export"] {
            app.open.insert(b);
        }
        app.lehra.search = "teen".into();
        app.ctx.page = Page::Lehra;
        check(&app);
        // notation: vocal, Hindi, Paluskar, every taal
        let _ = app.notation.update(crate::notation::Msg::Mode(crate::notation::Mode::Vocal), &mut app.ctx);
        let _ = app.notation.update(crate::notation::Msg::Lang(crate::notation::Lang::Hi), &mut app.ctx);
        let _ = app.notation.update(crate::notation::Msg::System(crate::notation::System::Paluskar), &mut app.ctx);
        app.ctx.page = Page::Notation;
        check(&app);
        for t in crate::notation::TAALS.iter() {
            let _ = app.notation.update(crate::notation::Msg::Taal(t.id.into()), &mut app.ctx);
            let _ = view(&app);
        }
        // games: each panel
        app.ctx.page = Page::Games;
        for p in [crate::games::Panel::Swar, crate::games::Panel::Sam] {
            let _ = app.games.update(crate::games::Msg::Open(p), &mut app.ctx);
            check(&app);
        }
        // carnatic: a custom suladi tala
        let _ = app.carnatic.update(crate::carnatic::Msg::Tala("custom".into()), &mut app.ctx);
        app.ctx.page = Page::Carnatic;
        check(&app);
    }
}
