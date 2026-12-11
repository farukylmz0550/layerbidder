//! Import page: 3MF drag & drop / file chooser (parser is ready in
//! `layerledger_core::threemf`; UI flow lands in the next milestone).

use libadwaita::prelude::*;

use super::{status_page, Ctx};

pub fn build(_ctx: &Ctx) -> gtk::Widget {
    status_page(
        "İçe Aktar",
        ".3mf dosyası seçimi yakında burada olacak. Dosya adını \
         sürükleyip bırakabileceksiniz.",
        "document-open-symbolic",
    )
    .upcast::<gtk::Widget>()
}
