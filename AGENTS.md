# AGENTS.md — LayerLedger Geliştirme Talimatları

Bu dosya, bu depoda çalışan her ajan/oturum için geçerlidir.

## Proje Özeti

`layerledger`, 3D baskı maliyet hesabı ve üretim takibi için native GNOME
masaüstü uygulaması. Rust backend + GTK4/libadwaita UI. Tamamen offline,
kişisel kullanım. Hedef repo: `farukylmz0550/layerledger` (**private**).

## Temel Kurallar

1. **Her anlamlı değişiklikte commit at.** Küçük, açıklayıcı Türkçe veya
   İngilizce commit mesajları kullan. Derleme/test geçmeden commit atma
   (istisna: sadece dosya taşıma/İskelet).
2. **Çalışır durumu koru.** Her bileşenden sonra:
   ```sh
   cargo build --workspace && cargo test --workspace && cargo clippy --workspace
   ```
3. **Her dosyanın tek sorumluluğu olsun (SRP).** UI, iş mantığı, veri
   erişimi, konfigürasyon ve dosya işleme ayrı katmanlarda.
4. **`core` crate'i GTK'den bağımlı olmamalı.** Bağımlılık yönü:
   `app → db, report, core`. Döngüsel bağımlılık yasak.
5. **Formüller koda sabitlenmez.** Tüm hesaplama mantığı
   `formulas/default.toml` üzerinden `evalexpr` ile değerlendirilir.
   Shell/kod çalıştırma yok — sadece aritmetik ifadeler.
6. **Hata mesajları insan-okunur olmalı.** `core` hata ve uyarı mesajları
   İngilizcedir; arayüz metinleri seçilen dilde gösterilir. `db`, `app` ve
   CLI mesajları şimdilik Türkçedir.

## Mimari

```
layerledger/
├── Cargo.toml             # workspace
├── crates/
│   ├── core/              # GTK'siz: model, threemf, formula, calc
│   ├── db/                # SQLite (rusqlite, bundled) + migration + store
│   └── report/            # PDF / XLSX
├── app/                   # GTK4 + libadwaita (bin: layerledger)
├── data/                  # .desktop, gresource, geçici ikon
├── formulas/default.toml  # gömülü varsayılan formüller
└── docs/                  # formül ve 3MF dokümanı, kararlar
```

## GNOME HIG Zorunlulukları

- **Navigasyon:** ≤5 eşdeğer sayfa → `AdwViewSwitcher`; >5 sayfa →
  sidebar (`AdwNavigationSplitView`). Alt sayfalarda geri butonu sol üstte
  (`AdwNavigationView`). Hiyerarşi max 1 seviye.
- **Listeler:** küçük/statik → boxed list (`AdwActionRow`, `AdwComboRow`,
  `AdwSpinRow`, `AdwEntryRow`); büyük/dinamik → `GtkListView`.
  Link satırı sonunda `go-next-symbolic`.
- **Geri bildirim:** yıkıcı işlem → önce toast ile geri al, yoksa
  `AdwAlertDialog` (iptal solda, somut fiil etiketi). Basit hata → toast.
  Boş liste → `AdwStatusPage`.
- **Tema:** varsayılan açık; `AdwStyleManager` ile sistemi izle;
  ayarlarda 3 seçenek (Açık/Koyu/Sistemi izle).
- **Tipografi:** Adwaita Sans; `body`, `heading`, `caption`, `title-*`
  sınıfları; font kodu/boyutu sabitlenmez; italik ve ALL CAPS yok.
  Birimlerde ince boşluk (`32 GB`), `×`, `…`, “ ”.
- **Adaptif:** min 1024×600; geniş pencerede içerik `AdwClamp` ile
  max genişlikte; header bar'da az kontrol + tooltip + sürükleme boşluğu.
- **Erişilebilirlik:** tüm kontroller odaklanabilir; high-contrast testi;
  renk tek başına anlam taşımasın.
- **Çok dillilik:** arayüz metinleri `tr()`/`trf()` ile yazılır ve
  `app/i18n/*.toml` kataloglarına (tüm dillere) eklenir; yeni dil için
  `docs/i18n.md` adımlarını izle.

## Veri & Dosya Yolları

- Veritabanı: `~/.local/share/layer-ledger/layerledger.db`
  (WAL, `foreign_keys=ON`, numaralı migration'lar transaction içinde)
- Formüller: `~/.config/layer-ledger/formulas.toml`
  (yoksa gömülü `formulas/default.toml` kullanılır)
- Yedek: ZIP içinde DB + formüller + ayarlar (manifest + sürüm)

## Test Öncelikleri

1. Doğru hesaplama (bilinen sayılarla)
2. 3MF parsing (fixture'lar: Bambu/Orca, PrusaSlicer, Cura)
3. Formül doğrulama (bilinmeyen değişken, döngü, sözdizimi)
4. Migration idempotentliği

## Kapsam Dışı (Yapma)

İşletme muhasebesi, vergi, ERP, tam envanter, marketplace, bulut servisi,
zorunlu dış API, web UI, Electron, Docker zorunluluğu.
Yeni büyük özellik eklemeden önce önce tartış.
