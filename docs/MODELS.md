# Models

Marswind downloads model weights on demand. The
[catalog](../src-tauri/src/models/catalog.rs) lists the publisher URL, size,
SHA-256 and license for each model. All offered recognition models are
multilingual. The catalog uses MIT and Apache-2.0 licenses.

## What you need

| Purpose | Model | Download size |
|---|---|---:|
| Speech recognition | One of six Whisper models | 78 MB–1.6 GB |
| Voice activity detection | Silero VAD | 885 KB |
| Translation | One of four translation models, optional | 1.3–5.0 GB |

In **Settings → Models**, installing a recognition model also downloads
Silero if needed. If the Silero download is interrupted, retry it from its
own row. You can listen with recognition and Silero alone.

### Automatic selection

**Settings → General** defaults to **Automatic** for recognition and
translation. Each time listening starts, Marswind uses the recommended model
if it is installed, otherwise the first installed model of that kind in
catalog order. A manually selected model takes priority while it is installed.
The recommendation depends on total memory and is independent of the
translation target language.

| Total memory | Recognition | Translation |
|---|---|---|
| 16 GB or more | Large v3 Turbo (compressed) | Qwen3 4B Instruct |
| 8 GB to under 16 GB | Small | Qwen3 1.7B |
| Under 8 GB | Base | Qwen3 1.7B |

## The catalog

### Recognition

| Model ID | Size |
|---|---:|
| `tiny` | 78 MB |
| `base` | 148 MB |
| `small` | 488 MB |
| `large-v3-turbo-q5_0` | 574 MB |
| `medium` | 1.53 GB |
| `large-v3-turbo` | 1.62 GB |

Whisper detects the source language by default. You can also choose it in
**Settings → General**.

#### Optional Core ML encoder on Apple Silicon

Build the app with Core ML support using `MARSWIND_COREML=1`.

```bash
MARSWIND_COREML=1 bash scripts/install-macos.sh
```

Install one of the Large v3 Turbo models in Settings. Extract the upstream
archive and place the whole `ggml-large-v3-turbo-encoder.mlmodelc` folder next
to the Whisper `.bin` in
`~/Library/Application Support/com.marswind.app/models/`. The archive is
1.17 GB and the extracted encoder adds about 1.28 GB. Verify the archive's
SHA-256 before extracting. [Whisper Turbo Core ML encoder](https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-large-v3-turbo-encoder.mlmodelc.zip)

```text
84bedfe895bd7b5de6e8e89a0803dfc5addf8c0c5bc4c937451716bf7cf7988a
```

The Core ML build uses the standard Whisper encoder when a companion
encoder is absent. The first run with the encoder can take longer while
Core ML prepares it. [Benchmarks](PERFORMANCE.md#core-ml)

### Translation

| Model ID | Size |
|---|---:|
| `qwen3-1.7b-q4` | 1.28 GB |
| `hy-mt3-1.8b-q4` | 1.35 GB |
| `qwen3-4b-instruct-q4` | 2.50 GB |
| `qwen3-8b-q4` | 5.03 GB |

All four use GGUF at Q4_K_M and support the app's thirteen target languages.
For the compact Hy-MT3 translator, install it in **Settings → Models** and
select it in **Settings → General**. [Translation measurements](PERFORMANCE.md#translation-models)

## Licenses

Settings shows a link to the model's license before you install it.

| Model | Published by | License |
|---|---|---|
| whisper `tiny` … `large-v3-turbo` | [ggerganov/whisper.cpp](https://huggingface.co/ggerganov/whisper.cpp) | [MIT](https://opensource.org/license/mit) |
| Silero VAD `v5.1.2` | [ggml-org/whisper-vad](https://huggingface.co/ggml-org/whisper-vad) | [MIT](https://opensource.org/license/mit) |
| Qwen3 1.7B | [ggml-org/Qwen3-1.7B-GGUF](https://huggingface.co/ggml-org/Qwen3-1.7B-GGUF) | [Apache-2.0](https://www.apache.org/licenses/LICENSE-2.0) |
| Qwen3 4B Instruct | [unsloth/Qwen3-4B-Instruct-2507-GGUF](https://huggingface.co/unsloth/Qwen3-4B-Instruct-2507-GGUF) | [Apache-2.0](https://www.apache.org/licenses/LICENSE-2.0) |
| Qwen3 8B | [unsloth/Qwen3-8B-GGUF](https://huggingface.co/unsloth/Qwen3-8B-GGUF) | [Apache-2.0](https://www.apache.org/licenses/LICENSE-2.0) |
| Tencent Hy-MT3 1.8B | [tencent/Hy-MT3-1.8B-GGUF](https://huggingface.co/tencent/Hy-MT3-1.8B-GGUF) | [Apache-2.0](https://huggingface.co/tencent/Hy-MT3-1.8B-GGUF/blob/02969629feae5b30a9c084179517a5de188f8862/LICENSE.txt) |

## What a download does

1. Streams the file from its catalog URL over HTTPS to a `.part` file,
   reporting progress and computing its SHA-256.
2. Checks the digest against the catalog and renames the verified file into
   place.
3. On cancellation or failure, removes the partial file before releasing the
   download slot so another attempt can start.

For files already on disk, the app checks that their size matches the catalog
when listing installed models.

## Where they live

```text
~/Library/Application Support/com.marswind.app/models/
```

Use **Settings → Models** to remove installed weights. Transcripts and
exports use a separate directory. [App data layout](ARCHITECTURE.md#data-on-disk)

## Adding one

Add a `ModelSpec` with the publisher's URL, exact file size in bytes,
SHA-256 and license. Use the file's Hugging Face LFS metadata or measure
the downloaded file.

```bash
shasum -a 256 path/to/model.gguf
stat -f %z path/to/model.gguf
```

If a translation model uses a new prompt format, update
[engine.rs](../translator/src/engine.rs) and verify translation across turns.
The catalog tests check IDs, filenames, checksums, license metadata and the
multilingual recognition policy.
