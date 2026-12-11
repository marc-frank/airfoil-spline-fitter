//! The one family of the Logbook design: B612, regular and bold, carried
//! by the app (assets/fonts, SIL Open Font License) on the desktop and in
//! the browser alike, so the window looks the same everywhere. B612 covers
//! Latin-1 and the Greek and math signs the app writes (κ, Δ, ∫, −, ⁻, ≤,
//! ≥, →); egui's own fonts stay last in each family as a safety net for
//! what a file brings (a name in another script). There is no monospace
//! face: B612's digits are tabular, so numbers line up in it.

use std::sync::Arc;

use eframe::egui::{self, FontData, FontDefinitions, FontFamily, FontId};

/// The bold family (B612 Bold, then the same fallbacks).
pub fn bold() -> FontFamily {
    FontFamily::Name("bold".into())
}

/// B612 Bold at `size` points.
pub fn bold_id(size: f32) -> FontId {
    FontId::new(size, bold())
}

const REGULAR: &[u8] = include_bytes!("../assets/fonts/B612-Regular.ttf");
const BOLD: &[u8] = include_bytes!("../assets/fonts/B612-Bold.ttf");

/// The families: proportional (and monospace, which points at it, so no
/// widget can reach a code face) is B612, bold is B612 Bold; egui's
/// default fonts follow when `fallbacks`.
fn definitions(fallbacks: bool) -> FontDefinitions {
    let mut fonts = FontDefinitions::default();
    let rest: Vec<String> = if fallbacks { fonts.families[&FontFamily::Proportional].clone() } else { Vec::new() };
    fonts.font_data.insert("B612".into(), Arc::new(FontData::from_static(REGULAR)));
    fonts.font_data.insert("B612 Bold".into(), Arc::new(FontData::from_static(BOLD)));
    let family = |first: &str| std::iter::once(first.to_string()).chain(rest.iter().cloned()).collect::<Vec<_>>();
    fonts.families.insert(FontFamily::Proportional, family("B612"));
    fonts.families.insert(FontFamily::Monospace, family("B612"));
    fonts.families.insert(bold(), family("B612 Bold"));
    fonts
}

/// Installs the families in `ctx`.
pub fn install(ctx: &egui::Context) {
    ctx.set_fonts(definitions(true));
}

/// The width of `text` laid out in `font`.
pub fn layout_width(ui: &egui::Ui, text: &str, font: &FontId) -> f32 {
    ui.painter().layout_no_wrap(text.to_string(), font.clone(), ui.visuals().text_color()).size().x
}

/// `text` with every digit written as 0: as wide laid out as `text`, the
/// digits being tabular ([`tests::digits_are_tabular`]) and not kerned
/// ([`tests::digits_are_not_kerned`]). Columns of numbers are measured once
/// per shape of number, not once per number.
pub fn digit_shape(text: &str) -> std::borrow::Cow<'_, str> {
    if text.bytes().any(|b| b.is_ascii_digit() && b != b'0') {
        text.chars().map(|c| if c.is_ascii_digit() { '0' } else { c }).collect::<String>().into()
    } else {
        text.into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::typeface;

    /// Runs `check` in a frame of a context with `fonts`.
    fn with_fonts(fonts: FontDefinitions, check: impl FnOnce(&mut egui::Ui)) {
        let ctx = egui::Context::default();
        ctx.set_fonts(fonts);
        let mut check = Some(check);
        let mut out = ctx.run_ui(Default::default(), |ui| (check.take().unwrap())(ui));
        out.textures_delta.clear();
    }

    /// egui lays text out without OpenType features, so `tnum` cannot be
    /// switched on: the ten digits must already share one advance, in
    /// every size of the type scale and both weights, for numbers to line
    /// up in columns. B612's do (0.65 em).
    #[test]
    fn digits_are_tabular() {
        with_fonts(definitions(true), |ui| {
            for size in typeface::SCALE {
                for family in [FontFamily::Proportional, bold()] {
                    let font = FontId::new(size, family.clone());
                    let widths: Vec<f32> = ui.ctx().fonts_mut(|f| ('0'..='9').map(|c| f.glyph_width(&font, c)).collect());
                    assert!(widths.iter().all(|w| (w - widths[0]).abs() < 1e-4), "{family:?} at {size}: {widths:?}");
                    assert!((widths[0] - 0.65 * size).abs() < 0.01 * size, "{family:?} at {size}: {}", widths[0]);
                    // And laid out: a column of numbers is as wide whatever its digits.
                    let a = layout_width(ui, "1.111e-11", &font);
                    let b = layout_width(ui, "8.088e-08", &font);
                    assert!((a - b).abs() < 1e-3, "{family:?} at {size}: {a} against {b}");
                }
            }
        });
    }

    /// No pair of a digit and a sign a number is written with (nor of two
    /// digits) is kerned: a number laid out is as wide as its
    /// [`digit_shape`].
    #[test]
    fn digits_are_not_kerned() {
        with_fonts(definitions(true), |ui| {
            let signs = ['0', '.', ',', '-', '−', '+', 'e', '×', ' ', '%', '°', '(', ')', ':', 'x', 'k', 'κ'];
            for family in [FontFamily::Proportional, bold()] {
                let font = FontId::new(typeface::BASE, family.clone());
                for sign in signs {
                    let shape = layout_width(ui, &format!("0{sign}0"), &font);
                    for (a, b) in ('0'..='9').flat_map(|a| ('0'..='9').map(move |b| (a, b))) {
                        let text = format!("{a}{sign}{b}");
                        assert_eq!(digit_shape(&text), format!("0{sign}0"));
                        let w = layout_width(ui, &text, &font);
                        assert!((w - shape).abs() < 1e-3, "{family:?}: {text:?} {w} against {shape}");
                    }
                }
            }
            assert_eq!(digit_shape("0.570, upper"), "0.000, upper");
            assert!(matches!(digit_shape("0.000"), std::borrow::Cow::Borrowed(_)));
        });
    }

    /// Every sign the app writes comes from B612 itself, never from a
    /// fallback face (or egui's replacement box).
    #[test]
    fn b612_has_every_sign() {
        with_fonts(definitions(false), |ui| {
            let signs = "κ Δ ∫ µ × ° ¹ ² ³ ⁰ ⁴ ⁵ ⁶ ⁷ ⁸ ⁹ − ⁻ ≤ ≥ → ← – é";
            for family in [FontFamily::Proportional, bold()] {
                let missing: String = ui.ctx().fonts_mut(|f| signs.chars().filter(|c| !f.has_glyph(&FontId::new(11.0, family.clone()), *c)).collect());
                assert!(missing.trim().is_empty(), "{family:?} lacks {missing:?}");
            }
        });
    }
}
