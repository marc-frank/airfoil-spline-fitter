//! The decimal point of the system locale.

/// Languages that write a decimal comma.
const COMMA_LANGUAGES: &[&str] = &[
    "bg", "ca", "cs", "da", "de", "el", "es", "et", "fi", "fr", "hr", "hu", "id", "it", "lt", "lv", "nb", "nl", "nn", "no", "pl", "pt",
    "ro", "ru", "sk", "sl", "sr", "sv", "tr", "uk", "vi",
];

/// `,` for locales that write a decimal comma, else `.`. Under test `.`,
/// whatever the machine's locale: the tests run side by side in one
/// process, and each window they make sets the decimal point for all of
/// them, also while another test reads its numbers.
pub fn decimal_point() -> char {
    if cfg!(test) {
        return '.';
    }
    #[cfg(not(target_arch = "wasm32"))]
    let locale = sys_locale::get_locale().unwrap_or_default().to_lowercase();
    #[cfg(target_arch = "wasm32")]
    let locale = crate::web::language().to_lowercase();
    let language = locale.split(['-', '_']).next().unwrap_or("");
    let swiss = locale.ends_with("-ch") && language == "de";
    if COMMA_LANGUAGES.contains(&language) && !swiss {
        ','
    } else {
        '.'
    }
}
