//! Printer profiles: list, add, edit and delete with validation
//! delegated to the database layer.

use std::rc::Rc;

use gtk::Button;
use layerbidder_core::model::PrinterProfile;
use libadwaita::prelude::*;
use libadwaita::{ActionRow, AlertDialog, EntryRow, ResponseAppearance, SpinRow};

use crate::i18n::{tr, trf};

use super::{boxed_list, heading, scrolled_clamp, status_page, Ctx};

pub fn build(ctx: &Ctx) -> gtk::Widget {
    let container = gtk::Box::new(gtk::Orientation::Vertical, 12);
    container.set_margin_top(24);
    container.set_margin_bottom(24);
    container.set_margin_start(24);
    container.set_margin_end(24);

    render(ctx, &container);
    scrolled_clamp(&container).upcast::<gtk::Widget>()
}

/// Rebuild list or empty state from the database.
fn render(ctx: &Ctx, container: &gtk::Box) {
    while let Some(child) = container.first_child() {
        container.remove(&child);
    }

    // Re-create the header (add button) — render() owns the page body.
    let header = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    header.set_hexpand(true);
    let title = heading(&tr("Yazıcı Profilleri"));
    title.set_hexpand(true);
    header.append(&title);
    let add = Button::from_icon_name("list-add-symbolic");
    add.add_css_class("suggested-action");
    add.add_css_class("flat");
    add.set_tooltip_text(Some(&tr("Yeni yazıcı")));
    let ctx_add = Rc::clone(ctx);
    let container_add = container.clone();
    add.connect_clicked(move |_| open_editor(&ctx_add, &container_add, None));
    header.append(&add);
    container.append(&header);

    let printers = match ctx.store.borrow().list_printers() {
        Ok(p) => p,
        Err(e) => {
            ctx.toast(&trf("Yazıcılar okunamadı: {e}", &[("e", &e.to_string())]));
            Vec::new()
        }
    };

    if printers.is_empty() {
        container.append(&status_page(
            &tr("Henüz yazıcı yok"),
            &tr(
                "3D yazıcınızın gücünü ve alış fiyatını girerek amortisman hesaplarını otomatik hesaplatın.",
            ),
            "printer-symbolic",
        ));
        return;
    }

    let list = boxed_list();
    for printer in &printers {
        list.append(&row_for(ctx, container, printer));
    }
    container.append(&list);
}

fn row_for(ctx: &Ctx, container: &gtk::Box, p: &PrinterProfile) -> ActionRow {
    let currency = ctx.settings.borrow().currency.clone();
    let subtitle = trf(
        "{power} W · {price} {currency} · {lifetime} saat ömür · %{rate} amortisman",
        &[
            ("power", &format!("{:.0}", p.power_watts)),
            ("price", &format!("{:.0}", p.purchase_price)),
            ("currency", &currency),
            ("lifetime", &format!("{:.0}", p.lifetime_hours)),
            ("rate", &format!("{:.0}", p.amortization_rate)),
        ],
    );

    let row = ActionRow::builder()
        .title(p.name.as_str())
        .subtitle(subtitle)
        .activatable(false)
        .build();

    let edit = Button::from_icon_name("document-edit-symbolic");
    edit.add_css_class("flat");
    edit.set_tooltip_text(Some(&tr("Düzenle")));
    edit.set_valign(gtk::Align::Center);
    let ctx_e = Rc::clone(ctx);
    let container_e = container.clone();
    let printer = p.clone();
    edit.connect_clicked(move |_| open_editor(&ctx_e, &container_e, Some(printer.clone())));
    row.add_suffix(&edit);

    let delete = Button::from_icon_name("user-trash-symbolic");
    delete.add_css_class("flat");
    delete.set_tooltip_text(Some(&tr("Sil")));
    delete.set_valign(gtk::Align::Center);
    let ctx_d = Rc::clone(ctx);
    let container_d = container.clone();
    let id = p.id.unwrap_or_default();
    let name = p.name.clone();
    delete.connect_clicked(move |_| confirm_delete(&ctx_d, &container_d, id, &name));
    row.add_suffix(&delete);

    row
}

/// Add (None) or edit (Some) dialog. Form fields follow the boxed-list
/// pattern inside the dialog body (HIG).
fn open_editor(ctx: &Ctx, container: &gtk::Box, printer: Option<PrinterProfile>) {
    let is_edit = printer.is_some();
    let printer = printer.unwrap_or_else(|| PrinterProfile {
        id: None,
        name: String::new(),
        power_watts: 200.0,
        purchase_price: 0.0,
        lifetime_hours: 8000.0,
        amortization_rate: 100.0,
        other_params: Default::default(),
    });

    let name = EntryRow::builder()
        .title(tr("Ad"))
        .text(&printer.name)
        .build();

    let power = spin_row(
        &tr("Güç"),
        "W",
        printer.power_watts,
        0.0,
        5000.0,
        1.0,
        0,
    );
    let price = spin_row(
        &tr("Alış fiyatı"),
        "",
        printer.purchase_price,
        0.0,
        10_000_000.0,
        100.0,
        0,
    );
    let lifetime = spin_row(
        &tr("Ömür"),
        &tr("saat"),
        printer.lifetime_hours,
        1.0,
        100_000.0,
        100.0,
        0,
    );
    let rate = spin_row(
        &tr("Amortisman oranı"),
        "%",
        printer.amortization_rate,
        0.0,
        100.0,
        5.0,
        0,
    );

    let form = boxed_list();
    form.append(&name);
    form.append(&power);
    form.append(&price);
    form.append(&lifetime);
    form.append(&rate);

    let dialog = AlertDialog::builder()
        .heading(if is_edit {
            tr("Yazıcıyı Düzenle")
        } else {
            tr("Yeni Yazıcı")
        })
        .extra_child(&form)
        .build();

    dialog.add_response("cancel", &tr("Vazgeç"));
    dialog.add_response("save", &tr("Kaydet"));
    dialog.set_response_appearance("save", ResponseAppearance::Suggested);
    dialog.set_default_response(Some("save"));
    dialog.set_close_response("cancel");

    let ctx = Rc::clone(ctx);
    let container_for_cb = container.clone();
    dialog.connect_response(None, move |_, response| {
        if response != "save" {
            return;
        }
        let mut p = PrinterProfile {
            id: printer.id,
            name: name.text().to_string(),
            power_watts: power.value(),
            purchase_price: price.value(),
            lifetime_hours: lifetime.value(),
            amortization_rate: rate.value(),
            other_params: Default::default(),
        };
        p.name = p.name.trim().to_string();

        let result = if is_edit {
            ctx.store.borrow_mut().update_printer(&p).map(|_| ())
        } else {
            ctx.store.borrow_mut().insert_printer(&p).map(|_| ())
        };

        match result {
            Ok(()) => {
                ctx.toast(&if is_edit {
                    tr("Yazıcı güncellendi")
                } else {
                    tr("Yazıcı eklendi")
                });
                render(&ctx, &container_for_cb);
            }
            Err(e) => ctx.toast(&trf("Kaydedilemedi: {e}", &[("e", &e.to_string())])),
        }
    });

    dialog.present(Some(container));
}

/// Confirm-then-delete (HIG: destructive → dialog).
fn confirm_delete(ctx: &Ctx, container: &gtk::Box, id: i64, name: &str) {
    let dialog = AlertDialog::builder()
        .heading(trf("“{name}” silinsin mi?", &[("name", name)]))
        .body(tr("Baskı kayıtlarındaki anlık görüntüler korunur."))
        .build();

    dialog.add_response("cancel", &tr("Vazgeç"));
    dialog.add_response("delete", &tr("Sil"));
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
        let result = ctx.store.borrow_mut().delete_printer(id);
        match result {
            Ok(()) => {
                ctx.toast(&tr("Yazıcı silindi"));
                render(&ctx, &container_for_cb);
            }
            Err(e) => ctx.toast(&trf("Silinemedi: {e}", &[("e", &e.to_string())])),
        }
    });

    dialog.present(Some(container));
}

/// SpinRow with sensible defaults for money/hour fields.
fn spin_row(
    title: &str,
    subtitle: &str,
    value: f64,
    min: f64,
    max: f64,
    step: f64,
    digits: u32,
) -> SpinRow {
    let adjustment = gtk::Adjustment::new(value, min, max, step, step * 10.0, 0.0);
    SpinRow::builder()
        .title(title)
        .subtitle(subtitle)
        .adjustment(&adjustment)
        .value(value)
        .digits(digits)
        .build()
}
