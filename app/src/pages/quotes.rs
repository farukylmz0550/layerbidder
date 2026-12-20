//! Customer quotes: each quote is derived from a saved print. The profit
//! rate defaults from settings but can be adjusted, and the discount is
//! entered by hand. The final price comes from the formula set, and every
//! quote keeps its own calculation snapshot.

use std::rc::Rc;

use gtk::{Button, StringList};
use layerledger_core::calc::calculate_quote;
use layerledger_core::model::{PrintRecord, Quote};
use libadwaita::prelude::*;
use libadwaita::{
    ActionRow, AlertDialog, ComboRow, EntryRow, ResponseAppearance, SpinRow,
};

use crate::i18n::{tr, trf};

use super::{
    boxed_list, format_formula_value, heading, info_row, scrolled_clamp, status_page, value_label,
    Ctx,
};

pub fn build(ctx: &Ctx) -> gtk::Widget {
    let container = gtk::Box::new(gtk::Orientation::Vertical, 12);
    container.set_margin_top(24);
    container.set_margin_bottom(24);
    container.set_margin_start(24);
    container.set_margin_end(24);

    render(ctx, &container);
    // Quotes depend on prints and formulas from other pages.
    {
        let ctx = Rc::clone(ctx);
        let cb_container = container.clone();
        container.connect_map(move |_| render(&ctx, &cb_container));
    }
    scrolled_clamp(&container).upcast::<gtk::Widget>()
}

/// Rebuild the list or empty state from the database.
fn render(ctx: &Ctx, container: &gtk::Box) {
    while let Some(child) = container.first_child() {
        container.remove(&child);
    }

    let header = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    header.set_hexpand(true);
    let title = heading(&tr("Teklifler"));
    title.set_hexpand(true);
    header.append(&title);
    let add = Button::from_icon_name("list-add-symbolic");
    add.add_css_class("suggested-action");
    add.add_css_class("flat");
    add.set_tooltip_text(Some(&tr("Yeni teklif")));
    let ctx_add = Rc::clone(ctx);
    let container_add = container.clone();
    add.connect_clicked(move |_| open_editor(&ctx_add, &container_add, None));
    header.append(&add);
    container.append(&header);

    let quotes = match ctx.store.borrow().list_quotes() {
        Ok(q) => q,
        Err(e) => {
            ctx.toast(&trf("Teklifler okunamadı: {e}", &[("e", &e.to_string())]));
            Vec::new()
        }
    };

    if quotes.is_empty() {
        container.append(&status_page(
            &tr("Henüz teklif yok"),
            &tr(
                "İçe Aktar sayfasından bir baskı kaydedin, ardından yukarıdaki + düğmesiyle iskonto girerek teklif oluşturun.",
            ),
            "document-send-symbolic",
        ));
        return;
    }

    let list = boxed_list();
    for quote in &quotes {
        list.append(&row_for(ctx, container, quote));
    }
    container.append(&list);
}

fn row_for(ctx: &Ctx, container: &gtk::Box, quote: &Quote) -> ActionRow {
    let currency = ctx.settings.borrow().currency.clone();
    let price = quote
        .calculation
        .get("final_price")
        .map(|v| format!("{v:.2} {currency}"))
        .unwrap_or_else(|| "—".into());
    let discount = format!("%{:.1}", quote.discount_rate);
    let subtitle = match quote.customer.as_deref().filter(|c| !c.is_empty()) {
        Some(customer) => trf(
            "{customer} · {price} · {discount} iskonto",
            &[("customer", customer), ("price", &price), ("discount", &discount)],
        ),
        None => trf(
            "{price} · {discount} iskonto",
            &[("price", &price), ("discount", &discount)],
        ),
    };

    let row = ActionRow::builder()
        .title(quote.title.as_str())
        .subtitle(subtitle)
        .activatable(true)
        .build();

    {
        let quote = quote.clone();
        let row_cb = row.clone();
        let currency = currency.clone();
        row.connect_activated(move |_| show_details(&row_cb, &quote, &currency));
    }

    let edit = Button::from_icon_name("document-edit-symbolic");
    edit.add_css_class("flat");
    edit.set_tooltip_text(Some(&tr("Teklifi düzenle")));
    edit.set_valign(gtk::Align::Center);
    let ctx_e = Rc::clone(ctx);
    let container_e = container.clone();
    let quote_e = quote.clone();
    edit.connect_clicked(move |_| open_editor(&ctx_e, &container_e, Some(quote_e.clone())));
    row.add_suffix(&edit);

    let delete = Button::from_icon_name("user-trash-symbolic");
    delete.add_css_class("flat");
    delete.set_tooltip_text(Some(&tr("Sil")));
    delete.set_valign(gtk::Align::Center);
    let ctx_d = Rc::clone(ctx);
    let container_d = container.clone();
    let id = quote.id.unwrap_or_default();
    let title = quote.title.clone();
    delete.connect_clicked(move |_| confirm_delete(&ctx_d, &container_d, id, &title));
    row.add_suffix(&delete);

    row
}

/// Create (None) or edit (Some) a quote. Profit rate and discount are the
/// pricing inputs; everything else comes from the selected print or the
/// stored snapshot.
fn open_editor(ctx: &Ctx, container: &gtk::Box, existing: Option<Quote>) {
    let is_edit = existing.is_some();
    let prints: Vec<PrintRecord> = if is_edit {
        Vec::new()
    } else {
        match ctx.store.borrow().list_prints() {
            Ok(p) => p,
            Err(e) => {
                ctx.toast(&trf("Baskılar okunamadı: {e}", &[("e", &e.to_string())]));
                return;
            }
        }
    };
    if !is_edit && prints.is_empty() {
        ctx.toast(&tr("Önce İçe Aktar sayfasından bir baskı kaydedin"));
        return;
    }

    let title = EntryRow::builder()
        .title(tr("Teklif başlığı"))
        .text(
            existing
                .as_ref()
                .map(|q| q.title.as_str())
                .or_else(|| prints.first().map(|p| p.title.as_str()))
                .unwrap_or(""),
        )
        .build();
    let customer = EntryRow::builder()
        .title(tr("Müşteri (isteğe bağlı)"))
        .text(
            existing
                .as_ref()
                .and_then(|q| q.customer.as_deref())
                .unwrap_or(""),
        )
        .build();

    // Source print: selectable only when creating; edits keep the snapshot.
    let print_names: Vec<String> = prints
        .iter()
        .map(|p| {
            let when: String = p.created_at.chars().take(10).collect();
            if when.is_empty() {
                p.title.clone()
            } else {
                format!("{} — {when}", p.title)
            }
        })
        .collect();
    let print_name_refs: Vec<&str> = print_names.iter().map(String::as_str).collect();
    let print_combo = ComboRow::builder()
        .title(tr("Kaynak baskı"))
        .model(&StringList::new(&print_name_refs))
        .selected(0)
        .build();
    {
        let title = title.clone();
        let prints = prints.clone();
        print_combo.connect_selected_notify(move |row| {
            if let Some(p) = prints.get(row.selected() as usize) {
                title.set_text(&p.title);
            }
        });
    }

    // Profit rate: the settings value is the default, adjustable per quote.
    let profit_default = existing
        .as_ref()
        .and_then(|q| q.calculation.get("profit_rate"))
        .unwrap_or_else(|| ctx.settings.borrow().profit_rate);
    let profit = SpinRow::builder()
        .title(tr("Kâr oranı"))
        .subtitle(tr("Ayarlardaki varsayılan; bu teklif için değiştirilebilir (%)"))
        .adjustment(&gtk::Adjustment::new(profit_default, 0.0, 100.0, 1.0, 10.0, 0.0))
        .value(profit_default)
        .digits(1)
        .build();

    let discount = SpinRow::builder()
        .title(tr("İskonto"))
        .subtitle(tr("Teklif fiyatı bu oran kadar düşürülür (%)"))
        .adjustment(&gtk::Adjustment::new(
            existing.as_ref().map(|q| q.discount_rate).unwrap_or(0.0),
            0.0,
            100.0,
            1.0,
            5.0,
            0.0,
        ))
        .value(existing.as_ref().map(|q| q.discount_rate).unwrap_or(0.0))
        .digits(1)
        .build();

    let form = boxed_list();
    form.append(&title);
    form.append(&customer);
    if is_edit {
        let source = existing
            .as_ref()
            .and_then(|q| q.print_id)
            .map(|id| trf("#{id} numaralı baskı", &[("id", &id.to_string())]))
            .unwrap_or_else(|| tr("silinmiş baskı (anlık görüntü korunuyor)"));
        form.append(&info_row(&tr("Kaynak"), &source));
    } else {
        form.append(&print_combo);
    }
    form.append(&profit);
    form.append(&discount);

    let dialog = AlertDialog::builder()
        .heading(if is_edit {
            tr("Teklifi Düzenle")
        } else {
            tr("Yeni Teklif")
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

        let title_text = title.text().trim().to_string();
        if title_text.is_empty() {
            ctx.toast(&tr("Teklif başlığı boş olamaz"));
            return;
        }
        let customer_text = customer.text().trim().to_string();

        let (base, print_id) = match &existing {
            Some(q) => (q.calculation.clone(), q.print_id),
            None => {
                let Some(print) = prints.get(print_combo.selected() as usize) else {
                    ctx.toast(&tr("Bir baskı seçin"));
                    return;
                };
                (print.calculation.clone(), print.id)
            }
        };

        // The formula set owns the pricing math; the borrow ends here.
        let calculation = match calculate_quote(
            &base,
            profit.value(),
            discount.value(),
            &ctx.formulas.borrow(),
        ) {
            Ok(c) => c,
            Err(e) => {
                ctx.toast(&trf("Teklif hesaplanamadı: {e}", &[("e", &e.to_string())]));
                return;
            }
        };

        let quote = Quote {
            id: existing.as_ref().and_then(|q| q.id),
            title: title_text,
            customer: (!customer_text.is_empty()).then_some(customer_text),
            print_id,
            discount_rate: discount.value(),
            calculation,
            created_at: String::new(),
            updated_at: String::new(),
        };

        let result = if is_edit {
            ctx.store.borrow_mut().update_quote(&quote)
        } else {
            ctx.store.borrow_mut().save_quote(&quote).map(|_| ())
        };
        match result {
            Ok(()) => {
                ctx.toast(&if is_edit {
                    tr("Teklif güncellendi")
                } else {
                    tr("Teklif oluşturuldu")
                });
                render(&ctx, &container_for_cb);
            }
            Err(e) => ctx.toast(&trf("Kaydedilemedi: {e}", &[("e", &e.to_string())])),
        }
    });

    dialog.present(Some(container));
}

/// Read-only breakdown of the stored quote snapshot.
fn show_details(parent: &ActionRow, quote: &Quote, currency: &str) {
    let list = boxed_list();

    if let Some(customer) = quote.customer.as_deref().filter(|c| !c.is_empty()) {
        list.append(&info_row(&tr("Müşteri"), customer));
    }
    if let Some(profit) = quote.calculation.get("profit_rate") {
        list.append(&info_row(&tr("Kâr oranı"), &format!("%{profit:.1}")));
    }
    list.append(&info_row(
        &tr("İskonto"),
        &format!("%{:.1}", quote.discount_rate),
    ));
    let when: String = quote.created_at.chars().take(16).collect();
    if !when.is_empty() {
        list.append(&info_row(&tr("Oluşturuldu"), &when));
    }

    for entry in &quote.calculation.trace {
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
        .heading(quote.title.as_str())
        .extra_child(&scroll)
        .build();
    dialog.add_response("close", &tr("Kapat"));
    dialog.set_default_response(Some("close"));
    dialog.set_close_response("close");
    dialog.present(Some(parent));
}

/// Destructive action → confirmation dialog first (HIG).
fn confirm_delete(ctx: &Ctx, container: &gtk::Box, id: i64, title: &str) {
    let dialog = AlertDialog::builder()
        .heading(trf("“{title}” silinsin mi?", &[("title", title)]))
        .body(tr("Bu teklif kalıcı olarak silinir."))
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
        let result = ctx.store.borrow_mut().delete_quote(id);
        match result {
            Ok(()) => {
                ctx.toast(&tr("Teklif silindi"));
                render(&ctx, &container_for_cb);
            }
            Err(e) => ctx.toast(&trf("Silinemedi: {e}", &[("e", &e.to_string())])),
        }
    });

    dialog.present(Some(container));
}
