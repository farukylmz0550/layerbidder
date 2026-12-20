//! LayerLedger application entry point.
//!
//! Builds the main window with GNOME HIG sidebar navigation
//! (`AdwNavigationSplitView`, >5 equal views), a shared header bar and
//! a toast overlay for lightweight feedback.

mod cli;
mod i18n;
mod pages;
mod state;

use libadwaita::prelude::*;
use libadwaita::{
    ActionRow, Application, ApplicationWindow, HeaderBar, NavigationPage, NavigationSplitView,
    ToastOverlay, ToolbarView,
};
use i18n::tr;
use state::AppCtx;

const APP_ID: &str = "io.github.farukylmz0550.layerledger";

/// (stack id, sidebar label, icon name, header title)
const PAGES: &[(&str, &str, &str, &str)] = &[
    ("dashboard", "Panel", "view-grid-symbolic", "Panel"),
    ("import", "İçe Aktar", "document-open-symbolic", "İçe Aktar"),
    ("history", "Baskı Geçmişi", "document-open-recent-symbolic", "Baskı Geçmişi"),
    ("quotes", "Teklifler", "document-send-symbolic", "Teklifler"),
    ("printers", "Yazıcılar", "printer-symbolic", "Yazıcılar"),
    ("filaments", "Filamentler", "media-floppy-symbolic", "Filamentler"),
    ("settings", "Ayarlar", "preferences-system-symbolic", "Ayarlar"),
];

fn main() {
    env_logger::init();

    // CLI mode (used by the Python test suite) never touches GTK.
    if let Some(exit) = cli::run(std::env::args().skip(1)) {
        std::process::exit(exit);
    }

    // Note: no libadwaita/GTK calls here — Gtk must be initialized first.
    // The theme preference is applied in build_window() via AppCtx.
    let app = Application::builder().application_id(APP_ID).build();
    app.connect_activate(build_window);
    app.run_with_args::<&str>(&[]);
}

fn build_window(app: &Application) {
    let ctx = AppCtx::open();
    ctx.apply_theme();

    let window = ApplicationWindow::builder()
        .application(app)
        .default_width(1024)
        .default_height(600)
        .title("LayerLedger")
        .build();

    // ---- Content: header + page stack --------------------------------
    let stack = gtk::Stack::new();
    stack.add_titled(&pages::dashboard::build(&ctx), Some("dashboard"), &tr("Panel"));
    stack.add_titled(&pages::import::build(&ctx), Some("import"), &tr("İçe Aktar"));
    stack.add_titled(&pages::history::build(&ctx), Some("history"), &tr("Baskı Geçmişi"));
    stack.add_titled(&pages::quotes::build(&ctx), Some("quotes"), &tr("Teklifler"));
    stack.add_titled(&pages::printers::build(&ctx), Some("printers"), &tr("Yazıcılar"));
    stack.add_titled(&pages::filaments::build(&ctx), Some("filaments"), &tr("Filamentler"));
    stack.add_titled(&pages::settings::build(&ctx), Some("settings"), &tr("Ayarlar"));

    let title_label = gtk::Label::new(Some(&tr("Panel")));
    title_label.add_css_class("title");

    let header = HeaderBar::new();
    header.set_title_widget(Some(&title_label));

    let toolbar = ToolbarView::new();
    toolbar.add_top_bar(&header);
    toolbar.set_content(Some(&stack));

    let content_page = NavigationPage::builder()
        .title("LayerLedger")
        .child(&toolbar)
        .build();

    // ---- Sidebar: navigation list (HIG "navigation-sidebar") --------
    let sidebar_list = gtk::ListBox::new();
    sidebar_list.add_css_class("navigation-sidebar");
    sidebar_list.set_selection_mode(gtk::SelectionMode::Single);

    for (id, label, icon, _) in PAGES {
        let row = ActionRow::builder()
            .title(tr(label))
            .activatable(true)
            .build();
        let image = gtk::Image::from_icon_name(icon);
        row.add_prefix(&image);
        row.set_widget_name(id); // maps row → stack page id
        sidebar_list.append(&row);
    }

    let sidebar_scroll = gtk::ScrolledWindow::builder()
        .hexpand(false)
        .vexpand(true)
        .child(&sidebar_list)
        .build();
    let sidebar_page = NavigationPage::builder()
        .title("LayerLedger")
        .child(&sidebar_scroll)
        .build();

    let split = NavigationSplitView::builder()
        .sidebar(&sidebar_page)
        .content(&content_page)
        .build();

    let overlay = ToastOverlay::new();
    overlay.set_child(Some(&split));
    ctx.attach_toasts(overlay.clone());

    window.set_content(Some(&overlay));

    wire_navigation(&sidebar_list, &stack, &title_label);
    window.present();
}

/// Connect sidebar selection to the page stack and the header title,
/// then select the first page.
fn wire_navigation(sidebar_list: &gtk::ListBox, stack: &gtk::Stack, title_label: &gtk::Label) {
    let stack = stack.clone();
    let title_label = title_label.clone();
    sidebar_list.connect_row_selected(move |_, row| {
        let Some(row) = row else { return };
        let id = row.widget_name();
        if id.is_empty() {
            return;
        }
        stack.set_visible_child_name(&id);
        if let Some((_, _, _, title)) = PAGES.iter().find(|(slug, _, _, _)| *slug == id) {
            title_label.set_text(&tr(title));
        }
    });

    // Screenshot/dev aid: open a specific sidebar page at startup.
    // Unknown values are ignored and the first page is selected.
    let start = std::env::var("LAYERLEDGER_START_PAGE")
        .ok()
        .and_then(|slug| PAGES.iter().position(|(id, _, _, _)| *id == slug))
        .unwrap_or(0) as i32;
    if let Some(row) = sidebar_list.row_at_index(start) {
        sidebar_list.select_row(Some(&row));
    }
}
