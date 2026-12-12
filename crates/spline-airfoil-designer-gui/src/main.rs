//! SplineAirfoilDesigner: fit B-spline chains to airfoil coordinates.
//!
//! A desktop application, and a web page built from the same code
//! (packaging/web: Trunk builds it to WebAssembly for GitHub Pages).

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod actions;
mod app;
mod axes;
mod chain;
mod chime;
mod compare;
mod dialogs;
mod explorer;
mod fitting;
mod fonts;
mod history;
mod job;
mod keys;
mod locale;
mod log;
#[cfg(windows)]
mod logitech;
mod measuring;
mod messages;
#[cfg(not(target_arch = "wasm32"))]
mod migrate;
mod motion;
mod overlays;
mod parent;
mod perf;
#[cfg(test)]
mod perf_tests;
mod plots;
mod profiles;
mod report;
mod runs;
mod settings;
mod sheet;
mod sidebar;
mod store;
mod theme;
mod trace;
#[cfg(test)]
mod ui_tests;
#[cfg(not(target_arch = "wasm32"))]
mod update;
#[cfg(target_arch = "wasm32")]
mod web;
mod widgets;
#[cfg(windows)]
mod windows_wheel;

#[cfg(not(target_arch = "wasm32"))]
use eframe::egui;

#[cfg(not(target_arch = "wasm32"))]
fn icon() -> Option<egui::IconData> {
    let image = image::load_from_memory(include_bytes!("../assets/app_icon.png")).ok()?.into_rgba8();
    let (width, height) = image.dimensions();
    Some(egui::IconData { rgba: image.into_raw(), width, height })
}

/// The files named on the command line, which the app opens once it has
/// started: a project or airfoil opened from the file manager (the
/// installers register the project extensions), or
/// `SplineAirfoilDesigner wing.splineairfoil`. Each is taken as a path,
/// relative ones from the folder the app was started in; the process
/// number older macOS passes (`-psn_...`) is none.
#[cfg(not(target_arch = "wasm32"))]
fn files_to_open(args: impl IntoIterator<Item = std::ffi::OsString>) -> Vec<std::path::PathBuf> {
    args.into_iter()
        .filter(|a| !a.to_string_lossy().starts_with("-psn_"))
        .map(|a| std::path::absolute(&a).unwrap_or_else(|_| a.into()))
        .collect()
}

#[cfg(not(target_arch = "wasm32"))]
fn main() -> eframe::Result {
    // Before eframe opens its own state and the app its settings.
    migrate::carry_over(&migrate::files());
    let files = files_to_open(std::env::args_os().skip(1));
    let mut viewport = egui::ViewportBuilder::default()
        .with_title(spline_airfoil_designer::APP_NAME)
        .with_app_id(store::APP_ID)
        .with_maximized(true)
        .with_min_inner_size(theme::size::MIN_WINDOW)
        .with_drag_and_drop(true);
    if let Some(icon) = icon() {
        viewport = viewport.with_icon(icon);
    }
    let options = eframe::NativeOptions { viewport, persist_window: false, ..Default::default() };
    eframe::run_native(
        spline_airfoil_designer::APP_NAME,
        options,
        Box::new(move |cc| {
            let mut app = app::App::new(cc);
            // As files dropped together open: a project among them alone,
            // else the airfoils, one alone or several in the load window.
            if !files.is_empty() {
                app.open_airfoil_paths(&files);
            }
            Ok(Box::new(app))
        }),
    )
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    /// The command line's files are paths, made absolute; the process
    /// number of older macOS is passed over.
    #[test]
    fn files_on_the_command_line_are_opened() {
        let here = std::env::current_dir().unwrap();
        let absolute = here.join("library.asfproj");
        let args = ["wing.splineairfoil".into(), "-psn_0_12345".into(), absolute.clone().into_os_string()];
        assert_eq!(super::files_to_open(args), [here.join("wing.splineairfoil"), absolute]);
        assert!(super::files_to_open(Vec::<std::ffi::OsString>::new()).is_empty());
    }
}

/// The web page: the app in the page's canvas (crates/spline-airfoil-designer-gui/index.html).
#[cfg(target_arch = "wasm32")]
fn main() {
    use wasm_bindgen::JsCast;

    wasm_bindgen_futures::spawn_local(async {
        let document = web_sys::window().and_then(|w| w.document()).expect("a web page");
        let canvas: web_sys::HtmlCanvasElement =
            document.get_element_by_id("app").expect("the page has a canvas with id app").unchecked_into();
        let runner = eframe::WebRunner::new();
        web::keep_runner(runner.clone());
        let started = runner.start(canvas, eframe::WebOptions::default(), Box::new(|cc| Ok(Box::new(app::App::new(cc))))).await;
        // Replace the loading text with the app, or with what went wrong.
        if let Some(loading) = document.get_element_by_id("loading") {
            match started {
                Ok(()) => loading.remove(),
                Err(e) => loading.set_text_content(Some(&format!("The app could not start: {e:?}"))),
            }
        }
    });
}
