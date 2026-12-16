<div align="center">

<img src="../../src-tauri/icons/128x128@2x.png" alt="" width="128" height="128">

# Marswind

**Subtítulos y traducción en vivo del audio de tu ordenador. Totalmente sin
conexión.**

[![Licencia: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](../../LICENSE)
[![Plataforma: macOS 14.4+](https://img.shields.io/badge/platform-macOS%2014.4%2B-lightgrey.svg)](#plataformas)
[![Version](https://img.shields.io/badge/version-0.2.1-brightgreen.svg)](https://github.com/glenau/marswind/releases/latest)

[English](../../README.md) ·
[Русский](README.ru.md) ·
[Deutsch](README.de.md) ·
**Español** ·
[Français](README.fr.md) ·
[Italiano](README.it.md) ·
[Português](README.pt.md) ·
[Polski](README.pl.md) ·
[Türkçe](README.tr.md) ·
[Українська](README.uk.md) ·
[中文](README.zh.md) ·
[日本語](README.ja.md) ·
[한국어](README.ko.md)

<img src="../screenshot.png" alt="La ventana de Marswind: el original a la izquierda, su traducción al español a la derecha" width="900">

</div>

Marswind subtitula en directo el audio de tu Mac, desde vídeos y llamadas
hasta archivos locales. Si activas la traducción, esta aparece junto al texto
original mientras se habla.

## Funciones

- Captura todo el audio del sistema o el de una sola aplicación mediante Core
  Audio, sin controladores de audio virtuales.
- Detecta automáticamente el idioma hablado y transcribe la voz sobre la marcha.
  También puedes fijar el idioma de origen en los ajustes.
- Instala seis modelos de Whisper y cuatro de traducción desde la aplicación.
  Muestra su tamaño, licencia y progreso, y comprueba las descargas mediante
  SHA-256.
- Guarda las transcripciones en el **Historial** local y permite exportarlas
  como texto, SRT o JSON.
- Incluye cuatro ejemplos de audio para probarlo, temas claro y oscuro y un
  tamaño de texto ajustable.

### Idiomas

La interfaz y la traducción admiten inglés, ruso, alemán, español, francés,
italiano, portugués, polaco, turco, ucraniano, chino, japonés y coreano.
El reconocimiento de voz cubre los idiomas compatibles con Whisper. En el
primer inicio, Marswind usa el primer idioma compatible del sistema para la
interfaz y la traducción. Si no encuentra ninguno, usa el inglés.

## Cómo funciona

Marswind remuestrea el audio a 16 kHz en mono. Silero detecta los tramos con
voz, whisper.cpp los transcribe y llama.cpp traduce los fragmentos confirmados
en un proceso independiente. El audio se almacena en un búfer mientras se
cargan los modelos. Whisper puede reutilizar la salida del codificador al
detectar el idioma automáticamente. En Apple Silicon, la versión estándar
limita el contexto del codificador para el audio en inglés con Large v3 Turbo.
Silero reutiliza en esta plataforma el estado de los bloques ya procesados
cuando se amplía la misma ventana de audio.

[Arquitectura](../ARCHITECTURE.md) · [Mediciones de rendimiento](../PERFORMANCE.md) · [Guía de pruebas](../../tests/README.md)

## Plataformas

Marswind admite **macOS 14.4 o posterior** en Apple Silicon e Intel.
La captura de audio aún no está disponible en Windows ni Linux.

Se recomiendan 8 GB de RAM para el reconocimiento y 16 GB con traducción.
Un modelo de reconocimiento, Silero y un modelo de traducción opcional
ocupan en total entre unos 80 MB y 6,7 GB en disco.
[Tamaños y licencias de los modelos](../MODELS.md)

## Instalación

### Descargar

En la [última versión](https://github.com/glenau/marswind/releases/latest),
elige la imagen `-arm64.dmg` para Apple Silicon o `-x86_64.dmg` para Intel.
Ábrela y arrastra Marswind a **Aplicaciones**.

La aplicación lleva una firma ad hoc. Si macOS bloquea el primer inicio,
comprueba la imagen con la suma SHA-256 publicada. Después, abre **Ajustes
del Sistema → Privacidad y seguridad** y confirma con **Abrir igualmente**
en el aviso de Marswind.

### Primer inicio

1. En **Ajustes → Modelos**, instala un modelo de reconocimiento. Marswind
   descarga también Silero VAD. Para traducir, instala un modelo de traducción
   y elige el idioma de destino en **General**. Sin un modelo de traducción,
   Marswind muestra solo el texto original.
2. Pulsa **Empezar a escuchar** y permite la grabación del audio del sistema
   cuando macOS te lo pida.
3. Reproduce algo con voz o uno de los ejemplos de **Ajustes → General**.

En modo **Automático**, Marswind utiliza el modelo recomendado para la cantidad
de RAM en cuanto lo instalas. Mientras tanto, utiliza el primer modelo de esa
categoría que ya esté instalado, siguiendo el orden del catálogo.

| RAM | Reconocimiento | Traducción |
|---|---|---|
| 16 GB o más | Large v3 Turbo (compressed) | Qwen3 4B Instruct |
| Desde 8 GB hasta menos de 16 GB | Small | Qwen3 1.7B |
| Menos de 8 GB | Base | Qwen3 1.7B |

Puedes elegir un modelo concreto en **Ajustes → General**. **Tencent Hy-MT3
1.8B** es una alternativa compacta para traducir.

### Actualizar

Abre **Ajustes → Acerca de → Buscar actualizaciones**. Si hay una versión más
reciente, pulsa **Descargar**. Marswind comprueba la imagen para tu Mac
con la suma SHA-256 publicada y la muestra en el Finder. Después, arrastra la
aplicación a **Aplicaciones**.

### Compilar desde el código fuente

Instala las herramientas de línea de comandos de Xcode
(`xcode-select --install`), [Rust](https://rustup.rs) estable,
[Node.js](https://nodejs.org) 20 o posterior con npm y [CMake](https://cmake.org).

```bash
git clone https://github.com/glenau/marswind.git
cd marswind
bash scripts/install-macos.sh
```

El script instala las versiones fijadas de las dependencias de npm cuando hace
falta. Compila, firma y verifica la aplicación y la copia en
`/Applications/Marswind.app`. Para actualizar, pon al día el código fuente,
cierra Marswind y vuelve a ejecutar el script.

## Desarrollo y pruebas

`npm run dev:macos` compila e inicia una aplicación de depuración firmada.
`npm run check` comprueba los tipos de Svelte y TypeScript.
`npm run build:dmg` crea una imagen de disco y su archivo SHA-256.
[Desarrollo](../../CONTRIBUTING.md) · [Pruebas](../../tests/README.md) · [Publicación](../RELEASING.md)

## Privacidad

El audio se procesa en memoria. Los modelos elegidos se descargan una vez y
después funcionan sin conexión. La aplicación accede a la red cuando solicitas
un modelo o una actualización. Las transcripciones quedan en la carpeta de
datos de la aplicación y se pueden eliminar desde el Historial. Marswind
funciona sin cuentas ni telemetría.

## Licencia

El código fuente se distribuye bajo la [licencia MIT](../../LICENSE).
[Licencias de terceros](../../THIRD-PARTY-NOTICES.md) · [Licencias de los modelos](../MODELS.md#licenses)
