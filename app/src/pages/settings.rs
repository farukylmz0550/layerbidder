//! Settings: currency, electricity price, theme and formula file
//! management. Every change persists immediately (SQLite) — the user's
//! choices stay across restarts.

use std::rc::Rc;

use gtk::{Button, StringList};
use layerledger_core::model::ThemePreference;
use libadwaita::prelude::*;
use libadwaita::{
    ActionRow, AlertDialog, Banner, ComboRow, EntryRow, PreferencesGroup, ResponseAppearance,
    SpinRow,
};

use super::{scrolled_clamp, Ctx};

/// Popular currencies — the user picks from this list (no free text).
/// Order matters: TRY (default) first, then common alternatives.
const CURRENCIES: &[&str] = &[
    "TRY", "USD", "EUR", "GBP", "JPY", "CHF", "CAD", "AUD", "CNY", "RUB", "UAH", "PLN", "SEK",
    "NOK", "DKK", "CZK", "HUF", "RON", "BGN", "HRK", "KZT", "AED", "SAR", "ILS", "INR", "KRW",
];

pub fn build(ctx: &Ctx) -> gtk::Widget {
    let page = gtk::Box::new(gtk::Orientation::Vertical, 24);
    page.set_margin_top(24);
    page.set_margin_bottom(24);
    page.set_margin_start(24);
    page.set_margin_end(24);

    // Broken formula file → warn at the top (defaults are active).
    if let Some(err) = ctx.formula_error.borrow().clone() {
        let banner = Banner::builder()
            .title(format!("Formül dosyası okunamadı, varsayılanlar kullanılıyor — {err}"))
            .button_label("Kapat")
            .build();
        let banner_weak = banner.downgrade();
        banner.connect_button_clicked(move |_| {
            if let Some(b) = banner_weak.upgrade() {
                b.set_revealed(false);
            }
        });
        page.append(&banner);
    }

    // ---- General -----------------------------------------------------
    let general = PreferencesGroup::builder()
        .title("Genel")
        .description("Para birimi ve elektrik fiyatı tüm hesaplarda kullanılır.")
        .build();

    // Currency: a fixed list, never free text (user request).
    let current = ctx.settings.borrow().currency.clone();
    let selected = CURRENCIES
        .iter()
        .position(|c| *c == current)
        .unwrap_or(0) as u32;
    let currency = ComboRow::builder()
        .title("Para birimi")
        .subtitle("Tüm maliyetler bu birimle gösterilir")
        .model(&StringList::new(CURRENCIES))
        .selected(selected)
        .build();
    {
        let ctx = Rc::clone(ctx);
        currency.connect_selected_notify(move |row| {
            let idx = row.selected() as usize;
            if let Some(code) = CURRENCIES.get(idx) {
                ctx.settings.borrow_mut().currency = (*code).to_string();
                ctx.persist();
            }
        });
    }
    general.add(&currency);

    let electricity = SpinRow::builder()
        .title("Elektrik fiyatı")
        .subtitle("kWh başına — tüm baskı hesaplarında kullanılır")
        .adjustment(&gtk::Adjustment::new(
            ctx.settings.borrow().electricity_price,
            0.0,
            100.0,
            0.1,
            1.0,
            0.0,
        ))
        .value(ctx.settings.borrow().electricity_price)
        .digits(2)
        .build();
    {
        let ctx = Rc::clone(ctx);
        electricity.connect_value_notify(move |row| {
            ctx.settings.borrow_mut().electricity_price = row.value();
            ctx.persist();
        });
    }
    general.add(&electricity);

    let theme = ComboRow::builder()
        .title("Tema")
        .subtitle("Sistemi izle seçiliyken masaüstünüzün ayarını takip eder")
        .model(&StringList::new(&["Açık", "Koyu", "Sistemi izle"]))
        .selected(match ctx.settings.borrow().theme {
            ThemePreference::Light => 0,
            ThemePreference::Dark => 1,
            ThemePreference::System => 2,
        })
        .build();
    {
        let ctx = Rc::clone(ctx);
        theme.connect_selected_notify(move |row| {
            let next = match row.selected() {
                0 => ThemePreference::Light,
                1 => ThemePreference::Dark,
                _ => ThemePreference::System,
            };
            ctx.settings.borrow_mut().theme = next;
            ctx.persist();
        });
    }
    general.add(&theme);
    page.append(&general);

    // ---- Company info (edited once, persisted forever) ----------------
    let company = PreferencesGroup::builder()
        .title("Şirket Bilgileri")
        .description("Raporlarda ve yazdırılan belgelerde gösterilir; bir kez girilir, kalıcı olarak saklanır.")
        .build();

    let company_fields: [(&str, &str, u8); 5] = [
        ("Şirket adı", "Örn. Ahşap Atölye", 0),
        ("Adres", "Mahalle, cadde, no, ilçe/il", 1),
        ("Vergi dairesi / no", "Örn. Kadıköy / 1234567890", 2),
        ("Telefon", "Örn. 0555 555 55 55", 3),
        ("E-posta", "Örn. info@ornek.com", 4),
    ];

    for (title, _placeholder, field) in company_fields {
        let row = EntryRow::builder()
            .title(title)
            .text(ctx.settings.borrow().company_field(field))
            .build();
        {
            let ctx = Rc::clone(ctx);
            row.connect_changed(move |r| {
                ctx.settings.borrow_mut().set_company_field(field, r.text().to_string());
                ctx.persist();
            });
        }
        company.add(&row);
    }
    page.append(&company);

    // ---- Formulas ----------------------------------------------------
    let formulas = PreferencesGroup::builder()
        .title("Formüller")
        .description("Hesaplama mantığı TOML dosyasından yönetilir; değiştirince yeniden derlenmez.")
        .build();

    let source = ActionRow::builder()
        .title("Aktif formül dosyası")
        .subtitle(ctx.formula_source.borrow().as_str())
        .activatable(false)
        .build();
    let reload = Button::from_icon_name("view-refresh-symbolic");
    reload.add_css_class("flat");
    reload.set_tooltip_text(Some("Formülleri yeniden yükle"));
    reload.set_valign(gtk::Align::Center);
    {
        let ctx = Rc::clone(ctx);
        let source = source.clone();
        reload.connect_clicked(move |_| {
            ctx.reload_formulas();
            source.set_subtitle(ctx.formula_source.borrow().as_str());
            match ctx.formula_error.borrow().as_ref() {
                Some(e) => ctx.toast(&format!("Formül hatası: {e}")),
                None => ctx.toast("Formüller yüklendi"),
            }
        });
    }
    source.add_suffix(&reload);
    formulas.add(&source);

    let restore = ActionRow::builder()
        .title("Varsayılan formüllere dön")
        .subtitle("Özel formül dosyanız kaldırılır")
        .activatable(true)
        .build();
    let undo = Button::from_icon_name("edit-undo-symbolic");
    undo.add_css_class("flat");
    undo.set_tooltip_text(Some("Geri yükle"));
    undo.set_valign(gtk::Align::Center);
    {
        let ctx = Rc::clone(ctx);
        let restore_row = restore.clone();
        undo.connect_clicked(move |_| confirm_restore(&ctx, &restore_row));
    }
    restore.add_suffix(&undo);
    formulas.add(&restore);
    page.append(&formulas);

    scrolled_clamp(&page).upcast::<gtk::Widget>()
}

/// Restoring defaults replaces the custom file → confirm first (HIG).
fn confirm_restore(ctx: &Ctx, restore_row: &ActionRow) {
    let dialog = AlertDialog::builder()
        .heading("Varsayılan formüllere dönülsün mü?")
        .body("Özel formül dosyanız silinir ve uygulama varsayılan \
               hesaplama mantığına geri döner.")
        .build();

    dialog.add_response("cancel", "Vazgeç");
    dialog.add_response("restore", "Geri Yükle");
    dialog.set_response_appearance("restore", ResponseAppearance::Suggested);
    dialog.set_default_response(Some("cancel"));
    dialog.set_close_response("cancel");

    let ctx = Rc::clone(ctx);
    let restore_row_for_cb = restore_row.clone();
    dialog.connect_response(None, move |_, response| {
        if response != "restore" {
            return;
        }
        match ctx.restore_default_formulas() {
            Ok(()) => {
                restore_row_for_cb.set_subtitle(ctx.formula_source.borrow().as_str());
                ctx.toast("Varsayılan formüller geri yüklendi");
            }
            Err(e) => ctx.toast(&format!("Geri yüklenemedi: {e}")),
        }
    });

    dialog.present(Some(restore_row));
}
