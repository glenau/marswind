<div align="center">

<img src="../../src-tauri/icons/128x128@2x.png" alt="" width="128" height="128">

# Marswind

**Sottotitoli e traduzione dal vivo dell'audio del tuo computer. Completamente
offline.**

[![Licenza: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](../../LICENSE)
[![Piattaforma: macOS 14.4+](https://img.shields.io/badge/platform-macOS%2014.4%2B-lightgrey.svg)](#piattaforme)
[![Version](https://img.shields.io/badge/version-0.2.2-brightgreen.svg)](https://github.com/glenau/marswind/releases/latest)

[English](../../README.md) ·
[Русский](README.ru.md) ·
[Deutsch](README.de.md) ·
[Español](README.es.md) ·
[Français](README.fr.md) ·
**Italiano** ·
[Português](README.pt.md) ·
[Polski](README.pl.md) ·
[Türkçe](README.tr.md) ·
[Українська](README.uk.md) ·
[中文](README.zh.md) ·
[日本語](README.ja.md) ·
[한국어](README.ko.md)

<img src="../screenshot.png" alt="La finestra di Marswind: l'originale a sinistra, la traduzione in spagnolo a destra" width="900">

</div>

Marswind genera sottotitoli in diretta per l’audio del tuo Mac, ad esempio
durante un video, una chiamata o la riproduzione di un file locale. Se attivi
la traduzione, questa compare accanto al testo originale mentre si parla.

## Funzionalità

- Acquisisce tutto l’audio di sistema o quello di una singola app tramite Core
  Audio, senza driver audio virtuali.
- Rileva automaticamente la lingua parlata e trascrive il parlato man mano.
  Nelle impostazioni puoi anche scegliere la lingua di partenza.
- Installa sei modelli Whisper e quattro modelli di traduzione dall’app.
  Mostra dimensioni, licenza e avanzamento, e verifica i download con SHA-256.
- Salva le trascrizioni nella **Cronologia** locale e le esporta in formato
  testo, SRT o JSON.
- Include quattro esempi audio, un tema chiaro e uno scuro e la possibilità di
  regolare le dimensioni del testo.

### Lingue

L’interfaccia e la traduzione sono disponibili in inglese, russo, tedesco,
spagnolo, francese, italiano, portoghese, polacco, turco, ucraino, cinese,
giapponese e coreano. Il riconoscimento vocale copre tutte le lingue supportate
da Whisper. Al primo avvio, Marswind usa la prima lingua di sistema
supportata per l’interfaccia e la traduzione. Se non ne trova una, usa
l’inglese.

## Come funziona

Marswind ricampiona l’audio in mono a 16 kHz. Silero rileva i tratti di parlato,
whisper.cpp li trascrive e llama.cpp traduce i frammenti confermati in un
processo separato. L’audio viene accumulato in un buffer mentre i modelli si
caricano. Whisper può riutilizzare l’output dell’encoder nel rilevamento
automatico della lingua. Su Apple Silicon, la versione standard limita il
contesto dell’encoder per l’audio in inglese con Large v3 Turbo. Su questa
piattaforma Silero riutilizza lo stato dei blocchi già elaborati quando si
estende la stessa finestra audio.

[Architettura](../ARCHITECTURE.md) · [Misure delle prestazioni](../PERFORMANCE.md) · [Guida ai test](../../tests/README.md)

## Piattaforme

Marswind supporta **macOS 14.4 o successivo** su Apple Silicon e Intel.
L’acquisizione dell’audio al momento non è disponibile su Windows e Linux.

Si consigliano 8 GB di RAM per il riconoscimento e 16 GB con la traduzione.
Un modello di riconoscimento, Silero e un modello di traduzione facoltativo
occupano in totale da circa 80 MB a 6,7 GB su disco.
[Dimensioni e licenze dei modelli](../MODELS.md)

## Installazione

### Scaricare

Nell’[ultima versione](https://github.com/glenau/marswind/releases/latest),
scegli l’immagine `-arm64.dmg` per Apple Silicon o `-x86_64.dmg` per Intel.
Aprila e trascina Marswind nella cartella **Applicazioni**.

L’app è firmata ad hoc. Se macOS blocca il primo avvio, verifica l’immagine
con la somma SHA-256 pubblicata. Poi apri **Impostazioni di Sistema → Privacy e
sicurezza** e conferma con **Apri comunque** alla voce relativa a Marswind.

### Primo avvio

1. Installa un modello di riconoscimento in **Impostazioni → Modelli**.
   Marswind scarica anche Silero VAD. Per tradurre, installa un modello di
   traduzione e scegli la lingua di destinazione in **Generale**. Senza un
   modello di traduzione, Marswind mostra solo il testo originale.
2. Premi **Inizia ad ascoltare** e consenti la registrazione dell’audio di
   sistema quando macOS lo richiede.
3. Riproduci un contenuto con del parlato o uno degli esempi in
   **Impostazioni → Generale**.

In modalità **Automatico**, Marswind usa il modello consigliato per la quantità
di RAM appena lo installi. Fino a quel momento usa il primo modello già
installato di quella categoria secondo l’ordine del catalogo.

| RAM | Riconoscimento | Traduzione |
|---|---|---|
| 16 GB o più | Large v3 Turbo (compressed) | Qwen3 4B Instruct |
| Da 8 GB a meno di 16 GB | Small | Qwen3 1.7B |
| Meno di 8 GB | Base | Qwen3 1.7B |

In **Impostazioni → Generale** puoi scegliere un modello specifico. **Tencent
Hy-MT3 1.8B** è un’alternativa compatta per la traduzione.

### Aggiornare

Apri **Impostazioni → Informazioni → Cerca aggiornamenti**. Se è disponibile
una versione più recente, seleziona **Scarica**. Marswind verifica l’immagine
adatta al tuo Mac con la somma SHA-256 pubblicata e la mostra nel Finder.
Quindi trascina l’app in **Applicazioni**.

### Compilare dai sorgenti

Installa gli strumenti a riga di comando di Xcode (`xcode-select --install`),
[Rust](https://rustup.rs) stabile, [Node.js](https://nodejs.org) 20 o successivo
con npm e [CMake](https://cmake.org).

```bash
git clone https://github.com/glenau/marswind.git
cd marswind
bash scripts/install-macos.sh
```

Lo script installa le versioni bloccate delle dipendenze npm quando serve.
Compila, firma e verifica l’app e la copia in `/Applications/Marswind.app`.
Per passare a una nuova versione, scarica i sorgenti aggiornati, chiudi
Marswind ed esegui di nuovo lo script.

## Sviluppo e test

`npm run dev:macos` compila e avvia un’app di debug firmata.
`npm run check` controlla i tipi Svelte e TypeScript.
`npm run build:dmg` crea un’immagine disco con il relativo file SHA-256.
[Sviluppo](../../CONTRIBUTING.md) · [Test](../../tests/README.md) · [Pubblicazione](../RELEASING.md)

## Privacy

L’audio viene elaborato in memoria. I modelli scelti si scaricano una sola
volta e poi funzionano offline. L’app accede alla rete su richiesta per i
modelli e gli aggiornamenti. Le trascrizioni rimangono nella cartella dati
dell’app e puoi eliminarle dalla Cronologia. Marswind funziona senza account
e senza telemetria.

## Licenza

Il codice sorgente è distribuito con [licenza MIT](../../LICENSE).
[Licenze di terze parti](../../THIRD-PARTY-NOTICES.md) · [Licenze dei modelli](../MODELS.md#licenses)
