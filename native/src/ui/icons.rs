//! The app's icons, drawn as vectors on a 24-unit grid: thin rounded
//! strokes and solid fills, so they stay crisp at any size and take the
//! theme's colours (instead of symbol characters from a fallback font).

use std::f32::consts::PI;

use iced::border::Radius;
use iced::mouse;
use iced::widget::canvas::{self, path::Arc, Frame, Geometry, LineCap, LineJoin, Path, Stroke};
use iced::widget::{button, canvas as canvas_widget, container, row, text};
use iced::{Alignment, Color, Element, Length, Point, Radians, Rectangle, Renderer, Size, Theme};

use super::style::*;
use crate::app::Message;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    Play,
    Pause,
    Stop,
    Record,
    Loop,
    Expand,
    Collapse,
    Close,
    Plus,
    Minus,
    ChevronDown,
    ChevronRight,
    ChevronLeft,
    Star,
    StarOutline,
    Undo,
    Redo,
    Lock,
    Clock,
    Note,
    Waveform,
    Drone,
    Gauge,
    Target,
    Pen,
    Check,
    Heart,
    HeartOutline,
    Keyboard,
    Help,
    /// The Swaralaya mark: a ring of matras around a bindu.
    Mark,
}

struct Glyph {
    icon: Icon,
    color: Color,
}

impl<M> canvas::Program<M> for Glyph {
    type State = ();

    fn draw(&self, _: &(), renderer: &Renderer, _: &Theme, bounds: Rectangle, _: mouse::Cursor) -> Vec<Geometry> {
        let mut f = Frame::new(renderer, bounds.size());
        let side = bounds.width.min(bounds.height);
        let pen = Pen { s: side / 24.0, ox: (bounds.width - side) / 2.0, oy: (bounds.height - side) / 2.0, color: self.color };
        pen.paint(&mut f, self.icon);
        vec![f.into_geometry()]
    }
}

/// Maps the 24-unit grid onto the frame.
struct Pen {
    s: f32,
    ox: f32,
    oy: f32,
    color: Color,
}

impl Pen {
    fn p(&self, x: f32, y: f32) -> Point {
        Point::new(self.ox + x * self.s, self.oy + y * self.s)
    }

    fn stroke(&self) -> Stroke<'static> {
        Stroke::default().with_color(self.color).with_width((1.8 * self.s).max(1.1)).with_line_cap(LineCap::Round).with_line_join(LineJoin::Round)
    }

    fn line(&self, f: &mut Frame, pts: &[(f32, f32)]) {
        let path = Path::new(|b| {
            b.move_to(self.p(pts[0].0, pts[0].1));
            for &(x, y) in &pts[1..] {
                b.line_to(self.p(x, y));
            }
        });
        f.stroke(&path, self.stroke());
    }

    fn polygon(&self, f: &mut Frame, pts: &[(f32, f32)]) {
        let path = Path::new(|b| {
            b.move_to(self.p(pts[0].0, pts[0].1));
            for &(x, y) in &pts[1..] {
                b.line_to(self.p(x, y));
            }
            b.close();
        });
        f.fill(&path, self.color);
        // a stroke of the same colour softens the corners
        f.stroke(&path, self.stroke().with_width((1.4 * self.s).max(1.0)));
    }

    fn rect(&self, f: &mut Frame, x: f32, y: f32, w: f32, h: f32, r: f32, filled: bool) {
        let path = Path::rounded_rectangle(self.p(x, y), Size::new(w * self.s, h * self.s), Radius::from(r * self.s));
        if filled {
            f.fill(&path, self.color);
        } else {
            f.stroke(&path, self.stroke());
        }
    }

    fn circle(&self, f: &mut Frame, x: f32, y: f32, r: f32, filled: bool) {
        let path = Path::circle(self.p(x, y), r * self.s);
        if filled {
            f.fill(&path, self.color);
        } else {
            f.stroke(&path, self.stroke());
        }
    }

    /// An arc (degrees, clockwise from 3 o'clock), with an arrowhead at its end when asked.
    fn arc(&self, f: &mut Frame, cx: f32, cy: f32, r: f32, from: f32, to: f32, arrow: bool) {
        let (a0, a1) = (from.to_radians(), to.to_radians());
        let path = Path::new(|b| {
            b.arc(Arc { center: self.p(cx, cy), radius: r * self.s, start_angle: Radians(a0), end_angle: Radians(a1) });
        });
        f.stroke(&path, self.stroke());
        if arrow {
            let tip = (cx + r * a1.cos(), cy + r * a1.sin());
            let dir = if a1 > a0 { (-a1.sin(), a1.cos()) } else { (a1.sin(), -a1.cos()) };
            self.arrowhead(f, tip, dir);
        }
    }

    fn arrowhead(&self, f: &mut Frame, tip: (f32, f32), dir: (f32, f32)) {
        let len = 3.6;
        let back = |turn: f32| {
            let (c, s) = (turn.cos(), turn.sin());
            let (dx, dy) = (-dir.0 * c + dir.1 * s, -dir.0 * s - dir.1 * c);
            (tip.0 + dx * len, tip.1 + dy * len)
        };
        let (l, r) = (back(0.65), back(-0.65));
        self.line(f, &[l, tip, r]);
    }

    fn star(&self, f: &mut Frame, filled: bool) {
        let pts: Vec<(f32, f32)> = (0..10)
            .map(|i| {
                let a = -PI / 2.0 + i as f32 * PI / 5.0;
                let r = if i % 2 == 0 { 9.0 } else { 3.9 };
                (12.0 + r * a.cos(), 12.8 + r * a.sin())
            })
            .collect();
        if filled {
            self.polygon(f, &pts);
        } else {
            let mut closed = pts.clone();
            closed.push(pts[0]);
            self.line(f, &closed);
        }
    }

    fn paint(&self, f: &mut Frame, icon: Icon) {
        match icon {
            Icon::Play => self.polygon(f, &[(8.5, 5.5), (19.0, 12.0), (8.5, 18.5)]),
            Icon::Pause => {
                self.rect(f, 6.8, 5.5, 3.7, 13.0, 1.2, true);
                self.rect(f, 13.5, 5.5, 3.7, 13.0, 1.2, true);
            }
            Icon::Stop => self.rect(f, 6.5, 6.5, 11.0, 11.0, 2.2, true),
            Icon::Record => self.circle(f, 12.0, 12.0, 5.5, true),
            Icon::Loop => self.arc(f, 12.0, 12.0, 7.0, -40.0, 250.0, true),
            Icon::Expand => {
                self.line(f, &[(5.0, 9.5), (5.0, 5.0), (9.5, 5.0)]);
                self.line(f, &[(14.5, 5.0), (19.0, 5.0), (19.0, 9.5)]);
                self.line(f, &[(19.0, 14.5), (19.0, 19.0), (14.5, 19.0)]);
                self.line(f, &[(9.5, 19.0), (5.0, 19.0), (5.0, 14.5)]);
            }
            Icon::Collapse => {
                self.line(f, &[(9.5, 5.0), (9.5, 9.5), (5.0, 9.5)]);
                self.line(f, &[(14.5, 5.0), (14.5, 9.5), (19.0, 9.5)]);
                self.line(f, &[(19.0, 14.5), (14.5, 14.5), (14.5, 19.0)]);
                self.line(f, &[(5.0, 14.5), (9.5, 14.5), (9.5, 19.0)]);
            }
            Icon::Close => {
                self.line(f, &[(6.5, 6.5), (17.5, 17.5)]);
                self.line(f, &[(17.5, 6.5), (6.5, 17.5)]);
            }
            Icon::Plus => {
                self.line(f, &[(12.0, 5.5), (12.0, 18.5)]);
                self.line(f, &[(5.5, 12.0), (18.5, 12.0)]);
            }
            Icon::Minus => self.line(f, &[(5.5, 12.0), (18.5, 12.0)]),
            Icon::ChevronDown => self.line(f, &[(7.0, 9.5), (12.0, 14.5), (17.0, 9.5)]),
            Icon::ChevronRight => self.line(f, &[(9.5, 7.0), (14.5, 12.0), (9.5, 17.0)]),
            Icon::ChevronLeft => self.line(f, &[(14.5, 7.0), (9.5, 12.0), (14.5, 17.0)]),
            Icon::Star => self.star(f, true),
            Icon::StarOutline => self.star(f, false),
            Icon::Undo | Icon::Redo => {
                // drawn as undo; redo is its mirror image
                let x = |v: f32| if icon == Icon::Redo { 24.0 - v } else { v };
                let path = Path::new(|b| {
                    b.move_to(self.p(x(5.0), 10.0));
                    b.line_to(self.p(x(14.0), 10.0));
                    b.bezier_curve_to(self.p(x(17.4), 10.0), self.p(x(19.5), 12.3), self.p(x(19.5), 15.0));
                    b.bezier_curve_to(self.p(x(19.5), 17.6), self.p(x(17.4), 19.0), self.p(x(14.5), 19.0));
                    b.line_to(self.p(x(11.0), 19.0));
                });
                f.stroke(&path, self.stroke());
                self.line(f, &[(x(9.0), 6.0), (x(5.0), 10.0), (x(9.0), 14.0)]);
            }
            Icon::Lock => {
                self.rect(f, 5.5, 10.5, 13.0, 9.5, 2.2, false);
                let path = Path::new(|b| {
                    b.move_to(self.p(8.5, 10.5));
                    b.line_to(self.p(8.5, 7.8));
                    b.arc(Arc { center: self.p(12.0, 7.8), radius: 3.5 * self.s, start_angle: Radians(PI), end_angle: Radians(2.0 * PI) });
                    b.line_to(self.p(15.5, 10.5));
                });
                f.stroke(&path, self.stroke());
                self.circle(f, 12.0, 15.2, 1.3, true);
            }
            Icon::Clock => {
                self.circle(f, 12.0, 12.0, 8.5, false);
                self.line(f, &[(12.0, 7.0), (12.0, 12.0), (15.5, 14.2)]);
            }
            Icon::Note => {
                // a quaver: head, stem and flag
                let head = Path::new(|b| {
                    b.ellipse(canvas::path::arc::Elliptical {
                        center: self.p(9.2, 17.2),
                        radii: iced::Vector::new(3.4 * self.s, 2.6 * self.s),
                        rotation: Radians(-0.35),
                        start_angle: Radians(0.0),
                        end_angle: Radians(2.0 * PI),
                    })
                });
                f.fill(&head, self.color);
                self.line(f, &[(12.3, 16.2), (12.3, 4.5)]);
                let flag = Path::new(|b| {
                    b.move_to(self.p(12.3, 4.5));
                    b.bezier_curve_to(self.p(13.2, 7.4), self.p(18.0, 8.0), self.p(17.0, 12.5));
                });
                f.stroke(&flag, self.stroke());
            }
            Icon::Waveform => {
                for (x, h) in [(4.0, 4.0), (7.2, 9.0), (10.4, 14.0), (13.6, 8.0), (16.8, 12.0), (20.0, 5.0)] {
                    self.line(f, &[(x, 12.0 - h / 2.0), (x, 12.0 + h / 2.0)]);
                }
            }
            Icon::Drone => {
                self.circle(f, 6.5, 12.0, 1.9, true);
                for r in [5.0, 9.0, 13.0] {
                    self.arc(f, 6.5, 12.0, r, -38.0, 38.0, false);
                }
            }
            Icon::Gauge => {
                self.arc(f, 12.0, 15.5, 8.5, 180.0, 360.0, false);
                for a in [200.0_f32, 240.0, 270.0, 300.0, 340.0] {
                    let r = a.to_radians();
                    self.line(f, &[(12.0 + 6.2 * r.cos(), 15.5 + 6.2 * r.sin()), (12.0 + 7.4 * r.cos(), 15.5 + 7.4 * r.sin())]);
                }
                self.line(f, &[(12.0, 15.5), (15.6, 9.6)]);
                self.circle(f, 12.0, 15.5, 1.8, true);
            }
            Icon::Target => {
                self.circle(f, 12.0, 12.0, 8.5, false);
                self.circle(f, 12.0, 12.0, 4.6, false);
                self.circle(f, 12.0, 12.0, 1.6, true);
            }
            Icon::Pen => {
                self.line(f, &[(15.5, 5.0), (19.0, 8.5), (9.0, 18.5), (4.8, 19.2), (5.5, 15.0), (15.5, 5.0)]);
                self.line(f, &[(13.2, 7.3), (16.7, 10.8)]);
            }
            Icon::Check => self.line(f, &[(5.5, 12.5), (10.0, 17.0), (18.5, 7.5)]),
            Icon::Heart | Icon::HeartOutline => {
                let path = Path::new(|b| {
                    b.move_to(self.p(12.0, 19.5));
                    b.bezier_curve_to(self.p(6.0, 15.2), self.p(3.6, 12.2), self.p(3.6, 9.2));
                    b.bezier_curve_to(self.p(3.6, 6.6), self.p(5.6, 4.8), self.p(8.0, 4.8));
                    b.bezier_curve_to(self.p(9.7, 4.8), self.p(11.1, 5.8), self.p(12.0, 7.3));
                    b.bezier_curve_to(self.p(12.9, 5.8), self.p(14.3, 4.8), self.p(16.0, 4.8));
                    b.bezier_curve_to(self.p(18.4, 4.8), self.p(20.4, 6.6), self.p(20.4, 9.2));
                    b.bezier_curve_to(self.p(20.4, 12.2), self.p(18.0, 15.2), self.p(12.0, 19.5));
                    b.close();
                });
                if icon == Icon::Heart {
                    f.fill(&path, self.color);
                }
                f.stroke(&path, self.stroke());
            }
            Icon::Keyboard => {
                self.rect(f, 3.0, 6.5, 18.0, 11.0, 2.2, false);
                for (x, y) in [(7.0, 10.0), (10.3, 10.0), (13.6, 10.0), (17.0, 10.0)] {
                    self.circle(f, x, y, 0.85, true);
                }
                self.line(f, &[(8.5, 14.0), (15.5, 14.0)]);
            }
            Icon::Help => {
                self.circle(f, 12.0, 12.0, 8.5, false);
                let hook = Path::new(|b| {
                    b.move_to(self.p(9.6, 9.9));
                    b.bezier_curve_to(self.p(9.6, 6.9), self.p(14.6, 6.9), self.p(14.6, 9.9));
                    b.bezier_curve_to(self.p(14.6, 11.6), self.p(12.0, 11.8), self.p(12.0, 13.6));
                });
                f.stroke(&hook, self.stroke());
                self.circle(f, 12.0, 16.6, 1.05, true);
            }
            Icon::Mark => {
                self.circle(f, 12.0, 12.0, 9.5, false);
                for i in 0..8 {
                    let a = -PI / 2.0 + i as f32 * PI / 4.0;
                    self.circle(f, 12.0 + 5.6 * a.cos(), 12.0 + 5.6 * a.sin(), if i == 0 { 1.25 } else { 0.8 }, true);
                }
                self.circle(f, 12.0, 12.0, 1.9, true);
            }
        }
    }
}

/// An icon at `size` pixels square.
pub fn icon<'a>(icon: Icon, size: f32, color: Color) -> Element<'a, Message> {
    canvas_widget(Glyph { icon, color }).width(size).height(size).into()
}

/// A round transport button with its icon in the centre (dark on the gold one, gold when lit).
pub fn round_icon<'a>(i: Icon, size: f32, diameter: f32, lit: bool, big: bool) -> button::Button<'a, Message> {
    let color = if big {
        BG
    } else if lit {
        GOLD
    } else {
        TEXT
    };
    button(container(icon(i, size, color)).center(Length::Fill)).padding(0).width(diameter).height(diameter).style(round_btn(lit, big))
}

/// A quiet button holding only an icon (fullscreen, undo, delete).
pub fn icon_btn<'a>(i: Icon, size: f32, msg: Option<Message>) -> button::Button<'a, Message> {
    let color = if msg.is_some() { TEXT } else { MUTED };
    button(container(icon(i, size, color)).center(Length::Shrink)).padding([7, 10]).style(ghost_btn).on_press_maybe(msg)
}

/// A bare icon that acts like a link (closing a toast or a dialog).
pub fn icon_link<'a>(i: Icon, size: f32, msg: Message) -> button::Button<'a, Message> {
    button(icon(i, size, SUB)).padding(4).style(link_btn(false)).on_press(msg)
}

/// A labelled button with an icon before its text.
pub fn icon_label<'a>(i: Icon, label: &'a str, color: Color) -> Element<'a, Message> {
    row![icon(i, 14.0, color), text(label).font(SEMI).size(14)].spacing(8).align_y(Alignment::Center).into()
}

/// Three stars, `n` of them earned.
pub fn stars<'a>(n: u32, size: f32) -> Element<'a, Message> {
    row((0..3).map(|i| if i < n { icon(Icon::Star, size, GOLD) } else { icon(Icon::StarOutline, size, with_alpha(GOLD, 0.55)) })).spacing(size * 0.18).into()
}

/// A small coloured dot (legends).
pub fn dot<'a>(color: Color, size: f32) -> Element<'a, Message> {
    container(iced::widget::Space::new()).width(size).height(size).style(fill_style(color, 999.0)).into()
}
