<div align="center">

<img src="../../src-tauri/icons/128x128@2x.png" alt="" width="128" height="128">

# Marswind

**컴퓨터에서 재생되는 소리를 위한 실시간 자막과 번역. 완전 오프라인.**

[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](../../LICENSE)
[![Platform: macOS 14.4+](https://img.shields.io/badge/platform-macOS%2014.4%2B-lightgrey.svg)](#지원-플랫폼)
[![Version](https://img.shields.io/badge/version-0.2.2-brightgreen.svg)](https://github.com/glenau/marswind/releases/latest)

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
[日本語](README.ja.md) ·
**한국어**

<img src="../screenshot.png" alt="Marswind 창: 왼쪽은 원문, 오른쪽은 스페인어 번역" width="900">

</div>

Marswind는 컴퓨터에서 재생되는 음성을 인식해 자막과 번역을 실시간으로 표시합니다.
시스템 전체의 소리를 듣거나, 동영상이나 통화가 재생되는 브라우저처럼 특정 앱을
선택할 수 있습니다. macOS에서는 Core Audio로 소리를 캡처합니다.

모델을 내려받은 뒤에는 음성 인식과 번역이 기기에서 실행됩니다.

## 주요 기능

- 말이 이어지는 대로 자막을 추가하고, 확정된 내용의 번역을 순차적으로 표시합니다.
- 모델을 내려받을 때 SHA-256을 검증합니다. 카탈로그에는 음성 인식 모델 6개, 번역 모델 4개, 음성 구간을 감지하는 Silero가 있습니다.
- 받아쓰기 결과를 「기록」에 저장하고 텍스트, 자막(`.srt`), 타임스탬프가 포함된 JSON으로 내보낼 수 있습니다.
- 예제 오디오 4개, 밝은 테마와 어두운 테마, 화면 배율 설정을 제공합니다.

### 언어

인터페이스와 번역은 영어, 러시아어, 독일어, 스페인어, 프랑스어, 이탈리아어, 포르투갈어,
폴란드어, 튀르키예어, 우크라이나어, 중국어, 일본어, 한국어 등 13개 언어를 지원합니다.
처음 실행하면 시스템 설정에 따라 인터페이스와 번역 대상 언어를 선택합니다. 일치하는
언어가 없으면 영어를 사용합니다. 발화 언어는 기본적으로 자동 감지하며, Whisper에서
지원하는 모든 언어를 인식할 수 있습니다.

## 작동 방식

```
시스템 오디오 → 16 kHz 모노 → 음성 구간 감지(Silero)
              → 음성 인식(whisper.cpp) → 번역(llama.cpp) → 자막
```

번역은 별도 프로세스에서 실행됩니다. 모델을 불러오는 동안 오디오를 메모리에
임시 저장해 두었다가 음성 인식이 시작된 뒤 처리합니다. Whisper는 언어 자동 감지에
사용한 인코더 출력을 재사용할 수 있습니다. Apple Silicon용 표준 빌드에서 Large v3 Turbo
모델은 영어 음성에 더 짧은 컨텍스트를 사용합니다. Apple Silicon에서 오디오 창이
길어지면 Silero는 앞부분의 오디오가 같을 때 기존 상태를 재사용합니다.
[아키텍처](../ARCHITECTURE.md) · [성능 측정](../PERFORMANCE.md)

## 지원 플랫폼

Apple Silicon과 Intel Mac에서 macOS 14.4 이상이면 시스템 오디오를 캡처할 수 있습니다.
Windows와 Linux에서는 아직 오디오 캡처를 지원하지 않습니다.

## 요구 사항

| | |
|---|---|
| 메모리 | 음성 인식만 사용하는 경우 8 GB, 번역도 사용하는 경우 16 GB 권장 |
| 디스크 공간 | 음성 인식 모델 1개, Silero, 선택 사항인 번역 모델 1개에 약 80 MB~6.7 GB |

## 설치

### 내려받기

[최신 릴리스](https://github.com/glenau/marswind/releases/latest)에서 Apple Silicon
Mac은 `arm64.dmg`, Intel Mac은 `x86_64.dmg`로 끝나는 파일을 내려받으세요.
디스크 이미지를 열고 Marswind를 「응용 프로그램」 폴더로 드래그하세요.

앱에는 ad hoc 서명이 적용되어 있습니다. Gatekeeper가 첫 실행을 차단하면 다운로드한
파일의 체크섬을 확인하세요. 그런 다음 **시스템 설정 → 개인정보 보호 및 보안**의
**보안** 항목에서 Marswind에 대해 **그래도 열기**를 선택하고 확인하세요.

### 소스에서 빌드

Xcode 명령줄 도구(`xcode-select --install`), 안정 버전의 [Rust](https://rustup.rs),
npm이 포함된 [Node.js](https://nodejs.org) 20 이상, [CMake](https://cmake.org)를
설치하세요.

```bash
git clone https://github.com/glenau/marswind.git
cd marswind
bash scripts/install-macos.sh
```

스크립트는 잠금 파일에 지정된 버전의 의존성을 설치하고 앱과 번역 구성 요소를 빌드하고
서명한 뒤, 앱을 `/Applications/Marswind.app`에 복사합니다. 현재 사용자 전용으로
설치하려면 `bash scripts/install-macos.sh "$HOME/Applications"`를 실행하세요.

### 첫 실행

1. Marswind를 열고 **설정 → 모델**에서 음성 인식 모델을 설치하세요. Silero가 함께 설치됩니다. 번역을 사용하려면 번역 모델도 설치하세요.
2. 메모리가 16 GB 이상인 Mac에는 `Large v3 Turbo (compressed)`와 `Qwen3 4B Instruct`(합계 약 3.1 GB), 8 GB 이상 16 GB 미만인 Mac에는 `Small`과 `Qwen3 1.7B`(합계 약 1.8 GB)를 권장합니다.
3. **자동 선택**은 권장 모델이 설치되어 있으면 해당 모델을 사용합니다. 권장 모델이 없으면 목록에서 같은 유형의 설치된 모델 중 첫 번째를 사용합니다. **설정 → 일반**에서 경량 번역 모델 Hy-MT3 1.8B 등 설치된 모델을 직접 선택할 수 있습니다. 번역 모델이 없으면 원문 자막이 표시됩니다. [모델과 라이선스](../MODELS.md)
4. **듣기 시작**을 누르고 macOS에서 요청하면 시스템 오디오 녹음을 허용하세요. 그런 다음 음성이 포함된 파일이나 설정에 있는 예제 오디오를 재생하세요. [오디오 녹음 권한](https://support.apple.com/guide/mac-help/mchld6aa7d23/mac)

### 업데이트

**설정 → 정보 → 업데이트 확인**을 선택하세요. 새 버전이 있으면 **내려받기**를 누르세요.
앱은 Mac의 아키텍처에 맞는 디스크 이미지를 「다운로드」에 저장하고 SHA-256을
확인한 뒤 Finder에 표시합니다. 이미지를 열고 「응용 프로그램」의 앱을 교체하세요.

소스에서 빌드한 앱을 업데이트하려면 앱을 종료하고 로컬 저장소를 갱신한 뒤, 같은 위치에
설치되도록 설치 스크립트를 다시 실행하세요. 다시 빌드하고 나면 macOS에서 시스템 오디오
녹음 권한을 다시 요청할 수 있습니다.

## 개발

```bash
npm run dev:macos
npm run check
npm run build:dmg
```

`dev:macos`는 디버그 앱을 빌드, 서명, 실행합니다. `check`는 Svelte와 TypeScript를
검사합니다. `build:dmg`는 서명된 앱의 디스크 이미지와 체크섬 파일을 Cargo 빌드 디렉터리
(기본값은 `src-tauri/target`)에 만듭니다.
[개발 및 빌드](../../CONTRIBUTING.md) · [릴리스 절차](../RELEASING.md) · [Apple Silicon에서 Core ML 인코더 지원 빌드](../MODELS.md#optional-core-ml-encoder-on-apple-silicon)

## 테스트

저장소를 막 복제했다면 번역 구성 요소를 먼저 빌드한 뒤 Rust 테스트를 실행하세요.

```bash
npm run build:sidecar
cargo test --locked --manifest-path src-tauri/Cargo.toml
cargo test --locked --manifest-path translator/Cargo.toml
```

캡처, 인식, 번역을 검사하는 스크립트에는 서명된 앱과 설치된 모델이 필요합니다.
테스트 오디오는 시스템 출력으로 재생됩니다. [테스트 명령 및 측정 방법](../../tests/README.md)

## 개인정보 보호

오디오는 메모리에서 처리됩니다. 받아쓰기 결과는 기기에 저장되며 「기록」에서 삭제할
수 있습니다. 앱은 사용자가 모델을 내려받거나 업데이트를 확인하고 내려받을 때만
네트워크에 연결합니다. 계정이 필요 없으며 원격 측정 데이터를 수집하지 않습니다.

## 기여

[기여 안내](../../CONTRIBUTING.md) · [행동 강령](../../CODE_OF_CONDUCT.md) · [보안 취약점 신고](../../SECURITY.md)

## 라이선스

Marswind의 코드는 [MIT](../../LICENSE) 라이선스를 따릅니다. Whisper와 Silero는 MIT,
Qwen3와 Hy-MT3는 Apache-2.0입니다. 각 모델을 내려받기 전에 앱에서 라이선스를 확인할 수
있습니다. [모델 라이선스](../MODELS.md#licenses) · [의존성 라이선스](../../THIRD-PARTY-NOTICES.md)
