//! LayerLedger application entry point.
//!
//! Sets up the `AdwApplication` and shows the main window. Page-by-page UI
//! lives in `src/pages/` and is added incrementally.

use libadwaita::prelude::*;
use libadwaita::{Application, ApplicationWindow, HeaderBar, StatusPage, ToolbarView};

const APP_ID: &str = "io.github.farukylm0550.LayerLedger";

fn main() {
    env_logger::init();

    let app = Application::builder().application_id(APP_ID).build();

    app.connect_activate(build_window);

    // Pass through command-line args (e.g. a .3mf file to open, later).
    app.run_with_args::<&str>(&[]);
}

fn build_window(app: &Application) {
    let window = ApplicationWindow::builder()
        .application(app)
        .default_width(1024)
        .default_height(600)
        .title("LayerLedger")
        .build();

    let header = HeaderBar::new();

    // Temporary placeholder — replaced by the sidebar navigation (HIG: >5
    // views use AdwNavigationSplitView) as pages land.
    let status = StatusPage::builder()
        .title("LayerLedger")
        .description("3D baskı maliyet hesabı ve üretim takibi")
        .icon_name("accessories-calculator-symbolic")
        .build();

    let toolbar = ToolbarView::new();
    toolbar.add_top_bar(&header);
    toolbar.set_content(Some(&status));
    window.set_content(Some(&toolbar));

    window.present();
}
