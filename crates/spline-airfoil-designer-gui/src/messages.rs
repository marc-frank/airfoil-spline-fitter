//! The status line and the message log (Logbook section 7.5): one line in
//! the frame that never wraps, and the session's last 200 messages in a
//! popover over the line's right end.

use std::collections::VecDeque;

use eframe::egui::{self, Align, Layout, RichText, Sense, Ui};

use crate::app::App;
use crate::theme::{size, typeface, Glyph, Palette};
use crate::widgets;

/// How many messages the log keeps: the session's last.
pub const KEPT: usize = 200;

/// What a message is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Pencil text: what happened, as it should.
    Ordinary,
    /// A problem (a tolerance missed, a solver that did not converge): its
    /// lamp, then ink text.
    Problem(Glyph),
    /// An error: the alert cross, then ink text, and the error chime.
    Error,
}

impl Kind {
    /// The glyph before the text, in alert (a cancelled run's square in
    /// pencil).
    pub fn glyph(self) -> Option<Glyph> {
        match self {
            Kind::Ordinary => None,
            Kind::Problem(lamp) => Some(lamp),
            Kind::Error => Some(Glyph::Cross),
        }
    }

    /// The word a copied message says it with.
    fn word(self) -> &'static str {
        match self {
            Kind::Ordinary => "",
            Kind::Problem(_) => "problem",
            Kind::Error => "error",
        }
    }
}

/// A message of the session.
#[derive(Debug, Clone, PartialEq)]
pub struct Message {
    pub text: String,
    pub kind: Kind,
    /// When it was said, "08:01:12".
    pub time: String,
    /// Its place in the session's messages, counted from the first.
    number: u64,
    /// The log was open when it was said, or has been since.
    seen: bool,
}

/// The session's messages, newest first; the errors among them not seen
/// yet are what the message log icon counts.
#[derive(Default)]
pub struct Messages {
    list: VecDeque<Message>,
    /// Messages said in the session: the next one's number.
    said: u64,
    /// The popover is open.
    pub open: bool,
    /// It lists only the errors.
    pub errors_only: bool,
}

/// The time of day now: "08:01:12".
fn now() -> String {
    spline_airfoil_designer::project::now_iso().chars().skip(11).take(8).collect()
}

impl Messages {
    /// Keeps a message. The same message said again moves to now rather
    /// than filling the log (a key held on a blocked action); not seen
    /// again until the log is opened.
    pub fn add(&mut self, text: &str, kind: Kind) {
        self.add_seen(text, kind, self.open);
    }

    /// Keeps a message already seen: the end of a job that counts the
    /// failures the log lists, which the icon counts once, as those.
    pub fn add_seen(&mut self, text: &str, kind: Kind, seen: bool) {
        if text.trim().is_empty() {
            return;
        }
        let time = now();
        let seen = seen || self.open;
        match self.list.front_mut().filter(|m| m.text == text && m.kind == kind) {
            Some(same) => {
                same.time = time;
                same.seen &= seen;
            }
            None => {
                self.list.push_front(Message { text: text.to_string(), kind, time, number: self.said, seen });
                self.said += 1;
                self.list.truncate(KEPT);
            }
        }
    }

    /// The errors in the log not seen yet: the icon's count. An error the
    /// log no longer keeps is not counted, nor one said again.
    pub fn unseen_errors(&self) -> usize {
        self.list.iter().filter(|m| m.kind == Kind::Error && !m.seen).count()
    }

    /// The number the next message gets: a job notes it at its start, to
    /// count its failures the log still keeps at its end.
    pub fn next_number(&self) -> u64 {
        self.said
    }

    /// The errors said from message `first` on that the log keeps once one
    /// more message is said (the job's end, which takes a place).
    pub fn errors_kept_since(&self, first: u64) -> usize {
        let since = |m: &&Message| m.number >= first && m.kind == Kind::Error;
        let kept = self.list.iter().filter(since).count();
        let dropped = self.list.len() >= KEPT && self.list.back().as_ref().is_some_and(since);
        kept - usize::from(dropped)
    }

    /// The messages, newest first; with `errors_only`, the errors.
    pub fn shown(&self, errors_only: bool) -> impl Iterator<Item = &Message> {
        self.list.iter().filter(move |m| !errors_only || m.kind == Kind::Error)
    }

    /// The messages shown, as text: a line each, its time, what it is and
    /// its text, tab separated, so they paste into a spreadsheet as cells.
    pub fn text(&self, errors_only: bool) -> String {
        self.shown(errors_only).map(|m| format!("{}\t{}\t{}\n", m.time, m.kind.word(), m.text)).collect()
    }

    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.list.len()
    }

    /// Opens or closes the popover; opened, its errors are seen.
    pub fn set_open(&mut self, open: bool) {
        self.open = open;
        if open {
            for m in &mut self.list {
                m.seen = true;
            }
        }
    }
}

/// Paints a message's glyph centred at `at`: a lamp in its 10-point box,
/// in alert (a cancelled run's square in pencil).
pub fn paint_glyph(ui: &Ui, p: &Palette, kind: Kind, at: egui::Pos2) {
    let Some(glyph) = kind.glyph() else { return };
    let color = if glyph == Glyph::LampCancelled { p.pencil } else { p.alert };
    glyph.paint(ui.painter(), at, size::LAMP, color);
}

impl App {
    /// The status line (26, frame): the latest message on one line, after
    /// its glyph, cut with an ellipsis and whole on hover; at the right the
    /// way back to a hidden log, the message log icon with the errors not
    /// seen yet, and the size grip.
    pub(crate) fn status_bar(&mut self, ui: &mut Ui) {
        let p = &self.palette.clone();
        let mut show_log = false;
        let margin = egui::Margin { left: size::LABEL_GAP as i8, right: size::LABEL_GAP as i8, top: 0, bottom: 0 };
        let maximized = ui.input(|i| i.viewport().maximized.unwrap_or(false));
        // The rule over the line is its own top pixel (painted last), so
        // the message log icon is as tall as every control.
        let panel = egui::Panel::bottom("status")
            .exact_size(size::STATUS_HEIGHT)
            .show_separator_line(false)
            .frame(egui::Frame::new().fill(p.frame).inner_margin(margin));
        let mut icon = None;
        panel.show(ui, |ui| {
            ui.spacing_mut().item_spacing.x = size::CONTROL_GAP;
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                // Room for the size grip in the window's corner.
                if !maximized {
                    ui.add_space(size::GRIP - size::LABEL_GAP + size::CONTROL_GAP);
                }
                icon = Some(self.message_log_icon(ui, p));
                // The log hidden, the way back is here.
                if !self.explorer_visible
                    && widgets::flat_icon_button(ui, p, Glyph::ChevronUp, "Show the project explorer (Ctrl+Shift+E)").clicked()
                {
                    show_log = true;
                }
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| self.status_text(ui, p));
            });
            // The size grip in the window's corner (none when maximized).
            if !maximized {
                let corner = ui.max_rect().right_bottom() + egui::vec2(margin.right as f32, margin.bottom as f32);
                widgets::size_grip(ui, p, corner);
            }
            let line = ui.max_rect().expand2(egui::vec2(margin.left as f32, 0.0));
            ui.painter().hline(line.x_range(), line.top() + 0.5, egui::Stroke::new(1.0, p.rule));
        });
        if show_log {
            self.set_explorer_visible(true);
        }
        if let Some(icon) = icon {
            self.message_log(ui.ctx(), p, &icon);
        }
    }

    /// The latest message: its glyph, then its text, ink for a problem or
    /// an error, pencil otherwise; one line, never wrapping.
    fn status_text(&self, ui: &mut Ui, p: &Palette) {
        let kind = self.status_kind;
        if kind.glyph().is_some() {
            let (rect, _) = ui.allocate_exact_size(egui::vec2(size::LAMP, ui.available_height()), Sense::hover());
            paint_glyph(ui, p, kind, rect.center());
            ui.add_space(size::CONTROL_GAP);
        }
        let color = if kind == Kind::Ordinary { p.pencil } else { p.ink };
        ui.add(egui::Label::new(RichText::new(&self.status).color(color)).truncate()).on_hover_text(&self.status);
    }

    /// The message log's icon (three lines): with the count of errors not
    /// seen yet in alert at its right while there are some. A click opens
    /// or closes the log.
    fn message_log_icon(&mut self, ui: &mut Ui, p: &Palette) -> egui::Response {
        let unseen = self.messages.unseen_errors();
        let count = (unseen > 0).then(|| unseen.to_string());
        let font = crate::fonts::bold_id(typeface::BASE);
        let count_width = count.as_ref().map_or(0.0, |c| crate::fonts::layout_width(ui, c, &font) + size::CONTROL_GAP);
        let (rect, response) = ui.allocate_exact_size(egui::vec2(size::CONTROL_HEIGHT + count_width, size::CONTROL_HEIGHT), Sense::click());
        let fill = if response.is_pointer_button_down_on() || self.messages.open {
            Some(p.selected)
        } else if response.hovered() {
            Some(p.raised)
        } else {
            None
        };
        if let Some(fill) = fill {
            ui.painter().rect_filled(rect, widgets::control_radius(), fill);
        }
        // With the keys, a border in the edge grey, as a field's.
        if response.has_focus() {
            ui.painter().add(widgets::focus_border(p, rect, widgets::control_radius()));
        }
        let glyph_at = egui::pos2(rect.left() + size::CONTROL_HEIGHT / 2.0, rect.center().y);
        Glyph::Messages.paint(ui.painter(), glyph_at, size::GLYPH, p.ink);
        if let Some(count) = &count {
            let at = egui::pos2(rect.left() + size::CONTROL_HEIGHT - size::CONTROL_GAP, rect.center().y);
            ui.painter().text(at, egui::Align2::LEFT_CENTER, count, font, p.alert);
        }
        let tip = match unseen {
            0 => "The messages of this session".to_string(),
            1 => "The messages of this session: 1 error not seen yet".to_string(),
            n => format!("The messages of this session: {n} errors not seen yet"),
        };
        response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, "Messages"));
        let response = response.on_hover_text(tip);
        if response.clicked() {
            self.messages.set_open(!self.messages.open);
        }
        response
    }

    /// The message log, a level-1 popover over the status line's right
    /// end, 520 x 320, smaller where the window leaves less above the
    /// status line: "Errors only" and the copy icon, then the messages,
    /// newest first, each with its time and glyph. Esc or a click outside
    /// closes it.
    fn message_log(&mut self, ctx: &egui::Context, p: &Palette, icon: &egui::Response) {
        if !self.messages.open {
            return;
        }
        let content = ctx.content_rect();
        let bottom = icon.rect.top() - size::CONTROL_GAP;
        let w = size::MESSAGE_LOG[0].min(content.width());
        let h = size::MESSAGE_LOG[1].min(bottom - content.top()).max(size::BAR_HEIGHT + 2.0 * size::INSET + 2.0);
        let right = (icon.rect.right() + size::CONTROL_GAP).min(content.right());
        let position = egui::pos2((right - w).max(content.left()), (bottom - h).max(content.top()));
        let inner = egui::vec2(w - 2.0 * size::INSET - 2.0, h - 2.0 * size::INSET - 2.0);
        let mut copy = None;
        let area = egui::Area::new(egui::Id::unique("message_log")).order(egui::Order::Foreground).fixed_pos(position).show(ctx, |ui| {
            let frame = egui::Frame::new()
                .fill(p.sheet)
                .stroke(egui::Stroke::new(1.0, p.rule))
                .corner_radius(egui::CornerRadius::same(size::MENU_RADIUS))
                // The theme's level-1 elevation.
                .shadow(ctx.global_style().visuals.popup_shadow)
                .inner_margin(egui::Margin::same(size::INSET as i8));
            frame.show(ui, |ui| {
                ui.set_width(inner.x);
                ui.set_height(inner.y);
                ui.spacing_mut().item_spacing.y = size::CONTROL_GAP;
                ui.horizontal(|ui| {
                    let mut errors_only = self.messages.errors_only;
                    if widgets::checkbox(ui, p, &mut errors_only, "Errors only").changed() {
                        self.messages.errors_only = errors_only;
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let any = self.messages.shown(self.messages.errors_only).next().is_some();
                        let tip = "Copy the messages as text: a line each with its time, tab separated";
                        let button = widgets::copy_button(ui, p, any, tip);
                        if button.clicked() {
                            copy = Some(button);
                        }
                    });
                });
                let list = ui.available_rect_before_wrap();
                ui.painter().hline(list.x_range(), list.top() - 0.5, egui::Stroke::new(1.0, p.rule));
                let errors_only = self.messages.errors_only;
                if self.messages.shown(errors_only).next().is_none() {
                    let hint = if errors_only { "No errors in this session." } else { "No messages yet." };
                    let (rect, response) = ui.allocate_exact_size(list.size(), Sense::hover());
                    crate::plots::centred_hint(ui.painter(), rect, hint, p.pencil, size::INSET);
                    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, hint));
                    return;
                }
                crate::theme::scroll_handles(ui, p);
                let time_width = crate::fonts::layout_width(ui, "00:00:00", &egui::FontId::proportional(typeface::BASE));
                egui::ScrollArea::vertical().id_salt("message_log_list").auto_shrink([false, false]).show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    let width = ui.available_width();
                    for m in self.messages.shown(errors_only) {
                        message_row(ui, p, m, width, time_width);
                    }
                });
            });
        });
        if let Some(button) = copy {
            let text = self.messages.text(self.messages.errors_only);
            match crate::parent::copy_text(ctx, text) {
                Ok(()) => {
                    widgets::mark_copied(ctx, &button);
                    self.set_status("Copied the messages");
                }
                Err(e) => self.fail(format!("Could not copy the messages: {e}")),
            }
        }
        let escape = ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
        if escape || (area.response.clicked_elsewhere() && !icon.clicked() && !icon.hovered()) {
            self.messages.set_open(false);
        }
    }
}

/// A message of the log: its time in pencil, its glyph, its text (ink for
/// a problem or an error, pencil otherwise), wrapped under itself.
fn message_row(ui: &mut Ui, p: &Palette, m: &Message, width: f32, time_width: f32) {
    let font = egui::FontId::proportional(typeface::BASE);
    let text_left = time_width + size::LABEL_GAP + size::GLYPH + size::CONTROL_GAP;
    let color = if m.kind == Kind::Ordinary { p.pencil } else { p.ink };
    let galley = ui.painter().layout(m.text.clone(), font.clone(), color, (width - text_left).max(40.0));
    let pad = (size::ROW_HEIGHT - typeface::BASE_LINE) / 2.0;
    let height = (galley.size().y + 2.0 * pad).max(size::ROW_HEIGHT);
    let (rect, response) = ui.allocate_exact_size(egui::vec2(width, height), Sense::hover());
    let first = rect.top() + size::ROW_HEIGHT / 2.0;
    ui.painter().text(egui::pos2(rect.left(), first), egui::Align2::LEFT_CENTER, &m.time, font, p.pencil);
    paint_glyph(ui, p, m.kind, egui::pos2(rect.left() + time_width + size::LABEL_GAP + size::GLYPH / 2.0, first));
    ui.painter().galley(egui::pos2(rect.left() + text_left, rect.top() + pad), galley, color);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, format!("{} {}", m.time, m.text)));
}

/// A part of a message that follows a name: its first letter lower case
/// where its first word is a plain word ("No coordinates" becomes "no
/// coordinates"; "RMS", "C:\data" and "e387" stay).
pub fn lower_first(text: &str) -> String {
    let word = text.split(' ').next().unwrap_or("").trim_end_matches([',', ';', ':']);
    let mut letters = word.chars();
    let plain = letters.next().is_some_and(char::is_uppercase) && word.len() > 1 && letters.all(char::is_lowercase);
    if plain {
        let mut chars = text.chars();
        chars.next().map(|c| c.to_lowercase().chain(chars).collect()).unwrap_or_default()
    } else {
        text.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The log keeps the last 200, newest first; the same message again
    /// moves to now; errors count until the log is opened.
    #[test]
    fn the_log_keeps_the_last_messages() {
        let mut m = Messages::default();
        for k in 0..250 {
            m.add(&format!("Message {k}"), Kind::Ordinary);
        }
        assert_eq!(m.len(), KEPT);
        assert_eq!(m.shown(false).next().unwrap().text, "Message 249");
        m.add("Message 249", Kind::Ordinary);
        assert_eq!(m.len(), KEPT, "said again, it is not kept twice");
        m.add("", Kind::Ordinary);
        assert_eq!(m.len(), KEPT, "nothing said, nothing kept");
        m.add("e912.dat: no coordinates in the file", Kind::Error);
        m.add("Missed", Kind::Problem(Glyph::LampMissed));
        assert_eq!(m.unseen_errors(), 1);
        assert_eq!(m.shown(true).count(), 1);
        assert!(m.text(true).ends_with("\terror\te912.dat: no coordinates in the file\n"), "{}", m.text(true));
        m.set_open(true);
        assert_eq!(m.unseen_errors(), 0);
        m.add("Another", Kind::Error);
        assert_eq!(m.unseen_errors(), 0, "seen as it comes while the log is open");
        // Said again with the log closed: one line, one error not seen.
        m.set_open(false);
        for _ in 0..3 {
            m.add("Not found: Z:/gone.dat", Kind::Error);
        }
        assert_eq!((m.unseen_errors(), m.shown(true).filter(|e| e.text == "Not found: Z:/gone.dat").count()), (1, 1));
        m.add("Not found: Z:/gone.dat", Kind::Ordinary);
        m.set_open(true);
        m.set_open(false);
        m.add("Another", Kind::Error);
        assert_eq!(m.unseen_errors(), 1, "seen, then said again: not seen");
    }

    /// The icon never counts more errors than the log lists, and a job's
    /// end says how many of its failures the log still keeps.
    #[test]
    fn a_job_counts_the_failures_the_log_keeps() {
        let mut m = Messages::default();
        m.add("Fitting 1,600 files", Kind::Ordinary);
        let first = m.next_number();
        for k in 0..150 {
            m.add(&format!("e{k}.dat: no coordinates in the file"), Kind::Error);
        }
        assert_eq!(m.errors_kept_since(first), 150, "all kept, with room for the end");
        for k in 150..300 {
            m.add(&format!("e{k}.dat: no coordinates in the file"), Kind::Error);
        }
        assert_eq!(m.errors_kept_since(first), KEPT - 1, "the end takes a place");
        m.add_seen("Fitted 1,300 airfoils in 4m 12s (300 failed)", Kind::Error, true);
        assert_eq!(m.shown(true).filter(|e| e.text.starts_with('e')).count(), KEPT - 1);
        assert_eq!(m.unseen_errors(), KEPT - 1, "only the errors the log lists");
    }

    #[test]
    fn a_name_is_followed_by_lower_case() {
        assert_eq!(lower_first("No coordinates found in the file"), "no coordinates found in the file");
        assert_eq!(lower_first("RMS deviation"), "RMS deviation");
        assert_eq!(lower_first(r"C:\data\e387.dat is read-only"), r"C:\data\e387.dat is read-only");
        assert_eq!(lower_first("Airfoil 1 (naca2412), run 2"), "airfoil 1 (naca2412), run 2");
        assert_eq!(lower_first(""), "");
    }
}
