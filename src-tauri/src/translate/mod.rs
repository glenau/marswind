//! Translating committed speech.
//!
//! Recognition hands over a segment as soon as enough words are frozen, rather
//! than waiting for the row they belong to to close; this turns each segment
//! into the target language and emits it. Engines sit behind one enum, so a
//! lighter one can be added without the rest of the pipeline noticing.

pub mod language;
pub mod sidecar;

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant, SystemTime};

use crossbeam_channel::{bounded, Receiver, RecvTimeoutError, Sender};
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter};

use crate::asr::{skip_reporter, Caption};
use crate::perf::{self, SourceTiming};
use crate::WorkerPhase;
use language::Language;
use sidecar::{SidecarProcess, SidecarTranslator, WorkerTiming};

/// How much of the conversation is carried into the next prompt, in characters
/// of source and translation together.
///
/// A sliding window of the last N captions looks like the obvious way to do
/// this and quietly costs everything: drop the oldest turn and the prompt no
/// longer starts the way the last one did, so the worker cannot reuse a single
/// token of what it already read. Letting the conversation grow instead means
/// each request adds a turn to the end and the whole prefix is reused - and the
/// translator has more context, not less.
const HISTORY_BUDGET_CHARS: usize = 2400;
/// Captions kept when the budget is reached. Trimming is what forces a full
/// re-read, so it happens rarely and takes a lot off at once.
const HISTORY_KEEP: usize = 2;
const RETAIN_FOR: Duration = Duration::from_secs(20);
const RESET_TIMEOUT: Duration = Duration::from_millis(250);
const GIB: u64 = 1024 * 1024 * 1024;
const MIN_RETAIN_MEMORY: u64 = 16 * GIB;
const MAX_RETAIN_WEIGHTS: u64 = 3 * GIB;

const TRANSLATION_EVENT: &str = "translate://line";
/// A translation still being generated. The reader gets the first words about a
/// second before the sentence is finished, which is most of the perceived lag.
const PARTIAL_EVENT: &str = "translate://partial";

#[derive(Debug, thiserror::Error)]
pub enum TranslateError {
    #[error("translation is already running")]
    AlreadyRunning,
    #[error("translation is not running")]
    NotRunning,
    #[error("unknown language '{0}'")]
    UnknownLanguage(String),
    #[error("could not load the translation model: {0}")]
    Load(String),
    #[error("translation failed: {0}")]
    Generation(String),
    #[error("{0}")]
    Other(String),
}

impl Serialize for TranslateError {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.to_string())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Engine {
    /// An instruction-tuned model through llama.cpp.
    Llm,
}

/// One translated sentence, kept as context for the next.
#[derive(Debug, Clone)]
pub struct Pair {
    pub source: String,
    pub target: String,
}

#[derive(Debug, Clone)]
pub struct TranslateConfig {
    pub engine: Engine,
    pub model_path: PathBuf,
    pub model_id: String,
    /// How this model wants its conversation laid out. It travels with the
    /// model rather than being guessed from its name.
    pub target: Language,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TranslateState {
    pub running: bool,
    #[serde(flatten)]
    pub phase: WorkerPhase,
    pub engine: Option<Engine>,
    pub model_id: Option<String>,
    pub target_language: Option<String>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct TranslationEvent {
    /// Matches the caption row, so the UI can attach the translation to it.
    line: u64,
    /// Where in that row this piece goes. A row is translated in segments as
    /// its words are committed, and they are appended in this order.
    seq: u32,
    source: String,
    text: String,
    translation_ms: u64,
    /// How long the reader actually waited: the time to the first word shown,
    /// which is the number the streaming exists to lower.
    first_word_ms: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    timing: Option<TranslationTiming>,
}

/// A translation as it is being written. Carries the whole text so far rather
/// than the new piece: a dropped or reordered event then costs nothing.
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct PartialEvent {
    line: u64,
    seq: u32,
    text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    timing: Option<TranslationTiming>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct TranslationTiming {
    #[serde(flatten)]
    source: SourceTiming,
    started_ms: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    first_visible_ms: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    finished_ms: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    worker: Option<WorkerTiming>,
}

struct WorkerControl {
    stopping: AtomicBool,
    // Load and pipe I/O can block. An idle reader is woken through the channel
    // and can hand back its ready worker. The lock prevents starting a request
    // while Stop decides whether it needs to kill the process.
    busy: Mutex<bool>,
    wake: Sender<()>,
}

impl WorkerControl {
    fn begin_request(&self) -> bool {
        let mut busy = self.busy.lock();
        if self.stopping.load(Ordering::Relaxed) {
            return false;
        }
        *busy = true;
        true
    }

    fn cancel(&self, process: &SidecarProcess, retain: bool) {
        let busy = self.busy.lock();
        self.stopping.store(true, Ordering::Relaxed);
        if *busy || !retain {
            process.stop();
        }
        let _ = self.wake.try_send(());
    }
}

struct Running {
    control: Arc<WorkerControl>,
    handle: JoinHandle<Option<SidecarTranslator>>,
    phase: Arc<Mutex<WorkerPhase>>,
    process: Arc<SidecarProcess>,
    engine: Engine,
    model_id: String,
    target_language: String,
    retain: Option<ModelFile>,
}

struct WorkerTask {
    control: Arc<WorkerControl>,
    wake: Receiver<()>,
    phase: Arc<Mutex<WorkerPhase>>,
    process: Arc<SidecarProcess>,
}

#[derive(PartialEq, Eq)]
struct ModelFile {
    engine: Engine,
    id: String,
    path: PathBuf,
    modified: SystemTime,
    size: u64,
}

impl ModelFile {
    fn for_retention(config: &TranslateConfig) -> Option<Self> {
        if crate::models::total_memory_bytes() < MIN_RETAIN_MEMORY
            || (std::env::var_os("MARSWIND_SELFTEST").is_some()
                && std::env::var("MARSWIND_SELFTEST_MT_RETAIN").as_deref() == Ok("0"))
        {
            return None;
        }
        let metadata = config.model_path.metadata().ok()?;
        if metadata.len() > MAX_RETAIN_WEIGHTS {
            return None;
        }
        Some(Self {
            engine: config.engine,
            id: config.model_id.clone(),
            path: config.model_path.clone(),
            modified: metadata.modified().ok()?,
            size: metadata.len(),
        })
    }
}

struct ParkedWorker {
    model: ModelFile,
    translator: SidecarTranslator,
    process: Arc<SidecarProcess>,
    expires: Instant,
    _lease: Sender<()>,
}

pub struct TranslationEngine {
    lifecycle: Mutex<()>,
    running: Mutex<Option<Running>>,
    idle: Arc<Mutex<Option<ParkedWorker>>>,
    #[cfg(target_os = "macos")]
    memory_pressure: dispatch2::DispatchRetained<dispatch2::DispatchSource>,
}

impl TranslationEngine {
    pub fn new() -> Self {
        let idle = Arc::new(Mutex::new(None));
        Self {
            lifecycle: Mutex::default(),
            running: Mutex::default(),
            #[cfg(target_os = "macos")]
            memory_pressure: memory_pressure_source(&idle),
            idle,
        }
    }

    pub fn state(&self) -> TranslateState {
        let running = self.running.lock();
        let phase = running
            .as_ref()
            .map(|r| r.phase.lock().clone())
            .unwrap_or_default();
        TranslateState {
            running: phase.is_running(),
            phase,
            engine: running.as_ref().map(|r| r.engine),
            model_id: running.as_ref().map(|r| r.model_id.clone()),
            target_language: running.as_ref().map(|r| r.target_language.clone()),
        }
    }

    pub fn start(
        &self,
        app: AppHandle,
        captions: Receiver<Caption>,
        config: TranslateConfig,
    ) -> Result<(), TranslateError> {
        let _lifecycle = self.lifecycle.lock();
        let mut running = self.running.lock();
        if running.is_some() {
            return Err(TranslateError::AlreadyRunning);
        }

        let retain = ModelFile::for_retention(&config);
        let retained = self.idle.lock().take().filter(|worker| {
            Some(&worker.model) == retain.as_ref()
                && worker.expires > Instant::now()
                && worker.translator.is_alive()
        });
        let process = retained
            .as_ref()
            .map(|worker| Arc::clone(&worker.process))
            .unwrap_or_default();
        let (wake, wake_signal) = bounded(1);
        let control = Arc::new(WorkerControl {
            stopping: AtomicBool::new(false),
            busy: Mutex::new(true),
            wake,
        });
        let phase = Arc::new(Mutex::new(WorkerPhase::Loading));
        let handle = spawn_worker(
            app,
            captions,
            config.clone(),
            WorkerTask {
                control: Arc::clone(&control),
                wake: wake_signal,
                phase: Arc::clone(&phase),
                process: Arc::clone(&process),
            },
            retained.map(|worker| worker.translator),
        )?;

        *running = Some(Running {
            control,
            handle,
            phase,
            process,
            engine: config.engine,
            model_id: config.model_id,
            target_language: config.target.code.to_string(),
            retain,
        });

        Ok(())
    }

    pub fn stop(&self) -> Result<(), TranslateError> {
        let _lifecycle = self.lifecycle.lock();
        self.stop_worker(true)
    }

    pub fn shutdown(&self) {
        let _lifecycle = self.lifecycle.lock();
        let _ = self.stop_worker(false);
        let idle = self.idle.lock().take();
        drop(idle);
    }

    pub fn evict_idle_model(&self, model_id: &str) {
        let _lifecycle = self.lifecycle.lock();
        let evicted = self
            .idle
            .lock()
            .take_if(|worker| worker.model.id == model_id);
        drop(evicted);
    }

    fn stop_worker(&self, retain: bool) -> Result<(), TranslateError> {
        let Some(running) = self.running.lock().take() else {
            return Err(TranslateError::NotRunning);
        };

        let retained_model = running
            .retain
            .filter(|model| retain && model.path.is_file());
        running
            .control
            .cancel(&running.process, retained_model.is_some());
        if let (Ok(Some(mut translator)), Some(model)) = (running.handle.join(), retained_model) {
            if translator.is_alive() && translator.reset(RESET_TIMEOUT) {
                self.park(model, translator, running.process);
            }
        }
        log::info!("translation stopped");
        Ok(())
    }

    fn park(&self, model: ModelFile, translator: SidecarTranslator, process: Arc<SidecarProcess>) {
        let (lease, parked) = bounded::<()>(0);
        let expires = Instant::now() + RETAIN_FOR;
        *self.idle.lock() = Some(ParkedWorker {
            model,
            translator,
            process,
            expires,
            _lease: lease,
        });
        let idle = Arc::downgrade(&self.idle);
        let timer = std::thread::Builder::new()
            .name("marswind-mt-idle".into())
            .spawn(move || {
                if matches!(
                    parked.recv_timeout(expires.saturating_duration_since(Instant::now())),
                    Err(RecvTimeoutError::Timeout)
                ) {
                    if let Some(idle) = idle.upgrade() {
                        let expired = idle
                            .lock()
                            .take_if(|worker| worker.expires <= Instant::now());
                        drop(expired);
                    }
                }
            });
        if timer.is_err() {
            let idle = self.idle.lock().take();
            drop(idle);
        }
    }
}

impl Drop for TranslationEngine {
    fn drop(&mut self) {
        #[cfg(target_os = "macos")]
        self.memory_pressure.cancel();
        self.shutdown();
    }
}

#[cfg(target_os = "macos")]
fn memory_pressure_source(
    idle: &Arc<Mutex<Option<ParkedWorker>>>,
) -> dispatch2::DispatchRetained<dispatch2::DispatchSource> {
    use dispatch2::{
        _dispatch_source_type_memorypressure, dispatch_source_memorypressure_flags_t as Pressure,
        DispatchObject, DispatchSource,
    };

    let mask =
        Pressure::DISPATCH_MEMORYPRESSURE_WARN.0 | Pressure::DISPATCH_MEMORYPRESSURE_CRITICAL.0;
    // SAFETY: this dispatch source uses handle zero, the OS memory-pressure
    // mask, and the default global queue. Dispatch copies the event block.
    unsafe {
        let source = DispatchSource::new(
            (&raw const _dispatch_source_type_memorypressure).cast_mut(),
            0,
            mask as usize,
            None,
        );
        let idle = Arc::downgrade(idle);
        let handler = block2::RcBlock::new(move || {
            if let Some(idle) = idle.upgrade() {
                let evicted = idle.lock().take();
                drop(evicted);
            }
        });
        source.set_event_handler_with_block(block2::RcBlock::as_ptr(&handler));
        source.activate();
        source
    }
}

fn spawn_worker(
    app: AppHandle,
    captions: Receiver<Caption>,
    config: TranslateConfig,
    task: WorkerTask,
    retained: Option<SidecarTranslator>,
) -> Result<JoinHandle<Option<SidecarTranslator>>, TranslateError> {
    std::thread::Builder::new()
        .name("marswind-translate".into())
        .spawn(move || {
            let result = run(&app, &captions, &config, &task, retained);
            if task.control.stopping.load(Ordering::Relaxed) {
                return result.ok();
            }
            let error = match result {
                Ok(_) => "recognition ended".into(),
                Err(error) => error.to_string(),
            };
            log::error!("translation stopped with an error: {error}");
            WorkerPhase::Failed { error }.publish(&app, &task.phase);

            // Recognition can continue. Settle the translation cells for
            // captions already queued or emitted after this failure.
            let mut skip = skip_reporter(&app);
            while !task.control.stopping.load(Ordering::Relaxed) {
                crossbeam_channel::select_biased! {
                    recv(task.wake) -> _ => break,
                    recv(captions) -> caption => match caption {
                        Ok(caption) => skip(caption.line, caption.seq),
                        Err(_) => break,
                    },
                }
            }
            None
        })
        .map_err(|e| TranslateError::Other(format!("could not start the translation thread: {e}")))
}

fn run(
    app: &AppHandle,
    captions: &Receiver<Caption>,
    config: &TranslateConfig,
    task: &WorkerTask,
    retained: Option<SidecarTranslator>,
) -> Result<SidecarTranslator, TranslateError> {
    let loading = Instant::now();
    let reused = retained.is_some();
    let mut translator = match retained {
        Some(translator) => translator,
        None => match config.engine {
            Engine::Llm => SidecarTranslator::spawn(
                &config.model_path,
                recommended_threads(),
                Arc::clone(&task.process),
                &task.control.stopping,
            )?,
        },
    };
    *task.control.busy.lock() = false;
    if task.control.stopping.load(Ordering::Relaxed) {
        return Ok(translator);
    }
    WorkerPhase::Ready.publish(app, &task.phase);
    log::info!(
        "translation started: engine=llm model={} target={} in {:?} reused={reused}",
        config.model_id,
        config.target.code,
        loading.elapsed()
    );

    let mut history: Vec<Pair> = Vec::new();
    let profile = perf::enabled();

    while !task.control.stopping.load(Ordering::Relaxed) {
        let caption = crossbeam_channel::select_biased! {
            recv(task.wake) -> _ => break,
            recv(captions) -> caption => match caption {
                Ok(caption) => caption,
                Err(_) => break,
            },
        };

        if caption.text.trim().is_empty() {
            continue;
        }
        if !task.control.begin_request() {
            break;
        }

        let started = Instant::now();
        let mut timing = profile.then(|| TranslationTiming {
            source: caption.timing.unwrap_or_default(),
            started_ms: perf::now_ms(),
            first_visible_ms: None,
            finished_ms: None,
            worker: None,
        });
        log::debug!(
            "translation queue_ms={} line={}.{}",
            started.duration_since(caption.queued_at).as_millis(),
            caption.line,
            caption.seq
        );

        // The pieces go straight to the UI as they arrive. Nothing is kept from
        // them: the finished translation below is what history and the
        // transcript are built from.
        let mut shown = String::new();
        let mut first_word: Option<Instant> = None;
        let mut on_delta = |delta: &str| {
            if task.control.stopping.load(Ordering::Relaxed) {
                return;
            }
            shown.push_str(delta);
            if shown.trim().is_empty() {
                return;
            }
            let first = first_word.is_none();
            if first {
                first_word = Some(Instant::now());
                if let Some(timing) = timing.as_mut() {
                    timing.first_visible_ms = Some(perf::now_ms());
                }
            }
            let event_timing = timing.clone().map(|mut timing| {
                timing.source.emitted_ms = Some(perf::now_ms());
                timing
            });
            let _ = app.emit(
                PARTIAL_EVENT,
                PartialEvent {
                    line: caption.line,
                    seq: caption.seq,
                    text: shown.trim_end().to_string(),
                    timing: event_timing,
                },
            );
        };

        let result = translator.translate(
            &caption.text,
            &history,
            config.target,
            profile,
            &mut on_delta,
        );
        *task.control.busy.lock() = false;
        if task.control.stopping.load(Ordering::Relaxed) {
            break;
        }
        let translated = match result {
            Ok(translated) => translated,
            Err(error) => {
                log::error!("could not translate a caption: {error}");
                skip_reporter(app)(caption.line, caption.seq);
                continue;
            }
        };
        let first_word_ms = first_word
            .map(|at| at.duration_since(started).as_millis() as u64)
            .unwrap_or_else(|| started.elapsed().as_millis() as u64);

        if translated.text.is_empty() {
            skip_reporter(app)(caption.line, caption.seq);
            continue;
        }

        history.push(Pair {
            source: caption.text.clone(),
            target: translated.text.clone(),
        });
        trim_history(&mut history);

        if let Some(timing) = timing.as_mut() {
            let finished = perf::now_ms();
            timing.finished_ms = Some(finished);
            timing.first_visible_ms.get_or_insert(finished);
            timing.worker = translated.timing;
        }
        let _ = app.emit(
            TRANSLATION_EVENT,
            TranslationEvent {
                line: caption.line,
                seq: caption.seq,
                source: caption.text,
                text: translated.text,
                translation_ms: started.elapsed().as_millis() as u64,
                first_word_ms,
                timing,
            },
        );
    }

    Ok(translator)
}

/// Drops the oldest captions once the conversation is too long to keep sending.
/// Nothing happens until the budget is reached, and then most of it goes at
/// once - see `HISTORY_BUDGET_CHARS`.
fn trim_history(history: &mut Vec<Pair>) {
    let length: usize = history
        .iter()
        .map(|pair| pair.source.len() + pair.target.len())
        .sum();

    if length > HISTORY_BUDGET_CHARS && history.len() > HISTORY_KEEP {
        history.drain(..history.len() - HISTORY_KEEP);
    }
}

/// Translation shares the machine with recognition, which is already using
/// most of it.
fn recommended_threads() -> i32 {
    let cores = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4);
    (cores / 2).clamp(2, 6) as i32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn state_is_idle_before_starting() {
        let engine = TranslationEngine::new();
        let state = engine.state();

        assert!(!state.running);
        assert!(state.model_id.is_none());
    }

    #[test]
    fn stopping_when_idle_is_an_error_not_a_panic() {
        let engine = TranslationEngine::new();
        assert!(matches!(engine.stop(), Err(TranslateError::NotRunning)));
    }

    #[test]
    fn thread_count_leaves_room_for_recognition() {
        let threads = recommended_threads();
        assert!((2..=6).contains(&threads));
    }

    fn pair(length: usize) -> Pair {
        Pair {
            source: "a".repeat(length),
            target: "b".repeat(length),
        }
    }

    #[test]
    fn a_short_conversation_is_kept_whole() {
        let mut history = vec![pair(50), pair(50), pair(50), pair(50)];

        trim_history(&mut history);

        // Nothing is dropped, so the next prompt still starts the way this one
        // did and the worker reuses all of it.
        assert_eq!(history.len(), 4);
    }

    #[test]
    fn a_conversation_past_its_budget_is_cut_back_hard() {
        let mut history: Vec<Pair> = (0..8).map(|_| pair(400)).collect();

        trim_history(&mut history);

        assert_eq!(history.len(), HISTORY_KEEP);
    }

    #[test]
    fn trimming_never_empties_the_context() {
        let mut history = vec![pair(4000)];

        trim_history(&mut history);

        assert_eq!(history.len(), 1);
    }
}
