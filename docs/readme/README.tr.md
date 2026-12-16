<div align="center">

<img src="../../src-tauri/icons/128x128@2x.png" alt="" width="128" height="128">

# Marswind

**Bilgisayarınızın sesi için canlı altyazı ve çeviri. Tamamen çevrimdışı.**

[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](../../LICENSE)
[![Platform: macOS 14.4+](https://img.shields.io/badge/platform-macOS%2014.4%2B-lightgrey.svg)](#platformlar)
[![Version](https://img.shields.io/badge/version-0.2.2-brightgreen.svg)](https://github.com/glenau/marswind/releases/latest)

[English](../../README.md) ·
[Русский](README.ru.md) ·
[Deutsch](README.de.md) ·
[Español](README.es.md) ·
[Français](README.fr.md) ·
[Italiano](README.it.md) ·
[Português](README.pt.md) ·
[Polski](README.pl.md) ·
**Türkçe** ·
[Українська](README.uk.md) ·
[中文](README.zh.md) ·
[日本語](README.ja.md) ·
[한국어](README.ko.md)

<img src="../screenshot.png" alt="Marswind penceresi: solda özgün metin, sağda İspanyolca çevirisi" width="900">

</div>

Marswind, bilgisayarınızda çalan konuşmayı tanır ve gerçek zamanlı olarak
altyazı ve çeviri gösterir. Tüm sistem sesini ya da video ve görüşmeler için
kullandığınız tarayıcı gibi tek bir uygulamayı dinleyebilirsiniz. macOS'te ses
Core Audio üzerinden yakalanır.

Modeller indirildikten sonra konuşma tanıma ve çeviri yerel olarak çalışır.

## Neler yapar

- Konuşma ilerledikçe altyazıyı genişletir ve kesinleşen metnin çevirisini parça parça gösterir.
- Modelleri indirirken SHA-256 doğrulaması yapar. Katalogda altı konuşma tanıma modeli, dört çeviri modeli ve konuşma bölümlerini saptayan Silero bulunur.
- Konuşma dökümlerini Geçmiş'te saklar ve metin, altyazı (`.srt`) veya zaman bilgili JSON olarak dışa aktarır.
- Dört örnek ses kaydı, açık ve koyu temalar ve arayüz ölçeklendirme ayarı sunar.

### Diller

Arayüz ve çeviri İngilizce, Rusça, Almanca, İspanyolca,
Fransızca, İtalyanca, Portekizce, Lehçe, Türkçe, Ukraynaca, Çince, Japonca ve
Korece. İlk açılışta arayüz ve hedef dil sistemin dil ayarlarından seçilir.
Uygun bir dil bulunamazsa İngilizce kullanılır. Konuşulan dil varsayılan olarak
otomatik belirlenir. Konuşma tanıma, Whisper'ın desteklediği tüm dilleri kapsar.

## Nasıl çalışır

```
Sistem sesi → 16 kHz, mono → konuşma etkinliği algılama (Silero)
            → konuşma tanıma (whisper.cpp) → çeviri (llama.cpp) → altyazı
```

Çeviri ayrı bir süreçte çalışır. Modeller yüklenirken ses bellekte biriktirilir
ve tanıma başlatılınca işlenir. Whisper, otomatik dil tespitinde kodlayıcı
çıktısını yeniden kullanabilir. Standart Apple Silicon derlemesinde Large v3 Turbo
modelleri İngilizce konuşma için daha kısa bir bağlam kullanır. Apple Silicon'da
ses penceresi uzadığında Silero, pencerenin değişmeyen başlangıcı için önceki
durumunu yeniden kullanır.
[Mimari](../ARCHITECTURE.md) · [Performans ölçümleri](../PERFORMANCE.md)

## Platformlar

Sistem sesi, Apple Silicon ve Intel işlemcili Mac'lerde macOS 14.4 ve üzerinde
yakalanabilir. Windows ve Linux'ta ses yakalama henüz kullanılamıyor.

## Gereksinimler

| | |
|---|---|
| Bellek | Konuşma tanıma için 8 GB, çeviri de kullanılacaksa 16 GB önerilir |
| Disk alanı | Bir konuşma tanıma modeli, Silero ve isteğe bağlı bir çeviri modeli için yaklaşık 80 MB–6,7 GB |

## Kurulum

### İndirme

[En son sürümden](https://github.com/glenau/marswind/releases/latest)
Apple Silicon için `arm64.dmg`, Intel için `x86_64.dmg` ile biten dosyayı
indirin. Disk imajını açıp Marswind'i Uygulamalar klasörüne sürükleyin.

Uygulama ad hoc imzalıdır. Gatekeeper ilk açılışı engellerse indirdiğiniz
dosyanın sağlama toplamını doğrulayın. Ardından
**Sistem Ayarları → Gizlilik ve Güvenlik** bölümünde **Güvenlik** başlığı altında
Marswind'i bulun, **Yine de Aç** seçeneğine tıklayın ve onaylayın.

### Kaynak koddan derleme

Xcode Komut Satırı Araçları'nı (`xcode-select --install`), kararlı
[Rust](https://rustup.rs) sürümünü, npm ile birlikte [Node.js](https://nodejs.org)
20 veya üzerini ve [CMake](https://cmake.org) kurun.

```bash
git clone https://github.com/glenau/marswind.git
cd marswind
bash scripts/install-macos.sh
```

Betik, bağımlılıkların kilitli sürümlerini kurar, uygulamayı çeviri süreciyle
birlikte derleyip imzalar ve `/Applications/Marswind.app` konumuna kopyalar.
Yalnızca kendi hesabınıza kurmak için
`bash scripts/install-macos.sh "$HOME/Applications"` komutunu çalıştırın.

### İlk çalıştırma

1. Marswind'i açın. **Ayarlar → Modeller** bölümünden bir konuşma tanıma modeli kurun. Silero birlikte kurulur. Çeviri için ayrıca bir çeviri modeli kurun.
2. 16 GB veya üzeri belleğe sahip Mac'lerde `Large v3 Turbo (compressed)` ve `Qwen3 4B Instruct` (toplam yaklaşık 3,1 GB) önerilir. Belleği en az 8 GB ve 16 GB'tan az olan Mac'lerde `Small` ve `Qwen3 1.7B` (toplam yaklaşık 1,8 GB) önerilir.
3. **Otomatik**, önerilen modeli kuruluysa seçer. Aksi durumda listeden ilgili türdeki ilk kurulu modeli kullanır. **Ayarlar → Genel** bölümünden kompakt Hy-MT3 1.8B çeviri modeli de dahil olmak üzere kurulu bir modeli elle seçebilirsiniz. Çeviri modeli kurulu değilse altyazı konuşulan dilde gösterilir. [Modeller ve lisanslar](../MODELS.md)
4. **Dinlemeye başla** düğmesine tıklayın ve macOS istediğinde sistem sesi kaydına izin verin. Ardından konuşma içeren bir kayıt veya ayarlardaki örneklerden birini oynatın. [Ses kaydı izinleri](https://support.apple.com/guide/mac-help/mchld6aa7d23/mac)

### Güncelleme

**Ayarlar → Hakkında → Güncellemeleri denetle** seçeneğine tıklayın. Yeni bir
sürüm varsa **İndir** düğmesine tıklayın. Uygulama Mac'inizin mimarisine uygun
imajı İndirilenler klasörüne kaydeder, SHA-256 değerini doğrular ve Finder'da
gösterir. İmajı açıp Uygulamalar klasöründeki Marswind'i yenisiyle değiştirin.

Kaynak koddan derlediğiniz sürümü güncellemek için uygulamayı kapatın, yerel
depoyu güncelleyin ve kurulum betiğini aynı hedefle yeniden çalıştırın. macOS,
yeniden derlemeden sonra sistem sesi kaydı iznini tekrar isteyebilir.

## Geliştirme

```bash
npm run dev:macos
npm run check
npm run build:dmg
```

`dev:macos` hata ayıklama sürümünü derler, imzalar ve başlatır. `check`, Svelte
ve TypeScript denetimlerini çalıştırır. `build:dmg`, Cargo derleme dizininde
(varsayılan olarak `src-tauri/target`) imzalı bir disk imajı ve sağlama toplamı
dosyası oluşturur.
[Geliştirme ve derleme](../../CONTRIBUTING.md) · [Sürüm yayımlama](../RELEASING.md) · [Apple Silicon'da Core ML kodlayıcısıyla derleme](../MODELS.md#optional-core-ml-encoder-on-apple-silicon)

## Testler

Yeni klonlanan bir depoda Rust testlerinden önce çeviri bileşenini derleyin.

```bash
npm run build:sidecar
cargo test --locked --manifest-path src-tauri/Cargo.toml
cargo test --locked --manifest-path translator/Cargo.toml
```

Ses yakalama, tanıma ve çeviri testleri imzalı bir uygulama paketi ve kurulu
modeller kullanır. Test sesi sistem çıkışından çalınır.
[Test komutları ve ölçüm yöntemi](../../tests/README.md)

## Gizlilik

Ses bellekte işlenir. Konuşma dökümleri yerelde saklanır ve Geçmiş'ten
silinebilir. Ağ bağlantısı yalnızca model indirme, güncelleme denetimi ve
güncelleme indirme işlemleri için kullanıcı isteğiyle kurulur. Telemetri ve
kullanıcı hesabı yoktur.

## Katkıda bulunma

[Katkı rehberi](../../CONTRIBUTING.md) · [Davranış kuralları](../../CODE_OF_CONDUCT.md) · [Güvenlik açığı bildirme](../../SECURITY.md)

## Lisans

Marswind kodu [MIT](../../LICENSE) lisanslıdır. Whisper ve Silero MIT, Qwen3
ve Hy-MT3 Apache-2.0 lisansını kullanır. Bir modeli indirmeden önce lisansı
uygulamada görebilirsiniz. [Model lisansları](../MODELS.md#licenses) · [Bağımlılık lisansları](../../THIRD-PARTY-NOTICES.md)
