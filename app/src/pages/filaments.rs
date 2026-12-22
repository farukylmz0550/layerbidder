//! Filament profiles: list, add, edit and delete.

use std::rc::Rc;

use gtk::Button;
use layerbidder_core::model::Filament;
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

    let header = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    header.set_hexpand(true);
    let title = heading(&tr("Filamentler"));
    title.set_hexpand(true);
    header.append(&title);
    let add = Button::from_icon_name("list-add-symbolic");
    add.add_css_class("suggested-action");
    add.add_css_class("flat");
    add.set_tooltip_text(Some(&tr("Yeni filament")));
    let ctx_add = Rc::clone(ctx);
    let container_add = container.clone();
    add.connect_clicked(move |_| open_editor(&ctx_add, &container_add, None));
    header.append(&add);
    container.append(&header);

    let filaments = match ctx.store.borrow().list_filaments() {
        Ok(f) => f,
        Err(e) => {
            ctx.toast(&trf("Filamentler okunamadı: {e}", &[("e", &e.to_string())]));
            Vec::new()
        }
    };

    if filaments.is_empty() {
        container.append(&status_page(
            &tr("Henüz filament yok"),
            &tr(
                "Kullandığınız makaraların kg fiyatını girerek malzeme maliyetini otomatik hesaplayın.",
            ),
            "media-floppy-symbolic",
        ));
        return;
    }

    let list = boxed_list();
    for filament in &filaments {
        list.append(&row_for(ctx, container, filament));
    }
    container.append(&list);
}

fn row_for(ctx: &Ctx, container: &gtk::Box, f: &Filament) -> ActionRow {
    let currency = ctx.settings.borrow().currency.clone();
    let spool = f
        .spool_grams
        .map(|g| trf(" · {grams} g makara", &[("grams", &format!("{g:.0}"))]))
        .unwrap_or_default();
    let subtitle = trf(
        "{material} · {price} {currency}/kg{spool}",
        &[
            ("material", &f.material),
            ("price", &format!("{:.0}", f.price_per_kg)),
            ("currency", &currency),
            ("spool", &spool),
        ],
    );

    let row = ActionRow::builder()
        .title(f.name.as_str())
        .subtitle(subtitle)
        .activatable(false)
        .build();

    let edit = Button::from_icon_name("document-edit-symbolic");
    edit.add_css_class("flat");
    edit.set_tooltip_text(Some(&tr("Düzenle")));
    edit.set_valign(gtk::Align::Center);
    let ctx_e = Rc::clone(ctx);
    let container_e = container.clone();
    let filament = f.clone();
    edit.connect_clicked(move |_| open_editor(&ctx_e, &container_e, Some(filament.clone())));
    row.add_suffix(&edit);

    let delete = Button::from_icon_name("user-trash-symbolic");
    delete.add_css_class("flat");
    delete.set_tooltip_text(Some(&tr("Sil")));
    delete.set_valign(gtk::Align::Center);
    let ctx_d = Rc::clone(ctx);
    let container_d = container.clone();
    let id = f.id.unwrap_or_default();
    let name = f.name.clone();
    delete.connect_clicked(move |_| confirm_delete(&ctx_d, &container_d, id, &name));
    row.add_suffix(&delete);

    row
}

/// Add (None) or edit (Some) dialog.
fn open_editor(ctx: &Ctx, container: &gtk::Box, filament: Option<Filament>) {
    let is_edit = filament.is_some();
    let filament = filament.unwrap_or_else(|| Filament {
        id: None,
        name: String::new(),
        material: "PLA".into(),
        price_per_kg: 0.0,
        spool_grams: None,
        density_g_cm3: None,
        color: None,
    });
    let currency = ctx.settings.borrow().currency.clone();

    let name = EntryRow::builder()
        .title(tr("Ad"))
        .text(filament.name.as_str())
        .build();
    let material = EntryRow::builder()
        .title(tr("Malzeme"))
        .text(filament.material.as_str())
        .build();
    let color = EntryRow::builder()
        .title(tr("Renk (hex)"))
        .text(filament.color.as_deref().unwrap_or(""))
        .build();

    let price = spin_row(
        &tr("Fiyat"),
        &format!("{currency}/kg"),
        filament.price_per_kg,
        0.0,
        1_000_000.0,
        10.0,
        0,
    );
    let spool = spin_row(
        &tr("Makara ağırlığı"),
        &tr("g · 0 = bilinmiyor"),
        filament.spool_grams.unwrap_or(0.0),
        0.0,
        10_000.0,
        100.0,
        0,
    );
    let density = spin_row(
        &tr("Yoğunluk"),
        &tr("g/cm³ · 0 = bilinmiyor"),
        filament.density_g_cm3.unwrap_or(0.0),
        0.0,
        10.0,
        0.01,
        3,
    );

    let form = boxed_list();
    form.append(&name);
    form.append(&material);
    form.append(&price);
    form.append(&spool);
    form.append(&density);
    form.append(&color);

    let dialog = AlertDialog::builder()
        .heading(if is_edit {
            tr("Filamenti Düzenle")
        } else {
            tr("Yeni Filament")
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
        let color_text = color.text().trim().to_string();
        let mut f = Filament {
            id: filament.id,
            name: name.text().trim().to_string(),
            material: material.text().trim().to_string(),
            price_per_kg: price.value(),
            spool_grams: (spool.value() > 0.0).then_some(spool.value()),
            density_g_cm3: (density.value() > 0.0).then_some(density.value()),
            color: (!color_text.is_empty()).then_some(color_text),
        };
        f.name = f.name.trim().to_string();

        let result = if is_edit {
            ctx.store.borrow_mut().update_filament(&f).map(|_| ())
        } else {
            ctx.store.borrow_mut().insert_filament(&f).map(|_| ())
        };

        match result {
            Ok(()) => {
                ctx.toast(&if is_edit {
                    tr("Filament güncellendi")
                } else {
                    tr("Filament eklendi")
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
        let result = ctx.store.borrow_mut().delete_filament(id);
        match result {
            Ok(()) => {
                ctx.toast(&tr("Filament silindi"));
                render(&ctx, &container_for_cb);
            }
            Err(e) => ctx.toast(&trf("Silinemedi: {e}", &[("e", &e.to_string())])),
        }
    });

    dialog.present(Some(container));
}

/// SpinRow with sensible defaults for numeric fields.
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
