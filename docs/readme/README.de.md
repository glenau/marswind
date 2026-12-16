<div align="center">

<img src="../../src-tauri/icons/128x128@2x.png" alt="" width="128" height="128">

# Marswind

**Live-Untertitel und Übersetzung für den Ton deines Computers. Vollständig
offline.**

[![Lizenz: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](../../LICENSE)
[![Plattform: macOS 14.4+](https://img.shields.io/badge/platform-macOS%2014.4%2B-lightgrey.svg)](#plattformen)
[![Version](https://img.shields.io/badge/version-0.2.2-brightgreen.svg)](https://github.com/glenau/marswind/releases/latest)

[English](../../README.md) ·
[Русский](README.ru.md) ·
**Deutsch** ·
[Español](README.es.md) ·
[Français](README.fr.md) ·
[Italiano](README.it.md) ·
[Português](README.pt.md) ·
[Polski](README.pl.md) ·
[Türkçe](README.tr.md) ·
[Українська](README.uk.md) ·
[中文](README.zh.md) ·
[日本語](README.ja.md) ·
[한국어](README.ko.md)

<img src="../screenshot.png" alt="Das Marswind-Fenster: links das Original, rechts die spanische Übersetzung" width="900">

</div>

Marswind erstellt Live-Untertitel für den Ton deines Macs, etwa für Videos,
Anrufe oder lokale Dateien. Wenn du die Übersetzung aktivierst, erscheint sie
während des Sprechens neben dem Original.

## Was Marswind kann

- Den gesamten Systemton oder den Ton einer einzelnen App über Core Audio
  erfassen. Dafür ist kein virtueller Audiotreiber nötig.
- Die gesprochene Sprache automatisch erkennen und den Text fortlaufend
  anzeigen. Eine feste Ausgangssprache kannst du in den Einstellungen wählen.
- Sechs Whisper-Modelle und vier Übersetzungsmodelle direkt in der App
  installieren. Lizenz, Größe und Ladefortschritt werden angezeigt. Downloads
  werden per SHA-256 geprüft.
- Transkripte lokal im **Verlauf** speichern und als Text, SRT oder JSON
  exportieren.
- Mit vier mitgelieferten Audiobeispielen starten. Die Oberfläche bietet ein
  helles und ein dunkles Design sowie eine einstellbare Schriftgröße.

### Sprachen

Oberfläche und Übersetzung unterstützen Englisch, Russisch, Deutsch, Spanisch,
Französisch, Italienisch, Portugiesisch, Polnisch, Türkisch, Ukrainisch,
Chinesisch, Japanisch und Koreanisch. Die Spracherkennung deckt alle von
Whisper unterstützten Sprachen ab. Beim ersten Start übernimmt Marswind für
die Oberfläche und als Zielsprache die erste unterstützte Systemsprache. Ist
keine verfügbar, verwendet die App Englisch.

## Wie es funktioniert

Marswind wandelt den Ton in ein Monosignal mit 16 kHz um. Silero erkennt
Sprachabschnitte, whisper.cpp transkribiert sie und llama.cpp übersetzt bestätigte
Textabschnitte in einem separaten Prozess. Der Ton wird bereits beim Laden der
Modelle gepuffert. Whisper kann bei automatischer Spracherkennung die
Encoder-Ausgabe wiederverwenden. Auf Apple Silicon begrenzt die
Standardversion mit Large v3 Turbo den Encoder-Kontext für englische
Sprache. Silero nutzt dort den Zustand bereits geprüfter Audioblöcke erneut,
wenn dasselbe Fenster wächst.

[Architektur](../ARCHITECTURE.md) · [Leistungsmessungen](../PERFORMANCE.md) · [Testanleitung](../../tests/README.md)

## Plattformen

Marswind unterstützt **macOS 14.4 oder neuer** auf Apple Silicon und Intel.
Die Audioerfassung ist unter Windows und Linux derzeit nicht verfügbar.

Für die Spracherkennung sind 8 GB RAM empfohlen, für die Übersetzung 16 GB.
Ein Erkennungsmodell, Silero und ein optionales Übersetzungsmodell belegen
zusammen etwa 80 MB bis 6,7 GB.
[Modellgrößen und Lizenzen](../MODELS.md)

## Installation

### Herunterladen

Wähle in der [neuesten Version](https://github.com/glenau/marswind/releases/latest)
das Disk-Image mit der Endung `-arm64.dmg` für Apple Silicon oder
`-x86_64.dmg` für Intel. Öffne es und ziehe Marswind in den Ordner **Programme**.

Die App ist ad hoc signiert. Wenn macOS den ersten Start blockiert, prüfe das
Disk-Image anhand der veröffentlichten SHA-256-Prüfsumme. Öffne anschließend
**Systemeinstellungen → Datenschutz & Sicherheit** und bestätige bei Marswind
mit **Dennoch öffnen**.

### Erster Start

1. Installiere unter **Einstellungen → Modelle** ein Erkennungsmodell. Marswind
   lädt Silero VAD mit. Für übersetzte Untertitel installiere ein
   Übersetzungsmodell und wähle unter **Allgemein** die Zielsprache. Ohne
   Übersetzungsmodell zeigt Marswind nur den Originaltext.
2. Drücke **Zuhören starten** und erlaube die Aufnahme des Systemtons, sobald
   macOS danach fragt.
3. Spiele etwas Gesprochenes ab oder verwende eines der Beispiele unter
   **Einstellungen → Allgemein**.

Im Modus **Automatisch** verwendet Marswind das für den Arbeitsspeicher
empfohlene Modell, sobald es installiert ist. Bis dahin verwendet die App das
erste bereits installierte Modell dieser Kategorie in der Katalogreihenfolge.

| Arbeitsspeicher | Erkennung | Übersetzung |
|---|---|---|
| Ab 16 GB | Large v3 Turbo (compressed) | Qwen3 4B Instruct |
| 8 bis unter 16 GB | Small | Qwen3 1.7B |
| Unter 8 GB | Base | Qwen3 1.7B |

Unter **Einstellungen → Allgemein** kannst du ein Modell fest auswählen, etwa
**Tencent Hy-MT3 1.8B** als kompakte Alternative für Übersetzungen.

### Aktualisieren

Öffne **Einstellungen → Über → Nach Updates suchen**. Wenn ein Update verfügbar
ist, klicke auf **Laden**. Marswind prüft das Disk-Image für deinen Mac anhand
der veröffentlichten SHA-256-Prüfsumme und zeigt es im Finder. Ziehe die App
anschließend in den Ordner **Programme**.

### Selbst bauen

Installiere die Xcode Command Line Tools (`xcode-select --install`),
[Rust](https://rustup.rs) (stabil), [Node.js](https://nodejs.org) ab Version 20
mit npm und [CMake](https://cmake.org).

```bash
git clone https://github.com/glenau/marswind.git
cd marswind
bash scripts/install-macos.sh
```

Das Skript installiert die festgelegten npm-Abhängigkeiten bei Bedarf. Es baut,
signiert und prüft das App-Bundle und kopiert es nach
`/Applications/Marswind.app`. Aktualisiere für ein Update den Quellcode, beende
Marswind und starte das Skript erneut.

## Entwicklung und Tests

`npm run dev:macos` baut und startet ein signiertes Debug-Bundle.
`npm run check` prüft Svelte und TypeScript. `npm run build:dmg` erstellt
ein Disk-Image mit SHA-256-Datei.
[Entwicklungsanleitung](../../CONTRIBUTING.md) · [Tests](../../tests/README.md) · [Veröffentlichung](../RELEASING.md)

## Datenschutz

Der Ton wird im Arbeitsspeicher verarbeitet. Ausgewählte Modelle werden einmalig
heruntergeladen und laufen danach offline. Die App verbindet sich für
Modelldownloads und Updates nur auf Anfrage mit dem Netz. Transkripte bleiben
im Datenordner der App und lassen sich im Verlauf löschen. Marswind benötigt
kein Konto und erfasst keine Telemetrie.

## Lizenz

Der Quellcode steht unter der [MIT-Lizenz](../../LICENSE).
[Drittanbieter-Lizenzen](../../THIRD-PARTY-NOTICES.md) · [Modelllizenzen](../MODELS.md#licenses)
