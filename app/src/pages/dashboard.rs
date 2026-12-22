//! Panel (dashboard): summary of everything the app knows — totals from
//! the print history plus the most recent records, so an import shows up
//! here immediately.
//!
//! The page re-renders every time it is mapped (GtkStack switches map/
//! unmapped children), so fresh imports are always reflected.

use std::rc::Rc;

use layerbidder_core::model::PrintRecord;
use libadwaita::prelude::*;

use crate::i18n::{tr, trf};

use super::{boxed_list, heading, scrolled_clamp, status_page, Ctx};

const RECENT_SHOWN: usize = 5;

pub fn build(ctx: &Ctx) -> gtk::Widget {
    let container = gtk::Box::new(gtk::Orientation::Vertical, 16);
    container.set_margin_top(24);
    container.set_margin_bottom(24);
    container.set_margin_start(24);
    container.set_margin_end(24);

    render(ctx, &container);
    {
        let ctx = Rc::clone(ctx);
        let cb_container = container.clone();
        container.connect_map(move |_| render(&ctx, &cb_container));
    }
    scrolled_clamp(&container).upcast::<gtk::Widget>()
}

fn render(ctx: &Ctx, container: &gtk::Box) {
    while let Some(child) = container.first_child() {
        container.remove(&child);
    }

    let prints = match ctx.store.borrow().list_prints() {
        Ok(p) => p,
        Err(e) => {
            ctx.toast(&trf("Kayıtlar okunamadı: {e}", &[("e", &e.to_string())]));
            Vec::new()
        }
    };

    if prints.is_empty() {
        container.append(&status_page(
            &tr("Henüz kayıt yok"),
            &tr(
                "İçe Aktar sayfasından bir .3mf dosyası seçtiğinizde özet ve son baskılar burada görünür.",
            ),
            "view-grid-symbolic",
        ));
        return;
    }

    let currency = ctx.settings.borrow().currency.clone();

    // ---- Totals -------------------------------------------------------
    let total_cost: f64 = prints
        .iter()
        .map(|r| r.calculation.get("total_cost").unwrap_or(0.0))
        .sum();
    let total_hours: f64 = prints
        .iter()
        .map(|r| r.duration_hours.unwrap_or(0.0))
        .sum();

    container.append(&heading(&tr("Özet")));
    let summary = boxed_list();
    summary.append(&simple_row(
        &tr("Toplam baskı"),
        &trf(
            "{count} kayıt",
            &[("count", &prints.len().to_string())],
        ),
    ));
    summary.append(&simple_row(
        &tr("Toplam maliyet"),
        &format!("{total_cost:.2} {currency}"),
    ));
    summary.append(&simple_row(
        &tr("Toplam baskı süresi"),
        &trf(
            "{hours} saat",
            &[("hours", &format!("{total_hours:.1}"))],
        ),
    ));
    container.append(&summary);

    // ---- Recent imports ----------------------------------------------
    container.append(&heading(&tr("Son Baskılar")));
    let recent = boxed_list();
    for record in prints.iter().take(RECENT_SHOWN) {
        recent.append(&print_row(ctx, record));
    }
    container.append(&recent);
}

fn simple_row(title: &str, subtitle: &str) -> libadwaita::ActionRow {
    libadwaita::ActionRow::builder()
        .title(title)
        .subtitle(subtitle)
        .activatable(false)
        .build()
}

fn print_row(ctx: &Ctx, record: &PrintRecord) -> libadwaita::ActionRow {
    let currency = ctx.settings.borrow().currency.clone();
    let total = record.calculation.get("total_cost").unwrap_or(0.0);
    let when = if record.created_at.is_empty() {
        tr("yeni")
    } else {
        // SQLite timestamps: "2026-12-11 21:03:44" → show date + time.
        record.created_at.chars().take(16).collect()
    };
    let subtitle = match record.duration_hours {
        Some(h) => trf(
            "{when} · {hours} saat · {total} {currency}",
            &[
                ("when", &when),
                ("hours", &format!("{h:.1}")),
                ("total", &format!("{total:.2}")),
                ("currency", &currency),
            ],
        ),
        None => trf(
            "{when} · {total} {currency}",
            &[
                ("when", &when),
                ("total", &format!("{total:.2}")),
                ("currency", &currency),
            ],
        ),
    };
    libadwaita::ActionRow::builder()
        .title(record.title.as_str())
        .subtitle(subtitle)
        .activatable(false)
        .build()
}
