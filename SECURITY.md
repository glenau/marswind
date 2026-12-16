# Security Policy

## Supported versions

Marswind provides fixes for the
[latest release](https://github.com/glenau/marswind/releases/latest) and `main`.

## Reporting a vulnerability

**Do not open a public issue.**

Use GitHub's private reporting -
[Security → Report a vulnerability](https://github.com/glenau/marswind/security/advisories/new)
- or email **glenaudev@gmail.com**.

Please include what you can of: what the flaw is, how to reproduce it, what an
attacker gets out of it, and which version and OS you saw it on.

You will get an acknowledgement within **72 hours** and a decision on whether it
is a vulnerability within **7 days**. This is a one-person project, so a fix may
take longer than that; you will be told where it stands rather than left
waiting. Credit in the release notes unless you would rather not have it.

## What is in scope

The parts of the attack surface this project actually owns:

- **Model downloads.** Models are fetched over HTTPS from Hugging Face and
  verified against a SHA-256 in `src-tauri/src/models/catalog.rs` before use.
  A path that lets a file through without that check, or lets a download escape
  the models directory, is in scope.
- **The sidecar protocol.** The app and `marswind-translator` exchange JSON
  lines over a pipe. Anything that makes the app act on data it should not
  trust, or that lets another process talk to the worker, is in scope.
- **Transcripts on disk.** Sessions are written to the app data directory as
  JSON. Anything that widens their permissions, or writes them somewhere else,
  is in scope.
- **The Tauri boundary.** The frontend is trusted, but the capability set in
  `src-tauri/capabilities/default.json` is meant to be the smallest one that
  works. A command reachable from the frontend that does more than its name
  says is in scope.
- **Audio.** Captured audio is held in memory and never written to disk except
  by the explicit self-test. Anything that persists or transmits it is in scope,
  and is the most serious thing you could find here.

## What is out of scope

- Vulnerabilities in whisper.cpp, llama.cpp, Tauri or the models themselves -
  report those upstream. Tell us anyway if Marswind's use of them makes an
  upstream flaw materially worse.
- Anything requiring an attacker who already has code execution as your user.
- The absence of Apple notarization. It is known and documented in the README.
- Missing hardening flags with no demonstrated impact.
- Advisories limited to unreachable SvelteKit server-side request handling.
  The frontend uses `adapter-static` with `ssr = false`.

## What the app does with your data

Captured audio stays in memory during normal use. Model downloads and
update checks or downloads are initiated by the user. Marswind has no
telemetry, analytics, crash reporting or account.

Session transcripts and exports are stored in the app data directory.
You can delete transcripts from History.
