//! Import page: pick or drop a `.3mf` file, preview what the slicer
//! stored in it, then save a calculated print record to the database.
//!
//! Layout rules (user request): wide, uncrammed text — no narrow clamp,
//! no scrolling. The whole page is the drop target; a card visualizes
//! the drop zone and holds the file chooser button.

use std::path::PathBuf;
use std::rc::Rc;

use gtk::{gio, glib};
use layerledger_core::calc::{self, CalculationInput};
use layerledger_core::model::{PrintFilamentUsage, PrintRecord};
use layerledger_core::threemf::{self, ExtractedMetadata};
use libadwaita::prelude::*;
use libadwaita::{AlertDialog, ResponseAppearance};

use super::Ctx;

pub fn build(ctx: &Ctx) -> gtk::Widget {
    // Full-width page, vertically centered, never scrollable.
    let page = gtk::Box::new(gtk::Orientation::Vertical, 24);
    page.set_hexpand(true);
    page.set_vexpand(true);
    page.set_halign(gtk::Align::Fill);
    page.set_valign(gtk::Align::Center);
    page.set_margin_top(48);
    page.set_margin_bottom(48);
    page.set_margin_start(48);
    page.set_margin_end(48);

    let icon = gtk::Image::from_icon_name("document-open-symbolic");
    icon.set_pixel_size(96);
    icon.set_halign(gtk::Align::Center);
    page.append(&icon);

    let title = gtk::Label::new(Some("3MF Dosyası İçe Aktar"));
    title.add_css_class("title-1");
    title.set_halign(gtk::Align::Center);
    page.append(&title);

    // One wide paragraph — spans the page, wraps only at the edge.
    let desc = gtk::Label::new(Some(
        "Bir .3mf dosyasını bu alana sürükleyip bırakın ya da aşağıdaki düğmeyle \
         seçin. Kesici programın yazdığı süre ve filament bilgileri otomatik \
         okunur; önizlemede görüp onayladığınızda Baskı Geçmişi’ne kaydedilir \
         ve Panel’de özet olarak görünür.",
    ));
    desc.set_wrap(true);
    desc.set_halign(gtk::Align::Fill);
    desc.set_hexpand(true);
    desc.set_justify(gtk::Justification::Center);
    page.append(&desc);

    // Drop zone card (visual affordance for drag & drop).
    let card = gtk::Box::new(gtk::Orientation::Vertical, 16);
    card.add_css_class("card");
    card.set_halign(gtk::Align::Fill);
    card.set_hexpand(true);

    let inner = gtk::Box::new(gtk::Orientation::Vertical, 16);
    inner.set_halign(gtk::Align::Center);
    inner.set_margin_top(32);
    inner.set_margin_bottom(32);
    inner.set_margin_start(32);
    inner.set_margin_end(32);

    let hint = gtk::Label::new(Some("Dosyayı buraya sürükleyip bırakın"));
    hint.add_css_class("dim-label");
    inner.append(&hint);

    let pick = gtk::Button::new();
    pick.add_css_class("suggested-action");
    {
        let child = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        child.append(&gtk::Image::from_icon_name("document-open-symbolic"));
        child.append(&gtk::Label::new(Some("Dosya Seç…")));
        pick.set_child(Some(&child));
    }
    pick.set_tooltip_text(Some("Bilgisayarınızdan bir .3mf dosyası seçin"));
    {
        let ctx = Rc::clone(ctx);
        let page_for_cb = page.clone();
        pick.connect_clicked(move |_| pick_file(&ctx, &page_for_cb));
    }
    inner.append(&pick);
    card.append(&inner);
    page.append(&card);

    // Whole page accepts 3MF drops.
    let drop_target = gtk::DropTarget::new(
        gtk::gdk::FileList::static_type(),
        gtk::gdk::DragAction::COPY,
    );
    {
        let ctx = Rc::clone(ctx);
        let page_for_cb = page.clone();
        drop_target.connect_drop(move |_, value, _, _| {
            if let Ok(list) = value.get::<gtk::gdk::FileList>() {
                if let Some(path) = list.files().into_iter().find_map(|f| f.path()) {
                    show_preview(&ctx, &page_for_cb, path);
                }
            }
            true
        });
    }
    page.add_controller(drop_target);

    page.upcast::<gtk::Widget>()
}

/// Open the native file chooser filtered to `.3mf` files.
fn pick_file(ctx: &Ctx, page: &gtk::Box) {
    let dialog = gtk::FileDialog::new();
    dialog.set_title("3MF dosyası seç");

    let filter = gtk::FileFilter::new();
    filter.set_name(Some("3MF dosyaları"));
    filter.add_pattern("*.3mf");
    filter.add_pattern("*.3MF");
    let any = gtk::FileFilter::new();
    any.set_name(Some("Tüm dosyalar"));
    any.add_pattern("*");
    let filters = gio::ListStore::new::<gtk::FileFilter>();
    filters.append(&filter);
    filters.append(&any);
    dialog.set_filters(Some(&filters));
    dialog.set_default_filter(Some(&filter));

    let parent = page
        .root()
        .and_then(|root| root.downcast::<gtk::Window>().ok());
    let ctx = Rc::clone(ctx);
    let page_for_cb = page.clone();
    let callback = move |result: Result<gio::File, glib::Error>| match result {
        Ok(file) => {
            if let Some(path) = file.path() {
                show_preview(&ctx, &page_for_cb, path);
            } else {
                ctx.toast("Dosya yolu alınamadı");
            }
        }
        Err(e) => ctx.toast(&format!("Dosya açılamadı: {e}")),
    };
    match parent {
        Some(win) => dialog.open(Some(&win), None::<&gio::Cancellable>, callback),
        None => dialog.open(None::<&gtk::Window>, None::<&gio::Cancellable>, callback),
    }
}

/// Parse the archive and show a preview dialog before anything is saved.
fn show_preview(ctx: &Ctx, page: &gtk::Box, path: PathBuf) {
    let meta = match threemf::parse_file(&path) {
        Ok(m) => m,
        Err(e) => {
            ctx.toast(&format!("3MF okunamadı: {e}"));
            return;
        }
    };

    let heading = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "3MF dosyası".to_string());

    let dialog = AlertDialog::builder()
        .heading(heading)
        .body(preview_body(&meta))
        .build();

    dialog.add_response("cancel", "Vazgeç");
    dialog.add_response("import", "İçe Aktar");
    dialog.set_response_appearance("import", ResponseAppearance::Suggested);
    dialog.set_default_response(Some("import"));
    dialog.set_close_response("cancel");

    let ctx = Rc::clone(ctx);
    dialog.connect_response(None, move |_, response| {
        if response == "import" {
            save_print(&ctx, &path, &meta);
        }
    });
    dialog.present(Some(page));
}

/// Human-readable summary of the extracted metadata (Turkish, HIG body).
fn preview_body(meta: &ExtractedMetadata) -> String {
    let mut lines = Vec::new();

    lines.push(format!(
        "Kesici: {}",
        meta.slicer.as_deref().unwrap_or("bilinmiyor")
    ));
    if let Some(printer) = &meta.printer {
        lines.push(format!("Yazıcı: {printer}"));
    }
    match meta.duration_hours {
        Some(h) => lines.push(format!("Tahmini süre: {h:.1} saat")),
        None => lines.push("Süre: dosyada yok (0 saat)".to_string()),
    }
    if !meta.sources.is_empty() {
        lines.push(format!("Okunan dosyalar: {}", meta.sources.join(", ")));
    }

    if meta.filaments.is_empty() {
        lines.push("Filament: dosyada tespit edilmedi".to_string());
    } else {
        let mut parts = Vec::new();
        for f in &meta.filaments {
            let name = f
                .material
                .clone()
                .or_else(|| f.color.clone())
                .unwrap_or_else(|| format!("Slot {}", f.slot));
            let weight = f.weight_g.unwrap_or(0.0);
            let mut usage = format!("{name}: {weight:.1} g");
            if let Some(length) = f.length_m {
                usage.push_str(&format!(" ({length:.1} m)"));
            }
            if let Some(purge) = f.purge_waste_g {
                usage.push_str(&format!(" (+{purge:.1} g fire)"));
            }
            parts.push(usage);
        }
        lines.push(format!("Filament: {}", parts.join(", ")));
    }

    if !meta.warnings.is_empty() {
        lines.push(String::new());
        lines.extend(meta.warnings.iter().cloned());
    }
    lines.join("\n")
}

/// Calculate with the current formulas and persist the print record.
fn save_print(ctx: &Ctx, path: &std::path::Path, meta: &ExtractedMetadata) {
    // Look up a printer to attribute the calculation to.
    let printers = match ctx.store.borrow().list_printers() {
        Ok(p) => p,
        Err(e) => {
            ctx.toast(&format!("Yazıcılar okunamadı: {e}"));
            return;
        }
    };
    let printer = match pick_printer(&printers, meta.printer.as_deref()) {
        Some(p) => p,
        None => {
            ctx.toast("Önce “Yazıcılar” sayfasından bir yazıcı ekleyin");
            return;
        }
    };

    // Known filament prices (matched by material name; unknown = 0).
    let known = ctx.store.borrow().list_filaments().unwrap_or_default();

    let mut usages: Vec<PrintFilamentUsage> = meta
        .filaments
        .iter()
        .map(|f| {
            let name = f
                .material
                .clone()
                .or_else(|| f.color.clone())
                .unwrap_or_else(|| format!("Slot {}", f.slot));
            let matched = known
                .iter()
                .find(|k| k.name.eq_ignore_ascii_case(&name))
                .or_else(|| known.iter().find(|k| k.material.eq_ignore_ascii_case(&name)));
            PrintFilamentUsage {
                filament_id: matched.and_then(|k| k.id),
                filament_name: matched.map(|k| k.name.clone()).unwrap_or(name),
                weight_g: f.weight_g.unwrap_or(0.0).max(0.0),
                purge_waste_g: f.purge_waste_g.unwrap_or(0.0).max(0.0),
                price_per_kg: matched.map(|k| k.price_per_kg).unwrap_or(0.0),
            }
        })
        .collect();

    // DB validation requires at least one filament row.
    if usages.is_empty() {
        usages.push(PrintFilamentUsage {
            filament_id: None,
            filament_name: "Bilinmiyor".to_string(),
            weight_g: 0.0,
            purge_waste_g: 0.0,
            price_per_kg: 0.0,
        });
    }

    let input = CalculationInput {
        printer: printer.clone(),
        duration_hours: meta.duration_hours.unwrap_or(0.0).max(0.0),
        electricity_price: ctx.settings.borrow().electricity_price,
        waste_rate: ctx.settings.borrow().waste_rate,
        profit_rate: ctx.settings.borrow().profit_rate,
        filaments: usages.clone(),
    };

    let calculation = match calc::calculate(&input, &ctx.formulas.borrow()) {
        Ok(r) => r,
        Err(e) => {
            ctx.toast(&format!("Hesaplama hatası: {e}"));
            return;
        }
    };

    let title = path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "İçe aktarılan baskı".to_string());

    let record = PrintRecord {
        id: None,
        title,
        printer_id: printer.id,
        batch_id: None,
        duration_hours: meta.duration_hours.map(|h| h.max(0.0)),
        source_3mf: Some(path.to_string_lossy().into_owned()),
        notes: meta.slicer.clone(),
        filaments: usages,
        calculation,
        created_at: String::new(),
        updated_at: String::new(),
    };

    // Drop the mutable borrow before any later store access.
    let saved = ctx.store.borrow_mut().save_print(&record);
    match saved {
        Ok(_) => {
            let total = record.calculation.get("total_cost").unwrap_or(0.0);
            let currency = ctx.settings.borrow().currency.clone();
            ctx.toast(&format!(
                "İçe aktarıldı — toplam maliyet {total:.2} {currency}"
            ));
        }
        Err(e) => ctx.toast(&format!("Kaydedilemedi: {e}")),
    }
}

/// Prefer the printer the slicer named; otherwise the first saved one.
fn pick_printer<'a>(
    printers: &'a [layerledger_core::model::PrinterProfile],
    slicer_name: Option<&str>,
) -> Option<&'a layerledger_core::model::PrinterProfile> {
    slicer_name
        .and_then(|wanted| {
            printers
                .iter()
                .find(|p| p.name.eq_ignore_ascii_case(wanted))
        })
        .or_else(|| printers.first())
}
