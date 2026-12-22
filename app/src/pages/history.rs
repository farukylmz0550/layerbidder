//! Print history: every saved calculation, newest first, with search,
//! a per-record detail view (calculation trace, filaments, source file)
//! and delete.

use std::rc::Rc;

use gtk::Button;
use layerbidder_core::model::PrintRecord;
use libadwaita::prelude::*;
use libadwaita::{ActionRow, AlertDialog, ResponseAppearance};

use crate::i18n::{tr, trf};

use super::{
    boxed_list, format_formula_value, heading, info_row, scrolled_clamp, status_page, value_label,
    Ctx,
};

pub fn build(ctx: &Ctx) -> gtk::Widget {
    let page = gtk::Box::new(gtk::Orientation::Vertical, 12);
    page.set_margin_top(24);
    page.set_margin_bottom(24);
    page.set_margin_start(24);
    page.set_margin_end(24);

    // Search stays outside the re-rendered body so the query survives
    // deletes and page switches.
    let search = gtk::SearchEntry::new();
    search.set_placeholder_text(Some(&tr("Başlık veya notlarda ara…")));
    search.set_hexpand(true);
    page.append(&search);

    let container = gtk::Box::new(gtk::Orientation::Vertical, 12);
    render(ctx, &container, "");
    page.append(&container);

    {
        let ctx = Rc::clone(ctx);
        let container = container.clone();
        search.connect_search_changed(move |entry| {
            render(&ctx, &container, entry.text().as_str());
        });
    }
    // Re-render every time the page is shown again (e.g. after an
    // import on another page) — GtkStack maps/unmaps children on switch.
    {
        let ctx = Rc::clone(ctx);
        let container = container.clone();
        let search = search.clone();
        page.connect_map(move |_| render(&ctx, &container, search.text().as_str()));
    }

    scrolled_clamp(&page).upcast::<gtk::Widget>()
}

/// Rebuild the list body from the database, filtered by `query`
/// (empty = everything). Also used after a delete so the empty state
/// can appear in place of the list.
fn render(ctx: &Ctx, container: &gtk::Box, query: &str) {
    while let Some(child) = container.first_child() {
        container.remove(&child);
    }

    let query = query.trim();
    let prints = match if query.is_empty() {
        ctx.store.borrow().list_prints()
    } else {
        ctx.store.borrow().search_prints(query)
    } {
        Ok(p) => p,
        Err(e) => {
            ctx.toast(&trf("Baskılar okunamadı: {e}", &[("e", &e.to_string())]));
            Vec::new()
        }
    };

    if prints.is_empty() {
        if query.is_empty() {
            container.append(&status_page(
                &tr("Henüz baskı yok"),
                &tr(
                    "İçe Aktar sayfasından bir .3mf dosyası seçtiğinizde kayıtlar burada listelenir.",
                ),
                "clock-symbolic",
            ));
        } else {
            container.append(&status_page(
                &tr("Sonuç yok"),
                &trf(
                    "“{query}” ile eşleşen baskı kaydı bulunamadı.",
                    &[("query", query)],
                ),
                "system-search-symbolic",
            ));
        }
        return;
    }

    container.append(&heading(&if query.is_empty() {
        tr("Kayıtlı Baskılar")
    } else {
        tr("Arama Sonuçları")
    }));
    let list = boxed_list();
    for record in &prints {
        list.append(&row_for(ctx, container, record, query));
    }
    container.append(&list);
}

fn row_for(ctx: &Ctx, container: &gtk::Box, record: &PrintRecord, query: &str) -> ActionRow {
    let currency = ctx.settings.borrow().currency.clone();
    let total = record
        .calculation
        .get("total_cost")
        .map(|v| format!("{v:.2} {currency}"))
        .unwrap_or_else(|| "—".into());
    let duration = record
        .duration_hours
        .map(|h| {
            trf(" · {hours} saat", &[("hours", &format!("{h:.1}"))])
        })
        .unwrap_or_default();

    let row = ActionRow::builder()
        .title(record.title.as_str())
        .subtitle(format!("{total}{duration}"))
        .activatable(true)
        .build();

    // Row activation opens the full record (breakdown, filaments, source).
    {
        let record = record.clone();
        let row_cb = row.clone();
        let currency = currency.clone();
        row.connect_activated(move |_| show_details(&row_cb, &record, &currency));
    }

    let delete = Button::from_icon_name("user-trash-symbolic");
    delete.add_css_class("flat");
    delete.set_tooltip_text(Some(&tr("Sil")));
    delete.set_valign(gtk::Align::Center);

    let ctx = Rc::clone(ctx);
    let container = container.clone();
    let id = record.id.unwrap_or_default();
    let title = record.title.clone();
    let query = query.to_string();
    delete.connect_clicked(move |_| confirm_delete(&ctx, &container, id, &title, &query));

    row.add_suffix(&delete);
    row
}

/// Read-only detail dialog: the stored calculation snapshot with its
/// explainable trace, filament rows and provenance.
fn show_details(parent: &ActionRow, record: &PrintRecord, currency: &str) {
    let list = boxed_list();

    // ---- Provenance ---------------------------------------------------
    let when = record.created_at.chars().take(16).collect::<String>();
    list.append(&info_row(
        &tr("Kaydedildiği tarih"),
        if when.is_empty() { "—" } else { &when },
    ));
    if let Some(h) = record.duration_hours {
        list.append(&info_row(
            &tr("Süre"),
            &trf("{hours} saat", &[("hours", &format!("{h:.2}"))]),
        ));
    }
    if let Some(src) = &record.source_3mf {
        list.append(&info_row(&tr("Kaynak 3MF"), src));
    }
    if let Some(notes) = &record.notes {
        if !notes.is_empty() {
            list.append(&info_row(&tr("Not"), notes));
        }
    }

    // ---- Filaments ----------------------------------------------------
    if !record.filaments.is_empty() {
        for f in &record.filaments {
            let row = ActionRow::builder()
                .title(f.filament_name.as_str())
                .subtitle(trf(
                    "{weight} g · fire {purge} g · {price} / kg",
                    &[
                        ("weight", &format!("{:.1}", f.weight_g)),
                        ("purge", &format!("{:.1}", f.purge_waste_g)),
                        ("price", &format!("{:.2}", f.price_per_kg)),
                    ],
                ))
                .activatable(false)
                .build();
            row.add_suffix(&value_label(&format!(
                "{:.2} {currency}",
                f.weight_g / 1000.0 * f.price_per_kg
            )));
            list.append(&row);
        }
    }

    // ---- Calculation trace -------------------------------------------
    for entry in &record.calculation.trace {
        let row = ActionRow::builder()
            .title(entry.label.as_str())
            .subtitle(entry.expression.as_str())
            .activatable(false)
            .build();
        row.add_suffix(&value_label(&format_formula_value(
            &entry.name,
            entry.value,
            currency,
        )));
        list.append(&row);
    }

    let scroll = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .vscrollbar_policy(gtk::PolicyType::Automatic)
        .max_content_height(420)
        .child(&list)
        .build();

    let dialog = AlertDialog::builder()
        .heading(record.title.as_str())
        .extra_child(&scroll)
        .build();
    dialog.add_response("close", &tr("Kapat"));
    dialog.set_default_response(Some("close"));
    dialog.set_close_response("close");
    dialog.present(Some(parent));
}

/// Destructive action → confirmation dialog first (HIG).
fn confirm_delete(ctx: &Ctx, container: &gtk::Box, id: i64, title: &str, query: &str) {
    let dialog = AlertDialog::builder()
        .heading(trf("“{title}” silinsin mi?", &[("title", title)]))
        .body(tr("Bu baskı kaydı kalıcı olarak silinir."))
        .build();

    dialog.add_response("cancel", &tr("Vazgeç"));
    dialog.add_response("delete", &tr("Sil"));
    dialog.set_response_appearance("delete", ResponseAppearance::Destructive);
    dialog.set_default_response(Some("cancel"));
    dialog.set_close_response("cancel");

    let ctx = Rc::clone(ctx);
    let container_for_cb = container.clone();
    let query = query.to_string();
    dialog.connect_response(None, move |_, response| {
        if response != "delete" {
            return;
        }
        // Drop the mutable borrow before render() re-borrows the store.
        let result = ctx.store.borrow_mut().delete_print(id);
        match result {
            Ok(()) => {
                ctx.toast(&tr("Baskı silindi"));
                render(&ctx, &container_for_cb, &query);
            }
            Err(e) => ctx.toast(&trf("Silinemedi: {e}", &[("e", &e.to_string())])),
        }
    });

    dialog.present(Some(container));
}
