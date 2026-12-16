<div align="center">

<img src="../../src-tauri/icons/128x128@2x.png" alt="" width="128" height="128">

# Marswind

**Napisy i tłumaczenie na żywo dla dźwięku z twojego komputera. W pełni
offline.**

[![Licencja: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](../../LICENSE)
[![Platforma: macOS 14.4+](https://img.shields.io/badge/platform-macOS%2014.4%2B-lightgrey.svg)](#platformy)
[![Version](https://img.shields.io/badge/version-0.2.2-brightgreen.svg)](https://github.com/glenau/marswind/releases/latest)

[English](../../README.md) ·
[Русский](README.ru.md) ·
[Deutsch](README.de.md) ·
[Español](README.es.md) ·
[Français](README.fr.md) ·
[Italiano](README.it.md) ·
[Português](README.pt.md) ·
**Polski** ·
[Türkçe](README.tr.md) ·
[Українська](README.uk.md) ·
[中文](README.zh.md) ·
[日本語](README.ja.md) ·
[한국어](README.ko.md)

<img src="../screenshot.png" alt="Okno Marswind: oryginał po lewej, tłumaczenie na hiszpański po prawej" width="900">

</div>

Marswind tworzy napisy na żywo z dźwięku odtwarzanego na Macu, na przykład
podczas filmu, rozmowy lub odtwarzania pliku lokalnego. Po włączeniu tłumaczenia
przetłumaczony tekst pojawia się obok oryginału w trakcie wypowiedzi.

## Funkcje

- Przechwytuje cały dźwięk systemowy albo dźwięk z jednej aplikacji za
  pośrednictwem Core Audio, bez wirtualnego sterownika dźwięku.
- Automatycznie wykrywa język mowy i transkrybuje wypowiedź na bieżąco.
  Język źródłowy można też wybrać w ustawieniach.
- Instaluje sześć modeli Whisper i cztery modele tłumaczenia z poziomu
  aplikacji. Pokazuje rozmiar, licencję i postęp pobierania oraz sprawdza sumy
  SHA-256 pobranych plików.
- Przechowuje transkrypcje w lokalnej **Historii** i pozwala je eksportować jako
  tekst, SRT lub JSON.
- Udostępnia cztery nagrania przykładowe, jasny i ciemny motyw oraz regulowany
  rozmiar tekstu.

### Języki

Interfejs i tłumaczenie są dostępne po angielsku, rosyjsku, niemiecku,
hiszpańsku, francusku, włosku, portugalsku, polsku, turecku, ukraińsku, chińsku,
japońsku i koreańsku. Rozpoznawanie mowy obejmuje języki obsługiwane przez
Whisper. Przy pierwszym uruchomieniu Marswind wybiera pierwszy obsługiwany
język systemu jako język interfejsu i tłumaczenia. Jeśli żaden nie jest
obsługiwany, wybiera angielski.

## Jak to działa

Marswind przetwarza dźwięk na sygnał mono o częstotliwości próbkowania 16 kHz.
Silero wykrywa fragmenty mowy, whisper.cpp je
transkrybuje, a llama.cpp tłumaczy zatwierdzone fragmenty tekstu w osobnym
procesie. Dźwięk jest buforowany już podczas wczytywania modeli. Whisper może
ponownie wykorzystać wynik kodera przy automatycznym wykrywaniu języka.
Standardowa kompilacja na Apple Silicon ogranicza kontekst kodera dla
angielskiej mowy w modelach Large v3 Turbo. Na tej platformie Silero
wykorzystuje stan przetworzonych już bloków, gdy to samo okno dźwięku się
wydłuża.

[Architektura](../ARCHITECTURE.md) · [Pomiary wydajności](../PERFORMANCE.md) · [Instrukcja testów](../../tests/README.md)

## Platformy

Marswind obsługuje **macOS 14.4 lub nowszy** na Apple Silicon i Intelu.
Przechwytywanie dźwięku jest obecnie niedostępne w systemach Windows i Linux.

Zalecamy 8 GB RAM do rozpoznawania mowy i 16 GB z tłumaczeniem. Model
rozpoznawania, Silero i opcjonalny model tłumaczenia zajmują łącznie od
około 80 MB do 6,7 GB na dysku.
[Rozmiary i licencje modeli](../MODELS.md)

## Instalacja

### Pobieranie

Na stronie [najnowszego wydania](https://github.com/glenau/marswind/releases/latest)
wybierz obraz dysku `-arm64.dmg` dla Apple Silicon lub `-x86_64.dmg` dla Maca
z procesorem Intel. Otwórz obraz i przeciągnij Marswind do folderu **Programy**.

Aplikacja ma podpis ad hoc. Jeśli macOS zablokuje pierwsze uruchomienie,
sprawdź obraz dysku za pomocą opublikowanej sumy SHA-256. Następnie otwórz
**Ustawienia systemowe → Prywatność i ochrona** i wybierz **Otwórz mimo to**
przy komunikacie o Marswind.

### Pierwsze uruchomienie

1. Zainstaluj model rozpoznawania w **Ustawienia → Modele**. Marswind pobierze
   również Silero VAD. Jeśli chcesz tłumaczyć, zainstaluj model tłumaczenia i
   wybierz język docelowy w sekcji **Ogólne**. Bez modelu tłumaczenia Marswind
   wyświetla sam tekst oryginalny.
2. Naciśnij **Zacznij słuchać** i zezwól na nagrywanie dźwięku systemowego, gdy
   macOS o to poprosi.
3. Odtwórz materiał z mową albo jedno z nagrań w **Ustawienia → Ogólne**.

W trybie **Automatycznie** Marswind używa modelu zalecanego dla danej ilości
RAM, gdy jest już zainstalowany. Do tego czasu używa pierwszego w kolejności
katalogu zainstalowanego modelu tej kategorii.

| RAM | Rozpoznawanie | Tłumaczenie |
|---|---|---|
| Co najmniej 16 GB | Large v3 Turbo (compressed) | Qwen3 4B Instruct |
| Od 8 GB do mniej niż 16 GB | Small | Qwen3 1.7B |
| Poniżej 8 GB | Base | Qwen3 1.7B |

W **Ustawienia → Ogólne** możesz wskazać konkretny model. **Tencent Hy-MT3
1.8B** to kompaktowa opcja tłumaczenia.

### Aktualizacja

Otwórz **Ustawienia → O programie → Sprawdź aktualizacje**. Jeśli jest nowsza
wersja, wybierz **Pobierz**. Marswind sprawdzi obraz dla Twojego Maca za
pomocą opublikowanej sumy SHA-256 i pokaże go w Finderze. Następnie przeciągnij
aplikację do folderu **Programy**.

### Kompilacja ze źródeł

Zainstaluj narzędzia wiersza poleceń Xcode (`xcode-select --install`),
stabilnego [Rusta](https://rustup.rs), [Node.js](https://nodejs.org) w wersji
co najmniej 20 z npm oraz [CMake](https://cmake.org).

```bash
git clone https://github.com/glenau/marswind.git
cd marswind
bash scripts/install-macos.sh
```

Skrypt w razie potrzeby instaluje wersje zależności npm zapisane w pliku
blokady. Kompiluje, podpisuje i weryfikuje aplikację, po czym kopiuje ją do
`/Applications/Marswind.app`. Aby zaktualizować aplikację, pobierz aktualny kod
źródłowy, zamknij Marswind i ponownie uruchom skrypt.

## Rozwój i testy

`npm run dev:macos` kompiluje i uruchamia podpisaną wersję do debugowania.
`npm run check` sprawdza typy Svelte i TypeScript.
`npm run build:dmg` tworzy obraz dysku z plikiem sumy SHA-256.
[Praca nad kodem](../../CONTRIBUTING.md) · [Testy](../../tests/README.md) · [Wydawanie wersji](../RELEASING.md)

## Prywatność

Dźwięk jest przetwarzany w pamięci. Wybrane modele pobiera się raz i później
działają offline. Aplikacja łączy się z siecią na żądanie, aby pobrać model lub
sprawdzić dostępność aktualizacji i ją pobrać. Transkrypcje pozostają w katalogu
danych aplikacji i można je usuwać z Historii. Marswind działa bez konta i
telemetrii.

## Licencja

Kod źródłowy jest udostępniany na [licencji MIT](../../LICENSE).
[Licencje zależności](../../THIRD-PARTY-NOTICES.md) · [Licencje modeli](../MODELS.md#licenses)
