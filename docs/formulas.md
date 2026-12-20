# Formüller

LayerLedger'da maliyet hesabı koda gömülü değildir. Tüm aritmetik,
`evalexpr` ile değerlendirilen TOML formül dosyalarından gelir; böylece
kullanıcı hesaplama mantığını yeniden derlemeden değiştirebilir.

## Formül dosyası nereden okunur?

Sıra (ilk geçerli kaynak kazanır):

1. Ayarlar → *Formül dosyası seç* ile seçilen harici `.toml`
   (veritabanındaki `formula_path` ayarı).
2. `~/.config/layer-ledger/formulas.toml`
3. Uygulamaya gömülü varsayılan (`formulas/default.toml`).

Dosya bozuksa uygulama gömülü varsayılana düşer ve Ayarlar sayfasında
kırmızı banner ile hatayı gösterir.

## Dosya yapısı

İki bölüm vardır; ikisi de isteğe bağlıdır ama en az bir formül tanımlanmalıdır:

```toml
# Filament başına değerlendirilir; çıktılar tüm filamentler için toplanır.
[per_filament]
filament_weight_kg = "filament_weight_g / 1000"
filament_cost = "filament_weight_kg * filament_price_per_kg"

# Baskı genelinde bir kez değerlendirilir.
[formulas]
total_cost = "filament_cost + electricity_cost"
selling_price = "total_cost * 1.3"
```

### Değerlendirme sırası

1. `[per_filament]` bölümü **her filament için ayrı ayrı** değerlendirilir
   (çok filamentli baskılarda doğru sonuç için).
2. Her formülün çıktısı filamentler arasında **toplanır** (`filament_cost`,
   `waste_cost`, …).
3. `[formulas]` bölümü baskı için **bir kez** değerlendirilir; girdi olarak
   motor değişkenleri ve toplanmış filament çıktıları kullanılabilir.

Bölüm içindeki formüller bağımlılık sırasına göre (topolojik) çalıştırılır;
alphabetik sıradan bağımsızdır.

## Girdi değişkenleri (motor tarafından sağlanır)

| Değişken | Açıklama |
| --- | --- |
| `filament_weight_g` | Baskıda kullanılan filament ağırlığı (gram) |
| `purge_waste_g` | Purge/fire malzemesi ağırlığı (gram) |
| `filament_price_per_kg` | Filament kilogram fiyatı |
| `power_watts` | Yazıcı güç tüketimi (watt) |
| `duration_hours` | Baskı süresi (saat) |
| `electricity_price` | Elektrik kilovat-saat fiyatı |
| `printer_purchase_price` | Yazıcı satın alma bedeli |
| `printer_lifetime_hours` | Yazıcı beklenen ömrü (baskı saati) |
| `amortization_rate` | Amortisman oranı (%0–100) |
| `waste_rate` | Fire oranı (%) |
| `profit_rate` | Kâr oranı (%) |
| `discount_rate` | Teklif iskonto oranı (%) — baskı hesaplarında `0` |

`[per_filament]` içinde `filament_weight_g`, `purge_waste_g` ve
`filament_price_per_kg` o filamentin değerleridir; `[formulas]` içinde
ağırlık toplamı, fiyat ise ağırlıklı ortalamadır.

Teklif oluştururken `profit_rate` ayarlardaki varsayılandan gelir (teklif
için değiştirilebilir) ve `discount_rate` yalnızca teklifte kullanılır;
kayıtlı baskının anlık görüntüsü değişmez.

## Varsayılan çıktılar

`[per_filament]`:

| Çıktı | Açıklama |
| --- | --- |
| `filament_weight_kg` | Filament ağırlığı (kg) |
| `filament_cost` | Filament maliyeti |
| `waste_cost` | Fire/purge maliyeti |

`[formulas]`:

| Çıktı | Açıklama |
| --- | --- |
| `electricity_cost` | Elektrik maliyeti |
| `amortization_cost` | Amortisman maliyeti |
| `total_cost` | Toplam baskı maliyeti (kâr hariç) |
| `profit_amount` | Kâr tutarı |
| `selling_price` | Önerilen satış fiyatı |
| `discount_amount` | İskonto tutarı |
| `final_price` | Teklif fiyatı (iskonto sonrası) |

Bunlar varsayılan isimlerdir; kendi formülünüzde istediğiniz isimleri
kullanabilirsiniz. `[formulas]`, `[per_filament]` çıktılarına ek olarak
motor girdilerini de görebilir.

## İfade dili

`evalexpr` sözdizimi:

- Aritmetik: `+ - * / %`, parantez.
- Karşılaştırma: `== != < <= > >=`.
- Mantık: `&&`, `||`, `!`.
- Koşul: `if(koşul, a, b)`.
- Hazır fonksiyonlar: `min`, `max`, `floor`, `ceil`, `round`, `len`,
  `contains`, `contains_any`, `typeof`, `bitand`, `bitor`, `bitxor`,
  `bitnot`, `shl`, `shr`.
- İsim alanları: `math::sqrt(x)`, `math::pow(x, y)`, `str::from(x)` gibi.

Yorumlar `// satır` ve `/* blok */` ile yazılabilir. **Kod veya shell
çalıştırılamaz** — ifadeler yalnızca sayısal ağaçlardır.

## Doğrulama kuralları

Bir formül dosyası kullanılmadan önce şunlar kontrol edilir ve tüm hatalar
birlikte raporlanır:

- TOML sözdizimi,
- ifade sözdizimi (evalexpr),
- bilinmeyen değişkenler,
- döngüsel bağımlılıklar (ör. `a = "b + 1"`, `b = "a + 1"`).

Değerlendirme sırasında ayrıca:

- eksik girdi değişkeni → okunabilir hata,
- sonsuz/NaN sonuç (sıfıra bölme) → hata.

Çekirdek formül hata mesajları İngilizcedir; `[bölüm] 'formül': mesaj`
biçimindedir. Arayüz metinleri seçilen dile çevrilir.

## Örnek hesaplama

100 g PLA (400 ₺/kg), 5 g purge, 5 saat, 200 W, 3 ₺/kWh, 12 000 ₺ yazıcı,
10 000 saat ömür, %100 amortisman, %5 fire, %30 kâr:

- filament: `0.1 kg × 400 = 40`
- fire: `5/1000 × 400 + 40 × 5/100 = 2 + 2 = 4`
- elektrik: `0.2 kW × 5 h × 3 = 3`
- amortisman: `12000 × 1.0 × 5/10000 = 6`
- toplam: `40 + 4 + 3 + 6 = 53`
- kâr: `15.9` → satış: `68.9`
- %10 iskonto → teklif fiyatı: `62.01`

## Komut satırı

```sh
# Gömülü varsayılanları doğrula
layerledger --validate-formulas default

# Kendi dosyanızı doğrula
layerledger --validate-formulas ~/formullerim.toml

# Hesaplama (JSON girdi ile)
layerledger --calc girdi.json --formulas ~/formullerim.toml
```

`--calc` girdisi `printer`, `duration_hours`, `electricity_price`,
`waste_rate`, `profit_rate` ve `filaments` alanlarını içerir; çıktı tüm
değerleri ve her formülün açıklamasını (`trace`) JSON olarak verir.

## İpuçları

- Birimleri karıştırmayın: ağırlık `g`, fiyat kg başına, süre saat.
- `[per_filament]` yalnızca motor girdilerini ve kendi tanımlarını görebilir.
- `[formulas]` bölümünde `filament_cost` gibi toplanmış değerler hazırdır.
- Sıfıra bölmeyi önleyin (`max(x, 0.0001)` gibi) ya da hata almayı bekleyin.
- İsimler büyük/küçük harfe duyarlıdır.
