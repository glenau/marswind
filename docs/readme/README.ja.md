<div align="center">

<img src="../../src-tauri/icons/128x128@2x.png" alt="" width="128" height="128">

# Marswind

**コンピューターの音声にリアルタイム字幕と翻訳を。完全オフライン。**

[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](../../LICENSE)
[![Platform: macOS 14.4+](https://img.shields.io/badge/platform-macOS%2014.4%2B-lightgrey.svg)](#対応プラットフォーム)
[![Version](https://img.shields.io/badge/version-0.2.1-brightgreen.svg)](https://github.com/glenau/marswind/releases/latest)

[English](../../README.md) ·
[Русский](README.ru.md) ·
[Deutsch](README.de.md) ·
[Español](README.es.md) ·
[Français](README.fr.md) ·
[Italiano](README.it.md) ·
[Português](README.pt.md) ·
[Polski](README.pl.md) ·
[Türkçe](README.tr.md) ·
[Українська](README.uk.md) ·
[中文](README.zh.md) ·
**日本語** ·
[한국어](README.ko.md)

<img src="../screenshot.png" alt="Marswind のウィンドウ：左が原文、右がスペイン語訳" width="900">

</div>

Marswind は、コンピューターで再生される話し言葉を認識し、字幕と翻訳を
リアルタイムで表示します。システム全体の音声や、動画や通話を再生しているブラウザーなど、
特定のアプリの音声を取り込めます。macOS では Core Audio を使います。

モデルのダウンロード後は、音声認識と翻訳は端末上で動作します。

## できること

- 話し言葉を字幕に順次追加し、確定した内容の翻訳を少しずつ表示します。
- モデルのダウンロード時に SHA-256 を検証します。カタログには音声認識モデルが 6 種類、翻訳モデルが 4 種類、音声区間検出用に Silero があります。
- 文字起こしを「履歴」に保存し、テキスト、字幕（`.srt`）、タイムスタンプ付きの JSON として書き出せます。
- 4 つのサンプル音声、ライト・ダークテーマ、インターフェースの拡大縮小に対応しています。

### 言語

インターフェースと翻訳は英語、ロシア語、ドイツ語、スペイン語、フランス語、
イタリア語、ポルトガル語、ポーランド語、トルコ語、ウクライナ語、中国語、日本語、
韓国語の 13 言語に対応しています。初回起動時はシステムの言語設定に従って
インターフェースの言語と翻訳先が選ばれます。該当する言語がなければ英語になります。
発話言語は既定で自動検出され、Whisper が扱うすべての言語を認識できます。

## しくみ

```
システム音声 → 16 kHz モノラル → 音声区間検出（Silero）
            → 音声認識（whisper.cpp） → 翻訳（llama.cpp） → 字幕
```

翻訳は別プロセスで実行されます。モデルの読み込み中は音声をメモリに一時保存し、
音声認識の開始後に処理します。Whisper は言語の自動検出時のエンコーダー出力を再利用
できます。Apple Silicon 向けの標準ビルドでは、Large v3 Turbo モデルが英語音声に
短いコンテキストを使います。また Apple Silicon 上の Silero は、処理対象の音声区間が
伸びるときに、先頭から変化していない部分の状態を再利用します。
[アーキテクチャ](../ARCHITECTURE.md) · [性能測定](../PERFORMANCE.md)

## 対応プラットフォーム

Apple Silicon と Intel の Mac で、macOS 14.4 以降ならシステム音声を取り込めます。
Windows と Linux での音声取り込みは未対応です。

## 動作要件

| | |
|---|---|
| メモリ | 音声認識には 8 GB、翻訳も使う場合は 16 GB を推奨 |
| ディスク容量 | 音声認識モデル 1 種類、Silero、必要に応じて翻訳モデル 1 種類で約 80 MB～6.7 GB |

## インストール

### ダウンロード

[最新リリース](https://github.com/glenau/marswind/releases/latest)から Apple Silicon
向けには `arm64.dmg`、Intel 向けには `x86_64.dmg` で終わるファイルをダウンロードします。
ディスクイメージを開き、Marswind を「アプリケーション」フォルダにドラッグします。

アプリには ad hoc 署名が付いています。初回起動が Gatekeeper によってブロックされた
場合は、ダウンロードしたファイルのチェックサムを確認します。次に
**システム設定 → プライバシーとセキュリティ**を開き、**セキュリティ**欄の Marswind に
対して**このまま開く**を選び、起動を承認します。

### ソースからビルド

Xcode コマンドラインツール（`xcode-select --install`）、安定版 [Rust](https://rustup.rs)、
npm が使える [Node.js](https://nodejs.org) 20 以降、[CMake](https://cmake.org) を
インストールします。

```bash
git clone https://github.com/glenau/marswind.git
cd marswind
bash scripts/install-macos.sh
```

スクリプトはロックファイルに記載された依存関係をインストールし、翻訳コンポーネントと
アプリをビルドして署名します。アプリは `/Applications/Marswind.app` にコピーされます。
自分のアカウントにだけインストールする場合は
`bash scripts/install-macos.sh "$HOME/Applications"` を実行します。

### 初回起動

1. Marswind を開き、**設定 → モデル**で音声認識モデルをインストールします。Silero も同時にインストールされます。翻訳を使う場合は翻訳モデルもインストールします。
2. メモリが 16 GB 以上の Mac には `Large v3 Turbo (compressed)` と `Qwen3 4B Instruct`（合計約 3.1 GB）、8 GB 以上 16 GB 未満の Mac には `Small` と `Qwen3 1.7B`（合計約 1.8 GB）を推奨します。
3. **自動選択**は推奨モデルがインストール済みならそのモデルを使い、未インストールなら一覧で同じ種類のインストール済みモデルの先頭を選びます。**設定 → 一般**で、軽量な翻訳モデル Hy-MT3 1.8B など、インストール済みのモデルを手動で選択できます。翻訳モデルがなければ原文字幕を表示します。[モデルとライセンス](../MODELS.md)
4. **聞き取りを開始**を押し、macOS に求められたらシステム音声の録音を許可します。話し声が含まれる音声や設定画面のサンプルを再生します。[音声録音の許可](https://support.apple.com/guide/mac-help/mchld6aa7d23/mac)

### アップデート

**設定 → このアプリについて → アップデートを確認**を選びます。新しいバージョンが
見つかったら、**ダウンロード**を押します。アプリが Mac のアーキテクチャに対応した
ディスクイメージを「ダウンロード」に保存し、SHA-256 を照合して Finder に表示します。
イメージを開き、「アプリケーション」内の Marswind を置き換えます。

ソースからビルドしたアプリを更新するには、アプリを終了してローカルリポジトリを
更新し、同じインストール先でスクリプトを再実行します。再ビルド後に macOS が
システム音声の録音許可を再度求めることがあります。

## 開発

```bash
npm run dev:macos
npm run check
npm run build:dmg
```

`dev:macos` はデバッグ版のビルド、署名、起動を行います。`check` は Svelte と
TypeScript を検査します。`build:dmg` は署名済みアプリのディスクイメージと
チェックサムファイルを Cargo のビルド先（既定では `src-tauri/target`）に生成します。
[開発とビルド](../../CONTRIBUTING.md) · [リリース手順](../RELEASING.md) · [Apple Silicon で Core ML エンコーダーを使うビルド](../MODELS.md#optional-core-ml-encoder-on-apple-silicon)

## テスト

クローン直後に Rust のテストを実行する場合は、先に翻訳コンポーネントをビルドします。

```bash
npm run build:sidecar
cargo test --locked --manifest-path src-tauri/Cargo.toml
cargo test --locked --manifest-path translator/Cargo.toml
```

音声取り込み、認識、翻訳の検証スクリプトには、署名済みのアプリとインストール済みの
モデルが必要です。テスト音声はシステム出力から再生されます。
[テストコマンドと測定方法](../../tests/README.md)

## プライバシー

音声はメモリ上で処理されます。文字起こしは端末に保存され、「履歴」から削除できます。
アプリが通信するのは、モデルのダウンロード、更新の確認、更新のダウンロードを操作した
ときだけです。アカウントは不要で、テレメトリーもありません。

## コントリビュート

[コントリビューションガイド](../../CONTRIBUTING.md) · [行動規範](../../CODE_OF_CONDUCT.md) · [脆弱性の報告](../../SECURITY.md)

## ライセンス

Marswind のコードは [MIT](../../LICENSE) ライセンスです。Whisper と Silero は MIT、
Qwen3 と Hy-MT3 は Apache-2.0 で配布されています。モデルのダウンロード前にアプリ内で
ライセンスを確認できます。[モデルのライセンス](../MODELS.md#licenses) · [依存関係のライセンス](../../THIRD-PARTY-NOTICES.md)
