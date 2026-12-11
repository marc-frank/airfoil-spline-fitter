//! The Logbook design language: every colour, size, type style, line and
//! glyph of the window (docs/design-language.md).
//!
//! Greys are OKLCH lightness values at no chroma, tinted by the theme's
//! temperature; sky, earth and alert are fixed. Ink (near black in light,
//! near white in dark) is the product: the fitted curve, text, the primary
//! button. Colour is information: sky and earth are the two sides (or
//! alternate sections), alert is "this needs you". This module is the only
//! place colours, fonts and sizes are defined.

use eframe::egui::{self, Color32, CornerRadius, FontFamily, FontId, Margin, Pos2, Shadow, Shape, Stroke, TextStyle, Vec2};

/// Light or dark mode choice.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ThemeMode {
    #[default]
    System,
    Light,
    Dark,
}

impl ThemeMode {
    pub const ALL: [ThemeMode; 3] = [Self::System, Self::Light, Self::Dark];

    pub fn value(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::Light => "light",
            Self::Dark => "dark",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::System => "System",
            Self::Light => "Light",
            Self::Dark => "Dark",
        }
    }

    pub fn from_value(value: &str) -> Self {
        Self::ALL.into_iter().find(|m| m.value() == value).unwrap_or_default()
    }

    /// egui's preference: System follows the system's setting, dark when
    /// it says none.
    pub fn preference(self) -> egui::ThemePreference {
        match self {
            Self::System => egui::ThemePreference::System,
            Self::Light => egui::ThemePreference::Light,
            Self::Dark => egui::ThemePreference::Dark,
        }
    }
}

/// OKLCH lightness of every grey token: (light, dark).
const GREY_LIGHTNESS: [(&str, f64, f64); 16] = [
    ("field", 1.000, 0.205),
    ("sheet", 0.985, 0.235),
    ("band", 0.970, 0.252),
    ("hover", 0.949, 0.285),
    ("frame", 0.943, 0.273),
    ("grid", 0.925, 0.301),
    ("raised", 0.910, 0.313),
    ("selected", 0.879, 0.356),
    ("rule", 0.861, 0.394),
    ("disabled", 0.699, 0.500),
    ("edge", 0.620, 0.600),
    ("pencil", 0.460, 0.760),
    ("ink", 0.235, 0.940),
    ("ink_hover", 0.329, 0.861),
    ("ink_pressed", 0.159, 0.991),
    ("key_hint", 0.783, 0.475),
];

/// The greatest chroma of a grey, at either end of the temperature.
const TINT_CHROMA: f64 = 0.012;
/// The hues of a cool and a warm tint.
const COOL_HUE: f64 = 250.0;
const WARM_HUE: f64 = 75.0;

/// The colour of OKLCH lightness `l`, chroma `c` and hue `h` (degrees),
/// its chroma lowered in steps of 0.002 until it is inside sRGB.
fn oklch(l: f64, c: f64, h: f64) -> Color32 {
    let linear = |c: f64| {
        let (a, b) = (c * h.to_radians().cos(), c * h.to_radians().sin());
        let l_ = (l + 0.3963377774 * a + 0.2158037573 * b).powi(3);
        let m_ = (l - 0.1055613458 * a - 0.0638541728 * b).powi(3);
        let s_ = (l - 0.0894841775 * a - 1.2914855480 * b).powi(3);
        [
            4.0767416621 * l_ - 3.3077115913 * m_ + 0.2309699292 * s_,
            -1.2684380046 * l_ + 2.6097574011 * m_ - 0.3413193965 * s_,
            -0.0041960863 * l_ - 0.7034186147 * m_ + 1.7076147010 * s_,
        ]
    };
    let mut chroma = c;
    let mut rgb = linear(chroma);
    while chroma > 0.0 && !rgb.iter().all(|v| (-1e-4..=1.0 + 1e-4).contains(v)) {
        chroma -= 0.002;
        rgb = linear(chroma.max(0.0));
    }
    let encode = |c: f64| {
        let c = c.clamp(0.0, 1.0);
        let s = if c <= 0.0031308 { 12.92 * c } else { 1.055 * c.powf(1.0 / 2.4) - 0.055 };
        (s * 255.0).round() as u8
    };
    Color32::from_rgb(encode(rgb[0]), encode(rgb[1]), encode(rgb[2]))
}

/// A grey of OKLCH lightness `l`, tinted by `temperature` in `[-1, 1]`:
/// cool (hue 250) below 0, warm (hue 75) above, its chroma rising from 0
/// at the centre to 0.012 at either end.
pub fn grey(l: f64, temperature: f64) -> Color32 {
    let hue = if temperature < 0.0 { COOL_HUE } else { WARM_HUE };
    oklch(l, TINT_CHROMA * temperature.abs(), hue)
}

/// The temperature slider's groove at `t` in `[0, 1]`: an edge grey from
/// four times the coolest tint to four times the warmest, so it reads.
pub fn temperature_groove(t: f32) -> Color32 {
    grey(0.62, -4.0 + 8.0 * t as f64)
}

/// `fg` laid over `bg` at `share` (0 to 1), in sRGB as egui blends.
pub fn mix(fg: Color32, bg: Color32, share: f32) -> Color32 {
    let m = |f: u8, b: u8| (share * f as f32 + (1.0 - share) * b as f32).round() as u8;
    Color32::from_rgb(m(fg.r(), bg.r()), m(fg.g(), bg.g()), m(fg.b(), bg.b()))
}

const fn hex(rgb: u32) -> Color32 {
    Color32::from_rgb((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8)
}

/// The fixed colours, (light, dark): equal in lightness for sky and earth,
/// alert darker than earth in light and lighter in dark, so the two stay
/// apart under every kind of colour blindness.
const SKY: (Color32, Color32) = (hex(0x2370BD), hex(0x4B95E5));
const EARTH: (Color32, Color32) = (hex(0x926502), hex(0xBD871C));
const ALERT: (Color32, Color32) = (hex(0x9B1207), hex(0xFE8674));

/// Every colour token for one mode and temperature.
#[derive(Debug, Clone, PartialEq)]
pub struct Palette {
    pub dark: bool,
    /// Fill of fields, dropdowns and checkboxes.
    pub field: Color32,
    /// Reading surfaces: plots, the run table, the report.
    pub sheet: Color32,
    /// Banded rows.
    pub band: Color32,
    /// A row or item under the pointer, on the sheet.
    pub hover: Color32,
    /// Chrome: sidebar, menu bar, status line, toolbars.
    pub frame: Color32,
    /// The plot grid.
    pub grid: Color32,
    /// A control under the pointer on the frame; a toggle that is on.
    pub raised: Color32,
    /// Selected rows and items; the pressed state; selected text.
    pub selected: Color32,
    /// 1-point separators, axes, field borders.
    pub rule: Color32,
    /// Labels and glyphs of disabled controls: dim, still visible.
    pub disabled: Color32,
    /// Edges that must reach 3:1 (field bottoms, checkboxes, segmented
    /// outlines); the focus (a control's border with the keys, as a
    /// field's); data rings; the control polygon.
    pub edge: Color32,
    /// Secondary text, tick labels, notes, control points, knots.
    pub pencil: Color32,
    /// Text, the fitted curve, the primary button; the focus of a control
    /// whose border is the edge grey already.
    pub ink: Color32,
    pub ink_hover: Color32,
    pub ink_pressed: Color32,
    /// The key ("Ctrl+Enter") on the ink button, and on it under the
    /// pointer: the sheet at 70 % over the button's fill, so it keeps 4.5:1
    /// on both.
    pub key_hint: Color32,
    pub key_hint_hover: Color32,
    /// Odd sections (the first, the third, ...; with two, the upper side
    /// of points listed counterclockwise, Selig order).
    pub sky: Color32,
    /// Even sections (with two, the lower side in Selig order).
    pub earth: Color32,
    /// A missed tolerance, a failed fit, an error, a destructive action.
    /// Nothing else.
    pub alert: Color32,
    /// Destructive hover; a wash beyond a limit.
    pub alert_tint: Color32,
    pub alert_pressed: Color32,
    /// Comb teeth of odd and even sections.
    pub sky_tooth: Color32,
    pub earth_tooth: Color32,
    /// Over the main window while a modal dialog is open.
    pub scrim: Color32,
    /// The handle of a scroll bar (and of the log's overview ruler).
    pub scroll_thumb: Color32,
    /// The runs chart's dots where there are many of them: ink at 60 %.
    pub dense_dot: Color32,
    /// The overview ruler's thumb: ink at 16 % (24 % in dark), over its
    /// ticks.
    pub ruler_thumb: Color32,
    /// The shadows of menus and popups (level 1) and of dialogs drawn
    /// inside the window (level 2).
    pub popup_shadow: Color32,
    pub dialog_shadow: Color32,
}

impl Palette {
    /// The palette of a mode at `temperature` in `[-100, 100]`.
    pub fn new(dark: bool, temperature: i32) -> Self {
        let t = temperature.clamp(-100, 100) as f64 / 100.0;
        let g = |name: &str| {
            let (_, light, dark_l) = GREY_LIGHTNESS.iter().find(|(n, _, _)| *n == name).unwrap();
            grey(if dark { *dark_l } else { *light }, t)
        };
        let pick = |pair: (Color32, Color32)| if dark { pair.1 } else { pair.0 };
        let by_mode = |light: f32, dark_share: f32| if dark { dark_share } else { light };
        let black = |share: f32| Color32::from_black_alpha((share * 255.0).round() as u8);
        let (sheet, ink) = (g("sheet"), g("ink"));
        let (sky, earth, alert) = (pick(SKY), pick(EARTH), pick(ALERT));
        Palette {
            dark,
            field: g("field"),
            sheet,
            band: g("band"),
            hover: g("hover"),
            frame: g("frame"),
            grid: g("grid"),
            raised: g("raised"),
            selected: g("selected"),
            rule: g("rule"),
            disabled: g("disabled"),
            edge: g("edge"),
            pencil: g("pencil"),
            ink,
            ink_hover: g("ink_hover"),
            ink_pressed: g("ink_pressed"),
            key_hint: g("key_hint"),
            key_hint_hover: mix(sheet, g("ink_hover"), 0.70),
            sky,
            earth,
            alert,
            alert_tint: mix(alert, sheet, by_mode(0.10, 0.16)),
            // The design's 26 % in dark leaves alert text on it at 4.3:1;
            // 22 % keeps 4.5.
            alert_pressed: mix(alert, sheet, by_mode(0.18, 0.22)),
            sky_tooth: mix(sky, sheet, by_mode(0.35, 0.40)),
            earth_tooth: mix(earth, sheet, by_mode(0.35, 0.40)),
            scrim: black(by_mode(0.28, 0.50)),
            scroll_thumb: mix(ink, sheet, by_mode(0.16, 0.24)),
            dense_dot: mix(ink, sheet, 0.60),
            ruler_thumb: ink.gamma_multiply(by_mode(0.16, 0.24)),
            popup_shadow: black(by_mode(0.14, 0.45)),
            dialog_shadow: black(by_mode(0.20, 0.55)),
        }
    }

    /// The colour of a section: sky for the first, earth for the second,
    /// and so on.
    pub fn section(&self, section: usize) -> Color32 {
        if section % 2 == 0 {
            self.sky
        } else {
            self.earth
        }
    }

    /// The comb teeth of a section, lighter than its colour.
    pub fn tooth(&self, section: usize) -> Color32 {
        if section % 2 == 0 {
            self.sky_tooth
        } else {
            self.earth_tooth
        }
    }

    /// The fitted curve's weight: thinner in dark, where light lines on a
    /// dark sheet look heavier.
    pub fn curve_width(&self) -> f32 {
        if self.dark {
            1.75
        } else {
            Line::Thick.width()
        }
    }

    /// egui's visuals in this palette.
    pub fn visuals(&self) -> egui::Visuals {
        let mut visuals = if self.dark { egui::Visuals::dark() } else { egui::Visuals::light() };
        let control = CornerRadius::same(size::CONTROL_RADIUS);
        let widget = |weak: Color32, bg: Color32, border: Color32| egui::style::WidgetVisuals {
            bg_fill: bg,
            weak_bg_fill: weak,
            bg_stroke: Stroke::new(1.0, border),
            corner_radius: control,
            fg_stroke: Stroke::new(1.0, self.ink),
            expansion: 0.0,
        };
        // A secondary button has no fill and a rule border; under the
        // pointer it is raised with an edge border; pressed, selected.
        visuals.widgets.noninteractive = widget(self.frame, self.frame, self.rule);
        visuals.widgets.inactive = widget(Color32::TRANSPARENT, self.field, self.rule);
        visuals.widgets.hovered = widget(self.raised, self.raised, self.edge);
        visuals.widgets.active = widget(self.selected, self.selected, self.edge);
        visuals.widgets.open = widget(self.raised, self.raised, self.edge);
        visuals.selection.bg_fill = self.selected;
        visuals.selection.stroke = Stroke::new(1.0, self.ink);
        visuals.text_cursor.stroke = Stroke::new(Line::Thick.width(), self.ink);
        visuals.hyperlink_color = self.ink;
        visuals.faint_bg_color = self.band;
        visuals.extreme_bg_color = self.field;
        visuals.text_edit_bg_color = Some(self.field);
        visuals.code_bg_color = self.band;
        visuals.warn_fg_color = self.alert;
        visuals.error_fg_color = self.alert;
        visuals.window_fill = self.sheet;
        visuals.window_stroke = Stroke::new(1.0, self.rule);
        visuals.window_corner_radius = CornerRadius::same(size::DIALOG_RADIUS);
        visuals.menu_corner_radius = CornerRadius::same(size::MENU_RADIUS);
        visuals.window_shadow = Shadow { offset: [0, 8], blur: 24, spread: 0, color: self.dialog_shadow };
        visuals.popup_shadow = Shadow { offset: [0, 2], blur: 8, spread: 0, color: self.popup_shadow };
        visuals.window_highlight_topmost = false;
        visuals.panel_fill = self.frame;
        visuals.weak_text_color = Some(self.pencil);
        visuals.override_text_color = None;
        visuals.striped = false;
        visuals.slider_trailing_fill = true;
        visuals
    }
}

/// Sizes in points (section 4.3 of the design language). The spacing
/// scale is 2, 4, 6, 8, 12, 16, 24 and 32: nothing uses an off-scale gap.
pub mod size {
    /// Between controls in a row, and between the rows of a form (a pitch
    /// of 30).
    pub const CONTROL_GAP: f32 = 4.0;
    /// Inside a cell or a field, from its edge to its text.
    pub const CELL_PADDING: f32 = 6.0;
    /// Between a label column and its control; between groups of a region.
    pub const LABEL_GAP: f32 = 8.0;
    /// Content from its region's edge; between sections and dialog groups.
    pub const INSET: f32 = 12.0;
    /// Between columns of facts, and between tabs.
    pub const WIDE_GAP: f32 = 16.0;

    /// Every input and button: fields, dropdowns, segmented choices,
    /// checkbox rows, icon buttons (square), menu items.
    pub const CONTROL_HEIGHT: f32 = 26.0;
    /// A bar row: a control and 2 above and below.
    pub const BAR_HEIGHT: f32 = 30.0;
    pub const MENU_BAR_HEIGHT: f32 = 28.0;
    pub const STATUS_HEIGHT: f32 = 26.0;
    /// A row of a table.
    pub const ROW_HEIGHT: f32 = 22.0;

    /// Space on each side of a button's text.
    pub const BUTTON_PADDING: f32 = 12.0;
    /// The strip of a number field's step chevrons.
    pub const STEP_STRIP: f32 = 16.0;
    /// The drop-down part of a split toggle.
    pub const SPLIT_ARROW: f32 = 20.0;
    /// A dropdown is this much wider than its longest item: the padding,
    /// a gap, the 8-point chevron and the padding at the right.
    pub const DROPDOWN_EXTRA: f32 = CELL_PADDING + LABEL_GAP + 8.0 + CELL_PADDING;
    /// A number field is this much wider than its widest value.
    pub const SPIN_EXTRA: f32 = CELL_PADDING + STEP_STRIP + CELL_PADDING;
    /// A checkbox's box, in a row of the control height.
    pub const CHECK_BOX: f32 = 14.0;
    /// Scroll bars: a track of 8, the handle 1 in and at least 24 long.
    pub const SCROLL_BAR: f32 = 8.0;
    pub const SCROLL_HANDLE_MARGIN: f32 = 1.0;
    pub const SCROLL_HANDLE_MIN: f32 = 24.0;
    /// A determinate progress bar.
    pub const PROGRESS: f32 = 6.0;
    /// The status line's size grip.
    pub const GRIP: f32 = 16.0;
    /// An icon's grid, centred in a square button of the control height.
    pub const GLYPH: f32 = 16.0;

    /// Corners say what a surface is: things you read have none, things
    /// you press or type into 2, things that come and go 4, dialogs 6.
    pub const CONTROL_RADIUS: u8 = 2;
    pub const MENU_RADIUS: u8 = 4;
    pub const DIALOG_RADIUS: u8 = 6;

    /// The gap of a sweep pair, "[start] to [end]", that holds the "to".
    pub const SWEEP_TO: f32 = 20.0;
    /// The tick before a settings row whose value differs from the shown
    /// run's: this wide and tall, in the gap before the control column.
    pub const DIFF_TICK: [f32; 2] = [2.0, 12.0];
    /// The state line and the plan line: at most this many lines.
    pub const STATE_LINES: usize = 2;
    pub const PLAN_LINES: usize = 3;
    /// The border of a junction chip that overrides Continuity.
    pub const OVERRIDE_BORDER: f32 = 1.5;
    /// A section of the junction chain is drawn at least this long; where
    /// the chips leave less, the last chip lists the rest.
    pub const CHAIN_SECTION_MIN: f32 = 16.0;

    /// The least width of a field (the label column of a form is measured:
    /// [`super::SettingsGrid`]).
    pub const FIELD_MIN_WIDTH: f32 = 70.0;
    /// The least window (section 5 of the design): every region still
    /// works in it. (The browser's page has no window of its own.)
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    pub const MIN_WINDOW: [f32; 2] = [880.0, 420.0];
    /// The settings column's widest; its least, and its default, is the
    /// settings grid's sum ([`super::SettingsGrid::sidebar_min`]).
    pub const SIDEBAR_MAX_WIDTH: f32 = 420.0;
    /// A hidden column's rail: one icon button and a point each side.
    pub const RAIL: f32 = 28.0;
    /// The report column: 280 wide in windows narrower than
    /// `REPORT_WIDE_WINDOW`, 320 from it on; the user's width between
    /// `REPORT_MIN` and `REPORT_MAX` is kept.
    pub const REPORT_NARROW: f32 = 280.0;
    pub const REPORT_WIDE: f32 = 320.0;
    pub const REPORT_WIDE_WINDOW: f32 = 1440.0;
    pub const REPORT_MIN: f32 = 240.0;
    pub const REPORT_MAX: f32 = 480.0;
    /// The report column shows only while it leaves the profile this wide.
    pub const PROFILE_MIN_WIDTH: f32 = 640.0;
    /// The sheet's least height while it is not folded to its title row:
    /// the title row, the legend strip and a profile.
    pub const SHEET_MIN_HEIGHT: f32 = 140.0;
    /// The log's top row, column heads and sideways scroll bar: its height
    /// without rows.
    pub const LOG_FIXED: f32 = BAR_HEIGHT + HEAD_HEIGHT + SCROLL_BAR;
    /// Column heads of a table (up to two lines of Base).
    pub const HEAD_HEIGHT: f32 = 34.0;
    /// The log's gutter before the Run column: the shown run's bar and the
    /// lamps.
    pub const GUTTER: f32 = 12.0;
    /// The shown run's bar at the gutter's left edge, and along the top of
    /// its column in the Columns view.
    pub const SHOWN_BAR: f32 = 2.0;
    /// A lamp glyph (in the gutter, a verdict).
    pub const LAMP: f32 = 10.0;
    /// The log's vertical scroll bar, which is also its overview ruler.
    pub const RULER: f32 = 12.0;
    /// Ticks on the ruler: a row that needs attention, the shown run.
    pub const RULER_TICK: f32 = 2.0;
    pub const RULER_SHOWN_TICK: f32 = 3.0;
    /// How far the runs of an open search stand in.
    pub const SEARCH_INDENT: f32 = 12.0;
    /// A search row's disclosure chevron.
    pub const ROW_CHEVRON: f32 = 12.0;
    /// The 1-point rule between two column heads is this tall.
    pub const HEAD_DIVIDER: f32 = 16.0;
    /// The sorted column's filled triangle.
    pub const SORT_TRIANGLE: f32 = 7.0;
    /// The part of a column head a click opens its filter from.
    pub const FUNNEL_BOX: f32 = 18.0;
    /// An airfoil's profile in the log: a box 64 wide and 18 tall, each
    /// outline in it as large as it holds, drawn this many times as tall
    /// as true.
    pub const PROFILE: [f32; 2] = [64.0, 18.0];
    pub const PROFILE_STRETCH: f32 = 1.5;
    /// A profile's outline keeps this far inside its box: half its thin
    /// line, and half a pixel of the line's anti-aliasing (at 1 point to
    /// the pixel or more), so the line's ink is inside the box too.
    pub const PROFILE_INSET: f32 = super::Line::Thin.width() / 2.0 + 0.5;
    /// The Columns view's Airfoil row, the profile over the name.
    pub const PROFILE_ROW: f32 = 40.0;
    /// Between the runs' columns of the Columns view.
    pub const RUN_COLUMN_GAP: f32 = 12.0;
    /// The column popup.
    pub const COLUMN_POPUP_WIDTH: f32 = 300.0;
    /// The message log's popover over the status line's right end.
    pub const MESSAGE_LOG: [f32; 2] = [520.0, 320.0];
    /// A notice's alert bar, at its left.
    pub const NOTICE_BAR: f32 = 3.0;
    /// A notice floating over the profile is at most this wide, and does
    /// not float where it would leave its text less than the least width.
    pub const NOTICE_MAX_WIDTH: f32 = 520.0;
    pub const NOTICE_MIN_WIDTH: f32 = 120.0;
    /// A menu bar title: its text this far in from each side and from the
    /// top.
    pub const MENU_TITLE_PAD: [f32; 2] = [10.0, 4.0];
    /// A menu (Logbook 8.8): 4 above and below its items; an item's text
    /// after a check column of 16 that stands 6 in, the shortcuts at one
    /// right edge 12 in from the menu's and at least 32 from the longest
    /// text; a separator is a 1-point rule with 4 above and below.
    pub const MENU_MARGIN: i8 = 4;
    pub const MENU_PAD_LEFT: f32 = 6.0;
    pub const MENU_CHECK_COLUMN: f32 = 16.0;
    pub const MENU_TEXT_X: f32 = MENU_PAD_LEFT + MENU_CHECK_COLUMN + 2.0;
    pub const MENU_PAD_RIGHT: f32 = 12.0;
    pub const MENU_SHORTCUT_GAP: f32 = 32.0;
    pub const MENU_SEPARATOR: f32 = 2.0 * MENU_MARGIN as f32 + 1.0;
    /// Values a column popup lists before it scrolls.
    pub const POPUP_VALUES: usize = 10;
    /// The runs chart's dots: up to `DENSE_RUNS` runs large with a halo,
    /// more small; the shown run's ring.
    pub const RUN_MARK: f32 = 6.0;
    pub const RUN_MARK_DENSE: f32 = 3.0;
    pub const RUN_MARK_HALO: f32 = 1.5;
    pub const DENSE_RUNS: usize = 500;
    pub const SHOWN_RING: f32 = 11.0;
    /// The share of the body the log starts with, before it is cut to
    /// whole rows.
    pub const LOG_SHARE: f32 = 0.48;
    /// The grab area of a draggable rule, centred on the 1-point rule.
    pub const GRAB: f32 = 6.0;
    pub const SLIDER_WIDTH: f32 = 220.0;

    /// Dialogs (Logbook section 7.7): the label column of their forms, the
    /// longest line of their sentences, and their buttons, at least 72
    /// wide and 8 apart, the default one with a border of 1.5.
    pub const DIALOG_LABEL: f32 = 112.0;
    pub const DIALOG_MEASURE: f32 = 440.0;
    pub const DIALOG_BUTTON_MIN: f32 = 72.0;
    pub const DIALOG_BUTTON_GAP: f32 = 8.0;
    pub const DEFAULT_BORDER: f32 = 1.5;
    /// The widths of the dialogs.
    pub const DIALOG_NARROW: f32 = 320.0;
    pub const DIALOG_CONFIRM: f32 = 380.0;
    pub const DIALOG_FORM: f32 = 420.0;
    pub const DIALOG_WIDE: f32 = 440.0;
    pub const DIALOG_DOCUMENT: f32 = 560.0;
    pub const DIALOG_TABLE: f32 = 640.0;
    /// The list of files at the left of the load window for several files,
    /// which is the load window's width wider by it and a gap of `INSET`
    /// (876, within the least window of 880).
    pub const LOAD_LIST: f32 = 224.0;
    pub const DIALOG_LOAD_MANY: f32 = DIALOG_TABLE + LOAD_LIST + INSET;
    /// The decoded NACA airfoil's profile in its dialog.
    pub const NACA_PROFILE: [f32; 2] = [280.0, 60.0];
    /// Scrolling text in a dialog (a licence, release notes): at most so
    /// tall, and at least so tall where the window is short.
    pub const DIALOG_TEXT: f32 = 320.0;
    pub const DIALOG_TEXT_MIN: f32 = 96.0;
    /// A dialog keeps this much of the main window's height free.
    pub const DIALOG_CLEARANCE: f32 = 48.0;

    /// Marks on plots: data rings, control-point squares, knot marks,
    /// curvature extrema (dots) and inflections (rings), runs in a chart,
    /// and the marked run.
    pub const DATA_RING: f32 = 5.0;
    pub const CONTROL_SQUARE: f32 = 5.0;
    /// Knots: ticks across the curve, this long.
    pub const KNOT_MARK: f32 = 7.0;
    /// The tip of a deviation whisker: a dot for a point outside the
    /// curve, a ring for one inside.
    pub const TIP_DOT: f32 = 4.0;
    pub const TIP_RING: f32 = 5.0;
    pub const EXTREMUM_DOT: f32 = 5.0;
    pub const INFLECTION_RING: f32 = 6.0;
    pub const RUN_DOT: f32 = 4.0;
    pub const MARKED_RING: f32 = 9.0;

    /// The profile's gutters round its plot area: left (the y labels, shared
    /// with the trace), right, bottom (the x labels) and top.
    pub const PROFILE_GUTTER: [f32; 4] = [44.0, 8.0, 20.0, 8.0];
    /// The profile's axis ticks point out this far.
    pub const AXIS_TICK: f32 = 4.0;
    /// Autoscale leaves this much round the data.
    pub const AUTOSCALE_MARGIN: f32 = 16.0;
    /// Major ticks of the profile stand at least this far apart.
    pub const PROFILE_TICK_MIN: f32 = 48.0;
    /// Data points draw as dots this wide where their median spacing on
    /// screen is under `DOT_SPACING`.
    pub const DATA_DOT: f32 = 2.0;
    pub const DOT_SPACING: f32 = 6.0;
    /// The comb at its automatic scale: the median tooth is this long; in
    /// the linear law a tooth longer than `COMB_CLIP` is cut, with a gap of
    /// `COMB_CLIP_GAP` before a cap `COMB_CAP` wide.
    pub const COMB_MEDIAN: f32 = 8.0;
    pub const COMB_CLIP: f32 = 64.0;
    pub const COMB_CLIP_GAP: f32 = 3.0;
    pub const COMB_CAP: f32 = 4.0;
    /// Deviation at its automatic scale: the reference is this long, and a
    /// whisker beyond the tolerance longer than `WHISKER_CLIP` is cut with
    /// a break mark of two slashes `BREAK_SLASH` long.
    pub const DEVIATION_REFERENCE: f32 = 14.0;
    pub const WHISKER_CLIP: f32 = 42.0;
    pub const BREAK_SLASH: f32 = 3.0;
    /// A junction: an ink tick across the curve, and its chip out along the
    /// normal, moved along the curve by up to `CHIP_SLIDE` to keep off the
    /// data.
    pub const JUNCTION_TICK: f32 = 12.0;
    pub const CHIP_OUT: f32 = 16.0;
    pub const CHIP_HEIGHT: f32 = 16.0;
    pub const CHIP_SLIDE: f32 = 24.0;
    /// The worst point's target: a ring and four ticks out from it.
    pub const WORST_RING: f32 = 11.0;
    pub const WORST_TICK: f32 = 4.0;
    /// Z: the view's width becomes this fraction of the autoscaled width.
    /// Zoomed with the worst point out of view, a triangle this big at the
    /// plot area's edge points to it.
    pub const WORST_ZOOM: f64 = 1.0 / 20.0;
    pub const AWAY_TRIANGLE: f32 = 7.0;
    /// A click within this of the worst point's centre zooms to it (its
    /// ring and ticks reach `WORST_RING / 2 + WORST_TICK`).
    pub const WORST_REACH: f32 = 8.0;
    /// Zoomed, the readout ("Zoomed 20 times") this far right of the
    /// autoscale icon.
    pub const ZOOM_READOUT_GAP: f32 = 6.0;
    /// On the profile two marks nearer the pointer than this apart are one
    /// place: the shown run's mark wins over a compared run's.
    pub const HOVER_TIE: f32 = 1.0;
    /// Compared runs: a thin phantom line this wide, labelled this far
    /// past the trailing edge, labels stacked this far apart.
    pub const COMPARED_LINE: f32 = 1.25;
    pub const COMPARED_LABEL_OUT: f32 = 6.0;
    pub const COMPARED_LABEL_STACK: f32 = 13.0;
    /// A pinned probe: a ring this big round the profile's probe ring,
    /// and a triangle this wide and tall on the trace's station axis.
    pub const PROBE_PIN_RING: f32 = 13.0;
    pub const PROBE_TRIANGLE: [f32; 2] = [6.0, 4.0];
    /// The sweep plan: a planned fit's ring, a left-out combination's
    /// cross, the baseline this far above the plot's bottom, the best
    /// fit's ink ring and its label this far to its right.
    pub const PLAN_RING: f32 = 6.0;
    pub const PLAN_CROSS: f32 = 5.0;
    /// The sheet square under a cross, so the baseline's dashes stop short.
    pub const PLAN_CROSS_KNOCKOUT: f32 = 7.0;
    pub const PLAN_BASELINE: f32 = 12.0;
    pub const BEST_RING: f32 = 11.0;
    pub const BEST_LABEL_GAP: f32 = 8.0;
    /// Hover on the profile: the curve within `HOVER_CURVE`, a data point
    /// within `HOVER_POINT`.
    pub const HOVER_CURVE: f32 = 12.0;
    pub const HOVER_POINT: f32 = 6.0;
    /// A legend swatch.
    pub const SWATCH: [f32; 2] = [16.0, 12.0];
    /// A framed chart's key (the report's shape chart): a sample of each
    /// line this long, `LABEL_GAP` before its name, `WIDE_GAP` between
    /// entries, in the band above the plot area.
    pub const KEY_SAMPLE: f32 = 20.0;
    /// The trace (section 6): each channel's height in a sheet at least so
    /// tall, tallest first; below the last, one channel of the last height
    /// in a sheet at least `TRACE_ONE_CHANNEL` tall, and none below that.
    pub const TRACE_CHANNELS: [(f32, f32); 3] = [(450.0, 64.0), (370.0, 52.0), (330.0, 48.0)];
    pub const TRACE_ONE_CHANNEL: f32 = 280.0;
    /// A channel's title line, over its plot area; the station axis row.
    pub const TRACE_TITLE: f32 = 16.0;
    pub const TRACE_AXIS: f32 = BAR_HEIGHT;
    /// A stem's dot within the tolerance and beyond it.
    pub const STEM_DOT: f32 = 2.5;
    pub const MISS_DOT: f32 = 4.0;
    /// Stems closer than this become a band per pixel column.
    pub const STEM_CROWD: f32 = 3.0;
    /// The rounding band's 45° hatch spacing.
    pub const HATCH: f32 = 4.0;
    /// The least room between two labels of the station axis or the
    /// curvature scale.
    pub const TRACE_LABEL_GAP: f32 = 14.0;
    /// A data point's own curvature.
    pub const DATA_CURVATURE_DOT: f32 = 2.5;
    /// How far the wash beyond a limit reaches either side of a miss, at
    /// most.
    pub const WASH_REACH: f32 = 6.0;
    /// The empty window's buttons.
    pub const INVITATION_WIDTH: f32 = 400.0;
}

/// The type scale: B612 in five sizes (points), from the classic scale.
pub mod typeface {
    /// Tick and station labels, the plot key, notes under fields.
    pub const MICRO: f32 = 10.0;
    /// Labels, values, cells, column heads, menus, buttons, tabs, tooltips.
    pub const BASE: f32 = 11.0;
    /// Sentences meant to be read: verdicts, notices, dialog sentences.
    pub const READING: f32 = 12.0;
    /// Names (bold): the airfoil's name, the report's title, dialog titles.
    pub const TITLE: f32 = 14.0;
    /// The empty window's one line.
    pub const DISPLAY: f32 = 18.0;
    /// Every size (the digit test checks each).
    #[cfg_attr(not(test), allow(dead_code))]
    pub const SCALE: [f32; 5] = [MICRO, BASE, READING, TITLE, DISPLAY];
    /// Line heights of Micro, Base, Reading and Title.
    pub const MICRO_LINE: f32 = 13.0;
    pub const BASE_LINE: f32 = 15.0;
    pub const READING_LINE: f32 = 18.0;
    pub const TITLE_LINE: f32 = 18.0;
}

/// egui's text styles in B612: Monospace points at B612 too, so no widget
/// can reach a code face.
fn text_styles() -> std::collections::BTreeMap<TextStyle, FontId> {
    let regular = |size: f32| FontId::new(size, FontFamily::Proportional);
    [
        (TextStyle::Small, regular(typeface::MICRO)),
        (TextStyle::Body, regular(typeface::BASE)),
        (TextStyle::Button, regular(typeface::BASE)),
        (TextStyle::Monospace, regular(typeface::BASE)),
        (TextStyle::Heading, crate::fonts::bold_id(typeface::TITLE)),
        (TextStyle::Name("reading".into()), regular(typeface::READING)),
        (TextStyle::Name("display".into()), regular(typeface::DISPLAY)),
    ]
    .into()
}

/// Sets up both of egui's styles, light and dark, from the palettes at
/// `temperature`: built together up front, so switching the mode only
/// picks the other one and never shows a frame of the wrong widgets. The
/// mode itself is chosen with `ctx.set_theme(mode.preference())`.
pub fn install(ctx: &egui::Context, temperature: i32) {
    for theme in [egui::Theme::Light, egui::Theme::Dark] {
        ctx.set_visuals_of(theme, Palette::new(theme == egui::Theme::Dark, temperature).visuals());
    }
    ctx.all_styles_mut(|style| {
        let s = &mut style.spacing;
        s.interact_size = Vec2::splat(size::CONTROL_HEIGHT);
        s.item_spacing = Vec2::splat(size::CONTROL_GAP);
        s.button_padding = Vec2::new(size::BUTTON_PADDING, size::CONTROL_GAP);
        s.window_margin = Margin::same(size::INSET as i8);
        s.menu_margin = Margin::same(size::CONTROL_GAP as i8);
        s.combo_width = size::FIELD_MIN_WIDTH;
        s.tooltip_width = 360.0;
        s.scroll = egui::style::ScrollStyle {
            floating: false,
            bar_width: size::SCROLL_BAR - 2.0 * size::SCROLL_HANDLE_MARGIN,
            handle_min_length: size::SCROLL_HANDLE_MIN,
            bar_inner_margin: size::SCROLL_HANDLE_MARGIN,
            bar_outer_margin: size::SCROLL_HANDLE_MARGIN,
            foreground_color: false,
            // Content runs to the edge, unfaded.
            fade: egui::style::ScrollFadeStyle { strength: 0.0, ..Default::default() },
            ..egui::style::ScrollStyle::solid()
        };
        style.interaction.tooltip_delay = 0.4;
        style.text_styles = text_styles();
    });
}

/// Colours scroll handles as the scroll thumb (pencil when hovered or
/// grabbed) in `ui`; egui paints them with the button fills, so only for a
/// region without buttons.
pub fn scroll_handles(ui: &mut egui::Ui, p: &Palette) {
    ui.visuals_mut().extreme_bg_color = p.sheet;
    let w = &mut ui.visuals_mut().widgets;
    w.inactive.bg_fill = p.scroll_thumb;
    w.hovered.bg_fill = p.edge;
    w.active.bg_fill = p.edge;
}

/// The settings column's grid, measured from B612 at Base: a label column
/// as wide as the widest label, and a control column as wide as the widest
/// choice with equal cells, each rounded up to a multiple of 4. Nothing is
/// typed in: a new or longer label widens the grid.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SettingsGrid {
    pub label: f32,
    /// The control column at the sidebar's least width.
    pub control: f32,
}

/// The labels of the settings column: the sidebar writes no other (its
/// rows check that they are here), so the grid is measured from what it
/// shows.
pub const SETTINGS_LABELS: [&str; 20] = [
    "Goal",
    "Target",
    "Max deviation",
    "RMS deviation",
    "Degree",
    "Control points",
    "Start count",
    "Step",
    "Bézier",
    "Sections",
    "Continuity",
    "Per junction",
    "Corners",
    "Optimizer",
    "Knots",
    "Parameterization",
    "Knot spacing",
    "Smoothing",
    "Junctions",
    "Live preview",
];

/// The choices of the settings column, whose cells share its width (the
/// sidebar's choices check that they are here).
pub const SETTINGS_CHOICES: [&[&str]; 7] = [
    &["Fixed count", "Tolerance"],
    &["Max deviation", "RMS deviation"],
    &["VarPro LM", "Direct LSQ"],
    &["Uniform", "Free"],
    &["Centripetal", "Arc length"],
    // The rows of the continuity matrix.
    &["G0", "G1", "G2", "G3"],
    &["C0", "C1", "C2", "C3"],
];

/// The Fit area's choice, Live preview, over Fit spline. Its cells share
/// the control column equally, as every choice's do, but it is not
/// measured into the grid: three cells of its labels and 8 each side would
/// take 204 and widen the column past 342, so that the legend strip's names
/// no longer fit at 1366 x 768. At the least width each cell holds its
/// label whole with at least `CONTROL_GAP` each side
/// (`the_settings_grid_follows_b612` checks it).
pub const FIT_AREA_CHOICE: [&str; 3] = crate::job::LiveMode::LABELS;

impl SettingsGrid {
    /// A segmented cell is its label and 8 each side; the cells are parted
    /// by 1-point rules inside a 1-point outline.
    const CELL_PADDING: f32 = 16.0;

    /// The grid, measured once when it is first asked for (the fonts are
    /// then in place) and kept in `ctx`: every form row lays out from it.
    pub fn of(ctx: &egui::Context) -> Self {
        let id = egui::Id::unique("settings_grid");
        if let Some(grid) = ctx.data(|d| d.get_temp::<SettingsGrid>(id)) {
            return grid;
        }
        let grid = Self::measure(ctx);
        ctx.data_mut(|d| d.insert_temp(id, grid));
        grid
    }

    /// The grid of B612 as `ctx` lays it out.
    pub fn measure(ctx: &egui::Context) -> Self {
        let font = FontId::proportional(typeface::BASE);
        let width = |text: &str| ctx.fonts_mut(|f| f.layout_no_wrap(text.to_string(), font.clone(), Color32::PLACEHOLDER).size().x);
        let up = |w: f32| (w / 4.0).ceil() * 4.0;
        let label = SETTINGS_LABELS.iter().map(|l| width(l)).fold(0.0, f32::max);
        let control = SETTINGS_CHOICES
            .iter()
            .map(|cells| {
                let n = cells.len() as f32;
                let widest = cells.iter().map(|c| width(c)).fold(0.0, f32::max);
                n * (widest + Self::CELL_PADDING) + (n - 1.0) + 2.0
            })
            .fold(0.0, f32::max);
        SettingsGrid { label: up(label), control: up(control) }
    }

    /// The control column in a column whose content, inside its insets,
    /// is `content` wide: the room the label column, its gap and the
    /// trailing slot leave. At the least width it is [`Self::control`].
    pub fn control_width(&self, content: f32) -> f32 {
        (content - self.label - size::LABEL_GAP - size::CONTROL_GAP - size::CONTROL_HEIGHT).max(0.0)
    }

    /// The parts of a settings row at `rect` (as wide as the column's
    /// content): the label column, the control column and the trailing
    /// slot, each as tall as the row. Every row of the settings column
    /// takes its control's place from here, so every control starts and
    /// ends on the same edges.
    pub fn row(&self, rect: egui::Rect) -> GridRow {
        let control = self.control_width(rect.width());
        let x = |offset: f32| rect.left() + offset;
        let span = |from: f32, width: f32| egui::Rect::from_x_y_ranges(x(from)..=x(from + width), rect.y_range());
        GridRow {
            label: span(0.0, self.label),
            control: span(self.label + size::LABEL_GAP, control),
            slot: span(self.label + size::LABEL_GAP + control + size::CONTROL_GAP, size::CONTROL_HEIGHT),
        }
    }

    /// The sidebar's least width: the inset, the label column, its gap, the
    /// control column, a gap, the trailing slot (one icon button) and the
    /// inset.
    pub fn sidebar_min(&self) -> f32 {
        size::INSET + self.label + size::LABEL_GAP + self.control + size::CONTROL_GAP + size::CONTROL_HEIGHT + size::INSET
    }
}

/// A row of the settings grid: its label column, control column and
/// trailing slot ([`SettingsGrid::row`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GridRow {
    pub label: egui::Rect,
    pub control: egui::Rect,
    pub slot: egui::Rect,
}

/// The line grammar of technical drawing: the weight says what a line is,
/// and a dash always means "not the product". Grids and axes are never
/// dashed. The whole grammar is here, though not every line is drawn yet.
#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Line {
    /// The fitted curve; misses; the current tab.
    Thick,
    /// Comb envelope, knots, rings, icon strokes.
    Medium,
    /// Rules, axes, grid, borders, comb teeth, data rings.
    Thin,
    /// Levels rather than lines (1 on, 3 off).
    Dotted,
    /// Construction: the control polygon, a mean line (4 on, 3 off).
    Dashed,
    /// Provisional: a curve still being fitted (8 on, 5 off).
    LongDashed,
    /// Reference: the chord line (12, 3, 2, 3).
    Chain,
    /// Limits and alternatives: the tolerance (12, 3, 2, 3, 2, 3).
    Phantom,
}

impl Line {
    pub const fn width(self) -> f32 {
        match self {
            Line::Thick | Line::LongDashed => 2.0,
            Line::Medium => 1.5,
            _ => 1.0,
        }
    }

    /// Dash and gap lengths; none for a continuous line.
    pub fn pattern(self) -> Option<(&'static [f32], &'static [f32])> {
        match self {
            Line::Thick | Line::Medium | Line::Thin => None,
            Line::Dotted => Some((&[1.0], &[3.0])),
            Line::Dashed => Some((&[4.0], &[3.0])),
            Line::LongDashed => Some((&[8.0], &[5.0])),
            Line::Chain => Some((&[12.0, 2.0], &[3.0, 3.0])),
            Line::Phantom => Some((&[12.0, 2.0, 2.0], &[3.0, 3.0, 3.0])),
        }
    }

    /// Draws `path` in `stroke` with this line's pattern, whose first
    /// point lies `start` points along the whole line: the pattern is
    /// anchored at the line's beginning, so it keeps its phase when a line
    /// is drawn in pieces and does not crawl as the view pans.
    pub fn draw(self, painter: &egui::Painter, path: &[Pos2], stroke: Stroke, start: f32) {
        painter.extend(self.shapes(path, stroke, start));
    }

    /// The shapes `draw` paints. egui starts a pattern with a whole dash
    /// `offset` along the path; to begin `start` into the pattern instead
    /// (inside a dash or a gap), the path is drawn from where its period
    /// began, extended back along its first segment. The extension lies
    /// outside the clip of a clipped line.
    fn shapes(self, path: &[Pos2], stroke: Stroke, start: f32) -> Vec<Shape> {
        let Some((dashes, gaps)) = self.pattern() else {
            return vec![Shape::line(path.to_vec(), stroke)];
        };
        let period: f32 = dashes.iter().chain(gaps).sum();
        let phase = start.rem_euclid(period);
        let first = path.windows(2).map(|w| w[1] - w[0]).find(|d| d.length() > 0.0);
        let mut from = path.to_vec();
        if let (true, Some(direction)) = (phase > 0.0, first) {
            from.insert(0, path[0] - direction.normalized() * phase);
        }
        Shape::dashed_line_with_offset(&from, stroke, dashes, gaps, 0.0)
    }
}

/// Glyphs: paths on a 16-point grid (the checkbox's on its 14 box), drawn
/// in 1.5 strokes by the painter in the current colour: no icon font and
/// no emoji.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Glyph {
    /// Chevrons. A disclosure chevron (a folder or search row, a section
    /// of the report or a dialog) points right closed and down open. A
    /// drop-down's chevron (a control that opens a menu or list of its
    /// own) points up or down by where its menu stands, see
    /// [`Glyph::drop_down`]. Left and right also show and hide panels.
    ChevronDown,
    ChevronUp,
    ChevronRight,
    ChevronLeft,
    /// A sorted column: a filled triangle.
    SortUp,
    SortDown,
    /// A funnel: hollow (under the pointer), filled (a filtered column).
    Filter,
    FilterFilled,
    /// The funnel with a slash: the filter inverted.
    InvertFilter,
    /// The funnel with a small cross at its lower right: clear the filter.
    ClearFilter,
    /// The sweep toggle: a bar, a double arrow, a bar.
    Sweep,
    /// An arrow to where the newest run is (the log's round button while a
    /// job of several fits adds runs).
    ArrowDown,
    ArrowUp,
    ArrowRight,
    ArrowLeft,
    /// Checkboxes and menu checkmarks.
    Check,
    /// Copy, for a moment after a click.
    Copied,
    /// A partly checked box.
    Dash,
    /// Close, clear.
    Cross,
    /// Autoscale: four corner brackets.
    Autoscale,
    /// Copy: a sheet in front of another.
    Copy,
    /// Export: a tray with an arrow out of it.
    Export,
    /// Load settings: a bar with an arrow into it.
    LoadSettings,
    /// Open: a folder.
    Open,
    /// Delete: a bin.
    Delete,
    /// The message log: three lines, the last one shorter.
    Messages,
    /// Reset: three quarters of a circle, open at the top right, with an
    /// arrowhead at its upper end (Preferences' section heads).
    Reset,
    /// Lamps of a run that needs attention, on a 10 grid: missed (a filled
    /// triangle), not converged (the triangle hollow), cancelled (a hollow
    /// square). Failed is the cross.
    LampMissed,
    LampNotConverged,
    LampCancelled,
}

/// The funnel of the filter glyphs, and its two convex parts.
const FUNNEL: &[(f32, f32)] = &[(2.0, 3.0), (14.0, 3.0), (9.5, 8.5), (9.5, 13.0), (6.5, 14.5), (6.5, 8.5), (2.0, 3.0)];
const FUNNEL_PARTS: [&[(f32, f32)]; 2] = [&[(2.0, 3.0), (14.0, 3.0), (9.5, 8.5), (6.5, 8.5)], &[(6.5, 8.5), (9.5, 8.5), (9.5, 13.0), (6.5, 14.5)]];

impl Glyph {
    /// The chevron of a drop-down whose menu opens upward (above the
    /// control) or downward, closed or `open`: closed, it points the way
    /// the menu will open; open, back toward the control, the way the menu
    /// folds away. So a menu below: down closed, up open; a menu above: up
    /// closed, down open. A drop-down not available shows it closed.
    pub fn drop_down(opens_upward: bool, open: bool) -> Glyph {
        if opens_upward != open {
            Glyph::ChevronUp
        } else {
            Glyph::ChevronDown
        }
    }

    /// The grid the paths are drawn on.
    fn grid(self) -> f32 {
        if matches!(self, Glyph::Check | Glyph::Dash) {
            14.0
        } else if matches!(self, Glyph::LampMissed | Glyph::LampNotConverged | Glyph::LampCancelled) {
            10.0
        } else {
            16.0
        }
    }

    /// Polylines of the glyph on its grid.
    fn strokes(self) -> &'static [&'static [(f32, f32)]] {
        match self {
            Glyph::ChevronDown => &[&[(4.0, 6.0), (8.0, 10.0), (12.0, 6.0)]],
            Glyph::ChevronUp => &[&[(4.0, 10.0), (8.0, 6.0), (12.0, 10.0)]],
            Glyph::ChevronRight => &[&[(6.0, 4.0), (10.0, 8.0), (6.0, 12.0)]],
            Glyph::ChevronLeft => &[&[(10.0, 4.0), (6.0, 8.0), (10.0, 12.0)]],
            Glyph::SortUp => &[&[(4.5, 10.5), (8.0, 4.5), (11.5, 10.5), (4.5, 10.5)]],
            Glyph::SortDown => &[&[(4.5, 5.5), (8.0, 11.5), (11.5, 5.5), (4.5, 5.5)]],
            Glyph::Filter | Glyph::FilterFilled => &[FUNNEL],
            Glyph::InvertFilter => &[FUNNEL, &[(2.0, 14.0), (14.0, 2.0)]],
            Glyph::ClearFilter => &[FUNNEL, &[(10.0, 10.0), (14.0, 14.0)], &[(14.0, 10.0), (10.0, 14.0)]],
            Glyph::Sweep => &[
                &[(2.0, 4.0), (2.0, 12.0)],
                &[(14.0, 4.0), (14.0, 12.0)],
                &[(4.0, 8.0), (12.0, 8.0)],
                &[(6.0, 6.0), (4.0, 8.0), (6.0, 10.0)],
                &[(10.0, 6.0), (12.0, 8.0), (10.0, 10.0)],
            ],
            Glyph::ArrowDown => &[&[(8.0, 3.0), (8.0, 13.0)], &[(4.0, 9.0), (8.0, 13.0), (12.0, 9.0)]],
            Glyph::ArrowUp => &[&[(8.0, 13.0), (8.0, 3.0)], &[(4.0, 7.0), (8.0, 3.0), (12.0, 7.0)]],
            Glyph::ArrowRight => &[&[(3.0, 8.0), (13.0, 8.0)], &[(9.0, 4.0), (13.0, 8.0), (9.0, 12.0)]],
            Glyph::ArrowLeft => &[&[(13.0, 8.0), (3.0, 8.0)], &[(7.0, 4.0), (3.0, 8.0), (7.0, 12.0)]],
            Glyph::Check => &[&[(3.0, 7.0), (6.0, 10.0), (11.0, 4.0)]],
            Glyph::Copied => &[&[(3.0, 8.5), (6.5, 12.0), (13.0, 4.0)]],
            Glyph::Dash => &[&[(3.5, 7.0), (10.5, 7.0)]],
            Glyph::Cross => &[&[(4.0, 4.0), (12.0, 12.0)], &[(12.0, 4.0), (4.0, 12.0)]],
            Glyph::Autoscale => &[
                &[(2.0, 6.0), (2.0, 2.0), (6.0, 2.0)],
                &[(10.0, 2.0), (14.0, 2.0), (14.0, 6.0)],
                &[(14.0, 10.0), (14.0, 14.0), (10.0, 14.0)],
                &[(6.0, 14.0), (2.0, 14.0), (2.0, 10.0)],
            ],
            Glyph::Copy => &[&[(2.0, 5.0), (11.0, 5.0), (11.0, 14.0), (2.0, 14.0), (2.0, 5.0)], &[(5.0, 5.0), (5.0, 2.0), (14.0, 2.0), (14.0, 11.0), (11.0, 11.0)]],
            Glyph::Export => &[&[(2.0, 10.0), (2.0, 14.0), (14.0, 14.0), (14.0, 10.0)], &[(8.0, 11.0), (8.0, 2.0)], &[(5.0, 5.0), (8.0, 2.0), (11.0, 5.0)]],
            Glyph::Open => &[&[(2.0, 13.0), (2.0, 4.0), (6.0, 4.0), (7.5, 5.5), (14.0, 5.5), (14.0, 13.0), (2.0, 13.0)]],
            Glyph::LoadSettings => &[&[(3.0, 3.0), (3.0, 13.0)], &[(14.0, 8.0), (6.0, 8.0)], &[(9.0, 5.0), (6.0, 8.0), (9.0, 11.0)]],
            Glyph::Delete => &[
                &[(3.0, 4.0), (13.0, 4.0)],
                &[(6.0, 4.0), (6.0, 2.5), (10.0, 2.5), (10.0, 4.0)],
                &[(4.0, 4.0), (5.0, 14.0), (11.0, 14.0), (12.0, 4.0)],
            ],
            Glyph::Messages => &[&[(3.0, 4.0), (13.0, 4.0)], &[(3.0, 8.0), (13.0, 8.0)], &[(3.0, 12.0), (10.0, 12.0)]],
            // A circle of radius 5 about (8, 8) every 22.5°, from its right
            // end down and round to its top.
            Glyph::Reset => &[
                &[
                    (13.0, 8.0),
                    (12.62, 9.91),
                    (11.54, 11.54),
                    (9.91, 12.62),
                    (8.0, 13.0),
                    (6.09, 12.62),
                    (4.46, 11.54),
                    (3.38, 9.91),
                    (3.0, 8.0),
                    (3.38, 6.09),
                    (4.46, 4.46),
                    (6.09, 3.38),
                    (8.0, 3.0),
                ],
                &[(6.2, 0.8), (8.6, 3.0), (6.2, 5.2)],
            ],
            Glyph::LampMissed | Glyph::LampNotConverged => &[&[(5.0, 1.0), (9.5, 9.0), (0.5, 9.0), (5.0, 1.0)]],
            Glyph::LampCancelled => &[&[(1.5, 1.5), (8.5, 1.5), (8.5, 8.5), (1.5, 8.5), (1.5, 1.5)]],
        }
    }

    /// Paints the glyph centred at `center`, its grid `side` points wide.
    pub fn paint(self, painter: &egui::Painter, center: Pos2, side: f32, color: Color32) {
        let scale = side / self.grid();
        let origin = center - Vec2::splat(side / 2.0);
        let stroke = Stroke::new(Line::Medium.width() * scale.max(0.7), color);
        for line in self.strokes() {
            let points: Vec<Pos2> = line.iter().map(|&(x, y)| origin + Vec2::new(x, y) * scale).collect();
            if self == Glyph::FilterFilled {
                // Not convex: filled as its cone and its stem.
                for part in FUNNEL_PARTS {
                    let points: Vec<Pos2> = part.iter().map(|&(x, y)| origin + Vec2::new(x, y) * scale).collect();
                    painter.add(Shape::convex_polygon(points, color, Stroke::NONE));
                }
            }
            if matches!(self, Glyph::SortUp | Glyph::SortDown | Glyph::LampMissed) {
                painter.add(Shape::convex_polygon(points, color, Stroke::NONE));
            } else {
                painter.add(Shape::line(points, stroke));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex_of(c: Color32) -> String {
        format!("#{:02X}{:02X}{:02X}", c.r(), c.g(), c.b())
    }

    /// A drop-down's chevron: closed, the way its menu opens; open, back
    /// toward the control.
    #[test]
    fn a_drop_downs_chevron_points_by_its_menu() {
        assert_eq!(Glyph::drop_down(false, false), Glyph::ChevronDown, "below, closed");
        assert_eq!(Glyph::drop_down(false, true), Glyph::ChevronUp, "below, open");
        assert_eq!(Glyph::drop_down(true, false), Glyph::ChevronUp, "above, closed");
        assert_eq!(Glyph::drop_down(true, true), Glyph::ChevronDown, "above, open");
    }

    /// The greys of the design's table, light and dark, at temperature 0.
    #[test]
    fn neutral_greys_match_the_table() {
        let (light, dark) = (Palette::new(false, 0), Palette::new(true, 0));
        let rows = [
            (light.field, dark.field, "#FFFFFF", "#171717"),
            (light.sheet, dark.sheet, "#FAFAFA", "#1E1E1E"),
            (light.band, dark.band, "#F5F5F5", "#222222"),
            (light.hover, dark.hover, "#EEEEEE", "#2A2A2A"),
            (light.frame, dark.frame, "#ECECEC", "#272727"),
            (light.grid, dark.grid, "#E6E6E6", "#2E2E2E"),
            (light.raised, dark.raised, "#E1E1E1", "#313131"),
            (light.selected, dark.selected, "#D7D7D7", "#3C3C3C"),
            (light.rule, dark.rule, "#D1D1D1", "#464646"),
            (light.disabled, dark.disabled, "#9E9E9E", "#636363"),
            (light.edge, dark.edge, "#868686", "#808080"),
            (light.pencil, dark.pencil, "#585858", "#B1B1B1"),
            (light.ink, dark.ink, "#1E1E1E", "#EBEBEB"),
            (light.ink_hover, dark.ink_hover, "#353535", "#D1D1D1"),
            (light.ink_pressed, dark.ink_pressed, "#0D0D0D", "#FCFCFC"),
            (light.key_hint, dark.key_hint, "#B8B8B8", "#5C5C5C"),
        ];
        for (l, d, lh, dh) in rows {
            assert_eq!((hex_of(l).as_str(), hex_of(d).as_str()), (lh, dh));
        }
        // The mixed tokens, mixed in sRGB: within one step of the design's
        // table, whose values went through one more rounding.
        let near = |c: Color32, hex: &str| {
            let want = u32::from_str_radix(&hex[1..], 16).unwrap();
            let (r, g, b) = ((want >> 16) as u8, (want >> 8) as u8, want as u8);
            assert!(c.r().abs_diff(r) <= 1 && c.g().abs_diff(g) <= 1 && c.b().abs_diff(b) <= 1, "{} is not {hex}", hex_of(c));
        };
        near(light.sky_tooth, "#AFCAE5");
        near(dark.earth_tooth, "#5E481D");
        near(light.alert_tint, "#F0E3E2");
        // 22 % rather than the design's 26 %, so alert text keeps 4.5:1.
        near(dark.alert_pressed, "#4F3531");
    }

    /// The temperature tints the greys only, in gamut at both ends.
    #[test]
    fn tinted_greys() {
        assert_eq!(hex_of(Palette::new(false, -100).sheet), "#F7FAFE");
        assert_eq!(hex_of(Palette::new(false, 100).sheet), "#FEF9F3");
        let (cool, warm) = (Palette::new(true, -100), Palette::new(true, 100));
        assert!(cool.sheet.b() > cool.sheet.r() && warm.sheet.r() > warm.sheet.b());
        assert_eq!((cool.sky, cool.earth, cool.alert), (warm.sky, warm.earth, warm.alert));
    }

    /// WCAG 2 contrast of `a` on `b`.
    fn contrast(a: Color32, b: Color32) -> f32 {
        let lum = |c: Color32| {
            let lin = |v: u8| {
                let s = v as f32 / 255.0;
                if s <= 0.04045 { s / 12.92 } else { ((s + 0.055) / 1.055).powf(2.4) }
            };
            0.2126 * lin(c.r()) + 0.7152 * lin(c.g()) + 0.0722 * lin(c.b())
        };
        let (x, y) = (lum(a), lum(b));
        (x.max(y) + 0.05) / (x.min(y) + 0.05)
    }

    /// Every text pair reaches 4.5:1 and every edge 3:1, in both modes, at
    /// both ends of the temperature and in the middle.
    #[test]
    fn contrast_holds_at_every_setting() {
        for dark in [false, true] {
            for t in [-100, 0, 100] {
                let p = Palette::new(dark, t);
                let surfaces = [p.sheet, p.band, p.hover, p.selected, p.frame, p.raised, p.field];
                for bg in surfaces {
                    assert!(contrast(p.ink, bg) >= 4.5, "ink {dark} {t}");
                    assert!(contrast(p.pencil, bg) >= 4.5, "pencil on {bg:?} {dark} {t}");
                }
                for bg in [p.sheet, p.frame, p.selected] {
                    assert!(contrast(p.alert, bg) >= 4.5, "alert {dark} {t}");
                }
                for bg in [p.alert_tint, p.alert_pressed] {
                    assert!(contrast(p.alert, bg) >= 4.5, "alert on a destructive button {dark} {t}");
                }
                assert!(contrast(p.sheet, p.ink) >= 4.5 && contrast(p.sheet, p.ink_hover) >= 4.5);
                assert!(contrast(p.key_hint, p.ink) >= 4.5 && contrast(p.key_hint_hover, p.ink_hover) >= 4.5, "key {dark} {t}");
                // The chosen cell of a choice that is locked or not available:
                // a disabled control (exempt from 4.5:1), kept readable at 3:1.
                assert!(contrast(p.sheet, p.edge) >= 3.0, "locked choice {dark} {t}");
                assert!(contrast(p.edge, p.frame) >= 3.0, "edge {dark} {t}");
                for hue in [p.sky, p.earth] {
                    assert!(contrast(hue, p.frame) >= 3.0 && contrast(hue, p.sheet) >= 3.0);
                }
            }
        }
    }

    /// A dash pattern is anchored at the line's beginning: drawn from
    /// anywhere along the line, its dashes fall in the same places.
    #[test]
    fn dashes_keep_their_place_along_the_line() {
        let stroke = Stroke::new(1.0, Color32::PLACEHOLDER);
        // Where the dashes of a horizontal line drawn from `x0` (that far
        // along it) begin and end, the part left of x0 cut off.
        let dashes = |line: Line, x0: f32| -> Vec<(f32, f32)> {
            let path = [Pos2::new(x0, 0.0), Pos2::new(200.0, 0.0)];
            line.shapes(&path, stroke, x0)
                .into_iter()
                .filter_map(|s| match s {
                    Shape::LineSegment { points: [a, b], .. } => Some((a.x.max(x0), b.x)),
                    _ => None,
                })
                .filter(|(a, b)| b > a)
                .map(|(a, b)| ((a * 100.0).round() / 100.0, (b * 100.0).round() / 100.0))
                .collect()
        };
        for line in [Line::Dashed, Line::Chain, Line::Phantom, Line::LongDashed] {
            let whole = dashes(line, 0.0);
            for x0 in [1.0, 3.0, 5.5, 13.0, 37.25] {
                let kept: Vec<(f32, f32)> =
                    whole.iter().filter(|(_, b)| *b > x0).map(|&(a, b)| (a.max(x0), b)).collect();
                assert_eq!(dashes(line, x0), kept, "{line:?} from {x0}");
            }
        }
    }

    /// The settings grid as B612 measures in egui: a label column of 92 and
    /// a control column of 188, so the sidebar is at least 342 wide (the
    /// numbers the design derived from B612 in a browser).
    #[test]
    fn the_settings_grid_follows_b612() {
        let ctx = egui::Context::default();
        crate::fonts::install(&ctx);
        let mut out = ctx.run_ui(Default::default(), |_| {});
        out.textures_delta.clear();
        let mut grid = None;
        let mut fit_area = 0.0;
        let mut out = ctx.run_ui(Default::default(), |ui| {
            grid = Some(SettingsGrid::measure(ui.ctx()));
            let font = FontId::proportional(typeface::BASE);
            fit_area = FIT_AREA_CHOICE.iter().map(|l| crate::fonts::layout_width(ui, l, &font)).fold(0.0, f32::max);
        });
        out.textures_delta.clear();
        let grid = grid.unwrap();
        assert_eq!((grid.label, grid.control, grid.sidebar_min()), (92.0, 188.0, 342.0));
        // Live preview, not measured into the grid, holds its labels whole
        // at the least width, with a control gap of air each side: its
        // narrowest cell, inside the outline and rules.
        let n = FIT_AREA_CHOICE.len() as f32;
        let cell = ((grid.control - 2.0 - (n - 1.0)) / n).floor();
        assert!(cell - fit_area >= 2.0 * size::CONTROL_GAP, "a Live preview cell of {cell} for a label of {fit_area}");
        // A row at the least width: the columns of section 7.1, every
        // control from x 112 to 300, the slot from 304 to 330.
        let content = |w: f32| egui::Rect::from_min_size(egui::pos2(size::INSET, 0.0), egui::vec2(w - 2.0 * size::INSET, size::CONTROL_HEIGHT));
        let row = grid.row(content(342.0));
        assert_eq!((row.label.left(), row.label.right()), (12.0, 104.0));
        assert_eq!((row.control.left(), row.control.right()), (112.0, 300.0));
        assert_eq!((row.slot.left(), row.slot.right()), (304.0, 330.0));
        // Wider, every point goes to the control column.
        let row = grid.row(content(420.0));
        assert_eq!((row.control.left(), row.control.width(), row.slot.right()), (112.0, 266.0, 408.0));
    }
}
