//! Talking to the translation worker.
//!
//! Translation runs in its own process, not out of caution but out of
//! necessity: whisper.cpp and llama.cpp each bundle a copy of ggml, and linking
//! both into one executable silently corrupts whichever loses the symbol race.
//! The failure is not a link error - recognition simply starts emitting
//! "!!!!!!!" instead of words.
//!
//! The upside of being forced here: a translator that runs out of memory or
//! crashes takes nothing else with it.

use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use crossbeam_channel::{bounded, RecvTimeoutError};
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};

use super::language::Language;
use super::{Pair, TranslateError};

const BINARY_NAME: &str = "marswind-translator";

#[derive(Serialize)]
struct Request<'a> {
    id: u64,
    source: &'a str,
    history: &'a [Pair],
    target: &'a str,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    profile: bool,
}

/// One line back from the worker. A `delta` is a piece of a translation still
/// being generated; anything else is the finished answer.
#[derive(Deserialize)]
struct Response {
    id: u64,
    #[serde(default)]
    delta: Option<String>,
    #[serde(default)]
    text: Option<String>,
    #[serde(default)]
    error: Option<String>,
    #[serde(default)]
    timing: Option<WorkerTiming>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct WorkerTiming {
    tokenize_ms: f64,
    prefill_ms: f64,
    first_token_ms: Option<f64>,
    decode_ms: f64,
    prompt_tokens: usize,
    reused_tokens: usize,
    output_tokens: usize,
}

pub(super) struct Translated {
    pub text: String,
    pub timing: Option<WorkerTiming>,
}

#[derive(Serialize)]
struct ResetRequest {
    id: u64,
    command: &'static str,
}

#[derive(Deserialize)]
struct ResetReply {
    id: u64,
    reset: bool,
}

#[derive(Deserialize)]
struct Ready {
    ready: bool,
    #[serde(rename = "loadMs", default)]
    load_ms: u64,
}

impl Serialize for Pair {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeStruct;
        let mut pair = serializer.serialize_struct("Pair", 2)?;
        pair.serialize_field("source", &self.source)?;
        pair.serialize_field("target", &self.target)?;
        pair.end()
    }
}

/// Shared with the controller so Stop can interrupt a blocked greeting or reply.
#[derive(Default)]
pub(super) struct SidecarProcess(Mutex<Option<Child>>);

impl SidecarProcess {
    fn publish(&self, child: Child, stop: &AtomicBool) -> bool {
        let mut slot = self.0.lock();
        if stop.load(Ordering::Relaxed) {
            drop(slot);
            Self::terminate(child);
            return false;
        }
        *slot = Some(child);
        true
    }

    pub(super) fn stop(&self) {
        let child = self.0.lock().take();
        if let Some(child) = child {
            Self::terminate(child);
        }
    }

    fn is_alive(&self) -> bool {
        self.0
            .lock()
            .as_mut()
            .is_some_and(|child| matches!(child.try_wait(), Ok(None)))
    }

    fn terminate(mut child: Child) {
        let _ = child.kill();
        let _ = child.wait();
    }
}

pub struct SidecarTranslator {
    process: Arc<SidecarProcess>,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
    next_id: u64,
}

impl SidecarTranslator {
    pub(super) fn spawn(
        model: &Path,
        threads: i32,
        process: Arc<SidecarProcess>,
        stop: &AtomicBool,
    ) -> Result<Self, TranslateError> {
        let binary = locate_binary()?;
        log::info!("starting the translation worker at {}", binary.display());

        let mut child = Command::new(&binary)
            .arg("--model")
            .arg(model)
            .arg("--threads")
            .arg(threads.to_string())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| {
                TranslateError::Load(format!("could not start {}: {e}", binary.display()))
            })?;

        let (Some(stdin), Some(stdout)) = (child.stdin.take(), child.stdout.take()) else {
            SidecarProcess::terminate(child);
            return Err(TranslateError::Load(
                "the worker has no stdin or stdout".into(),
            ));
        };
        let stderr = child.stderr.take();
        if !process.publish(child, stop) {
            return Err(TranslateError::Load(
                "the worker was stopped during startup".into(),
            ));
        }

        // llama.cpp is chatty on stderr. Draining it into the log keeps the
        // pipe from filling up and stalling the worker mid-sentence.
        if let Some(stderr) = stderr {
            std::thread::spawn(move || {
                for line in BufReader::new(stderr).lines().map_while(Result::ok) {
                    log::debug!("translator: {line}");
                }
            });
        }

        let mut translator = Self {
            process,
            stdin,
            stdout: BufReader::new(stdout),
            next_id: 1,
        };
        translator.wait_until_ready()?;

        Ok(translator)
    }

    /// The worker announces itself once the model is loaded, so a slow load
    /// looks like a slow start rather than a translation that never arrives.
    fn wait_until_ready(&mut self) -> Result<(), TranslateError> {
        let mut line = String::new();
        if self
            .stdout
            .read_line(&mut line)
            .map_err(|e| TranslateError::Load(e.to_string()))?
            == 0
        {
            return Err(TranslateError::Load(
                "the worker exited before it was ready - check the log for its error".into(),
            ));
        }

        let ready: Ready = serde_json::from_str(line.trim())
            .map_err(|e| TranslateError::Load(format!("unexpected greeting {line:?}: {e}")))?;
        if !ready.ready {
            return Err(TranslateError::Load("the worker reported a failure".into()));
        }

        log::info!(
            "translation worker ready, model loaded in {} ms",
            ready.load_ms
        );
        Ok(())
    }

    pub(super) fn is_alive(&self) -> bool {
        self.process.is_alive()
    }

    /// Clear the previous conversation as part of stopping, before retaining
    /// the model. A failed reset leaves nothing to reuse.
    pub(super) fn reset(&mut self, timeout: Duration) -> bool {
        let process = Arc::clone(&self.process);
        let (completed, pending) = bounded::<()>(0);
        let Ok(watchdog) = std::thread::Builder::new()
            .name("marswind-mt-reset".into())
            .spawn(move || {
                if matches!(
                    pending.recv_timeout(timeout),
                    Err(RecvTimeoutError::Timeout)
                ) {
                    process.stop();
                }
            })
        else {
            return false;
        };

        let id = self.take_id();
        let request = ResetRequest {
            id,
            command: "reset",
        };
        let mut line = String::new();
        let reset = self.send(&request).is_ok()
            && self
                .stdout
                .read_line(&mut line)
                .is_ok_and(|bytes| bytes > 0)
            && serde_json::from_str::<ResetReply>(line.trim())
                .is_ok_and(|reply| reply.id == id && reply.reset);

        drop(completed);
        let _ = watchdog.join();
        reset && self.is_alive()
    }

    pub(super) fn translate(
        &mut self,
        source: &str,
        history: &[Pair],
        target: Language,
        profile: bool,
        on_delta: &mut dyn FnMut(&str),
    ) -> Result<Translated, TranslateError> {
        let id = self.take_id();
        self.send(&Request {
            id,
            source,
            history,
            target: target.name,
            profile,
        })?;

        // Requests are answered in order, so anything with a different id is a
        // stale answer from a request we gave up on.
        loop {
            let mut line = String::new();
            if self
                .stdout
                .read_line(&mut line)
                .map_err(|e| TranslateError::Generation(e.to_string()))?
                == 0
            {
                return Err(TranslateError::Generation(
                    "the worker exited mid-translation".into(),
                ));
            }

            let response: Response = match serde_json::from_str(line.trim()) {
                Ok(response) => response,
                Err(e) => {
                    log::warn!("unparseable answer from the worker {line:?}: {e}");
                    continue;
                }
            };

            if response.id != id {
                continue;
            }
            if let Some(delta) = response.delta {
                on_delta(&delta);
                continue;
            }
            if let Some(error) = response.error {
                return Err(TranslateError::Generation(error));
            }
            return Ok(Translated {
                text: response.text.unwrap_or_default(),
                timing: response.timing,
            });
        }
    }

    fn send(&mut self, request: &impl Serialize) -> Result<(), TranslateError> {
        let request = serde_json::to_string(request)
            .map_err(|e| TranslateError::Generation(e.to_string()))?;
        writeln!(self.stdin, "{request}")
            .and_then(|()| self.stdin.flush())
            .map_err(|e| TranslateError::Generation(format!("the worker is gone: {e}")))
    }

    fn take_id(&mut self) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        id
    }
}

impl Drop for SidecarTranslator {
    fn drop(&mut self) {
        self.process.stop();
    }
}

/// Finds the worker binary next to the app, which is where both a bundle and a
/// development build put it.
fn locate_binary() -> Result<PathBuf, TranslateError> {
    let mut candidates = Vec::new();

    if let Ok(executable) = std::env::current_exe() {
        if let Some(directory) = executable.parent() {
            candidates.push(directory.join(BINARY_NAME));
            candidates.push(directory.join(format!("{BINARY_NAME}-{}", target_triple())));
        }
    }

    // Running from a checkout, before anything has been bundled.
    if let Ok(directory) = std::env::current_dir() {
        candidates.push(
            directory
                .join("translator/target/release")
                .join(BINARY_NAME),
        );
        candidates.push(
            directory
                .join("../translator/target/release")
                .join(BINARY_NAME),
        );
    }

    candidates
        .iter()
        .find(|path| path.is_file())
        .cloned()
        .ok_or_else(|| {
            TranslateError::Load(format!(
                "could not find the translation worker; looked in {}",
                candidates
                    .iter()
                    .map(|p| p.display().to_string())
                    .collect::<Vec<_>>()
                    .join(", ")
            ))
        })
}

fn target_triple() -> &'static str {
    // Tauri names bundled sidecars after the target they were built for.
    if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
        "aarch64-apple-darwin"
    } else if cfg!(all(target_os = "macos", target_arch = "x86_64")) {
        "x86_64-apple-darwin"
    } else if cfg!(all(target_os = "windows", target_arch = "x86_64")) {
        "x86_64-pc-windows-msvc"
    } else {
        "unknown"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    fn test_worker(mut command: Command) -> SidecarTranslator {
        let process = Arc::new(SidecarProcess::default());
        let mut child = command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let stdin = child.stdin.take().unwrap();
        let stdout = BufReader::new(child.stdout.take().unwrap());
        assert!(process.publish(child, &AtomicBool::new(false)));
        SidecarTranslator {
            process,
            stdin,
            stdout,
            next_id: 1,
        }
    }

    #[cfg(unix)]
    #[test]
    fn an_acknowledged_reset_keeps_the_worker_alive() {
        let mut command = Command::new("/bin/sh");
        command.arg("-c").arg(
            r#"IFS= read -r request &&
               [ "$request" = '{"id":1,"command":"reset"}' ] &&
               printf '%s\n' '{"id":1,"reset":true}' &&
               IFS= read -r next"#,
        );
        let mut translator = test_worker(command);
        assert!(translator.reset(Duration::from_secs(2)));
        assert!(translator.is_alive());
    }

    #[cfg(unix)]
    #[test]
    fn a_worker_that_does_not_acknowledge_reset_is_reaped() {
        let mut command = Command::new("/bin/sleep");
        command.arg("30");
        let mut translator = test_worker(command);
        assert!(!translator.reset(Duration::from_millis(25)));
        assert!(!translator.is_alive());
    }

    #[cfg(unix)]
    #[test]
    fn stopping_the_process_unblocks_an_unready_sidecar() {
        use std::{sync::mpsc, time::Duration};

        let mut command = Command::new("/bin/sleep");
        command.arg("30");
        let mut translator = test_worker(command);
        let process = Arc::clone(&translator.process);
        let (done, ready) = mpsc::channel();
        let reader = std::thread::spawn(move || done.send(translator.wait_until_ready()).unwrap());
        process.stop();
        assert!(matches!(
            ready.recv_timeout(Duration::from_secs(2)).unwrap(),
            Err(TranslateError::Load(_))
        ));
        reader.join().unwrap();
        assert!(process.0.lock().is_none());
    }

    #[cfg(unix)]
    #[test]
    fn a_child_started_after_stop_is_reaped_without_becoming_active() {
        let process = SidecarProcess::default();
        let child = Command::new("/bin/sleep").arg("30").spawn().unwrap();
        assert!(!process.publish(child, &AtomicBool::new(true)));
        assert!(process.0.lock().is_none());
    }

    #[test]
    fn a_request_serialises_with_the_language_name() {
        let language = crate::translate::language::find("ru").unwrap();
        let json = serde_json::to_string(&Request {
            id: 1,
            source: "Good evening.",
            history: &[],
            target: language.name,
            profile: false,
        })
        .unwrap();

        assert!(json.contains("\"target\":\"Russian\""));
        assert!(json.contains("\"id\":1"));
    }

    #[test]
    fn history_serialises_as_pairs() {
        let history = vec![Pair {
            source: "The committee met.".into(),
            target: "Комитет собрался.".into(),
        }];
        let json = serde_json::to_string(&Request {
            id: 2,
            source: "They voted.",
            history: &history,
            target: "Russian",
            profile: false,
        })
        .unwrap();

        assert!(json.contains("Комитет собрался."));
    }

    #[test]
    fn a_response_parses_either_way() {
        let ok: Response =
            serde_json::from_str(r#"{"id":1,"text":"Добрый вечер.","ms":10}"#).unwrap();
        assert_eq!(ok.text.as_deref(), Some("Добрый вечер."));
        assert!(ok.error.is_none());

        let failed: Response = serde_json::from_str(r#"{"id":2,"error":"boom","ms":0}"#).unwrap();
        assert_eq!(failed.error.as_deref(), Some("boom"));
    }

    #[test]
    fn a_chunk_is_told_apart_from_an_answer() {
        let chunk: Response = serde_json::from_str(r#"{"id":3,"delta":"Добрый "}"#).unwrap();
        assert_eq!(chunk.delta.as_deref(), Some("Добрый "));
        assert!(chunk.text.is_none());

        let answer: Response =
            serde_json::from_str(r#"{"id":3,"text":"Добрый вечер.","ms":900}"#).unwrap();
        assert!(answer.delta.is_none());
    }

    #[test]
    fn the_target_triple_is_known_on_this_platform() {
        assert_ne!(target_triple(), "unknown");
    }
}
