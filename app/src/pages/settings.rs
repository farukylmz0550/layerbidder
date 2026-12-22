//! Settings: language, currency, electricity price, theme and formula
//! file management. Every change persists immediately (SQLite) — the
//! user's choices stay across restarts.

use std::rc::Rc;

use gtk::{Button, StringList};
use layerbidder_core::model::ThemePreference;
use libadwaita::prelude::*;
use libadwaita::{
    ActionRow, AlertDialog, Banner, ComboRow, EntryRow, PreferencesGroup, ResponseAppearance,
    SpinRow,
};

use crate::i18n::{self, tr, trf};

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
            .title(trf(
                "Formül dosyası okunamadı, varsayılanlar kullanılıyor — {err}",
                &[("err", &err)],
            ))
            .button_label(tr("Kapat"))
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
        .title(tr("Genel"))
        .description(tr(
            "Dil, para birimi, elektrik fiyatı, fire ve kâr oranı tüm hesaplarda kullanılır.",
        ))
        .build();

    // Language: applies on the next start (the UI is built once).
    let current_language = ctx.settings.borrow().language.clone();
    let language_names: Vec<&str> = i18n::LANGUAGES.iter().map(|l| l.name).collect();
    let language = ComboRow::builder()
        .title(tr("Dil"))
        .subtitle(tr("Arayüz dili; değişiklik yeniden başlatınca uygulanır"))
        .model(&StringList::new(&language_names))
        .selected(
            i18n::LANGUAGES
                .iter()
                .position(|l| l.code == current_language)
                .unwrap_or(0) as u32,
        )
        .build();
    {
        let ctx = Rc::clone(ctx);
        language.connect_selected_notify(move |row| {
            let idx = row.selected() as usize;
            if let Some(lang) = i18n::LANGUAGES.get(idx) {
                ctx.settings.borrow_mut().language = lang.code.to_string();
                ctx.persist();
                ctx.toast(&tr("Dil değişikliği yeniden başlatınca uygulanır"));
            }
        });
    }
    general.add(&language);

    // Currency: a fixed list, never free text (user request).
    let current = ctx.settings.borrow().currency.clone();
    let selected = CURRENCIES
        .iter()
        .position(|c| *c == current)
        .unwrap_or(0) as u32;
    let currency = ComboRow::builder()
        .title(tr("Para birimi"))
        .subtitle(tr("Tüm maliyetler bu birimle gösterilir"))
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
        .title(tr("Elektrik fiyatı"))
        .subtitle(tr("kWh başına — tüm baskı hesaplarında kullanılır"))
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

    let waste = SpinRow::builder()
        .title(tr("Fire oranı"))
        .subtitle(tr("Malzeme maliyetine eklenecek fire payı (%)"))
        .adjustment(&gtk::Adjustment::new(
            ctx.settings.borrow().waste_rate,
            0.0,
            100.0,
            0.5,
            5.0,
            0.0,
        ))
        .value(ctx.settings.borrow().waste_rate)
        .digits(1)
        .build();
    {
        let ctx = Rc::clone(ctx);
        waste.connect_value_notify(move |row| {
            ctx.settings.borrow_mut().waste_rate = row.value();
            ctx.persist();
        });
    }
    general.add(&waste);

    let profit = SpinRow::builder()
        .title(tr("Kâr oranı"))
        .subtitle(tr("Toplam maliyetin üzerine eklenecek kâr (%)"))
        .adjustment(&gtk::Adjustment::new(
            ctx.settings.borrow().profit_rate,
            0.0,
            100.0,
            1.0,
            10.0,
            0.0,
        ))
        .value(ctx.settings.borrow().profit_rate)
        .digits(1)
        .build();
    {
        let ctx = Rc::clone(ctx);
        profit.connect_value_notify(move |row| {
            ctx.settings.borrow_mut().profit_rate = row.value();
            ctx.persist();
        });
    }
    general.add(&profit);

    let theme_options = [tr("Açık"), tr("Koyu"), tr("Sistemi izle")];
    let theme_refs: Vec<&str> = theme_options.iter().map(String::as_str).collect();
    let theme = ComboRow::builder()
        .title(tr("Tema"))
        .subtitle(tr("Sistemi izle seçiliyken masaüstünüzün ayarını takip eder"))
        .model(&StringList::new(&theme_refs))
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
        .title(tr("Şirket Bilgileri"))
        .description(tr(
            "Raporlarda ve yazdırılan belgelerde gösterilir; bir kez girilir, kalıcı olarak saklanır.",
        ))
        .build();

    let company_fields: [(&str, u8); 5] = [
        ("Şirket adı", 0),
        ("Adres", 1),
        ("Vergi dairesi / no", 2),
        ("Telefon", 3),
        ("E-posta", 4),
    ];

    for (title, field) in company_fields {
        let row = EntryRow::builder()
            .title(tr(title))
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
        .title(tr("Formüller"))
        .description(tr(
            "Hesaplama mantığı TOML dosyasından yönetilir; değiştirince yeniden derlenmez.",
        ))
        .build();

    let source = ActionRow::builder()
        .title(tr("Aktif formül dosyası"))
        .subtitle(ctx.formula_source.borrow().as_str())
        .activatable(false)
        .build();
    let reload = Button::from_icon_name("view-refresh-symbolic");
    reload.add_css_class("flat");
    reload.set_tooltip_text(Some(&tr("Formülleri yeniden yükle")));
    reload.set_valign(gtk::Align::Center);
    {
        let ctx = Rc::clone(ctx);
        let source = source.clone();
        reload.connect_clicked(move |_| {
            ctx.reload_formulas();
            source.set_subtitle(ctx.formula_source.borrow().as_str());
            match ctx.formula_error.borrow().as_ref() {
                Some(e) => ctx.toast(&trf("Formül hatası: {e}", &[("e", e)])),
                None => ctx.toast(&tr("Formüller yüklendi")),
            }
        });
    }
    source.add_suffix(&reload);
    formulas.add(&source);

    // Pick an external formula TOML (persisted in settings.formula_path;
    // reload chain: chosen file → config default → embedded).
    let pick_row = ActionRow::builder()
        .title(tr("Formül dosyası seç"))
        .subtitle(tr("Harici bir .toml dosyasını aktif formül kaynağı yap"))
        .activatable(true)
        .build();
    let pick_btn = Button::from_icon_name("document-open-symbolic");
    pick_btn.add_css_class("flat");
    pick_btn.set_tooltip_text(Some(&tr("Dosya seç")));
    pick_btn.set_valign(gtk::Align::Center);
    {
        let ctx = Rc::clone(ctx);
        let page_for_cb = page.clone();
        let source_for_cb = source.clone();
        pick_btn.connect_clicked(move |_| pick_formula_file(&ctx, &page_for_cb, &source_for_cb));
    }
    pick_row.add_suffix(&pick_btn);
    formulas.add(&pick_row);

    let restore = ActionRow::builder()
        .title(tr("Varsayılan formüllere dön"))
        .subtitle(tr("Özel formül dosyanız kaldırılır"))
        .activatable(true)
        .build();
    let undo = Button::from_icon_name("edit-undo-symbolic");
    undo.add_css_class("flat");
    undo.set_tooltip_text(Some(&tr("Geri yükle")));
    undo.set_valign(gtk::Align::Center);
    {
        let ctx = Rc::clone(ctx);
        let restore_row = restore.clone();
        undo.connect_clicked(move |_| confirm_restore(&ctx, &restore_row));
    }
    restore.add_suffix(&undo);
    formulas.add(&restore);
    page.append(&formulas);

    // ---- Backup -------------------------------------------------------
    let backup_group = PreferencesGroup::builder()
        .title(tr("Yedekleme"))
        .description(tr(
            "Yedek ZIP’i veritabanını, aktif formül dosyasını ve içindeki ayarları (sürüm manifest’iyle birlikte) kapsar.",
        ))
        .build();

    let backup_row = ActionRow::builder()
        .title(tr("Yedek oluştur"))
        .subtitle(tr("Veritabanı + formüller + ayarlar ZIP dosyasına yazılır"))
        .activatable(true)
        .build();
    let backup_btn = Button::from_icon_name("document-save-symbolic");
    backup_btn.add_css_class("flat");
    backup_btn.set_tooltip_text(Some(&tr("Yedek oluştur")));
    backup_btn.set_valign(gtk::Align::Center);
    {
        let ctx = Rc::clone(ctx);
        let page_for_cb = page.clone();
        backup_btn.connect_clicked(move |_| create_backup_dialog(&ctx, &page_for_cb));
    }
    backup_row.add_suffix(&backup_btn);
    backup_group.add(&backup_row);

    let restore_row = ActionRow::builder()
        .title(tr("Yedekten geri yükle"))
        .subtitle(tr("Mevcut veriler yedektekiyle değiştirilir — önce onay alınır"))
        .activatable(true)
        .build();
    let restore_btn = Button::from_icon_name("document-open-symbolic");
    restore_btn.add_css_class("flat");
    restore_btn.set_tooltip_text(Some(&tr("Yedekten geri yükle")));
    restore_btn.set_valign(gtk::Align::Center);
    {
        let ctx = Rc::clone(ctx);
        let page_for_cb = page.clone();
        let source_for_cb = source.clone();
        restore_btn
            .connect_clicked(move |_| restore_backup_dialog(&ctx, &page_for_cb, &source_for_cb));
    }
    restore_row.add_suffix(&restore_btn);
    backup_group.add(&restore_row);
    page.append(&backup_group);

    scrolled_clamp(&page).upcast::<gtk::Widget>()
}

/// Choose an external formula TOML → persist as override → reload.
fn pick_formula_file(ctx: &Ctx, page: &gtk::Box, source_row: &ActionRow) {
    let dialog = gtk::FileDialog::new();
    dialog.set_title(&tr("Formül dosyası seç"));

    let filter = gtk::FileFilter::new();
    filter.set_name(Some(&tr("TOML dosyaları")));
    filter.add_pattern("*.toml");
    filter.add_pattern("*.TOML");
    let any = gtk::FileFilter::new();
    any.set_name(Some(&tr("Tüm dosyalar")));
    any.add_pattern("*");
    let filters = gtk::gio::ListStore::new::<gtk::FileFilter>();
    filters.append(&filter);
    filters.append(&any);
    dialog.set_filters(Some(&filters));
    dialog.set_default_filter(Some(&filter));

    let parent = page
        .root()
        .and_then(|root| root.downcast::<gtk::Window>().ok());
    let ctx = Rc::clone(ctx);
    let source_row = source_row.clone();
    let callback = move |result: Result<gtk::gio::File, gtk::glib::Error>| {
        let file = match result {
            Ok(f) => f,
            Err(e) => {
                ctx.toast(&trf("Dosya açılamadı: {e}", &[("e", &e.to_string())]));
                return;
            }
        };
        let Some(path) = file.path() else {
            ctx.toast(&tr("Dosya yolu alınamadı"));
            return;
        };
        ctx.settings.borrow_mut().formula_path =
            Some(path.to_string_lossy().into_owned());
        ctx.persist();
        ctx.reload_formulas();
        source_row.set_subtitle(ctx.formula_source.borrow().as_str());
        match ctx.formula_error.borrow().as_ref() {
            Some(e) => ctx.toast(&trf("Formül hatası: {e}", &[("e", e)])),
            None => ctx.toast(&tr("Formül dosyası etkinleştirildi")),
        }
    };
    match parent {
        Some(win) => dialog.open(Some(&win), None::<&gtk::gio::Cancellable>, callback),
        None => dialog.open(None::<&gtk::Window>, None::<&gtk::gio::Cancellable>, callback),
    }
}

/// Save-dialog → create a backup ZIP at the chosen location.
fn create_backup_dialog(ctx: &Ctx, page: &gtk::Box) {
    let dialog = gtk::FileDialog::new();
    dialog.set_title(&tr("Yedek oluştur"));
    dialog.set_initial_name(Some("layerbidder-yedek.zip"));

    let filter = gtk::FileFilter::new();
    filter.set_name(Some(&tr("ZIP arşivi")));
    filter.add_pattern("*.zip");
    filter.add_pattern("*.ZIP");
    let filters = gtk::gio::ListStore::new::<gtk::FileFilter>();
    filters.append(&filter);
    dialog.set_filters(Some(&filters));
    dialog.set_default_filter(Some(&filter));

    let parent = page
        .root()
        .and_then(|root| root.downcast::<gtk::Window>().ok());
    let ctx = Rc::clone(ctx);
    let callback = move |result: Result<gtk::gio::File, gtk::glib::Error>| {
        let file = match result {
            Ok(f) => f,
            Err(e) => {
                ctx.toast(&trf(
                    "İptal edildi veya açılamadı: {e}",
                    &[("e", &e.to_string())],
                ));
                return;
            }
        };
        let Some(path) = file.path() else {
            ctx.toast(&tr("Dosya yolu alınamadı"));
            return;
        };
        match ctx.create_backup(&path) {
            Ok(msg) => ctx.toast(&msg),
            Err(e) => ctx.toast(&trf("Yedek oluşturulamadı: {e}", &[("e", &e)])),
        }
    };
    match parent {
        Some(win) => dialog.save(Some(&win), None::<&gtk::gio::Cancellable>, callback),
        None => dialog.save(None::<&gtk::Window>, None::<&gtk::gio::Cancellable>, callback),
    }
}

/// Open-dialog → confirm (destructive) → restore over current data.
fn restore_backup_dialog(ctx: &Ctx, page: &gtk::Box, source_row: &ActionRow) {
    let dialog = gtk::FileDialog::new();
    dialog.set_title(&tr("Yedekten geri yükle"));

    let filter = gtk::FileFilter::new();
    filter.set_name(Some(&tr("ZIP arşivi")));
    filter.add_pattern("*.zip");
    filter.add_pattern("*.ZIP");
    let any = gtk::FileFilter::new();
    any.set_name(Some(&tr("Tüm dosyalar")));
    any.add_pattern("*");
    let filters = gtk::gio::ListStore::new::<gtk::FileFilter>();
    filters.append(&filter);
    filters.append(&any);
    dialog.set_filters(Some(&filters));
    dialog.set_default_filter(Some(&filter));

    let parent = page
        .root()
        .and_then(|root| root.downcast::<gtk::Window>().ok());
    let ctx = Rc::clone(ctx);
    let page_for_cb = page.clone();
    let source_for_cb = source_row.clone();
    let callback = move |result: Result<gtk::gio::File, gtk::glib::Error>| {
        let file = match result {
            Ok(f) => f,
            Err(e) => {
                ctx.toast(&trf("Dosya açılamadı: {e}", &[("e", &e.to_string())]));
                return;
            }
        };
        let Some(path) = file.path() else {
            ctx.toast(&tr("Dosya yolu alınamadı"));
            return;
        };
        confirm_restore_backup(&ctx, &page_for_cb, &source_for_cb, path);
    };
    match parent {
        Some(win) => dialog.open(Some(&win), None::<&gtk::gio::Cancellable>, callback),
        None => dialog.open(None::<&gtk::Window>, None::<&gtk::gio::Cancellable>, callback),
    }
}

/// Destructive confirmation before overwriting live data (HIG).
fn confirm_restore_backup(
    ctx: &Ctx,
    page: &gtk::Box,
    source_row: &ActionRow,
    zip_path: std::path::PathBuf,
) {
    let dialog = AlertDialog::builder()
        .heading(tr("Yedek geri yüklensin mi?"))
        .body(tr(
            "Mevcut veritabanı ve formül dosyası yedektekiyle değiştirilir. Bu işlem geri alınamaz.",
        ))
        .build();

    dialog.add_response("cancel", &tr("Vazgeç"));
    dialog.add_response("restore", &tr("Geri Yükle"));
    dialog.set_response_appearance("restore", ResponseAppearance::Destructive);
    dialog.set_default_response(Some("cancel"));
    dialog.set_close_response("cancel");

    let ctx = Rc::clone(ctx);
    let source_for_cb = source_row.clone();
    dialog.connect_response(None, move |_, response| {
        if response != "restore" {
            return;
        }
        match ctx.restore_backup(&zip_path) {
            Ok(()) => {
                source_for_cb.set_subtitle(ctx.formula_source.borrow().as_str());
                ctx.toast(&tr("Yedek geri yüklendi"));
            }
            Err(e) => ctx.toast(&trf("Geri yüklenemedi: {e}", &[("e", &e)])),
        }
    });
    dialog.present(Some(page));
}

/// Restoring defaults replaces the custom file → confirm first (HIG).
fn confirm_restore(ctx: &Ctx, restore_row: &ActionRow) {
    let dialog = AlertDialog::builder()
        .heading(tr("Varsayılan formüllere dönülsün mü?"))
        .body(tr(
            "Özel formül dosyanız silinir ve uygulama varsayılan hesaplama mantığına geri döner.",
        ))
        .build();

    dialog.add_response("cancel", &tr("Vazgeç"));
    dialog.add_response("restore", &tr("Geri Yükle"));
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
                ctx.toast(&tr("Varsayılan formüller geri yüklendi"));
            }
            Err(e) => ctx.toast(&trf("Geri yüklenemedi: {e}", &[("e", &e)])),
        }
    });

    dialog.present(Some(restore_row));
}
