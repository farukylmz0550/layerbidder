# Mimari

LayerLedger, Rust workspace'i + GTK4/libadwaita arayüzüdür. Tamamen
çevrimdışı çalışır; kişisel veriler kullanıcının kendi makinesinde kalır.

## Bağımlılık kuralı

```
app ──► db ──► core ◄── report
```

- `core` **GTK'den bağımsızdır**; hiçbir UI tipi içermez.
- `app`, `db`, `report` ve `core`'u kullanabilir.
- Döngüsel bağımlılık yoktur.

Bu sayede hesaplama, 3MF okuma ve formül mantığı GUI olmadan test
edilebilir ve CLI (`--import`, `--calc`, …) aynı kodu kullanır.

## Crate'ler

### `crates/core` (GTK'siz çekirdek)

| Modül | Sorumluluk |
| --- | --- |
| `model.rs` | Saf veri tipleri: `PrinterProfile`, `Filament`, `PrintFilamentUsage`, `PrintRecord`, `Quote`, `Batch`, `AppSettings`, `ThemePreference` |
| `threemf/` | ZIP/OPC arşivinden slicer metadata'sı çıkarma; adapter'lar |
| `formula/` | TOML formül sistemi: `parser` (doğrulama), `evaluator` (evalexpr), `schema` (değişken dokümantasyonu + gömülü varsayılanlar) |
| `calc/` | Maliyet motoru (`engine`), teklif fiyatlandırma (`quote`) ve açıklamalı sonuç (`trace`) |
| `backup.rs` | Sürümlü ZIP yedek/geri yükleme |
| `error.rs` | `CoreError` — Türkçe, insan-okunur mesajlar |

### `crates/db` (SQLite)

`rusqlite` (bundled SQLite). `Store` bağlantıyı sahiplenir; yazma
işlemleri `&mut self` alır ve transaction içinde çalışır.

- `migrations.rs` — numaralı, transaction içinde uygulanan, `schema_version`
  tablosunda kaydedilen migration'lar (idempotent).
- `store/printers.rs` — yazıcı CRUD.
- `store/filaments.rs` — filament CRUD.
- `store/prints.rs` — baskı kayıtları: kaydet, listele, getir, ara, sil.
- `store/quotes.rs` — teklifler: kaydet, güncelle, listele, getir, sil.
- `store.rs` — ayarlar (`settings` anahtar/değer) ve ortak yardımcılar.

Veritabanı ayarları `~/.local/share/layer-ledger/layerledger.db`'dir
(WAL, `foreign_keys=ON`, `busy_timeout=5000`).

Şema (özet):

- `printers` — ad (benzersiz), güç, alış fiyatı, ömür, amortisman oranı,
  `other_params` (JSON).
- `filaments` — ad (benzersiz), malzeme, kg fiyatı, makara gramajı,
  yoğunluk, renk.
- `prints` + `print_filaments` — baskı kaydı ve filament anlık görüntüleri.
- `quotes` — baskıdan türetilen teklifler; iskonto ve fiyat anlık görüntüsü.
- `batches` — toplu hesaplama için ayrılmış tablo (arayüzü henüz yok).
- `settings` — anahtar/değer ayarlar.

Yabancı anahtarlar `ON DELETE SET NULL` / `CASCADE` ile tanımlıdır: yazıcı
veya filament silinse bile geçmiş kayıtları kendi anlık görüntülerini
korur.

### `crates/report`

PDF ve XLSX dışa aktarma için ayrılmış crate. Bağımlılıklar (`printpdf`,
`rust_xlsxwriter`) tanımlı, üretim kodu henüz iskelet aşamasındadır.

### `app` (GTK4 + libadwaita)

- `main.rs` — uygulama girişi; `AdwNavigationSplitView` (6'dan fazla eşit
  görünüm için sidebar) ve `AdwToastOverlay`.
- `state.rs` — paylaşılan `AppCtx`: veritabanı (`RefCell<Store>`), ayarlar,
  aktif formül seti, kaynak/hatta bilgisi ve toast yardımcısı.
- `cli.rs` — GTK başlatmayan komut satırı: `--import`,
  `--validate-formulas`, `--db-check`, `--calc`.
- `i18n.rs` — derlemeye gömülü TOML kataloglarıyla çok dilli arayüz
  (ayrıntı: [i18n.md](i18n.md)).
- `pages/` — her sidebar girdisi için bir dosya: `dashboard`, `import`,
  `history`, `quotes`, `printers`, `filaments`, `settings`.

## Veri akışları

### Baskı içe aktarma

1. Kullanıcı `.3mf` seçer veya sürükler.
2. `threemf::parse_file` → `ExtractedMetadata`.
3. Önizleme dialogu ne bulunduğunu/neyin eksik olduğunu gösterir.
4. Onayda: eşleşen yazıcı ve filamentler bulunur, `calc::calculate`
   mevcut formül setiyle maliyeti hesaplar.
5. `PrintRecord` (tam hesap anlık görüntüsüyle) veritabanına yazılır.

### Teklif

1. Teklifler sayfasında kayıtlı bir baskı seçilir.
2. **Kâr oranı** ayarlardaki varsayılanla gelir ve bu teklif için
   düzenlenebilir; **iskonto** (%) girilir. Başlık/müşteri isteğe bağlıdır.
3. `calc::calculate_quote` baskının anlık görüntüsünü girdi kabul edip
   `profit_rate` ve `discount_rate` ile `[formulas]` bölümünü yeniden
   değerlendirir.
4. Sonuç (`final_price` dahil) `Quote` olarak saklanır.

Kâr ve iskonto aritmetiği de TOML'dadır (`profit_amount`,
`selling_price`, `discount_amount`, `final_price`); kodda sabit formül
yoktur. Kayıtlı baskının anlık görüntüsü teklif yüzünden değişmez.

## Formül sistemi

Ayrıntı: [formulas.md](formulas.md). Kısaca:

- İki bölüm: `[per_filament]` (filament başına, çıktılar toplanır) ve
  `[formulas]` (baskı başına bir kez).
- Kullanıcı dosyası → yapılandırma varsayılanı → gömülü varsayılan sırası.
- Kullanılmadan önce sözdizimi, bilinmeyen değişken ve döngü doğrulaması.
- Yalnızca aritmetik; shell/kod çalıştırma yok.

## 3MF okuma

Ayrıntı: [threemf.md](threemf.md). Mesh çizilmez; yalnızca slicer
metadata'sı okunur. Eksik veri `None` + Türkçe uyarıdır.

## Yedekleme

`backup.rs` ZIP içinde şunları taşır:

- `manifest.json` — `version`, `created_at`, `files`
- `layerledger.db` (+ varsa `-wal`)
- `formulas.toml` (aktif formül dosyası varsa)

Geri yüklemede manifest önce doğrulanır, mevcut bağlantı kapatılır,
eski `-wal`/`-shm` yan dosyaları temizlenir, sonra dosyalar değiştirilir.
Daha yeni bir manifest sürümü reddedilir.

## Hata yönetimi

- `core` hata mesajları İngilizcedir; arayüz metinleri seçilen dile
  çevrilir. `db` ve `app` mesajları Türkçedir.
- `CoreError`, `DbError`, `ReportError` `thiserror` ile tanımlıdır.
- GUI'de basit geri bildirim toast; yıkıcı işlemler önce onay dialogu
  (HIG: iptal solda, somut fiil etiketi).
- CLI çıkış kodları: `0` başarı, `1` çalışma/IO hatası, `2` doğrulama
  hatası, `101` panik (testler bunun asla olmamasını bekler).

## Test stratejisi

1. **Rust birim testleri** (`cargo test --workspace`): hesap doğruluğu
   bilinen sayılarla, 3MF adapter'ları sentetik fixture'larla, formül
   doğrulaması, migration idempotentliği, yedek roundtrip'i.
2. **Python adversarial suite** (`python3 -m unittest discover -s
   tests/python -v`): gerçek derlenmiş ikiliyi sandboxed `HOME` ile
   çalıştırır; bozuk arşiv/XML/JSON/TOML, aşırı büyük değerler, rastgele
   bayraklar ve ekran olmayan ortamları dener. Panik/askıda kalma
   başarısızlıktır.
3. GUI smoke testi: ekran varsa uygulama panik yapmadan başlamalıdır.

## Tasarım kararları

- **GTK'siz çekirdek** — hesap ve ayrıştırma masaüstünden bağımsız test
  edilebilsin diye.
- **Anlık görüntü (snapshot) semantiği** — geçmiş kayıtları, sonradan
  değişen formül/profil ayarlarından etkilenmez; her kayıt kendi
  hesaplamasını taşır.
- **Formüller TOML'da** — kullanıcı hesap mantığını değiştirebilsin,
  yeniden derleme gerekmesin.
- **Shell yok** — formüller yalnızca sayısal ifadelerdir.
- **Çevrimdışı ve yerel** — bulut, hesap, harici API yok.
- **GNOME HIG** — `AdwNavigationSplitView`, boxed list'ler,
  `AdwStatusPage`, toast/AlertDialog ayrımı, Adwaita tipografisi.

## Bilinen eksikler

- `report` crate'i henüz PDF/XLSX üretmiyor.
- `Batch` modeli ve `batches` tablosu arayüzde kullanılmıyor.
- `PrinterProfile.other_params` alanı formül motoruna bağlanmadı.
- Paylaşılan bir "gerçek zamanlı önizleme" yok; hesap içe aktarma/teklif
  akışında yapılır.
- Arayüz 6 dilde; CLI çıktısı ve `db` hata mesajları Türkçe, `core`
  hata mesajları İngilizcedir ([i18n.md](i18n.md)).
