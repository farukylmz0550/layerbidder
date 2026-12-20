//! UI pages — one module per sidebar entry (SRP: one page, one file).

pub mod dashboard;
pub mod filaments;
pub mod history;
pub mod import;
pub mod printers;
pub mod quotes;
pub mod settings;

use std::rc::Rc;

use libadwaita::prelude::*;
use libadwaita::{ActionRow, Clamp, StatusPage};

use crate::state::AppCtx;

/// Standard page body: a scrolled, width-clamped column (HIG: content
/// stays centered and readable on wide windows).
pub fn scrolled_clamp(child: &impl IsA<gtk::Widget>) -> gtk::ScrolledWindow {
    let clamp = Clamp::builder()
        .maximum_size(720)
        .tightening_threshold(360)
        .child(child)
        .build();
    gtk::ScrolledWindow::builder()
        .hexpand(true)
        .vexpand(true)
        .child(&clamp)
        .build()
}

/// An empty-state page (HIG: empty lists show `AdwStatusPage`).
pub fn status_page(title: &str, description: &str, icon: &str) -> StatusPage {
    StatusPage::builder()
        .title(title)
        .description(description)
        .icon_name(icon)
        .build()
}

/// A boxed list container (HIG: small/static lists use boxed lists).
pub fn boxed_list() -> gtk::ListBox {
    let list = gtk::ListBox::new();
    list.add_css_class("boxed-list");
    list.set_selection_mode(gtk::SelectionMode::None);
    list
}

/// Section heading label used above boxed lists on a page.
pub fn heading(text: &str) -> gtk::Label {
    let label = gtk::Label::new(Some(text));
    label.set_xalign(0.0);
    label.add_css_class("heading");
    label
}

/// A plain, non-activatable two-line row for metadata.
pub fn info_row(title: &str, subtitle: &str) -> ActionRow {
    ActionRow::builder()
        .title(title)
        .subtitle(subtitle)
        .activatable(false)
        .build()
}

/// Dim, vertically centered label used as a row suffix.
pub fn value_label(text: &str) -> gtk::Label {
    let label = gtk::Label::new(Some(text));
    label.add_css_class("dim-label");
    label.set_valign(gtk::Align::Center);
    label
}

/// Format a formula value for display: money with the active currency,
/// weights in kg and rates in percent.
pub fn format_formula_value(name: &str, value: f64, currency: &str) -> String {
    if name.ends_with("_kg") {
        format!("{value:.3} kg")
    } else if name.contains("rate") {
        format!("%{value:.1}")
    } else if currency.is_empty() {
        format!("{value:.2}")
    } else {
        format!("{value:.2} {currency}")
    }
}

/// Convenience alias used by every page builder.
pub type Ctx = Rc<AppCtx>;
