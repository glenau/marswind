<div align="center">

<img src="../../src-tauri/icons/128x128@2x.png" alt="" width="128" height="128">

# Marswind

**Sous-titres et traduction en direct de l'audio de votre ordinateur.
Entièrement hors ligne.**

[![Licence: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](../../LICENSE)
[![Plateforme: macOS 14.4+](https://img.shields.io/badge/platform-macOS%2014.4%2B-lightgrey.svg)](#plateformes)
[![Version](https://img.shields.io/badge/version-0.2.1-brightgreen.svg)](https://github.com/glenau/marswind/releases/latest)

[English](../../README.md) ·
[Русский](README.ru.md) ·
[Deutsch](README.de.md) ·
[Español](README.es.md) ·
**Français** ·
[Italiano](README.it.md) ·
[Português](README.pt.md) ·
[Polski](README.pl.md) ·
[Türkçe](README.tr.md) ·
[Українська](README.uk.md) ·
[中文](README.zh.md) ·
[日本語](README.ja.md) ·
[한국어](README.ko.md)

<img src="../screenshot.png" alt="La fenêtre de Marswind : l'original à gauche, sa traduction espagnole à droite" width="900">

</div>

Marswind sous-titre en direct le son de votre Mac, qu’il s’agisse d’une vidéo,
d’un appel ou d’un fichier local. Si la traduction est activée, elle s’affiche
à côté du texte original au fil de la conversation.

## Fonctionnalités

- Capturer tout le son du système ou celui d’une seule application via Core
  Audio, sans pilote audio virtuel.
- Détecter automatiquement la langue parlée et transcrire la parole en continu.
  Vous pouvez aussi choisir la langue source dans les réglages.
- Installer six modèles Whisper et quatre modèles de traduction depuis
  l’application. La taille, la licence et la progression sont affichées, et
  les téléchargements sont vérifiés par somme SHA-256.
- Retrouver les transcriptions dans l’**Historique** et les exporter au format
  texte, SRT ou JSON.
- Essayer quatre extraits audio intégrés. L’interface propose des thèmes clair
  et sombre et une taille de texte réglable.

### Langues

L’interface et la traduction sont disponibles en anglais, russe, allemand,
espagnol, français, italien, portugais, polonais, turc, ukrainien, chinois,
japonais et coréen. La reconnaissance vocale couvre les langues prises en
charge par Whisper. Au premier lancement, Marswind choisit la première langue
système prise en charge pour l’interface et la traduction. À défaut, il utilise
l’anglais.

## Comment ça marche

Marswind rééchantillonne le son à 16 kHz en mono. Silero détecte les passages
parlés, whisper.cpp les transcrit et llama.cpp traduit les segments validés
dans un processus séparé. Le son est mis en mémoire tampon pendant le
chargement des modèles. Whisper peut réutiliser la sortie de l’encodeur lors
de la détection automatique de la langue. Sur Apple Silicon, la version
standard limite le contexte de l’encodeur pour les extraits en anglais avec
Large v3 Turbo. Silero y réutilise l’état des blocs déjà traités lorsque la
même fenêtre audio s’allonge.

[Architecture](../ARCHITECTURE.md) · [Mesures de performances](../PERFORMANCE.md) · [Guide des tests](../../tests/README.md)

## Plateformes

Marswind prend en charge **macOS 14.4 ou ultérieur** sur Apple Silicon et Intel.
La capture audio est actuellement indisponible sur Windows et Linux.

Il est conseillé d’avoir 8 Go de RAM pour la reconnaissance seule et 16 Go avec
la traduction. Un modèle de reconnaissance, Silero et un modèle de traduction
facultatif occupent ensemble environ 80 Mo à 6,7 Go sur le disque.
[Taille et licence des modèles](../MODELS.md)

## Installation

### Télécharger

Sur la page de la [dernière version](https://github.com/glenau/marswind/releases/latest),
choisissez l’image `-arm64.dmg` pour Apple Silicon ou `-x86_64.dmg` pour Intel.
Ouvrez-la et glissez Marswind dans le dossier **Applications**.

L’application utilise une signature ad hoc. Si macOS bloque le premier
lancement, vérifiez l’image à l’aide de la somme SHA-256 publiée. Ouvrez ensuite
**Réglages Système → Confidentialité et sécurité** et cliquez sur
**Ouvrir quand même** pour Marswind.

### Premier lancement

1. Dans **Réglages → Modèles**, installez un modèle de reconnaissance. Marswind
   télécharge aussi Silero VAD. Pour obtenir des sous-titres traduits, installez
   un modèle de traduction et choisissez la langue cible dans **Général**.
   Sans modèle de traduction, Marswind affiche uniquement le texte original.
2. Cliquez sur **Commencer à écouter** et autorisez l’enregistrement de l’audio
   système à la demande de macOS.
3. Lancez un contenu parlé ou l’un des extraits audio proposés dans
   **Réglages → Général**.

En mode **Automatique**, Marswind utilise le modèle recommandé pour la quantité
de RAM dès qu’il est installé. En attendant, il utilise le premier modèle
déjà installé dans cette catégorie, dans l’ordre du catalogue.

| RAM | Reconnaissance | Traduction |
|---|---|---|
| 16 Go ou plus | Large v3 Turbo (compressed) | Qwen3 4B Instruct |
| De 8 à moins de 16 Go | Small | Qwen3 1.7B |
| Moins de 8 Go | Base | Qwen3 1.7B |

Vous pouvez choisir un modèle dans **Réglages → Général**. **Tencent Hy-MT3
1.8B** est une option compacte pour la traduction.

### Mettre à jour

Ouvrez **Réglages → À propos → Rechercher des mises à jour**. Si une version
plus récente est disponible, cliquez sur **Télécharger**. Marswind vérifie
l’image adaptée à votre Mac à l’aide de la somme SHA-256 publiée et l’affiche
dans le Finder. Glissez ensuite l’application dans **Applications**.

### Compiler depuis les sources

Installez les outils en ligne de commande de Xcode (`xcode-select --install`),
[Rust](https://rustup.rs) stable, [Node.js](https://nodejs.org) 20 ou ultérieur
avec npm et [CMake](https://cmake.org).

```bash
git clone https://github.com/glenau/marswind.git
cd marswind
bash scripts/install-macos.sh
```

Le script installe les versions verrouillées des dépendances npm au besoin.
Il compile, signe et vérifie l’application, puis la copie dans
`/Applications/Marswind.app`. Pour une mise à jour, actualisez les sources,
quittez Marswind et relancez le script.

## Développement et tests

`npm run dev:macos` compile et lance une application de débogage signée.
`npm run check` vérifie les types Svelte et TypeScript. `npm run build:dmg`
crée une image disque avec son fichier SHA-256.
[Développement](../../CONTRIBUTING.md) · [Tests](../../tests/README.md) · [Publication](../RELEASING.md)

## Confidentialité

Le son est traité en mémoire. Les modèles choisis sont téléchargés une fois,
puis fonctionnent hors ligne. L’application se connecte au réseau à votre
demande pour les modèles ou les mises à jour. Les transcriptions restent dans
le dossier de données de l’application et peuvent être supprimées depuis
l’Historique. Marswind fonctionne sans compte et sans télémétrie.

## Licence

Le code source est distribué sous [licence MIT](../../LICENSE).
[Licences tierces](../../THIRD-PARTY-NOTICES.md) · [Licences des modèles](../MODELS.md#licenses)
