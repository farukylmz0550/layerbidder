//! Print history: every saved calculation, newest first, with delete.

use std::rc::Rc;

use gtk::Button;
use layerledger_core::model::PrintRecord;
use libadwaita::prelude::*;
use libadwaita::{ActionRow, AlertDialog, ResponseAppearance};

use super::{boxed_list, heading, scrolled_clamp, status_page, Ctx};

pub fn build(ctx: &Ctx) -> gtk::Widget {
    let container = gtk::Box::new(gtk::Orientation::Vertical, 12);
    container.set_margin_top(24);
    container.set_margin_bottom(24);
    container.set_margin_start(24);
    container.set_margin_end(24);

    render(ctx, &container);
    // Re-render every time the page is shown again (e.g. after an
    // import on another page) — GtkStack maps/unmaps children on switch.
    {
        let ctx = Rc::clone(ctx);
        let cb_container = container.clone();
        container.connect_map(move |_| render(&ctx, &cb_container));
    }
    scrolled_clamp(&container).upcast::<gtk::Widget>()
}

/// Rebuild the whole page body from the database (also used after a
/// delete so the empty state can appear in place of the list).
fn render(ctx: &Ctx, container: &gtk::Box) {
    while let Some(child) = container.first_child() {
        container.remove(&child);
    }

    let prints = match ctx.store.borrow().list_prints() {
        Ok(p) => p,
        Err(e) => {
            ctx.toast(&format!("Baskılar okunamadı: {e}"));
            Vec::new()
        }
    };

    if prints.is_empty() {
        container.append(&status_page(
            "Henüz baskı yok",
            "İçe Aktar sayfasından bir .3mf dosyası seçtiğinizde \
             kayıtlar burada listelenir.",
            "clock-symbolic",
        ));
        return;
    }

    container.append(&heading("Kayıtlı Baskılar"));
    let list = boxed_list();
    for record in &prints {
        list.append(&row_for(ctx, container, record));
    }
    container.append(&list);
}

fn row_for(ctx: &Ctx, container: &gtk::Box, record: &PrintRecord) -> ActionRow {
    let currency = ctx.settings.borrow().currency.clone();
    let total = record
        .calculation
        .get("total_cost")
        .map(|v| format!("{v:.2} {currency}"))
        .unwrap_or_else(|| "—".into());
    let duration = record
        .duration_hours
        .map(|h| format!(" · {h:.1} saat"))
        .unwrap_or_default();

    let row = ActionRow::builder()
        .title(record.title.as_str())
        .subtitle(format!("{total}{duration}"))
        .activatable(false)
        .build();

    let delete = Button::from_icon_name("user-trash-symbolic");
    delete.add_css_class("flat");
    delete.set_tooltip_text(Some("Sil"));
    delete.set_valign(gtk::Align::Center);

    let ctx = Rc::clone(ctx);
    let container = container.clone();
    let id = record.id.unwrap_or_default();
    let title = record.title.clone();
    delete.connect_clicked(move |_| confirm_delete(&ctx, &container, id, &title));

    row.add_suffix(&delete);
    row
}

/// Destructive action → confirmation dialog first (HIG).
fn confirm_delete(ctx: &Ctx, container: &gtk::Box, id: i64, title: &str) {
    let dialog = AlertDialog::builder()
        .heading(format!("“{title}” silinsin mi?"))
        .body("Bu baskı kaydı kalıcı olarak silinir.")
        .build();

    dialog.add_response("cancel", "Vazgeç");
    dialog.add_response("delete", "Sil");
    dialog.set_response_appearance("delete", ResponseAppearance::Destructive);
    dialog.set_default_response(Some("cancel"));
    dialog.set_close_response("cancel");

    let ctx = Rc::clone(ctx);
    let container_for_cb = container.clone();
    dialog.connect_response(None, move |_, response| {
        if response != "delete" {
            return;
        }
        // Drop the mutable borrow before render() re-borrows the store.
        let result = ctx.store.borrow_mut().delete_print(id);
        match result {
            Ok(()) => {
                ctx.toast("Baskı silindi");
                render(&ctx, &container_for_cb);
            }
            Err(e) => ctx.toast(&format!("Silinemedi: {e}")),
        }
    });

    dialog.present(Some(container));
}
