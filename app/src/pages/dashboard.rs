//! Dashboard: starting point with guidance (no stats yet — history page
//! will grow into it once the import flow lands).

use libadwaita::prelude::*;

use super::{status_page, Ctx};

pub fn build(_ctx: &Ctx) -> gtk::Widget {
    status_page(
        "LayerLedger",
        "3D baskı maliyet hesabı ve üretim takibi. Başlamak için \
         sol menüden “İçe Aktar” sayfasını açın.",
        "accessories-calculator-symbolic",
    )
    .upcast::<gtk::Widget>()
}
