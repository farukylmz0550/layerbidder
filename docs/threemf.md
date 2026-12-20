# 3MF okuma

3MF, bir ZIP arşividir (OPC paketi). LayerLedger mesh verisini çizmez;
yalnızca kesici programın (slicer) arşive yazdığı **metadata**yı okur ve
maliyet hesabına hazır hale getirir.

## Boru hattı

`threemf::parse_file(path)` → ZIP açılır → `metadata::extract()` tüm
adapter'ları çalıştırır → `ExtractedMetadata` döner.

Eksik her alan `None` kalır; arayüz bunları “elle girilmesi gerekiyor”
uyarısıyla gösterir. Tanınmayan dosya hata değildir: mümkün olan her şey
çıkarılır, kalanı uyarı olur.

## Adapter'lar

| Dosya | Kullananlar | Çıkarılan |
| --- | --- | --- |
| `Metadata/slice_info.config` | Bambu Studio, OrcaSlicer, Creality Print | Süre (saniye), plaka sayısı, filament slotu başına `used_g`, `used_m`, `flush_g`, tip, renk |
| `Metadata/project_settings.config` | Bambu Studio, OrcaSlicer, Creality Print | Yazıcı modeli, filament tipleri (`filament_type`), renkler (`filament_colour`) |
| `Metadata/Slic3r_PE.config` | PrusaSlicer | Yazıcı (`printer_model`, `printer_settings_id`), filament tipleri (`filament_type`, `filament_settings_id`), uygulama adı |
| `3D/3dmodel.model` | Hepsi (çekirdek 3MF) | `Application` metadata'sı, varsa `Printer` / `Printer_name` |

Cura, ayarlarını `3D/3dmodel.model` içindeki metadata olarak yazar; bu
yüzden aynı adapter Cura için de kullanılır (`Cura/` girdileri varsa
slicer adı buna göre tahmin edilir).

`project_settings.config` ve `Slic3r_PE.config` değerleri hem JSON dizi
(`["PLA","PETG"]`) hem noktalı virgüllü metin (`"PLA;PETG"`) biçiminde
kabul edilir.

## Öncelik ve birleştirme

1. `slice_info.config` varsa **süre ve filament tüketimi** ondan gelir;
   çok plakalı işlerde plakalar toplanır ve bir uyarı eklenir.
2. Yazıcı adı ve filament kimliği eksikse yapılandırma dosyaları tamamlar.
3. Slicer adı en son `Application` metadata'sından ya da arşivde bulunan
   dosyalardan tahmin edilir.

Aynı slot birden çok plakada görünürse `merge_slot` ile tek satırda
toplanır: ağırlık, uzunluk ve purge değerleri toplanır; tip/renk ilk
dolu değerdir.

## Çıktı (`ExtractedMetadata`)

| Alan | Anlam |
| --- | --- |
| `slicer` | Kesici program adı (ör. `BambuStudio 1.9.4`) |
| `printer` | Yazıcı adı/modeli |
| `duration_hours` | Tahmini baskı süresi (saat) |
| `filaments` | Slot başına `FilamentUsage` listesi |
| `warnings` | Eksik/okunamayan veri için Türkçe açıklamalar |
| `sources` | Veriye katkıda bulunan arşiv girdileri |

`FilamentUsage`:

| Alan | Anlam |
| --- | --- |
| `slot` | 1 tabanlı filament yuvası |
| `material` | `PLA`, `PETG`, … |
| `color` | `#RRGGBB` |
| `weight_g` | Model ağırlığı (gram) |
| `length_m` | Kullanılan filament uzunluğu (metre) |
| `purge_waste_g` | Purge/fire malzemesi (gram) |

## Ağırlık bulunamazsa

Dosyada yalnızca filament tipi varsa (ör. kesilmemiş proje), slotlar
tip/renkle doldurulur ve şu uyarı eklenir (çekirdek mesajları
İngilizcedir):
“Filament weights are missing from the file; enter them manually”.

Hiç filament yoksa: “No filament information found in the file; enter it
manually”. Süre yoksa benzer şekilde uyarılır.

## Sınırlar

- Mesh, geometri ve nesne bazlı maliyet kırılımı okunmaz.
- Bambu/Orca'nın plaka bazlı detaylarından yalnızca toplamlar alınır.
- Şifreli/parola korumalı 3MF desteklenmez (ZIP açılamazsa okunabilir
  hata döner).
- Bozuk ZIP → `failed to read 3MF file`; eksik metadata → uyarı, hata değil.

## Komut satırı

```sh
layerledger --import model.3mf
```

Çıktı, `ExtractedMetadata` yapısının JSON'udur (GUI önizlemesiyle aynı
veri). Bu komut GTK başlatmaz; test ve otomasyonda güvenle kullanılır.

## Testler

Adapter'ların her biri kendi birim testleriyle gelir (`crates/core/src/
threemf/adapters/*.rs`) ve `tests/python/test_import_adversarial.py`
bozuk/eksik arşivlere karşı CLI üzerinden davranışı doğrular.
