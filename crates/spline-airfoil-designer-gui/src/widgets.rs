//! Controls of the Logbook design: form rows, segmented choices, number
//! fields with step chevrons, the sweep toggle, captions and headers. Each
//! takes its colours from the palette it is given.

use eframe::egui::{self, Button, CornerRadius, FontId, Key, Response, RichText, Sense, TextEdit, Ui, Vec2};
use spline_airfoil_designer::formatting::{decimal_point, number};

use crate::theme::{size, typeface, Glyph, Line, Palette, SettingsGrid};

/// The corners of a control: things you press or type into.
pub(crate) fn control_radius() -> CornerRadius {
    CornerRadius::same(size::CONTROL_RADIUS)
}

/// A caption naming a region: its name in sentence case, Base Bold, ink.
pub fn caption(ui: &mut Ui, p: &Palette, text: &str) -> Response {
    let galley = ui.painter().layout_no_wrap(text.to_string(), crate::fonts::bold_id(typeface::BASE), p.ink);
    let (rect, response) = ui.allocate_exact_size(Vec2::new(galley.size().x, typeface::BASE_LINE), Sense::hover());
    ui.painter().galley(rect.min, galley, p.ink);
    response
}

/// Tabs that choose a block's view: Base labels in pencil, the current one
/// in ink over a 2-point ink underline (never bold, so the tabs never
/// shift), ink under the pointer; true when the choice changed.
pub fn caption_tabs(ui: &mut Ui, p: &Palette, current: &mut usize, names: &[&str]) -> bool {
    // The tabs' wider spacing stays with them, not the rest of the row.
    ui.scope(|ui| caption_tab_row(ui, p, current, names)).inner
}

/// The width [`caption_tabs`] take for `names`.
pub fn caption_tabs_width(ui: &Ui, names: &[&str]) -> f32 {
    let font = FontId::proportional(typeface::BASE);
    let words: f32 = names.iter().map(|name| crate::fonts::layout_width(ui, name, &font)).sum();
    words + size::WIDE_GAP * names.len().saturating_sub(1) as f32
}

fn caption_tab_row(ui: &mut Ui, p: &Palette, current: &mut usize, names: &[&str]) -> bool {
    let mut changed = false;
    ui.spacing_mut().item_spacing.x = size::WIDE_GAP;
    // A tab is a control's height and its word with room on either side,
    // the room laid in the gap the tabs keep, so the words stand where they
    // would without it: with the keys the focus border on its edge stays
    // clear of the word, its underline and the next tab.
    let room = size::CELL_PADDING;
    for (i, name) in names.iter().enumerate() {
        let galley = ui.painter().layout_no_wrap(name.to_string(), FontId::proportional(typeface::BASE), p.ink);
        ui.add_space(-room);
        let (rect, response) = ui.allocate_exact_size(Vec2::new(galley.size().x + 2.0 * room, size::CONTROL_HEIGHT), Sense::click());
        ui.add_space(-room);
        let word = egui::Rect::from_center_size(rect.center(), Vec2::new(galley.size().x, typeface::BASE_LINE + 4.0));
        let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
        let chosen = i == *current;
        let color = if chosen || response.hovered() { p.ink } else { p.pencil };
        ui.painter().galley(word.min, galley, color);
        if chosen {
            let under = egui::Rect::from_min_max(egui::pos2(word.left() - 4.0, word.bottom() - 2.0), egui::pos2(word.right() + 4.0, word.bottom()));
            ui.painter().rect_filled(under, 0.0, p.ink);
        }
        if response.has_focus() {
            ui.painter().add(focus_border(p, rect, control_radius()));
        }
        // Painted, not a widget of egui's: a tab, named for a screen reader here.
        response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Tab, true, chosen, *name));
        if response.clicked() && !chosen {
            *current = i;
            changed = true;
        }
    }
    changed
}

/// A determinate progress bar as wide as the room: a raised track filled
/// in ink from the left as far as `share` (0 to 1) of the work is done.
pub fn progress_bar(ui: &mut Ui, p: &Palette, share: f32) -> Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::new(ui.available_width(), size::PROGRESS), Sense::hover());
    ui.painter().rect_filled(rect, 0.0, p.raised);
    let done = rect.width() * share.clamp(0.0, 1.0);
    if done > 0.0 {
        let filled = egui::Rect::from_min_size(rect.min, Vec2::new(done, size::PROGRESS));
        ui.painter().rect_filled(filled, 0.0, p.ink);
    }
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::ProgressIndicator, true, format!("{:.0} %", 100.0 * share)));
    response
}

/// A note: Micro in pencil, under what it is about.
pub fn muted(ui: &mut Ui, p: &Palette, text: impl Into<String>) -> Response {
    ui.label(RichText::new(text.into()).size(typeface::MICRO).color(p.pencil))
}

/// Where a locked form keeps that it is locked while it is drawn.
fn locked_id() -> egui::Id {
    egui::Id::unique("form_locked")
}

/// Runs `add` with its controls locked while `locked` (a fit runs): they
/// are disabled, and draw so that their values stay readable (section 8.2
/// of the design) rather than as not available.
pub fn lock_form<R>(ui: &mut Ui, locked: bool, add: impl FnOnce(&mut Ui) -> R) -> R {
    let id = locked_id();
    let before = ui.ctx().data(|d| d.get_temp::<bool>(id)).unwrap_or(false);
    ui.ctx().data_mut(|d| d.insert_temp(id, before || locked));
    let inner = ui.add_enabled_ui(!locked, add).inner;
    ui.ctx().data_mut(|d| d.insert_temp(id, before));
    inner
}

/// How a control is drawn: live, locked while a fit runs (its value stays
/// readable), or not available.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    Live,
    Locked,
    Off,
}

fn state(ui: &Ui) -> State {
    if ui.is_enabled() {
        State::Live
    } else if ui.ctx().data(|d| d.get_temp::<bool>(locked_id())).unwrap_or(false) {
        State::Locked
    } else {
        State::Off
    }
}

/// A form row: the label column of the settings grid, then the field.
pub fn form_row<R>(ui: &mut Ui, p: &Palette, label: &str, enabled: bool, tooltip: &str, field: impl FnOnce(&mut Ui) -> R) -> R {
    form_row_of(ui, p, label, enabled, tooltip, field)
}

fn form_row_of<R>(ui: &mut Ui, p: &Palette, label: &str, enabled: bool, tooltip: &str, field: impl FnOnce(&mut Ui) -> R) -> R {
    let label_width = SettingsGrid::of(ui.ctx()).label;
    labelled_row(ui, p, label, label_width, enabled, tooltip, field)
}

/// A form row whose label column is `label_width` wide: a dialog's, 112
/// (Logbook section 7.7). The label is Base ink, dimmed when the row is
/// off; the field takes the rest of the row.
pub fn labelled_row<R>(ui: &mut Ui, p: &Palette, label: &str, label_width: f32, enabled: bool, tooltip: &str, field: impl FnOnce(&mut Ui) -> R) -> R {
    let height = size::CONTROL_HEIGHT;
    // A horizontal layout starts as tall as an interactive item.
    let interact = ui.spacing().interact_size.y;
    ui.spacing_mut().interact_size.y = height;
    let inner = ui
        .horizontal(|ui| {
            ui.set_min_height(height);
            // A label of a control that is not available dims, also while
            // the whole form is locked (a fit runs).
            let color = if enabled && ui.is_enabled() { p.ink } else { p.disabled };
            let (rect, response) = ui.allocate_exact_size(Vec2::new(label_width, height), Sense::hover());
            ui.add_space(size::LABEL_GAP - ui.spacing().item_spacing.x);
            ui.painter().text(rect.left_center(), egui::Align2::LEFT_CENTER, label, FontId::proportional(typeface::BASE), color);
            if !tooltip.is_empty() {
                response.on_hover_text(tooltip);
            }
            field(ui)
        })
        .inner;
    ui.spacing_mut().interact_size.y = interact;
    inner
}

/// The primary action, the one per window, as a split button: the action
/// across `width` less a chevron part a control's height wide at its
/// right, which opens a menu of more ways to take it (`more` names that
/// part for assistive tools). The action is an ink button with its label
/// in the sheet colour (Base Bold) 12 points in from the left and its
/// shortcut at the right in the key hint grey. Each part is ink (ink
/// hover, ink pressed), raised with its label in the disabled grey where
/// it is not available, and takes the pointer and the keys on its own; a
/// 1-point line in the labels' colour, 4 short of each edge, divides them.
/// `menu` shows the chevron's menu, placed as `place` says, before the
/// chevron is drawn, so it points by where that menu stands this frame
/// ([`Glyph::drop_down`]). The action's response, then the chevron's.
#[allow(clippy::too_many_arguments)]
pub fn split_primary_button(
    ui: &mut Ui,
    p: &Palette,
    text: &str,
    key: &str,
    width: f32,
    enabled: bool,
    more: &str,
    more_enabled: bool,
    place: MenuPlace,
    menu: impl FnOnce(&mut Ui, &Response),
) -> (Response, Response) {
    let (enabled, more_enabled) = (enabled && ui.is_enabled(), more_enabled && ui.is_enabled());
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, size::CONTROL_HEIGHT), Sense::hover());
    let chevron = egui::Rect::from_min_max(egui::pos2(rect.right() - size::CONTROL_HEIGHT, rect.top()), rect.max);
    let main = rect.with_max_x(chevron.left());
    let sense = |on: bool| if on { Sense::click() } else { Sense::hover() };
    let id = ui.auto_id_with("split_primary");
    let main_response = ui.interact(main, id.with("main"), sense(enabled));
    let more_response = ui.interact(chevron, id.with("more"), sense(more_enabled));
    let fills = |response: &Response, on: bool| {
        if !on {
            (p.raised, p.disabled, p.disabled)
        } else if response.is_pointer_button_down_on() {
            (p.ink_pressed, p.sheet, p.key_hint)
        } else if response.hovered() {
            (p.ink_hover, p.sheet, p.key_hint_hover)
        } else {
            (p.ink, p.sheet, p.key_hint)
        }
    };
    let r = control_radius();
    unfaded(ui, |ui| {
        let painter = ui.painter();
        let (fill, label, hint) = fills(&main_response, enabled);
        painter.rect_filled(main, CornerRadius { nw: r.nw, sw: r.sw, ne: 0, se: 0 }, fill);
        let middle = rect.center().y;
        painter.text(egui::pos2(main.left() + size::BUTTON_PADDING, middle), egui::Align2::LEFT_CENTER, text, crate::fonts::bold_id(typeface::BASE), label);
        if !key.is_empty() {
            painter.text(egui::pos2(main.right() - size::BUTTON_PADDING, middle), egui::Align2::RIGHT_CENTER, key, FontId::proportional(typeface::BASE), hint);
        }
        let (fill, _, _) = fills(&more_response, more_enabled);
        painter.rect_filled(chevron, CornerRadius { nw: 0, sw: 0, ne: r.ne, se: r.se }, fill);
        // The divide, in the colour of the labels it stands between.
        let line = if enabled || more_enabled { p.sheet } else { p.disabled };
        let x = chevron.left() - 0.5;
        painter.vline(x, (rect.top() + size::CONTROL_GAP)..=(rect.bottom() - size::CONTROL_GAP), egui::Stroke::new(1.0, line));
        // With the keys: each part's own border in the edge grey, over the ink.
        for (part, response, radius) in [(main, &main_response, CornerRadius { nw: r.nw, sw: r.sw, ne: 0, se: 0 }), (chevron, &more_response, CornerRadius { nw: 0, sw: 0, ne: r.ne, se: r.se })] {
            if response.has_focus() {
                painter.add(focus_border(p, part, radius));
            }
        }
    });
    // The menu, then the chevron that points by it.
    menu(ui, &more_response);
    let popup_id = egui::Popup::default_response_id(&more_response);
    let open = egui::Popup::is_id_open(ui.ctx(), popup_id);
    let above = menu_above(popup_id, open, &more_response, place);
    let (_, glyph, _) = fills(&more_response, more_enabled);
    unfaded(ui, |ui| Glyph::drop_down(above, open).paint(ui.painter(), chevron.center(), size::GLYPH, glyph));
    // Painted, not widgets of egui's: named for a screen reader here.
    main_response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, text));
    more_response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, more_enabled, more));
    let main_response = if enabled { main_response.on_hover_cursor(egui::CursorIcon::PointingHand) } else { main_response };
    let more_response = if more_enabled { more_response.on_hover_cursor(egui::CursorIcon::PointingHand) } else { more_response };
    (main_response, more_response)
}

/// Adds a widget of egui's for its behaviour and its name for assistive
/// tools, without drawing it: the caller paints it.
fn unpainted<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    ui.scope(|ui| {
        ui.set_opacity(0.0);
        add(ui)
    })
    .inner
}

/// A secondary button: its text and 12 points each side, no fill, a rule
/// border; raised with an edge border under the pointer, the selected fill
/// pressed; with the keys, the edge border alone, as a field's.
pub fn push_button(ui: &mut Ui, p: &Palette, enabled: bool, text: &str) -> Response {
    let width = push_button_width(ui, text);
    push_button_sized(ui, p, enabled, text, width)
}

/// A secondary button `width` wide (at least its text's), its text in the
/// middle.
pub fn push_button_sized(ui: &mut Ui, p: &Palette, enabled: bool, text: &str, width: f32) -> Response {
    let padding = ui.spacing().button_padding.x;
    ui.spacing_mut().button_padding.x = 0.0;
    let button = Button::new(text).min_size(Vec2::new(width, size::CONTROL_HEIGHT));
    let live = enabled && ui.is_enabled();
    // egui's button for its behaviour and its name; painted here, so the
    // focus is not shown as pressed.
    let response = unpainted(ui, |ui| ui.add_enabled(live, button));
    ui.spacing_mut().button_padding.x = padding;
    if live {
        let (fill, border) = if response.is_pointer_button_down_on() {
            (Some(p.selected), p.edge)
        } else if response.hovered() {
            (Some(p.raised), p.edge)
        } else if response.has_focus() {
            (None, p.edge)
        } else {
            (None, p.rule)
        };
        let painter = ui.painter();
        if let Some(fill) = fill {
            painter.rect_filled(response.rect, control_radius(), fill);
        }
        painter.rect_stroke(response.rect, control_radius(), egui::Stroke::new(1.0, border), egui::StrokeKind::Inside);
        painter.text(response.rect.center(), egui::Align2::CENTER_CENTER, text, FontId::proportional(typeface::BASE), p.ink);
    } else {
        unfaded(ui, |ui| paint_disabled_button(ui, p, &response, text, control_radius()));
    }
    response
}

/// A button that is not available: no fill, a rule border, its text in
/// the disabled grey (not egui's faded enabled look).
pub fn paint_disabled_button(ui: &Ui, p: &Palette, response: &Response, text: &str, radius: CornerRadius) {
    paint_disabled(ui, p, response.rect, text, radius, egui::Align2::CENTER_CENTER);
}

/// Paints a control that is not available: a rule border, its text in
/// the disabled grey (centred, or at a field's padding).
fn paint_disabled(ui: &Ui, p: &Palette, rect: egui::Rect, text: &str, radius: CornerRadius, align: egui::Align2) {
    let painter = ui.painter();
    painter.rect_stroke(rect, radius, egui::Stroke::new(1.0, p.rule), egui::StrokeKind::Inside);
    let at = if align == egui::Align2::CENTER_CENTER { rect.center() } else { egui::pos2(rect.left() + size::CELL_PADDING, rect.center().y) };
    painter.text(at, align, text, FontId::proportional(typeface::BASE), p.disabled);
}

/// A button's width: its text and the padding beside it.
pub fn push_button_width(ui: &Ui, text: &str) -> f32 {
    crate::fonts::layout_width(ui, text, &FontId::proportional(typeface::BASE)) + 2.0 * size::BUTTON_PADDING
}

/// A secondary button `width` wide with its text at the left and its key
/// at the right in pencil: the empty window's ways to start.
pub fn key_button(ui: &mut Ui, p: &Palette, text: &str, key: &str, width: f32) -> Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, size::CONTROL_HEIGHT), Sense::click());
    let painter = ui.painter();
    // With the keys, the edge border, as a field's.
    let (fill, border) = if response.is_pointer_button_down_on() {
        (Some(p.selected), p.edge)
    } else if response.hovered() {
        (Some(p.raised), p.edge)
    } else if response.has_focus() {
        (None, p.edge)
    } else {
        (None, p.rule)
    };
    if let Some(fill) = fill {
        painter.rect_filled(rect, control_radius(), fill);
    }
    painter.rect_stroke(rect, control_radius(), egui::Stroke::new(1.0, border), egui::StrokeKind::Inside);
    let middle = rect.center().y;
    let font = FontId::proportional(typeface::BASE);
    painter.text(egui::pos2(rect.left() + size::BUTTON_PADDING, middle), egui::Align2::LEFT_CENTER, text, font.clone(), p.ink);
    painter.text(egui::pos2(rect.right() - size::BUTTON_PADDING, middle), egui::Align2::RIGHT_CENTER, key, font, p.pencil);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, text));
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// The width of a toggle of the legend strip: its swatch with a gap each
/// side, and its name when shown.
pub fn legend_toggle_width(ui: &Ui, name: &str, show_name: bool) -> f32 {
    let swatch = size::LABEL_GAP + size::SWATCH[0] + size::LABEL_GAP;
    if show_name {
        swatch + size::CELL_PADDING - size::LABEL_GAP + crate::fonts::layout_width(ui, name, &FontId::proportional(typeface::BASE)) + size::LABEL_GAP
    } else {
        swatch
    }
}

/// A toggle of the legend strip: its swatch, then its name unless the strip
/// has room for swatches only. On, it is raised with an ink label and the
/// swatch in colour (under the pointer, raised a step further); off, it has
/// no fill, a pencil label and the swatch as a grey outline; disabled (a
/// disabled Ui), no fill, and the label and the swatch's outline in the
/// disabled grey. `corners` round its ends (a split arrow takes the right
/// ones). Named by `name` for a screen reader, and its tooltip names it
/// where the name is not shown. `swatch` paints the swatch at a centre, as
/// it looks.
#[allow(clippy::too_many_arguments)]
pub fn legend_toggle(
    ui: &mut Ui,
    p: &Palette,
    name: &str,
    show_name: bool,
    on: bool,
    tooltip: &str,
    corners: CornerRadius,
    swatch: impl FnOnce(&egui::Painter, egui::Pos2, crate::plots::SwatchLook),
) -> Response {
    let width = legend_toggle_width(ui, name, show_name);
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, size::CONTROL_HEIGHT), Sense::click());
    let enabled = ui.is_enabled();
    let fill = if !enabled {
        None
    } else if response.is_pointer_button_down_on() || (on && response.hovered()) {
        // Raised a step further: the next grey of the scale.
        Some(p.selected)
    } else if on {
        Some(p.raised)
    } else if response.hovered() {
        Some(p.hover)
    } else {
        None
    };
    let painter = ui.painter();
    if let Some(fill) = fill {
        painter.rect_filled(rect, corners, fill);
    }
    let centre = egui::pos2(rect.left() + size::LABEL_GAP + size::SWATCH[0] / 2.0, rect.center().y);
    let look = crate::plots::SwatchLook { on: on && enabled, grey: if enabled { p.edge } else { p.disabled }, ground: fill.unwrap_or(p.frame) };
    swatch(painter, centre, look);
    if show_name {
        let color = if !enabled { p.disabled } else if on { p.ink } else { p.pencil };
        let at = egui::pos2(rect.left() + size::LABEL_GAP + size::SWATCH[0] + size::CELL_PADDING, rect.center().y);
        painter.text(at, egui::Align2::LEFT_CENTER, name, FontId::proportional(typeface::BASE), color);
    }
    if response.has_focus() {
        painter.add(focus_border(p, rect, corners));
    }
    // Painted, not a widget of egui's: named for a screen reader here.
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, enabled, on, name));
    let tip = if show_name { tooltip.to_string() } else { format!("{name}\n{tooltip}") };
    response.on_hover_text(tip)
}

/// The arrow of a split toggle in the legend strip: a drop-down's chevron
/// that opens the toggle's popover ([`Glyph::drop_down`]): closed, it
/// points the way the popover opens (`opens_upward`, asked with the
/// arrow's response: up over the profile, down where the window leaves no
/// room above), open, back toward the arrow; raised with the toggle while
/// it is on, outlined in ink while its popover is open.
pub fn legend_arrow(
    ui: &mut Ui,
    p: &Palette,
    on: bool,
    open: bool,
    tooltip: &str,
    corners: CornerRadius,
    opens_upward: impl FnOnce(&Response) -> bool,
) -> Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::new(size::SPLIT_ARROW, size::CONTROL_HEIGHT), Sense::click());
    let fill = if response.is_pointer_button_down_on() || ((on || open) && response.hovered()) {
        Some(p.selected)
    } else if on || open {
        Some(p.raised)
    } else if response.hovered() {
        Some(p.hover)
    } else {
        None
    };
    if let Some(fill) = fill {
        ui.painter().rect_filled(rect, corners, fill);
    }
    if open {
        ui.painter().rect_stroke(rect, corners, egui::Stroke::new(1.0, p.ink), egui::StrokeKind::Inside);
    } else if response.has_focus() {
        ui.painter().add(focus_border(p, rect, corners));
    }
    let glyph = Glyph::drop_down(opens_upward(&response), open);
    glyph.paint(ui.painter(), rect.center(), size::GLYPH, if open || on { p.ink } else { p.pencil });
    // Without a text: named for assistive tools by what it opens.
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, tooltip));
    response.on_hover_text(tooltip)
}

/// A checkbox: a 14-point box (field fill, edge border; checked, ink with
/// a check in the sheet colour), 8 points, then its text.
pub fn checkbox(ui: &mut Ui, p: &Palette, checked: &mut bool, text: impl Into<RichText>) -> Response {
    tristate_checkbox(ui, p, checked, false, text)
}

/// The width of a checkbox with `text`: its box, the gap and the text.
pub fn checkbox_width(ui: &Ui, text: &str) -> f32 {
    size::CHECK_BOX + size::LABEL_GAP + crate::fonts::layout_width(ui, text, &FontId::proportional(typeface::BASE))
}

/// A checkbox that can show a bar: some of what it stands for checked.
pub fn tristate_checkbox(ui: &mut Ui, p: &Palette, checked: &mut bool, partly: bool, text: impl Into<RichText>) -> Response {
    let text: RichText = text.into();
    unfaded(ui, |ui| checkbox_body(ui, p, checked, partly, text))
}

/// A checkbox is its 14 box and its text; the row it stands in (a
/// [`check_row`]) is the control height.
fn checkbox_body(ui: &mut Ui, p: &Palette, checked: &mut bool, partly: bool, text: RichText) -> Response {
    const BOX: f32 = size::CHECK_BOX;
    let state = state(ui);
    let enabled = state == State::Live;
    let width = checkbox_width(ui, text.text());
    let color = if enabled { p.ink } else { p.disabled };
    let name = text.text().to_string();
    let galley = egui::WidgetText::from(text).into_galley(ui, Some(egui::TextWrapMode::Extend), f32::INFINITY, egui::TextStyle::Body);
    let height = galley.size().y.max(BOX);
    let (rect, mut response) = ui.allocate_exact_size(Vec2::new(width, height), Sense::click());
    if response.clicked() {
        *checked = !*checked;
        response.mark_changed();
    }
    // Painted, not a widget of egui's: named, with its state, here.
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, enabled, *checked, &name));
    let indicator = egui::Rect::from_center_size(egui::pos2(rect.left() + BOX / 2.0, rect.center().y), Vec2::splat(BOX));
    let on = *checked || partly;
    let pressed = response.is_pointer_button_down_on();
    // With the keys (Space toggles it), the box's own border shows it: ink
    // round an empty box, as under the pointer; the edge grey round a
    // checked one, as a field's, over the ink.
    let focused = response.has_focus();
    let (fill, border) = match (state, on) {
        // Locked while a fit runs: a checked box stays readable in pencil.
        (State::Locked, true) => (p.pencil, p.pencil),
        // Not available: the box in the disabled grey.
        (State::Off, true) => (p.disabled, p.disabled),
        (State::Locked | State::Off, false) => (p.field, p.disabled),
        (State::Live, true) if pressed => (p.ink_pressed, p.ink_pressed),
        (State::Live, true) if focused => (p.ink, p.edge),
        (State::Live, true) => (p.ink, p.ink),
        (State::Live, false) if pressed => (p.selected, p.ink),
        (State::Live, false) if focused || response.hovered() => (p.field, p.ink),
        (State::Live, false) => (p.field, p.edge),
    };
    ui.painter().rect(indicator, control_radius(), fill, egui::Stroke::new(1.0, border), egui::StrokeKind::Inside);
    if partly {
        Glyph::Dash.paint(ui.painter(), indicator.center(), BOX, p.sheet);
    } else if *checked {
        Glyph::Check.paint(ui.painter(), indicator.center(), BOX, p.sheet);
    }
    ui.painter().galley(egui::pos2(indicator.right() + size::LABEL_GAP, rect.center().y - galley.size().y / 2.0), galley, color);
    response.on_hover_cursor(egui::CursorIcon::Default)
}

/// A scroll bar in `track`, down it or (`sideways`) along it, for a view
/// showing `view` of `content` from `offset`: the scroll thumb, the edge
/// grey under the pointer. Dragging the handle or clicking the track (a
/// page) returns the new offset.
#[allow(clippy::too_many_arguments)]
pub fn scroll_bar(ui: &mut Ui, p: &Palette, id: egui::Id, track: egui::Rect, offset: f32, content: f32, view: f32, sideways: bool) -> Option<f32> {
    let range = (content - view).max(0.0);
    if range <= 0.0 {
        return None;
    }
    // Along the bar and across it.
    let along = |v: Vec2| if sideways { v.x } else { v.y };
    let place = |along: f32, across: f32| if sideways { Vec2::new(along, across) } else { Vec2::new(across, along) };
    let inner = track.shrink(size::SCROLL_HANDLE_MARGIN);
    let room = along(inner.size());
    let length = (room * view / content).max(size::SCROLL_HANDLE_MIN).min(room);
    let travel = (room - length).max(1.0);
    let start = travel * (offset / range).clamp(0.0, 1.0);
    let across = if sideways { inner.height() } else { inner.width() };
    let handle = egui::Rect::from_min_size(inner.min + place(start, 0.0), place(length, across));
    // Neither is a Tab stop: the keys scroll the view they belong to.
    let track_response = ui.interact(track, id.with("track"), Sense::CLICK);
    let response = ui.interact(handle, id.with("handle"), Sense::DRAG);
    let color = if response.hovered() || response.dragged() { p.edge } else { p.scroll_thumb };
    ui.painter().rect_filled(handle, control_radius(), color);
    if response.dragged() {
        return Some((offset + along(response.drag_delta()) * range / travel).clamp(0.0, range));
    }
    if track_response.clicked() {
        let at = along(track_response.interact_pointer_pos()?.to_vec2());
        let page = if at < along(handle.min.to_vec2()) { -view } else { view };
        return Some((offset + page).clamp(0.0, range));
    }
    None
}

/// The width of a number field that can show `texts` (its least and
/// greatest values): the widest with a space after it, and the room for
/// the padding and the step chevrons.
pub fn spin_width(ui: &Ui, texts: &[&str]) -> f32 {
    let font = FontId::proportional(typeface::BASE);
    texts.iter().map(|t| crate::fonts::layout_width(ui, &format!("{t} "), &font)).fold(0.0, f32::max) + size::SPIN_EXTRA
}

/// Qt selects a field's text when the focus comes by keyboard (or with a
/// dialog's opening), not by a click: typing then replaces it.
fn select_on_focus(ui: &Ui, response: &Response, chars: usize) {
    if !response.gained_focus() || ui.input(|i| i.pointer.any_pressed() || i.pointer.any_down()) {
        return;
    }
    if let Some(mut state) = TextEdit::load_state(ui.ctx(), response.id) {
        let all = egui::text::CCursorRange::two(egui::text::CCursor::new(0), egui::text::CCursor::new(chars));
        state.cursor.set_char_range(Some(all));
        state.store(ui.ctx(), response.id);
    }
}

/// A one-line text field (a number field's frame, without the step
/// chevrons); at most `limit` characters (0: any).
pub fn text_field(ui: &mut Ui, p: &Palette, id_salt: &str, text: &mut String, width: f32, hint: &str, limit: usize) -> Response {
    field_of(ui, p, id_salt, text, width, hint, limit, false).0
}

/// A text field with a clear button (a cross at the right while it holds
/// text); true with the response when the button was clicked. The caller
/// empties the field (it may first use what it held).
pub fn clearable_field(ui: &mut Ui, p: &Palette, id_salt: &str, text: &mut String, width: f32, hint: &str) -> (Response, bool) {
    field_of(ui, p, id_salt, text, width, hint, 0, true)
}

#[allow(clippy::too_many_arguments)]
fn field_of(
    ui: &mut Ui,
    p: &Palette,
    id_salt: &str,
    text: &mut String,
    width: f32,
    hint: &str,
    limit: usize,
    clearable: bool,
) -> (Response, bool) {
    unfaded(ui, |ui| field_body(ui, p, id_salt, text, width, hint, limit, clearable))
}

/// Runs `add` with a disabled `ui` drawn at full opacity: a field draws
/// its disabled look itself instead of egui's faded enabled look.
fn unfaded<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    if ui.is_enabled() {
        return add(ui);
    }
    ui.scope(|ui| {
        ui.set_opacity(1.0);
        add(ui)
    })
    .inner
}

/// The frame of a text or number field: the field fill, a rule on three
/// sides and an edge at the bottom (3:1 on the frame), the edge all round
/// under the pointer or with the keys. No focus ring: the caret and the
/// edge border show the focus, and nothing beside the field is covered.
/// Not available, it has no fill and a rule border; locked while a fit
/// runs, neither, so nothing looks editable.
fn field_frame(p: &Palette, rect: egui::Rect, state: State, hovered: bool, focused: bool) -> egui::Shape {
    let radius = control_radius();
    let mut shapes = Vec::new();
    match state {
        State::Locked => return egui::Shape::Noop,
        State::Off => {
            return egui::Shape::Rect(egui::epaint::RectShape::stroke(rect, radius, egui::Stroke::new(1.0, p.rule), egui::StrokeKind::Inside));
        }
        State::Live => {}
    }
    let border = if hovered || focused { p.edge } else { p.rule };
    shapes.push(egui::Shape::Rect(egui::epaint::RectShape::new(rect, radius, p.field, egui::Stroke::new(1.0, border), egui::StrokeKind::Inside)));
    if !(hovered || focused) {
        let y = rect.bottom() - 0.5;
        shapes.push(egui::Shape::hline(rect.left() + 1.0..=rect.right() - 1.0, y, egui::Stroke::new(1.0, p.edge)));
    }
    egui::Shape::Vec(shapes)
}

/// A field's value: ink; locked while a fit runs, pencil, readable (it is
/// what is being fitted); not available, the disabled grey.
fn value_color(p: &Palette, state: State) -> egui::Color32 {
    match state {
        State::Live => p.ink,
        State::Locked => p.pencil,
        State::Off => p.disabled,
    }
}

/// The focus as a field shows it ([`field_frame`]): with the keys a
/// control's own border, whole, 1 point, in the edge grey, on the control's
/// edge and inside it, so it covers nothing in the control or beside it.
/// A control without a border of its own (a flat icon button, a toggle of
/// the legend strip, a head, a link) takes this one in its place. A control
/// whose border is the edge grey already (a check box, a segmented choice,
/// the continuity matrix) draws its own in ink instead.
pub(crate) fn focus_border(p: &Palette, rect: egui::Rect, radius: CornerRadius) -> egui::Shape {
    egui::Shape::Rect(egui::epaint::RectShape::stroke(rect, radius, egui::Stroke::new(Line::Thin.width(), p.edge), egui::StrokeKind::Inside))
}

#[allow(clippy::too_many_arguments)]
fn field_body(
    ui: &mut Ui,
    p: &Palette,
    id_salt: &str,
    text: &mut String,
    width: f32,
    hint: &str,
    limit: usize,
    clearable: bool,
) -> (Response, bool) {
    const CLEAR: f32 = 20.0;
    let state = state(ui);
    let enabled = state == State::Live;
    let (outer, frame_response) = ui.allocate_exact_size(Vec2::new(width, size::CONTROL_HEIGHT), Sense::hover());
    let show_clear = clearable && enabled && !text.is_empty();
    let edit_rect = if clearable { egui::Rect::from_min_max(outer.min, egui::pos2(outer.right() - CLEAR, outer.bottom())) } else { outer };
    let background = ui.painter().add(egui::Shape::Noop);
    let padding = size::CELL_PADDING;
    let mut edit = TextEdit::singleline(text)
        .id(ui.make_persistent_id(id_salt))
        .frame(egui::Frame::NONE.inner_margin(egui::Margin { left: padding as i8, right: padding as i8, top: 0, bottom: 0 }))
        .hint_text(RichText::new(hint).color(p.pencil))
        .text_color(value_color(p, state))
        .align(egui::Align2::LEFT_CENTER)
        .desired_width(edit_rect.width() - 2.0 * padding)
        .min_size(edit_rect.size());
    if limit > 0 {
        edit = edit.char_limit(limit);
    }
    let response = ui.new_child(egui::UiBuilder::new().max_rect(edit_rect)).add(edit);
    select_on_focus(ui, &response, text.chars().count());
    let mut cleared = false;
    if show_clear {
        let button = egui::Rect::from_min_max(egui::pos2(outer.right() - CLEAR, outer.top()), outer.max);
        let clear =
            ui.interact(button, ui.make_persistent_id((id_salt, "clear")), Sense::click()).on_hover_cursor(egui::CursorIcon::Default);
        let color = if clear.hovered() { p.ink } else { p.pencil };
        Glyph::Cross.paint(ui.painter(), button.center(), size::GLYPH * 0.75, color);
        // A Tab stop of its own: with the keys, its border, as a field's.
        if clear.has_focus() {
            ui.painter().add(focus_border(p, button, control_radius()));
        }
        cleared = clear.clicked();
    }
    let hovered = response.hovered() || frame_response.hovered();
    ui.painter().set(background, field_frame(p, outer, state, hovered, response.has_focus()));
    (response, cleared)
}

/// The temperature slider: a 4-point groove from cool to warm and a
/// 12-point round handle; values -100 to 100. With the keys, the handle's
/// border in the edge grey; Left and Right step 5, Page Down and Page Up 25,
/// Home and End go to the ends, 0 back to neutral.
pub fn temperature_slider(ui: &mut Ui, p: &Palette, value: &mut i32, width: f32) -> Response {
    let height = size::CONTROL_HEIGHT;
    let (rect, mut response) = ui.allocate_exact_size(Vec2::new(width, height), Sense::click_and_drag());
    let handle = 12.0;
    let span = (rect.left() + handle / 2.0)..=(rect.right() - handle / 2.0);
    let mut wanted = None;
    if let Some(pos) = response.interact_pointer_pos().filter(|_| response.dragged() || response.clicked()) {
        let t = ((pos.x - span.start()) / (span.end() - span.start())).clamp(0.0, 1.0);
        wanted = Some((-100.0 + 200.0 * t).round() as i32);
    }
    if response.has_focus() {
        // The arrows are the slider's, not a move of the focus.
        let arrows = egui::EventFilter { horizontal_arrows: true, ..Default::default() };
        ui.memory_mut(|m| m.set_focus_lock_filter(response.id, arrows));
        let keys = [(Key::ArrowLeft, -5), (Key::ArrowRight, 5), (Key::PageDown, -25), (Key::PageUp, 25), (Key::Home, -200), (Key::End, 200)];
        for (key, step) in keys {
            if ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, key)) {
                wanted = Some((wanted.unwrap_or(*value) + step).clamp(-100, 100));
            }
        }
        if ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Num0)) {
            wanted = Some(0);
        }
    }
    if let Some(v) = wanted.filter(|v| v != value) {
        *value = v;
        response.mark_changed();
    }
    // The groove, exaggerated from cool to warm so it can be read.
    let groove = egui::Rect::from_center_size(rect.center(), Vec2::new(width, 4.0));
    let steps = 32;
    let mut mesh = egui::Mesh::default();
    for i in 0..=steps {
        let t = i as f32 / steps as f32;
        let color = crate::theme::temperature_groove(t);
        let x = groove.left() + t * groove.width();
        mesh.colored_vertex(egui::pos2(x, groove.top()), color);
        mesh.colored_vertex(egui::pos2(x, groove.bottom()), color);
        if i > 0 {
            let k = 2 * i as u32;
            mesh.add_triangle(k - 2, k - 1, k);
            mesh.add_triangle(k - 1, k, k + 1);
        }
    }
    ui.painter().add(egui::Shape::mesh(mesh));
    let x = span.start() + (*value as f32 + 100.0) / 200.0 * (span.end() - span.start());
    let fill = if response.hovered() || response.dragged() { p.ink_hover } else { p.ink };
    let centre = egui::pos2(x, rect.center().y);
    // With the keys, the handle's own border in the edge grey, as a
    // field's (the sheet colour else).
    let border = if response.has_focus() { p.edge } else { p.sheet };
    ui.painter().circle(centre, handle / 2.0, fill, egui::Stroke::new(1.0, border));
    // Painted, not a widget of egui's: a slider for a screen reader.
    response.widget_info(|| egui::WidgetInfo::slider(ui.is_enabled(), f64::from(*value), "Temperature"));
    response
}

/// A flat icon button: a 16-point glyph in ink, no fill until it is under
/// the pointer.
pub fn flat_icon_button(ui: &mut Ui, p: &Palette, glyph: Glyph, tooltip: &str) -> Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(size::CONTROL_HEIGHT), Sense::click());
    let enabled = ui.is_enabled();
    if enabled && response.is_pointer_button_down_on() {
        ui.painter().rect_filled(rect, control_radius(), p.selected);
    } else if enabled && response.hovered() {
        ui.painter().rect_filled(rect, control_radius(), p.raised);
    }
    if enabled && response.has_focus() {
        ui.painter().add(focus_border(p, rect, control_radius()));
    }
    glyph.paint(ui.painter(), rect.center(), size::GLYPH, if enabled { p.ink } else { p.disabled });
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, spoken(tooltip)));
    if tooltip.is_empty() {
        response
    } else {
        response.on_hover_text(tooltip)
    }
}

/// A flat icon button with a name of its own for a screen reader (and the
/// tests), today's label of what it does: "Load settings", "Delete". Not
/// available, its glyph dims and its tooltip says why.
pub fn named_icon_button(ui: &mut Ui, p: &Palette, glyph: Glyph, enabled: bool, name: &str, tooltip: &str) -> Response {
    let enabled = enabled && ui.is_enabled();
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(size::CONTROL_HEIGHT), sense);
    if enabled && response.is_pointer_button_down_on() {
        ui.painter().rect_filled(rect, control_radius(), p.selected);
    } else if enabled && response.hovered() {
        ui.painter().rect_filled(rect, control_radius(), p.raised);
    }
    if enabled && response.has_focus() {
        ui.painter().add(focus_border(p, rect, control_radius()));
    }
    glyph.paint(ui.painter(), rect.center(), size::GLYPH, if enabled { p.ink } else { p.disabled });
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, name));
    response.on_hover_text(tooltip)
}

/// A round icon button that floats over a list at `centre` (the log's,
/// that brings the newest run back into view): a 26 circle on the frame in
/// a rule border, the glyph in ink; raised under the pointer, `selected`
/// pressed; with the keys its border in the edge grey, as a field's. Always
/// with its tooltip, and named by it.
pub fn round_icon_button(ui: &mut Ui, p: &Palette, id: egui::Id, centre: egui::Pos2, glyph: Glyph, tooltip: &str) -> Response {
    let side = size::CONTROL_HEIGHT;
    let rect = egui::Rect::from_center_size(centre, Vec2::splat(side));
    let response = ui.interact(rect, id, Sense::click());
    let fill = if response.is_pointer_button_down_on() {
        p.selected
    } else if response.hovered() {
        p.raised
    } else {
        p.frame
    };
    let border = if response.has_focus() { p.edge } else { p.rule };
    let width = Line::Thin.width();
    ui.painter().circle(centre, (side - width) / 2.0, fill, egui::Stroke::new(width, border));
    glyph.paint(ui.painter(), centre, size::GLYPH, p.ink);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, spoken(tooltip)));
    response.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(tooltip)
}

/// A draggable rule between two regions: the 1-point rule along `line`
/// (horizontal or vertical) and a grab area of 6 centred on it, which
/// shows the resize cursor. The caller moves the rule with the drag; a
/// double-click puts it back.
pub fn drag_rule(ui: &mut Ui, p: &Palette, id: egui::Id, line: egui::Rect) -> Response {
    let across = line.width() < line.height();
    let grab = if across { line.expand2(Vec2::new((size::GRAB - line.width()) / 2.0, 0.0)) } else { line.expand2(Vec2::new(0.0, (size::GRAB - line.height()) / 2.0)) };
    // Not a Tab stop: the keys do nothing with it.
    let response = ui.interact(grab, id, Sense::CLICK | Sense::DRAG);
    let cursor = if across { egui::CursorIcon::ResizeHorizontal } else { egui::CursorIcon::ResizeVertical };
    let response = response.on_hover_cursor(cursor);
    if response.dragged() {
        ui.ctx().set_cursor_icon(cursor);
    }
    let color = if response.hovered() || response.dragged() { p.edge } else { p.rule };
    ui.painter().rect_filled(line, 0.0, color);
    response
}

/// What an icon button is called for a screen reader: its tooltip without
/// the shortcut in brackets at its end.
fn spoken(tooltip: &str) -> &str {
    match tooltip.rfind(" (") {
        Some(k) if tooltip.ends_with(')') => &tooltip[..k],
        _ => tooltip,
    }
}

/// How long a copy button shows that it copied, in seconds.
const COPIED_SHOWN: f64 = 1.5;

/// The button that copies the content of the block it stands in: a flat
/// glyph of two sheets, at the right end of the block's header row and
/// not a worded button under the block. After `mark_copied` it shows a
/// check for a moment: the answer where it was asked.
pub fn copy_button(ui: &mut Ui, p: &Palette, enabled: bool, tooltip: &str) -> Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(size::CONTROL_HEIGHT), if enabled { Sense::click() } else { Sense::hover() });
    let now = ui.input(|i| i.time);
    let left = ui.ctx().data(|d| d.get_temp::<f64>(response.id)).map(|at| COPIED_SHOWN - (now - at)).filter(|left| *left > 0.0);
    if let Some(left) = left {
        ui.ctx().request_repaint_after(std::time::Duration::from_secs_f64(left));
    }
    if enabled && response.hovered() {
        ui.painter().rect_filled(rect, control_radius(), p.raised);
    }
    if enabled && response.has_focus() {
        ui.painter().add(focus_border(p, rect, control_radius()));
    }
    let (glyph, color) = match (enabled, left.is_some()) {
        (false, _) => (Glyph::Copy, p.disabled),
        (true, true) => (Glyph::Copied, p.ink),
        (true, false) => (Glyph::Copy, p.ink),
    };
    glyph.paint(ui.painter(), rect.center(), size::GLYPH, color);
    // Without a text: named for assistive tools by what it does.
    let name = if left.is_some() { "Copied" } else { "Copy" };
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, name));
    response.on_hover_text(tooltip)
}

/// The copy button `button` copied: it shows so for a moment.
pub fn mark_copied(ctx: &egui::Context, button: &Response) {
    let now = ctx.input(|i| i.time);
    ctx.data_mut(|d| d.insert_temp(button.id, now));
    ctx.request_repaint();
}

/// An icon button that can be on (a sweep toggle): flat, raised
/// while on, the glyph in ink.
pub fn icon_button(ui: &mut Ui, p: &Palette, glyph: Glyph, checked: bool, tooltip: &str) -> Response {
    let side = size::CONTROL_HEIGHT;
    let enabled = ui.is_enabled();
    let response = unpainted(ui, |ui| ui.add(Button::new("").min_size(Vec2::splat(side)).selected(checked)));
    let rect = response.rect;
    let fill = if !enabled {
        None
    } else if response.is_pointer_button_down_on() {
        Some(p.selected)
    } else if checked || response.hovered() {
        Some(p.raised)
    } else {
        None
    };
    if let Some(fill) = fill {
        ui.painter().rect_filled(rect, control_radius(), fill);
    }
    if response.has_focus() {
        ui.painter().add(focus_border(p, rect, control_radius()));
    }
    glyph.paint(ui.painter(), rect.center(), size::GLYPH, if enabled { p.ink } else { p.disabled });
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, enabled, checked, spoken(tooltip)));
    if tooltip.is_empty() {
        response
    } else {
        response.on_hover_text(tooltip)
    }
}

/// A segmented choice of two to four options: cells of equal width that
/// share `width`, in a 1-point edge outline with rules between them. The
/// chosen one is ink with its label in the sheet colour; the others have
/// no fill. Not available, the outline is a rule, the labels dim and the
/// chosen cell stays readable in the edge grey. True when the choice
/// changed.
pub fn segmented<T: PartialEq + Copy>(ui: &mut Ui, p: &Palette, value: &mut T, items: &[(T, &str, &str)], width: f32) -> bool {
    segmented_why(ui, p, value, items, width, "")
}

/// A segmented choice outside the settings column (the log's top row):
/// each cell as wide as its label with 8 each side (Logbook section 8.3).
pub fn segmented_by_labels<T: PartialEq + Copy>(ui: &mut Ui, p: &Palette, value: &mut T, items: &[(T, &str, &str)]) -> bool {
    let cells = label_cells(ui, items.iter().map(|i| i.1));
    unfaded(ui, |ui| segmented_cells(ui, p, value, items, &cells, ""))
}

/// The width of [`segmented_by_labels`] of these labels.
pub fn segmented_by_labels_width(ui: &Ui, labels: &[&str]) -> f32 {
    *label_cells(ui, labels.iter().copied()).last().unwrap_or(&0.0)
}

/// The left edges of cells as wide as their labels with 8 each side, and
/// last where the last ends.
fn label_cells<'a>(ui: &Ui, labels: impl Iterator<Item = &'a str>) -> Vec<f32> {
    let font = FontId::proportional(typeface::BASE);
    let mut edges = vec![0.0];
    for label in labels {
        let width = (crate::fonts::layout_width(ui, label, &font) + 2.0 * size::LABEL_GAP).ceil();
        edges.push(edges.last().unwrap() + width);
    }
    edges
}

/// A segmented choice that says `why_not` over every cell while it is not
/// available (else each cell's own tooltip).
pub fn segmented_why<T: PartialEq + Copy>(ui: &mut Ui, p: &Palette, value: &mut T, items: &[(T, &str, &str)], width: f32, why_not: &str) -> bool {
    // Disabled, it draws its own look rather than egui's faded one.
    unfaded(ui, |ui| segmented_body(ui, p, value, items, width, why_not))
}

/// One Tab stop for a group of cells that holds one choice (a segmented
/// choice, the continuity matrix) over `whole`: the cells take clicks, the
/// group takes the focus. Whether it has the focus, and an arrow pressed
/// then, for the caller to move the choice; the arrows then move nothing
/// else. The caller then draws its outline in ink.
fn choice_focus(ui: &mut Ui, id: egui::Id, whole: egui::Rect) -> (bool, Option<egui::Key>) {
    if !ui.is_enabled() {
        return (false, None);
    }
    let response = ui.interact(whole, id, Sense::FOCUSABLE);
    if !response.has_focus() {
        return (false, None);
    }
    let arrows = egui::EventFilter { horizontal_arrows: true, vertical_arrows: true, ..Default::default() };
    ui.memory_mut(|m| m.set_focus_lock_filter(id, arrows));
    let key = [egui::Key::ArrowLeft, egui::Key::ArrowRight, egui::Key::ArrowUp, egui::Key::ArrowDown]
        .into_iter()
        .find(|&key| ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, key)));
    (true, key)
}

fn segmented_body<T: PartialEq + Copy>(ui: &mut Ui, p: &Palette, value: &mut T, items: &[(T, &str, &str)], width: f32, why_not: &str) -> bool {
    let n = items.len();
    let width = width.round();
    let cells: Vec<f32> = (0..=n).map(|i| cell_edge(width, i, n)).collect();
    segmented_cells(ui, p, value, items, &cells, why_not)
}

/// A segmented choice of cells from `cells[i]` to `cells[i + 1]`.
fn segmented_cells<T: PartialEq + Copy>(ui: &mut Ui, p: &Palette, value: &mut T, items: &[(T, &str, &str)], cells: &[f32], why_not: &str) -> bool {
    let mut changed = false;
    let n = items.len();
    let width = cells[n];
    let enabled = ui.is_enabled();
    let (whole, _) = ui.allocate_exact_size(Vec2::new(width, size::CONTROL_HEIGHT), Sense::hover());
    // Left and Right move the choice while the group has the focus.
    let at = items.iter().position(|(item, _, _)| *item == *value);
    let group = ui.make_persistent_id(("segmented", items.iter().map(|i| i.1).collect::<Vec<_>>()));
    let (focused, key) = choice_focus(ui, group, whole);
    let moved = match (key, at) {
        (Some(egui::Key::ArrowLeft), Some(i)) if i > 0 => Some(i - 1),
        (Some(egui::Key::ArrowRight), Some(i)) if i + 1 < n => Some(i + 1),
        _ => None,
    };
    if let Some(i) = moved {
        *value = items[i].0;
        changed = true;
    }
    let r = size::CONTROL_RADIUS;
    let font = FontId::proportional(typeface::BASE);
    for (i, (item, text, tooltip)) in items.iter().enumerate() {
        let radius = CornerRadius {
            nw: if i == 0 { r } else { 0 },
            sw: if i == 0 { r } else { 0 },
            ne: if i + 1 == items.len() { r } else { 0 },
            se: if i + 1 == items.len() { r } else { 0 },
        };
        let rect = egui::Rect::from_x_y_ranges(whole.left() + cells[i]..=whole.left() + cells[i + 1], whole.y_range());
        let checked = *value == *item;
        let id = ui.make_persistent_id(("segment", text, i));
        // The group, not the cell, takes the focus: one Tab stop.
        let mut response = ui.interact(rect, id, if enabled { Sense::CLICK } else { Sense::hover() });
        let pressed = enabled && response.is_pointer_button_down_on();
        let (fill, label) = match (enabled, checked) {
            (false, true) => (Some(p.edge), p.sheet),
            (false, false) => (None, p.disabled),
            (true, true) if pressed => (Some(p.ink_pressed), p.sheet),
            (true, true) if response.hovered() => (Some(p.ink_hover), p.sheet),
            (true, true) => (Some(p.ink), p.sheet),
            (true, false) if pressed => (Some(p.selected), p.ink),
            (true, false) if response.hovered() => (Some(p.raised), p.ink),
            (true, false) => (None, p.ink),
        };
        if let Some(fill) = fill {
            ui.painter().rect_filled(rect, radius, fill);
        }
        if i > 0 {
            ui.painter().vline(rect.left(), rect.y_range(), egui::Stroke::new(1.0, p.rule));
        }
        ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, *text, font.clone(), label);
        response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, enabled, checked, *text));
        if !tooltip.is_empty() {
            response = response.on_hover_text(*tooltip);
        }
        // Not available: the reason where the pointer is, on the control.
        if !why_not.is_empty() {
            response = response.on_disabled_hover_text(why_not);
        }
        if response.clicked() && *value != *item {
            *value = *item;
            changed = true;
        }
    }
    // With the keys, the outline in ink: it is the edge grey already.
    let outline = if focused { p.ink } else if enabled { p.edge } else { p.rule };
    ui.painter().rect_stroke(whole, control_radius(), egui::Stroke::new(1.0, outline), egui::StrokeKind::Inside);
    changed
}

/// The left edge of cell `i` of `n` equal cells across `width`, on a whole
/// point: the cells share the width, so the last ends where it does.
fn cell_edge(width: f32, i: usize, n: usize) -> f32 {
    (width * i as f32 / n as f32).round()
}

/// Width and tooltip of a field.
#[derive(Debug, Clone, Copy, Default)]
pub struct Field<'a> {
    pub width: f32,
    pub tooltip: &'a str,
}

impl<'a> Field<'a> {
    pub fn new(width: f32, tooltip: &'a str) -> Self {
        Field { width, tooltip }
    }
}

/// How an integer field shows its value.
#[derive(Debug, Clone, Copy)]
pub struct IntOptions<'a> {
    /// Text after the number (` points`).
    pub suffix: &'a str,
    /// Text shown in place of 0 (`Off`).
    pub zero: Option<&'a str>,
    /// Change of one arrow step.
    pub step: usize,
}

impl Default for IntOptions<'_> {
    fn default() -> Self {
        IntOptions { suffix: "", zero: None, step: 1 }
    }
}

/// How a numeric field shows, reads and steps its value.
pub struct NumberFormat<'a> {
    pub format: &'a dyn Fn(f64) -> String,
    pub parse: &'a dyn Fn(&str) -> Option<f64>,
    pub step: &'a dyn Fn(f64, i32) -> f64,
}

/// Whether the edge at `x` of a resizable panel spanning `rect` was
/// double-clicked this frame.
pub fn edge_double_clicked(ctx: &egui::Context, rect: egui::Rect, x: f32) -> bool {
    let grab = ctx.global_style().interaction.resize_grab_radius_side;
    ctx.input(|i| {
        i.pointer.button_double_clicked(egui::PointerButton::Primary)
            && i.pointer.interact_pos().is_some_and(|p| (p.x - x).abs() <= grab && rect.y_range().contains(p.y))
    })
}

/// Normalize browser wheel distances to the default three-line notch.
/// Chrome on Windows sends 100 pixels for three lines. At one line per
/// notch it sends a third of that, preserving the user's scroll speed.
#[cfg_attr(not(any(target_arch = "wasm32", test)), allow(dead_code))]
pub fn wheel_as_desktop(events: &mut [egui::Event]) {
    for event in events {
        if let egui::Event::MouseWheel { unit, delta, .. } = event {
            match unit {
                egui::MouseWheelUnit::Point => {
                    *delta /= BROWSER_NOTCH_PIXELS;
                    *unit = egui::MouseWheelUnit::Line;
                }
                egui::MouseWheelUnit::Line => *delta /= BROWSER_NOTCH_LINES,
                egui::MouseWheelUnit::Page => {}
            }
        }
    }
}

/// A wheel notch at the default system speed.
const BROWSER_NOTCH_PIXELS: f32 = 100.0;
pub const BROWSER_NOTCH_LINES: f32 = 3.0;

/// Points a list scrolls for a wheel line: egui's on the desktop, set for
/// the browser too (where egui's own is a browser's line, a third of a notch).
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub const LINE_SCROLL: f32 = 40.0;

/// Wheel distance this frame in default-speed notches, upward positive
/// (a touchpad's pixels count as a 50-point notch, a page as three).
pub fn wheel_notches(ctx: &egui::Context) -> f64 {
    ctx.input(|i| wheel_distance(&i.events))
}

pub fn wheel_distance(events: &[egui::Event]) -> f64 {
    events.iter().map(|e| match e {
        egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Line, delta, .. } => delta.y as f64,
        egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta, .. } => delta.y as f64 / 50.0,
        egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Page, delta, .. } => delta.y as f64 * 3.0,
        _ => 0.0,
    }).sum()
}

/// A horizontal wheel moves the content by the same distance as in a list.
/// Shift can turn vertical motion into horizontal motion inside egui, but
/// the plots already use that vertical input for zooming.
pub fn wheel_pan(ctx: &egui::Context) -> f32 {
    ctx.input_mut(|i| {
        if i.modifiers.shift || i.modifiers.command {
            0.0
        } else {
            std::mem::take(&mut i.smooth_scroll_delta.x)
        }
    })
}

/// The profile, charts and trace share a wheel step and a cubic glide.
pub fn wheel_log_zoom(notches: f64) -> f64 {
    1.02f64.ln() * 15.0 * notches
}

#[derive(Default)]
pub struct ZoomClock {
    elapsed: f64,
}

impl ZoomClock {
    /// Advance even on the first frame of a new wheel step, so a stream
    /// of steps never stalls. Exclude idle time before the step and
    /// limit the jump after a delayed repaint.
    pub fn advance(&mut self, ctx: &egui::Context, motion_ms: u64) -> f64 {
        if motion_ms == 0 {
            return 1.0;
        }
        let dt = ctx.input(|i| if self.elapsed == 0.0 { i.stable_dt.min(i.predicted_dt) } else { i.stable_dt });
        self.elapsed += f64::from(dt.clamp(0.0, 0.1));
        let t = (self.elapsed * 1000.0 / motion_ms as f64).min(1.0);
        if t < 1.0 {
            ctx.request_repaint();
        }
        1.0 - (1.0 - t).powi(3)
    }
}

/// Touch has its own centre. Native trackpad zoom follows the pointer.
/// Read only Zoom events here: Ctrl+wheel is already a wheel step.
pub fn pinch(response: &egui::Response, touch: Option<egui::MultiTouchInfo>) -> Option<(egui::Pos2, f32)> {
    let (at, factor) = if let Some(t) = touch {
        (t.center_pos, t.zoom_delta)
    } else {
        let at = response.hover_pos()?;
        let factor = response.ctx.input(|i| i.events.iter().filter_map(|e| match e {
            egui::Event::Zoom(factor) => Some(*factor),
            _ => None,
        }).product());
        (at, factor)
    };
    (factor.is_finite() && factor > 0.0 && factor != 1.0).then_some((at, factor))
}

/// A touch gesture owned by this visible plot, respecting the same
/// input layers as mouse interaction (including embedded dialogs).
pub fn touch_gesture(ui: &Ui, rect: egui::Rect) -> Option<egui::MultiTouchInfo> {
    ui.input(|i| i.multi_touch()).filter(|t| {
        ui.is_enabled()
            && rect.intersect(ui.clip_rect()).contains(t.start_pos)
            && ui.ctx().layer_id_at(t.start_pos) == Some(ui.layer_id())
            && ui.ctx().memory(|m| m.allows_interaction(ui.layer_id()))
    })
}

/// The text being typed into a numeric field, until it is committed.
#[derive(Clone, Default)]
struct EditBuffer(String);

/// Drops what is being typed into numeric fields, so they show their
/// values again (after an undo or redo changed them).
pub fn forget_edits(ctx: &egui::Context) {
    ctx.data_mut(|d| d.remove_by_type::<EditBuffer>());
}

/// A spin box: a text field holding a number, with step arrows inside its
/// frame (hidden while disabled); edits apply on Enter or when the field
/// loses focus. Returns true when the value changed.
pub fn number_field(
    ui: &mut Ui,
    p: &Palette,
    id_salt: impl std::hash::Hash + std::fmt::Debug,
    value: &mut f64,
    range: (f64, f64),
    field: Field,
    fmt: &NumberFormat,
) -> bool {
    unfaded(ui, |ui| number_body(ui, p, id_salt, value, range, field, fmt))
}

fn number_body(
    ui: &mut Ui,
    p: &Palette,
    id_salt: impl std::hash::Hash + std::fmt::Debug,
    value: &mut f64,
    range: (f64, f64),
    field: Field,
    fmt: &NumberFormat,
) -> bool {
    let Field { width, tooltip } = field;
    let id = ui.make_persistent_id(id_salt);
    let buffer_id = id.with("buffer");
    let mut changed = false;
    let arrows = size::STEP_STRIP;
    let state = state(ui);
    let enabled = state == State::Live;
    let (outer, frame_response) = ui.allocate_exact_size(Vec2::new(width.max(40.0), size::CONTROL_HEIGHT), Sense::hover());
    let background = ui.painter().add(egui::Shape::Noop);
    let editing: Option<String> = ui.data(|d| d.get_temp::<EditBuffer>(buffer_id)).map(|b| b.0);
    let mut text = editing.clone().unwrap_or_else(|| (fmt.format)(*value));
    let text_rect = egui::Rect::from_min_max(outer.min, egui::pos2(outer.right() - arrows, outer.bottom()));
    let edit = TextEdit::singleline(&mut text)
        .id(id)
        .frame(egui::Frame::NONE.inner_margin(egui::Margin { left: size::CELL_PADDING as i8, right: 0, top: 0, bottom: 0 }))
        .font(FontId::proportional(typeface::BASE))
        .text_color(value_color(p, state))
        .align(egui::Align2::LEFT_CENTER)
        .desired_width(text_rect.width() - size::CELL_PADDING)
        .min_size(text_rect.size());
    // In a child, so the layout cursor stays after the whole field.
    let response = ui.new_child(egui::UiBuilder::new().max_rect(text_rect)).add(edit);
    // A spin box selects its number, not the unit after it.
    let number = if text.starts_with(|c: char| c.is_ascii_digit() || c == '-') {
        text.chars().take_while(|c| !c.is_whitespace()).count()
    } else {
        text.chars().count()
    };
    select_on_focus(ui, &response, number);
    let mut response = if tooltip.is_empty() { response } else { response.on_hover_text(tooltip) };
    let commit = |text: &str, value: &mut f64| {
        if let Some(v) = (fmt.parse)(text) {
            let v = v.clamp(range.0, range.1);
            if v != *value {
                *value = v;
                return true;
            }
        }
        false
    };
    if response.has_focus() {
        let (up, down) = ui.input(|i| (i.key_pressed(Key::ArrowUp), i.key_pressed(Key::ArrowDown)));
        if up || down {
            let v = (fmt.step)(*value, if up { 1 } else { -1 }).clamp(range.0, range.1);
            changed |= v != *value;
            *value = v;
            text = (fmt.format)(*value);
        }
        ui.data_mut(|d| d.insert_temp(buffer_id, EditBuffer(text.clone())));
    } else if editing.is_some() {
        changed |= commit(&text, value);
        ui.data_mut(|d| d.remove::<EditBuffer>(buffer_id));
    }
    if response.lost_focus() && editing.is_some() {
        changed |= commit(&text, value);
        ui.data_mut(|d| d.remove::<EditBuffer>(buffer_id));
    }
    // Step chevrons in a strip at the right, shown while the field is under
    // the pointer or has the focus, gone while it is disabled.
    let arrow_rect = egui::Rect::from_min_max(egui::pos2(outer.right() - arrows, outer.top()), outer.max);
    let half = arrow_rect.height() / 2.0;
    let mut hovered = frame_response.hovered() || response.hovered();
    let mut steps = Vec::new();
    if enabled {
        for (k, glyph) in [(1, Glyph::ChevronUp), (-1, Glyph::ChevronDown)] {
            let r = if k == 1 {
                egui::Rect::from_min_size(arrow_rect.min, Vec2::new(arrows, half))
            } else {
                egui::Rect::from_min_size(arrow_rect.min + Vec2::new(0.0, half), Vec2::new(arrows, half))
            };
            let arrow = ui.interact(r, id.with(k), Sense::click());
            hovered |= arrow.hovered();
            steps.push((r, glyph, arrow.is_pointer_button_down_on(), arrow.has_focus()));
            if arrow.clicked() {
                let v = (fmt.step)(*value, k).clamp(range.0, range.1);
                changed |= v != *value;
                *value = v;
                ui.data_mut(|d| d.remove::<EditBuffer>(buffer_id));
            }
        }
    }
    // The wheel over the field steps it as the arrows do, focused or not,
    // one step per notch (a touchpad's fractions add up), and the panel
    // behind it does not scroll.
    if enabled && hovered {
        let notches = wheel_notches(ui.ctx());
        #[cfg(windows)]
        let notches = crate::windows_wheel::field_notches(ui.ctx(), notches);
        if notches != 0.0 {
            let wheel_id = id.with("wheel");
            let total = ui.data(|d| d.get_temp::<f64>(wheel_id)).unwrap_or(0.0) + notches;
            let steps = total.trunc();
            ui.data_mut(|d| d.insert_temp(wheel_id, total - steps));
            if steps != 0.0 {
                let v = (fmt.step)(*value, steps as i32).clamp(range.0, range.1);
                changed |= v != *value;
                *value = v;
                ui.data_mut(|d| d.remove::<EditBuffer>(buffer_id));
            }
            ui.ctx().input_mut(|i| {
                i.smooth_scroll_delta = Vec2::ZERO;
                i.events.retain(|e| !matches!(e, egui::Event::MouseWheel { .. }));
            });
        }
    }
    ui.painter().set(background, field_frame(p, outer, state, hovered, response.has_focus()));
    // A chevron is a Tab stop of its own: with the keys, it shows with
    // its border, as a field's.
    let chevron_focused = steps.iter().any(|s| s.3);
    if hovered || response.has_focus() || chevron_focused {
        for (r, glyph, pressed, focused) in steps {
            if pressed {
                ui.painter().rect_filled(r.shrink(1.0), 0.0, p.selected);
            }
            if focused {
                ui.painter().add(focus_border(p, r, CornerRadius::ZERO));
            }
            glyph.paint(ui.painter(), r.center(), size::GLYPH, p.ink);
        }
    }
    if changed {
        response.mark_changed();
    }
    changed
}

/// An integer field (`suffix` after the number, `zero` in place of 0).
pub fn int_field(
    ui: &mut Ui,
    p: &Palette,
    id_salt: impl std::hash::Hash + std::fmt::Debug,
    value: &mut usize,
    range: (usize, usize),
    field: Field,
    options: IntOptions,
) -> bool {
    let IntOptions { suffix, zero, step } = options;
    let format = |v: f64| match zero {
        Some(z) if v == 0.0 => z.to_string(),
        _ => format!("{}{suffix}", v as usize),
    };
    let parse = |t: &str| {
        let t = t.trim().trim_end_matches(suffix.trim()).trim();
        if zero.is_some_and(|z| z.eq_ignore_ascii_case(t)) {
            return Some(0.0);
        }
        t.parse::<i64>().ok().map(|v| v.max(0) as f64)
    };
    let stepper = |v: f64, k: i32| (v + (k as f64) * step as f64).max(0.0);
    let fmt = NumberFormat { format: &format, parse: &parse, step: &stepper };
    let mut v = *value as f64;
    let changed = number_field(ui, p, id_salt, &mut v, (range.0 as f64, range.1 as f64), field, &fmt);
    *value = v as usize;
    changed
}

/// Parses a number written with the display decimal point.
pub fn parse_scientific(text: &str) -> Option<f64> {
    let point = decimal_point();
    let t = text.trim();
    if t.is_empty() || !t.chars().all(|c| c.is_ascii_digit() || "eE+-.".contains(c) || c == point) {
        return None;
    }
    t.replace(point, ".").parse::<f64>().ok().filter(|v| v.is_finite())
}

/// One ladder step (1, 2, 5 per decade) up or down from `v`.
pub fn ladder_step(v: f64, up: bool, single_step: f64, minimum: f64) -> f64 {
    if v <= 0.0 {
        return if up { single_step } else { 0.0 };
    }
    let e = v.log10().floor() as i32;
    let mut ladder: Vec<f64> = (e - 1..=e + 1).flat_map(|k| [1.0, 2.0, 5.0].map(|m| m * 10f64.powf(k as f64))).collect();
    ladder.sort_by(f64::total_cmp);
    if up {
        ladder.into_iter().find(|&x| x > v * (1.0 + 1e-9)).unwrap_or(v)
    } else {
        ladder.into_iter().rev().find(|&x| x < v * (1.0 - 1e-9)).filter(|&x| x >= minimum).unwrap_or(minimum)
    }
}

/// A field for values spanning decades: six significant digits, stepping
/// along 1-2-5 ladders.
pub fn scientific_field(
    ui: &mut Ui,
    p: &Palette,
    id_salt: impl std::hash::Hash + std::fmt::Debug,
    value: &mut f64,
    range: (f64, f64),
    single_step: f64,
    field: Field,
) -> bool {
    let min = range.0;
    let format = |v: f64| number(v, ".6g");
    let parse = |t: &str| parse_scientific(t);
    let step = |v: f64, k: i32| {
        let mut x = v;
        for _ in 0..k.unsigned_abs() {
            x = ladder_step(x, k > 0, single_step, min);
        }
        x
    };
    let fmt = NumberFormat { format: &format, parse: &parse, step: &step };
    number_field(ui, p, id_salt, value, range, field, &fmt)
}

/// The sweep toggle: a bar, a double arrow, a bar, as a drawing marks a
/// span.
/// Not `allowed`, it dims and says `why_not` on hover.
pub fn sweep_toggle(ui: &mut Ui, p: &Palette, active: &mut bool, allowed: bool, why_not: &str) -> bool {
    const TIP: &str = "Sweep a range of values: one fit per value, or per combination with the other swept settings";
    let mut response = ui.add_enabled_ui(allowed && ui.is_enabled(), |ui| icon_button(ui, p, Glyph::Sweep, *active, TIP)).inner;
    if !allowed && !why_not.is_empty() {
        response = response.on_disabled_hover_text(why_not);
    }
    if response.clicked() {
        *active = !*active;
        return true;
    }
    false
}

/// The head of a settings section in a bar row as wide as `rect` (the
/// column's whole width): inside its insets the disclosure chevron and the
/// title in Base Bold, and while closed the section's values in pencil
/// from `values_from` (the control column's left edge) to the inset, cut
/// short with an ellipsis and whole on hover, so nothing hides. The head is
/// a control, 26 tall in the middle of the row, raised under the pointer;
/// the whole of it opens and closes the section, also while a fit runs.
///
/// `values` are `(full, short)`: the full ones where they fit the room,
/// else the short ones, so a narrow column still shows every value.
pub fn section_head(ui: &mut Ui, p: &Palette, rect: egui::Rect, title: &str, open: &mut bool, values_from: f32, values: (&str, &str)) -> Response {
    let (values, short) = values;
    let rect = egui::Rect::from_center_size(rect.center(), Vec2::new(rect.width(), size::CONTROL_HEIGHT));
    let response = ui.interact(rect, ui.make_persistent_id(("section_head", title)), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
    if response.hovered() {
        ui.painter().rect_filled(rect, 0.0, p.raised);
    }
    if response.has_focus() {
        ui.painter().add(focus_border(p, rect, CornerRadius::ZERO));
    }
    let middle = rect.center().y;
    let left = rect.left() + size::INSET;
    let glyph = if *open { Glyph::ChevronDown } else { Glyph::ChevronRight };
    glyph.paint(ui.painter(), egui::pos2(left + size::GLYPH / 2.0, middle), size::GLYPH, p.ink);
    let title_at = egui::pos2(left + size::GLYPH + size::CONTROL_GAP, middle);
    ui.painter().text(title_at, egui::Align2::LEFT_CENTER, title, crate::fonts::bold_id(typeface::BASE), p.ink);
    let mut response = response;
    if !*open && !values.is_empty() {
        let room = (rect.right() - size::INSET - values_from).max(0.0);
        let font = FontId::proportional(typeface::BASE);
        let shown = if crate::fonts::layout_width(ui, values, &font) <= room { values } else { short };
        let mut job = egui::text::LayoutJob::simple_singleline(shown.to_string(), font, p.pencil);
        job.wrap = egui::text::TextWrapping::truncate_at_width(room);
        let galley = ui.painter().layout_job(job);
        ui.painter().galley(egui::pos2(values_from, middle - galley.size().y / 2.0), galley, p.pencil);
        response = response.on_hover_text(values);
    }
    if response.clicked() {
        *open = !*open;
    }
    let state = *open;
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, state, title));
    response
}

/// The continuity matrix: two rows of four cells across `width`, G0 to
/// G3 above and C0 to C3 below, in one edge outline. A cell sets the
/// order and the kind together; `chosen` is the cell shown chosen. A row
/// that is not available (`rows[0]` the G row, `rows[1]` the C row) dims
/// its labels, its chosen cell staying readable in the edge grey. Returns
/// the cell clicked: (order, geometric).
pub fn continuity_matrix(
    ui: &mut Ui,
    p: &Palette,
    id: egui::Id,
    chosen: (usize, bool),
    rows: [bool; 2],
    width: f32,
    tip: &dyn Fn(usize, bool) -> String,
) -> Option<(usize, bool)> {
    unfaded(ui, |ui| {
        let live = ui.is_enabled();
        let width = width.round();
        let (whole, _) = ui.allocate_exact_size(Vec2::new(width, 2.0 * size::CONTROL_HEIGHT), Sense::hover());
        let r = size::CONTROL_RADIUS;
        let font = FontId::proportional(typeface::BASE);
        // The arrows move the choice in two dimensions while the matrix
        // has the focus: Left and Right the order, Up and Down the kind,
        // onto a row that is available.
        let (order, geometric) = chosen;
        let row_of = |geometric: bool| usize::from(!geometric);
        let (focused, key) = choice_focus(ui, id.with("group"), whole);
        let moved = match key {
            Some(egui::Key::ArrowLeft) if order > 0 => Some((order - 1, geometric)),
            Some(egui::Key::ArrowRight) if order < 3 => Some((order + 1, geometric)),
            Some(egui::Key::ArrowUp) if !geometric && rows[row_of(true)] => Some((order, true)),
            Some(egui::Key::ArrowDown) if geometric && rows[row_of(false)] => Some((order, false)),
            _ => None,
        };
        let chosen = moved.unwrap_or(chosen);
        let mut clicked = moved;
        for (row, geometric) in [(0, true), (1, false)] {
            let enabled = live && rows[row];
            for order in 0..4 {
                let radius = CornerRadius {
                    nw: if row == 0 && order == 0 { r } else { 0 },
                    ne: if row == 0 && order == 3 { r } else { 0 },
                    sw: if row == 1 && order == 0 { r } else { 0 },
                    se: if row == 1 && order == 3 { r } else { 0 },
                };
                let top = whole.top() + row as f32 * size::CONTROL_HEIGHT;
                let x = whole.left() + cell_edge(width, order, 4)..=whole.left() + cell_edge(width, order + 1, 4);
                let rect = egui::Rect::from_x_y_ranges(x, top..=top + size::CONTROL_HEIGHT);
                let text = format!("{}{order}", if geometric { 'G' } else { 'C' });
                let checked = chosen == (order, geometric);
                // The matrix, not the cell, takes the focus: one Tab stop.
                let response = ui.interact(rect, id.with((row, order)), if enabled { Sense::CLICK } else { Sense::hover() });
                let pressed = enabled && response.is_pointer_button_down_on();
                let (fill, label) = match (enabled, checked) {
                    (false, true) => (Some(p.edge), p.sheet),
                    (false, false) => (None, p.disabled),
                    (true, true) if pressed => (Some(p.ink_pressed), p.sheet),
                    (true, true) if response.hovered() => (Some(p.ink_hover), p.sheet),
                    (true, true) => (Some(p.ink), p.sheet),
                    (true, false) if pressed => (Some(p.selected), p.ink),
                    (true, false) if response.hovered() => (Some(p.raised), p.ink),
                    (true, false) => (None, p.ink),
                };
                if let Some(fill) = fill {
                    ui.painter().rect_filled(rect, radius, fill);
                }
                if order > 0 {
                    ui.painter().vline(rect.left(), rect.y_range(), egui::Stroke::new(1.0, p.rule));
                }
                ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, &text, font.clone(), label);
                let name = text.clone();
                response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, enabled, checked, &name));
                let tip = tip(order, geometric);
                let response = response.on_hover_text(&tip).on_disabled_hover_text(&tip);
                if response.clicked() && !checked {
                    clicked = Some((order, geometric));
                }
            }
        }
        let middle = whole.top() + size::CONTROL_HEIGHT;
        ui.painter().hline(whole.x_range(), middle, egui::Stroke::new(1.0, p.rule));
        // With the keys, the outline in ink, as a segmented choice's.
        let outline = if focused { p.ink } else if live && (rows[0] || rows[1]) { p.edge } else { p.rule };
        ui.painter().rect_stroke(whole, control_radius(), egui::Stroke::new(1.0, outline), egui::StrokeKind::Inside);
        clicked
    })
}

/// How a junction chip reads.
#[derive(Debug, Clone, Copy, Default)]
pub struct ChipLook {
    /// It overrides Continuity: the 1.5 ink border.
    pub overridden: bool,
    /// Its value is set by a rule, not chosen (G0 on a corner): in
    /// pencil, as a derived value is.
    pub derived: bool,
}

/// A chip that names a junction's continuity: 26 tall, its text in Base
/// ink in a rule border, a 1.5 ink border where it overrides Continuity,
/// the text in pencil where a rule set it; raised under the pointer. With
/// the keys its border is the edge grey, as a field's; one that overrides
/// keeps its ink border and is raised instead. Named `name` for a screen
/// reader.
#[allow(clippy::too_many_arguments)]
pub fn chip(ui: &mut Ui, p: &Palette, rect: egui::Rect, id: egui::Id, text: &str, look: ChipLook, name: &str, tooltip: &str) -> Response {
    let ChipLook { overridden, derived } = look;
    let live = ui.is_enabled();
    let response = ui.interact(rect, id, if live { Sense::click() } else { Sense::hover() });
    let focused = response.has_focus();
    unfaded(ui, |ui| {
        let painter = ui.painter();
        if live && response.is_pointer_button_down_on() {
            painter.rect_filled(rect, control_radius(), p.selected);
        } else if live && (response.hovered() || (focused && overridden)) {
            painter.rect_filled(rect, control_radius(), p.raised);
        } else {
            painter.rect_filled(rect, control_radius(), p.frame);
        }
        let border = if overridden {
            egui::Stroke::new(size::OVERRIDE_BORDER, if live { p.ink } else { p.pencil })
        } else {
            egui::Stroke::new(1.0, if focused { p.edge } else { p.rule })
        };
        painter.rect_stroke(rect, control_radius(), border, egui::StrokeKind::Inside);
        let color = match state(ui) {
            State::Live if derived => p.pencil,
            State::Live => p.ink,
            State::Locked => p.pencil,
            State::Off => p.disabled,
        };
        painter.text(rect.center(), egui::Align2::CENTER_CENTER, text, FontId::proportional(typeface::BASE), color);
    });
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, live, name));
    response.on_hover_text(tooltip)
}

/// The width of a chip of `text`: the text and 8 each side, at least
/// square.
pub fn chip_width(ui: &Ui, text: &str) -> f32 {
    (crate::fonts::layout_width(ui, text, &FontId::proportional(typeface::BASE)) + 2.0 * size::LABEL_GAP).max(size::CONTROL_HEIGHT)
}

/// The primary button while its job runs: Cancel on a raised track, the
/// progress at its right in pencil ("12 evaluations", "searching, fit 4",
/// "5 of 23"). With a `share` of the work done (a sweep, the fits of
/// several airfoils), an
/// ink fill grows from the left one finished fit at a time, and the
/// label is drawn twice, in the sheet colour over the ink and in ink over
/// the track. Cancelling, it reads "Cancelling..." in the disabled grey
/// and takes no click. With the keys, the edge border, as a field's.
/// Named by its label for a screen reader.
pub fn busy_button(ui: &mut Ui, p: &Palette, width: f32, progress: &str, share: Option<f32>, cancelling: bool) -> Response {
    let sense = if cancelling { Sense::hover() } else { Sense::click() };
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, size::CONTROL_HEIGHT), sense);
    let label = if cancelling { "Cancelling..." } else { "Cancel" };
    unfaded(ui, |ui| {
        let painter = ui.painter();
        let track = if !cancelling && response.is_pointer_button_down_on() {
            p.selected
        } else if !cancelling && response.hovered() {
            mix_toward(p.raised, p.selected)
        } else {
            p.raised
        };
        painter.rect_filled(rect, control_radius(), track);
        let middle = rect.center().y;
        let draw = |painter: &egui::Painter, text_color: egui::Color32, hint: egui::Color32| {
            painter.text(egui::pos2(rect.left() + size::BUTTON_PADDING, middle), egui::Align2::LEFT_CENTER, label, crate::fonts::bold_id(typeface::BASE), text_color);
            if !progress.is_empty() && !cancelling {
                painter.text(egui::pos2(rect.right() - size::BUTTON_PADDING, middle), egui::Align2::RIGHT_CENTER, progress, FontId::proportional(typeface::BASE), hint);
            }
        };
        let (ink, hint) = if cancelling { (p.disabled, p.disabled) } else { (p.ink, p.pencil) };
        draw(painter, ink, hint);
        if let Some(share) = share.filter(|_| !cancelling) {
            let done = (rect.width() * share.clamp(0.0, 1.0)).round();
            if done > 0.0 {
                let filled = egui::Rect::from_min_size(rect.min, Vec2::new(done, rect.height()));
                let clipped = painter.with_clip_rect(filled.intersect(painter.clip_rect()));
                clipped.rect_filled(rect, control_radius(), p.ink);
                draw(&clipped, p.sheet, p.key_hint);
            }
        }
        // The edge grey shows over the track and over the ink alike.
        if response.has_focus() {
            painter.add(focus_border(p, rect, control_radius()));
        }
    });
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, !cancelling, label));
    if cancelling {
        response
    } else {
        response.on_hover_cursor(egui::CursorIcon::PointingHand)
    }
}

/// The fill of the raised track under the pointer: a step toward selected.
fn mix_toward(from: egui::Color32, to: egui::Color32) -> egui::Color32 {
    crate::theme::mix(to, from, 0.5)
}

/// A derived value across `width`: the value in pencil with no fill, so
/// it reads as set by a rule, not typed; the edge grey all round under the
/// pointer. Locked or not available, the value dims as a field's does.
pub fn derived_value(ui: &mut Ui, p: &Palette, text: &str, width: f32, tooltip: &str) -> Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, size::CONTROL_HEIGHT), Sense::hover());
    unfaded(ui, |ui| {
        let state = state(ui);
        if state == State::Live && response.hovered() {
            ui.painter().rect_stroke(rect, control_radius(), egui::Stroke::new(1.0, p.edge), egui::StrokeKind::Inside);
        }
        let color = if state == State::Off { p.disabled } else { p.pencil };
        let at = egui::pos2(rect.left() + size::CELL_PADDING, rect.center().y);
        ui.painter().text(at, egui::Align2::LEFT_CENTER, text, FontId::proportional(typeface::BASE), color);
    });
    // Not available, the caller's tooltip says why.
    response.on_hover_text(tooltip).on_disabled_hover_text(tooltip)
}

/// A size grip with its bottom right at `corner`: a triangle of dots that
/// resizes the window when dragged.
pub fn size_grip(ui: &mut Ui, p: &Palette, corner: egui::Pos2) {
    let rect = egui::Rect::from_min_max(corner - Vec2::splat(size::GRIP), corner);
    // Not a Tab stop: the keys do nothing with it.
    let response = ui.interact(rect, ui.scope_id().with("size_grip"), Sense::DRAG).on_hover_cursor(egui::CursorIcon::ResizeSouthEast);
    if response.drag_started() {
        ui.ctx().send_viewport_cmd(egui::ViewportCommand::BeginResize(egui::viewport::ResizeDirection::SouthEast));
    }
    // Four rows of 2-point dots, 3 apart, 1 in from the corner.
    for row in 0..4 {
        for col in 0..=row {
            let at = corner - Vec2::new(3.0 + 3.0 * col as f32, 3.0 + 3.0 * (3 - row) as f32);
            ui.painter().rect_filled(egui::Rect::from_min_size(at, Vec2::splat(2.0)), 0.0, p.edge);
        }
    }
}

/// Brings the control the keys just went to by Tab into view in the scroll
/// area whose content `ui` lays out (egui leaves the area where it is, so
/// the keys could go to a control scrolled out of sight), by as little a
/// scroll as shows it. Called at the end of the area's content.
pub fn keys_into_view(ui: &Ui) {
    let ctx = ui.ctx();
    let Some(id) = ctx.memory(|m| m.focused()) else { return };
    let Some(response) = ctx.read_response(id) else { return };
    if !response.gained_focus() || ctx.input(|i| i.pointer.any_down() || i.pointer.any_released()) {
        return;
    }
    let rect = response.rect;
    if response.layer_id == ui.layer_id() && ui.min_rect().contains(rect.center()) && !ui.clip_rect().contains_rect(rect) {
        ui.scroll_to_rect(rect, None);
    }
}

/// A 1-point rule across the room.
pub fn rule(ui: &mut Ui, p: &Palette) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.0), Sense::hover());
    ui.painter().rect_filled(rect, 0.0, p.rule);
}

/// Alt+Down opens the focused dropdown's list (Logbook section 8.4), as
/// Space and Enter do.
pub(crate) fn alt_down_opens(ui: &Ui, response: &egui::Response) {
    if response.has_focus() && ui.input_mut(|i| i.consume_key(egui::Modifiers::ALT, egui::Key::ArrowDown)) {
        egui::Popup::open_id(ui.ctx(), egui::Popup::default_response_id(response));
        ui.ctx().request_repaint();
    }
}

/// How a drop-down's menu is placed against its control, as its egui
/// popup is told: the side it takes where it fits the window
/// (`RectAlign`), the sides egui tries in turn where it does not (`None`:
/// egui's own list, the side's mirror images and then its menu sides),
/// and about how tall the menu is, for before it was first shown.
#[derive(Debug, Clone, Copy)]
pub struct MenuPlace {
    pub align: egui::RectAlign,
    pub alternatives: Option<&'static [egui::RectAlign]>,
    pub estimate: f32,
}

impl MenuPlace {
    /// Egui's place for a menu or a combo box's list: below the control,
    /// its left edge on the control's, else the first other side that fits.
    pub fn below(estimate: f32) -> MenuPlace {
        MenuPlace { align: egui::RectAlign::BOTTOM_START, alternatives: None, estimate }
    }

    /// About how tall a menu of `rows` items (Logbook 8.8, each 26) is.
    pub const fn menu_rows(rows: usize) -> f32 {
        rows as f32 * size::CONTROL_HEIGHT + 2.0 * size::MENU_MARGIN as f32 + 2.0
    }
}

/// Whether the menu `popup_id` of a drop-down whose control is `control`
/// stands above it, for the drop-down's chevron ([`Glyph::drop_down`]).
/// Open (and laid out this frame or the last), where it is; otherwise
/// where egui will place it when it opens: the first side of `place` that
/// fits the window for the size the menu had when last shown (before it
/// ever was, `place`'s estimate), then moved into the window as every
/// area is. A menu beside the control, centred on it, counts as on the
/// side `place` sets.
pub fn menu_above(popup_id: egui::Id, open: bool, control: &Response, place: MenuPlace) -> bool {
    let last = egui::AreaState::load(&control.ctx, popup_id).and_then(|s| s.size);
    menu_above_at(popup_id, open, control, place, last)
}

/// [`menu_above`] for a menu that opens at `size` (`None`: `place`'s
/// estimate), where that is not the size it had when last shown: a list
/// shown filtered opens again whole.
fn menu_above_at(popup_id: egui::Id, open: bool, control: &Response, place: MenuPlace, size: Option<Vec2>) -> bool {
    let ctx = &control.ctx;
    // Where egui anchors a popup on the control.
    let anchor = egui::PopupAnchor::from(control).rect(popup_id, ctx).unwrap_or(control.interact_rect);
    let window = ctx.content_rect();
    let shown = if open { ctx.read_response(popup_id).map(|r| r.rect).filter(|r| r.is_positive()) } else { None };
    let placed = shown.unwrap_or_else(|| {
        let size = size.unwrap_or(Vec2::new(anchor.width(), place.estimate));
        let others: Vec<egui::RectAlign> = match place.alternatives {
            Some(sides) => sides.to_vec(),
            None => place.align.symmetries().into_iter().chain(egui::RectAlign::MENU_ALIGNS).collect(),
        };
        let align = egui::RectAlign::find_best_align(std::iter::once(place.align).chain(others), window, anchor, 0.0, size).unwrap_or(place.align);
        let placed = align.align_rect(&anchor, size, 0.0);
        // An area is kept inside the window, unless it is taller.
        let spare = (placed.height() - window.height()).max(0.0);
        let top = placed.top().min(window.bottom() + spare - placed.height()).max(window.top() - spare);
        placed.translate(Vec2::new(0.0, top - placed.top()))
    });
    let (middle, centre) = (placed.center().y, anchor.center().y);
    if (middle - centre).abs() <= 0.5 {
        place.align.child.y() == egui::Align::Max
    } else {
        middle < centre
    }
}

/// About how tall a combo box's list of `rows` rows is: each 26, `gap`
/// apart, scrolled past `cap`, in the popup frame's margins.
fn combo_estimate(rows: usize, gap: f32, cap: f32) -> f32 {
    let rows = rows.max(1) as f32;
    (rows * size::CONTROL_HEIGHT + (rows - 1.0) * gap).min(cap) + 2.0 * size::CONTROL_GAP + 2.0
}

/// The chevron of the combo box `response`, once its list is shown this
/// frame: its list is egui's popup below it, above where there is no room.
fn combo_glyph(ui: &Ui, response: &Response, estimate: f32) -> Glyph {
    let popup_id = egui::Popup::default_response_id(response);
    let open = egui::Popup::is_id_open(ui.ctx(), popup_id);
    Glyph::drop_down(menu_above(popup_id, open, response, MenuPlace::below(estimate)), open)
}

/// A dropdown with a name for assistive tools: that of the label drawn
/// beside it. One without a tooltip has no other name. It looks like a
/// field: the field fill, a rule border with an edge at the bottom, its
/// value in Base ink and an 8-point chevron at the right, which points by
/// where egui places the list, below or above where there is no room
/// ([`Glyph::drop_down`]).
#[allow(clippy::too_many_arguments)]
pub fn named_combo(
    ui: &mut Ui,
    p: &Palette,
    id_salt: impl std::hash::Hash + std::fmt::Debug,
    name: &str,
    selected: &mut usize,
    items: &[&str],
    width: f32,
    tooltip: &str,
) -> bool {
    let before = *selected;
    // As wide as the longest item, its padding and the chevron.
    let width = if width > 0.0 { width } else { combo_width(ui, items) };
    let state = state(ui);
    let enabled = state == State::Live;
    let chevron = if enabled { p.ink } else { p.disabled };
    let text = items.get(*selected).copied().unwrap_or("");
    let font = FontId::proportional(typeface::BASE);
    let text_width = ui.painter().layout_no_wrap(text.to_string(), font, p.ink).size().x;
    let spacing = ui.spacing().clone();
    let visuals = ui.visuals().clone();
    let pad = size::CELL_PADDING;
    let icon = size::GLYPH;
    let gap = (width - 2.0 * pad - icon - text_width).max(0.0);
    ui.spacing_mut().button_padding.x = pad;
    ui.spacing_mut().icon_width = icon;
    ui.spacing_mut().icon_spacing = gap;
    // The button as a field: its fill and border whatever the state.
    let states = &mut ui.visuals_mut().widgets;
    // With the keys egui draws it active: the field fill and the edge
    // border all round, as a field with the keys.
    for state in [&mut states.inactive, &mut states.hovered, &mut states.active, &mut states.open] {
        state.weak_bg_fill = p.field;
    }
    states.inactive.bg_stroke.color = p.rule;
    // The chevron is drawn once the list is placed, below.
    let combo = egui::ComboBox::from_id_salt(id_salt).width(width).selected_text(text).icon(|_, _, _, _| {});
    let list = combo_estimate(items.len(), ui.spacing().item_spacing.y, ui.spacing().combo_height);
    let show = |ui: &mut Ui, selected: &mut usize| {
        combo
            .show_ui(ui, |ui| {
                *ui.spacing_mut() = spacing.clone();
                *ui.visuals_mut() = visuals.clone();
                for (i, item) in items.iter().enumerate() {
                    ui.selectable_value(selected, i, *item);
                }
            })
            .response
    };
    let response = if enabled { show(ui, selected) } else { unpainted(ui, |ui| show(ui, selected)) };
    *ui.spacing_mut() = spacing;
    *ui.visuals_mut() = visuals;
    if !name.is_empty() {
        response.widget_info(|| {
            let mut info = egui::WidgetInfo::labeled(egui::Role::ComboBox, enabled, name);
            info.current_text_value = Some(text.to_string());
            info
        });
    }
    if enabled {
        alt_down_opens(ui, &response);
    }
    let rect = response.rect;
    let glyph = combo_glyph(ui, &response, list);
    let at = egui::pos2(rect.right() - pad - icon / 2.0, rect.center().y);
    if enabled {
        if !(response.hovered() || response.has_focus()) {
            ui.painter().hline(rect.left() + 1.0..=rect.right() - 1.0, rect.bottom() - 0.5, egui::Stroke::new(1.0, p.edge));
        }
        glyph.paint(ui.painter(), at, size::GLYPH, chevron);
    } else {
        unfaded(ui, |ui| {
            // Not available: a rule border and the value dim; locked: the
            // value readable in pencil, no border.
            if state == State::Off {
                ui.painter().rect_stroke(rect, control_radius(), egui::Stroke::new(1.0, p.rule), egui::StrokeKind::Inside);
            }
            let value = egui::pos2(rect.left() + size::CELL_PADDING, rect.center().y);
            ui.painter().text(value, egui::Align2::LEFT_CENTER, text, FontId::proportional(typeface::BASE), value_color(p, state));
            glyph.paint(ui.painter(), at, size::GLYPH, p.disabled);
        });
    }
    if !tooltip.is_empty() {
        response.on_hover_text(tooltip).on_disabled_hover_text(tooltip);
    }
    *selected != before
}

/// A filter's token: a 26-tall chip, raised, its text in ink and a 16 ×
/// at its right (Logbook section 8.2). The chip and its × are two parts:
/// the chip's response, and whether the × was clicked (the caller removes
/// the filter). Without `removable` it has no ×.
pub fn token(ui: &mut Ui, p: &Palette, text: &str, removable: bool, tooltip: &str) -> (Response, bool) {
    let font = FontId::proportional(typeface::BASE);
    let cross = if removable { size::GLYPH + size::CONTROL_GAP } else { 0.0 };
    let width = (token_width(ui, text, removable)).ceil();
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, size::CONTROL_HEIGHT), Sense::click());
    let x_rect = egui::Rect::from_min_max(egui::pos2(rect.right() - cross - size::CONTROL_GAP / 2.0, rect.top()), rect.max);
    let remove = if removable { Some(ui.interact(x_rect, response.id.with("remove"), Sense::click())) } else { None };
    let on_cross = remove.as_ref().is_some_and(|r| r.hovered());
    let fill = if response.is_pointer_button_down_on() || remove.as_ref().is_some_and(|r| r.is_pointer_button_down_on()) {
        p.rule
    } else if response.hovered() || on_cross {
        p.selected
    } else {
        p.raised
    };
    ui.painter().rect_filled(rect, control_radius(), fill);
    if response.has_focus() {
        ui.painter().add(focus_border(p, rect, control_radius()));
    }
    ui.painter().text(egui::pos2(rect.left() + size::LABEL_GAP, rect.center().y), egui::Align2::LEFT_CENTER, text, font, p.ink);
    let mut removed = false;
    if let Some(remove) = remove {
        Glyph::Cross.paint(ui.painter(), egui::pos2(rect.right() - size::CONTROL_GAP - size::GLYPH / 2.0, rect.center().y), size::GLYPH, p.ink);
        // The × is a Tab stop of its own: with the keys, its border.
        if remove.has_focus() {
            ui.painter().add(focus_border(p, x_rect, control_radius()));
        }
        remove.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, format!("Remove {text}")));
        let remove = remove.on_hover_text("Remove this filter");
        removed = remove.clicked();
    }
    // With the focus, Backspace or Delete removes it (and does nothing
    // else: not a run deleted).
    if removable && response.has_focus() {
        removed |= ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Backspace) | i.consume_key(egui::Modifiers::NONE, egui::Key::Delete));
    }
    // The token is named by its text, for a screen reader.
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, text));
    let response = if tooltip.is_empty() { response } else { response.on_hover_text(tooltip) };
    (response, removed)
}

/// A token's width: its text, 8 before it, and the × with 4 each side.
pub fn token_width(ui: &Ui, text: &str, removable: bool) -> f32 {
    let cross = if removable { size::GLYPH + size::CONTROL_GAP } else { 0.0 };
    size::LABEL_GAP + crate::fonts::layout_width(ui, text, &FontId::proportional(typeface::BASE)) + size::CONTROL_GAP + cross
}

/// An icon button that is a state (the filter's Invert): raised while on,
/// named `name` with its state for a screen reader.
pub fn named_icon_toggle(ui: &mut Ui, p: &Palette, glyph: Glyph, checked: bool, name: &str, tooltip: &str) -> Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(size::CONTROL_HEIGHT), Sense::click());
    let fill = if response.is_pointer_button_down_on() {
        Some(p.selected)
    } else if checked || response.hovered() {
        Some(p.raised)
    } else {
        None
    };
    if let Some(fill) = fill {
        ui.painter().rect_filled(rect, control_radius(), fill);
    }
    if response.has_focus() {
        ui.painter().add(focus_border(p, rect, control_radius()));
    }
    glyph.paint(ui.painter(), rect.center(), size::GLYPH, p.ink);
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, checked, name));
    response.on_hover_text(tooltip)
}

/// What a tick of the overview ruler marks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RulerTick {
    /// A row that needs attention: alert, 2 tall, across the ruler.
    Attention,
    /// A selected row: pencil, across the right half.
    Selected,
    /// The shown run: ink, 3 tall, across the ruler.
    Shown,
}

/// A tick of the overview ruler as drawn: the rows `rows` of one kind in
/// neighbouring points of the track, from `top` to `bottom` down it.
#[derive(Debug, Clone, PartialEq)]
pub struct RulerMark {
    pub kind: RulerTick,
    pub top: f32,
    pub bottom: f32,
    /// The first and last row it stands for.
    pub rows: std::ops::RangeInclusive<usize>,
}

/// The ruler's ticks for `rows` rows on a track of `height` points: each
/// kind's ticks in whole points of the track, those that touch merged into
/// one, so a ruler draws at most a few hundred however many rows it maps
/// (a cluster of misses reads as a band). Worked out when the rows, the
/// selection or the track change, not on every frame.
pub fn ruler_marks(rows: usize, height: f32, ticks: impl IntoIterator<Item = (usize, RulerTick)>) -> Vec<RulerMark> {
    let height = height.max(1.0);
    let y_of = |row: usize| (row as f32 + 0.5) / rows.max(1) as f32 * height;
    let mut by_kind: [Vec<usize>; 3] = Default::default();
    for (row, kind) in ticks {
        by_kind[kind as usize].push(row);
    }
    let mut marks = Vec::new();
    for (kind, mut rows) in [RulerTick::Attention, RulerTick::Selected, RulerTick::Shown].into_iter().zip(by_kind) {
        let thick = match kind {
            RulerTick::Attention => size::RULER_TICK,
            RulerTick::Selected => 1.0,
            RulerTick::Shown => size::RULER_SHOWN_TICK,
        };
        rows.sort_unstable();
        let mut open: Option<RulerMark> = None;
        for row in rows {
            let y = y_of(row).floor() + 0.5;
            let (top, bottom) = (y - thick / 2.0, y + thick / 2.0);
            match open.as_mut() {
                // Touching the last: one mark.
                Some(mark) if top <= mark.bottom => {
                    mark.bottom = mark.bottom.max(bottom);
                    mark.rows = *mark.rows.start()..=row;
                }
                _ => marks.extend(open.replace(RulerMark { kind, top, bottom, rows: row..=row })),
            }
        }
        marks.extend(open);
    }
    marks
}

/// The overview ruler (Logbook section 7.4): the scroll bar of `rows` rows
/// of `row_height` that is also a map of them, its `marks` ([`ruler_marks`],
/// for the track's inner height) a row that needs attention, is selected
/// or is shown, the thumb drawn over them. Dragging the thumb scrolls; a
/// click on a tick brings its row (of a merged one, the row at the click)
/// to the middle of the view, elsewhere on the track it pages. The new
/// offset.
#[allow(clippy::too_many_arguments)]
pub fn overview_ruler(
    ui: &mut Ui,
    p: &Palette,
    id: egui::Id,
    track: egui::Rect,
    offset: f32,
    view: f32,
    rows: usize,
    row_height: f32,
    marks: &[RulerMark],
) -> Option<f32> {
    let content = rows as f32 * row_height;
    let range = (content - view).max(0.0);
    let inner = ruler_inner(track);
    let painter = ui.painter().with_clip_rect(track);
    let place = |mark: &RulerMark| {
        let (top, bottom) = (inner.top() + mark.top, inner.top() + mark.bottom);
        match mark.kind {
            RulerTick::Attention => (egui::Rect::from_x_y_ranges(inner.x_range(), top..=bottom), p.alert),
            RulerTick::Selected => (egui::Rect::from_x_y_ranges(inner.center().x..=inner.right(), top..=bottom), p.pencil),
            RulerTick::Shown => (egui::Rect::from_x_y_ranges(inner.x_range(), top..=bottom), p.ink),
        }
    };
    for mark in marks {
        let (rect, color) = place(mark);
        painter.rect_filled(rect, 0.0, color);
    }
    if range <= 0.0 {
        return None;
    }
    let room = inner.height();
    let length = (room * view / content).max(size::SCROLL_HANDLE_MIN).min(room);
    let travel = (room - length).max(1.0);
    let handle = egui::Rect::from_min_size(egui::pos2(inner.left(), inner.top() + travel * (offset / range).clamp(0.0, 1.0)), Vec2::new(inner.width(), length));
    // Neither is a Tab stop: the keys scroll the view they belong to.
    let track_response = ui.interact(track, id.with("track"), Sense::CLICK);
    let response = ui.interact(handle, id.with("handle"), Sense::DRAG);
    let color = if response.hovered() || response.dragged() { p.edge } else { p.ruler_thumb };
    painter.rect_filled(handle, control_radius(), color);
    if response.dragged() {
        return Some((offset + response.drag_delta().y * range / travel).clamp(0.0, range));
    }
    if track_response.clicked() {
        let at = track_response.interact_pointer_pos()?.y;
        // On a tick: its row (the one at the click, of a merged tick), in
        // the middle of the view.
        let distance = |m: &RulerMark| (inner.top() + m.top - at).max(at - inner.top() - m.bottom).max(0.0);
        let near = marks.iter().map(|m| (m, distance(m))).filter(|(_, d)| *d <= 3.0).min_by(|a, b| a.1.total_cmp(&b.1));
        if let Some((mark, _)) = near {
            let row = (((at - inner.top()) / room * rows as f32).floor().max(0.0) as usize).clamp(*mark.rows.start(), *mark.rows.end());
            return Some((row as f32 * row_height - (view - row_height) / 2.0).clamp(0.0, range));
        }
        let page = if at < handle.top() { -view } else { view };
        return Some((offset + page).clamp(0.0, range));
    }
    None
}

/// Where a ruler's ticks and thumb are, in its track.
pub fn ruler_inner(track: egui::Rect) -> egui::Rect {
    track.shrink(size::SCROLL_HANDLE_MARGIN)
}

/// A dropdown whose list is searchable and grouped (the runs chart's
/// axes, Logbook section 8.4): a filter field at the top of the list, the
/// groups' captions in Base Bold, items 26 tall with a check at the
/// current one; Enter takes the first item the filter leaves. Named `name`
/// for assistive tools.
#[allow(clippy::too_many_arguments)]
pub fn searchable_combo(
    ui: &mut Ui,
    p: &Palette,
    id_salt: &str,
    name: &str,
    selected: &mut usize,
    items: &[&str],
    groups: &[(&str, Vec<usize>)],
    tooltip: &str,
) -> bool {
    let before = *selected;
    let width = combo_width(ui, items);
    let text = items.get(*selected).copied().unwrap_or("");
    let spacing = ui.spacing().clone();
    let visuals = ui.visuals().clone();
    let pad = size::CELL_PADDING;
    let font = FontId::proportional(typeface::BASE);
    let text_width = crate::fonts::layout_width(ui, text, &font);
    ui.spacing_mut().button_padding.x = pad;
    ui.spacing_mut().icon_width = size::GLYPH;
    ui.spacing_mut().icon_spacing = (width - 2.0 * pad - size::GLYPH - text_width).max(0.0);
    let states = &mut ui.visuals_mut().widgets;
    // With the keys egui draws it active: the field fill and the edge
    // border all round, as a field with the keys.
    for state in [&mut states.inactive, &mut states.hovered, &mut states.active, &mut states.open] {
        state.weak_bg_fill = p.field;
    }
    states.inactive.bg_stroke.color = p.rule;
    let search_id = ui.make_persistent_id((id_salt, "search"));
    const HEIGHT: f32 = 360.0;
    // The chevron is drawn once the list is placed, below.
    let combo = egui::ComboBox::from_id_salt(id_salt)
        .width(width)
        .height(HEIGHT)
        .selected_text(text)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .icon(|_, _, _, _| {});
    // The search field, the groups' captions and the items.
    let list = combo_estimate(1 + groups.len() + groups.iter().map(|(_, m)| m.len()).sum::<usize>(), 0.0, HEIGHT) + size::CONTROL_GAP;
    // Whether the list was shown this frame with no filter, all of it.
    let mut whole = false;
    let response = combo
        .show_ui(ui, |ui| {
            *ui.spacing_mut() = spacing.clone();
            *ui.visuals_mut() = visuals.clone();
            ui.spacing_mut().item_spacing.y = 0.0;
            let mut search: String = ui.data(|d| d.get_temp(search_id)).unwrap_or_default();
            let field = text_field(ui, p, &format!("{id_salt}_search"), &mut search, width.max(180.0), "Search columns", 0);
            let opened = ui.data(|d| d.get_temp::<bool>(search_id.with("opened"))).is_none();
            if opened {
                field.request_focus();
                ui.data_mut(|d| d.insert_temp(search_id.with("opened"), true));
            }
            ui.add_space(size::CONTROL_GAP);
            let words: Vec<String> = search.split_whitespace().map(str::to_lowercase).collect();
            whole = words.is_empty();
            let matches =|item: &str| words.iter().all(|w| item.to_lowercase().contains(w.as_str()));
            let enter = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            let mut chosen = None;
            for (caption, members) in groups {
                let members: Vec<usize> = members.iter().copied().filter(|&i| matches(items[i])).collect();
                if members.is_empty() {
                    continue;
                }
                let (row, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), size::CONTROL_HEIGHT), Sense::hover());
                ui.painter().text(egui::pos2(row.left() + size::CELL_PADDING, row.center().y), egui::Align2::LEFT_CENTER, *caption, crate::fonts::bold_id(typeface::BASE), p.ink);
                for i in members {
                    let (row, item) = ui.allocate_exact_size(Vec2::new(ui.available_width(), size::CONTROL_HEIGHT), Sense::click());
                    if item.hovered() {
                        ui.painter().rect_filled(row, control_radius(), p.raised);
                    }
                    if i == *selected {
                        Glyph::Check.paint(ui.painter(), egui::pos2(row.left() + size::CELL_PADDING + 7.0, row.center().y), size::CHECK_BOX, p.ink);
                    }
                    let at = egui::pos2(row.left() + size::CELL_PADDING + size::GLYPH + size::CONTROL_GAP, row.center().y);
                    ui.painter().text(at, egui::Align2::LEFT_CENTER, items[i], FontId::proportional(typeface::BASE), p.ink);
                    item.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, i == *selected, items[i]));
                    if item.clicked() || (enter && chosen.is_none()) {
                        chosen = Some(i);
                    }
                }
            }
            if let Some(i) = chosen {
                *selected = i;
                search.clear();
                ui.close();
            }
            ui.data_mut(|d| d.insert_temp(search_id, search));
        })
        .response;
    *ui.spacing_mut() = spacing;
    *ui.visuals_mut() = visuals;
    alt_down_opens(ui, &response);
    let at = egui::pos2(response.rect.right() - pad - size::GLYPH / 2.0, response.rect.center().y);
    // The list opens unfiltered (its search is cleared below), so closed the
    // chevron goes by the size the whole list had when last shown, not by
    // that of a filtered list shown last.
    let popup_id = egui::Popup::default_response_id(&response);
    let open = egui::Popup::is_id_open(ui.ctx(), popup_id);
    let last = egui::AreaState::load(ui.ctx(), popup_id).and_then(|s| s.size);
    let whole_id = search_id.with("whole size");
    if let Some(size) = last.filter(|_| whole) {
        ui.data_mut(|d| d.insert_temp(whole_id, size));
    }
    let opens_at = if open { last } else { ui.data(|d| d.get_temp::<Vec2>(whole_id)) };
    Glyph::drop_down(menu_above_at(popup_id, open, &response, MenuPlace::below(list), opens_at), open).paint(ui.painter(), at, size::GLYPH, p.ink);
    // A list closed is searched afresh when it opens again.
    if !open {
        ui.data_mut(|d| {
            d.remove::<bool>(search_id.with("opened"));
            d.remove::<String>(search_id);
        });
    }
    response.widget_info(|| {
        let mut info = egui::WidgetInfo::labeled(egui::Role::ComboBox, true, name);
        info.current_text_value = Some(text.to_string());
        info
    });
    let rect = response.rect;
    if !(response.hovered() || response.has_focus()) {
        ui.painter().hline(rect.left() + 1.0..=rect.right() - 1.0, rect.bottom() - 0.5, egui::Stroke::new(1.0, p.edge));
    }
    if !tooltip.is_empty() {
        response.on_hover_text(tooltip);
    }
    *selected != before
}

/// The width of a dropdown that fits `items`: the longest item and the
/// room around it.
pub fn combo_width(ui: &Ui, items: &[&str]) -> f32 {
    let font = FontId::proportional(typeface::BASE);
    items.iter().map(|t| crate::fonts::layout_width(ui, t, &font)).fold(0.0, f32::max) + size::DROPDOWN_EXTRA
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The focus is shown as a field shows it: a 1-point border in the
    /// edge grey on the control's own edge, inside it, so it covers nothing
    /// in the control or beside it.
    #[test]
    fn the_focus_border_is_a_fields() {
        let p = crate::theme::Palette::new(false, 0);
        let rect = egui::Rect::from_min_size(egui::pos2(10.0, 10.0), Vec2::new(120.0, size::CONTROL_HEIGHT));
        let border = focus_border(&p, rect, control_radius());
        let egui::Shape::Rect(shape) = &border else { panic!("{border:?}") };
        assert_eq!((shape.stroke.color, shape.stroke.width, shape.stroke_kind), (p.edge, 1.0, egui::StrokeKind::Inside));
        assert_eq!(shape.rect, rect, "on the control's own edge");
        // The field's border with the keys: the same grey and width.
        let field = field_frame(&p, rect, State::Live, false, true);
        let egui::Shape::Vec(parts) = &field else { panic!("{field:?}") };
        let egui::Shape::Rect(frame) = &parts[0] else { panic!("{field:?}") };
        assert_eq!((frame.stroke.color, frame.stroke.width), (shape.stroke.color, shape.stroke.width));
    }

    #[test]
    fn ladder() {
        assert_eq!(ladder_step(1e-5, true, 1e-6, 1e-9), 2e-5);
        assert_eq!(ladder_step(2e-5, true, 1e-6, 1e-9), 5e-5);
        assert!((ladder_step(5e-5, true, 1e-6, 1e-9) - 1e-4).abs() < 1e-18);
        assert_eq!(ladder_step(1e-5, false, 1e-6, 1e-9), 5.0 * 10f64.powf(-6.0));
        assert_eq!(ladder_step(0.0, true, 0.001, 0.0), 0.001);
        assert_eq!(ladder_step(0.0, false, 0.001, 0.0), 0.0);
    }

    /// A notch of a browser's wheel is a notch: one line, as on the desktop.
    #[test]
    fn a_browser_notch_is_a_line() {
        let wheel = |unit, y: f32| egui::Event::MouseWheel {
            unit,
            delta: Vec2::new(0.0, y),
            modifiers: Default::default(),
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Unknown,
        };
        use egui::MouseWheelUnit::{Line, Page, Point};
        // Chrome's notch, Firefox's notch, a touchpad's 25 pixels, a page.
        let mut events = [wheel(Point, -100.0), wheel(Line, 3.0), wheel(Point, 25.0), wheel(Page, 1.0), egui::Event::Copy];
        wheel_as_desktop(&mut events);
        let read: Vec<(egui::MouseWheelUnit, f32)> = events
            .iter()
            .filter_map(|e| match e {
                egui::Event::MouseWheel { unit, delta, .. } => Some((*unit, delta.y)),
                _ => None,
            })
            .collect();
        assert_eq!(read, [(Line, -1.0), (Line, 1.0), (Line, 0.25), (Page, 1.0)]);
        // And so the plots and number fields count it as one.
        let ctx = egui::Context::default();
        ctx.input_mut(|i| i.events = events[..1].to_vec());
        assert_eq!(wheel_notches(&ctx), -1.0);
        ctx.input_mut(|i| i.events = events[..3].to_vec());
        assert_eq!(wheel_notches(&ctx), 0.25);
    }

    #[test]
    fn parses_numbers() {
        assert_eq!(parse_scientific("1e-5"), Some(1e-5));
        assert_eq!(parse_scientific("abc"), None);
        assert_eq!(parse_scientific("inf"), None);
    }
}
