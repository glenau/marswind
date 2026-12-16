//! Streaming speech recognition on top of whisper.cpp.
//!
//! Whisper works on fixed windows, so turning it into a live captioner means
//! deciding two things continuously: when to run it, and which of its words to
//! believe. Silero VAD answers the first (run on speech, cut on silence) and
//! LocalAgreement-2 answers the second.

pub mod agreement;

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use crossbeam_channel::{bounded, Receiver, Sender, TrySendError};
use parking_lot::Mutex;
use serde::Serialize;
use tauri::{AppHandle, Emitter};
use unicode_segmentation::UnicodeSegmentation;
use whisper_rs::{
    FullParams, SamplingStrategy, WhisperContext, WhisperContextParameters, WhisperVadContext,
    WhisperVadContextParams, WhisperVadParams,
};

use crate::audio::{AudioReader, TARGET_SAMPLE_RATE};
use crate::perf::{self, SourceTiming};
use crate::WorkerPhase;
use agreement::{
    is_suffix_punctuation, join, same_spoken_unit, separator, terminal_punctuation, LocalAgreement,
    Word,
};

const SAMPLE_RATE_F: f64 = TARGET_SAMPLE_RATE as f64;

/// Don't bother whisper until there is at least this much audio. Whisper is
/// unreliable on very short windows - the first words of a phrase come out
/// mangled - and two consecutive runs can agree on the same mangled guess,
/// which would commit it.
const MIN_INFER_SECONDS: f64 = 1.6;
/// How much new audio to accumulate between runs. A word needs two runs to
/// agree before it is committed, so this lands directly in the caption lag -
/// but dropping below the time one run takes would just queue work.
const STEP_SECONDS: f64 = 0.5;
/// A phrase this long without a pause gets committed anyway. Whisper degrades
/// on very long windows and the user should not wait forever for a full stop.
const MAX_WINDOW_SECONDS: f64 = 20.0;
/// A delayed reader feeds the normal recognition loop several seconds at a
/// time. Each pass keeps enough overlap for agreement across the backlog.
const MAX_READ_SAMPLES: usize = 4 * TARGET_SAMPLE_RATE as usize;
/// Whisper's encoder downsamples its 10 ms mel frames by two.
const SAMPLES_PER_ENCODER_FRAME: usize = TARGET_SAMPLE_RATE as usize / 50;
/// Whisper's flash attention aligns the encoder context to blocks of 256.
const ENCODER_FRAME_BLOCK: usize = 256;
/// Trailing silence that ends a phrase.
const FLUSH_SILENCE_SECONDS: f32 = 0.7;
/// A window with less speech than this is not worth transcribing. Whisper
/// invents text when handed silence - "Thank you." and "Be a man." are its
/// favourites - so silence must never reach it.
const MIN_SPEECH_SECONDS: f32 = 0.25;
/// Audio kept when discarding a silent window, so a word starting right at the
/// boundary is not cut in half.
const SILENCE_KEEP_SECONDS: f64 = 0.5;
/// Audio kept before the last committed word when trimming. Whisper's word
/// timestamps are approximate, so this is deliberately generous:
/// re-transcribing a little audio is free, losing a word is not.
///
/// Keeping several seconds of already-captioned audio here as context for the
/// model was tried and measured clearly worse - 32.5% word error rate against
/// 10.4% on the same clip - so the margin stays small on purpose.
const TRIM_MARGIN_SECONDS: f64 = 0.3;
/// Words of already-committed text fed back to whisper as context.
const PROMPT_WORDS: usize = 32;
/// Committed words kept for spotting a re-read. The trim leaves a fraction of a
/// second of captioned audio in the window, which is a word or two.
const RECENT_WORDS: usize = 6;
/// How far past the captioned audio a word may end and still count as a re-read
/// of it. Whisper's word times move by around a tenth of a second between
/// windows, and the word straddling the boundary is the one that matters most.
const RE_READ_SLACK_SECONDS: f64 = 0.5;
/// Shortest line that may be closed by a full stop. Without this, "Mr." or a
/// one-word answer would each become their own caption.
const MIN_WORDS_PER_LINE: usize = 4;
/// Shortest row that may be closed at a comma.
const MIN_CLAUSE_WORDS: usize = 8;
/// Longest row allowed without any boundary at all. A row is what the reader
/// reads, so this is a readability limit, not a latency one - the translator
/// stopped waiting for rows when segments were introduced, below.
const MAX_WORDS_PER_LINE: usize = 16;

// A row of the transcript and a unit of translation used to be the same thing,
// and that is what made the translation lag a whole line behind the speaker: a
// row only closes at a boundary, so committed words - words LocalAgreement has
// already frozen and shown in full brightness - sat untranslated waiting for the
// rest of a sentence they were never going to change with.
//
// They are separate now. Committed words go to the translator in **segments** as
// soon as there are enough of them to translate, while the row they belong to
// keeps growing on screen. Segments are smaller than rows and cut on the same
// kinds of boundary, so what the reader gets is still one row of source beside
// one row of target, assembled from two or three pieces that each started as
// early as they could.
//
/// Shortest segment that may be closed by a full stop.
const MIN_SEGMENT_SENTENCE_WORDS: usize = 4;
/// Shortest segment that may be closed at a comma.
const MIN_SEGMENT_CLAUSE_WORDS: usize = 5;
/// Longest segment with no boundary in it at all.
///
/// The floor here is not quality, it is arithmetic: every segment is a request
/// to a language model sharing a GPU with recognition, and segments this size
/// arrive about every two seconds of speech. Smaller ones translate worse -
/// there is not enough of a clause to place the words - and stop being free.
const MAX_SEGMENT_WORDS: usize = 8;
const EARLY_SEGMENT_SENTENCE_WORDS: usize = 2;
const EARLY_SEGMENT_CLAUSE_WORDS: usize = 4;
/// Words at the end of a hypothesis that are never committed, however often
/// whisper repeats them.
///
/// Whisper completes what it thinks it heard, so a window that ends mid-phrase
/// gets an invented ending - and because the next window starts with the same
/// audio, it often invents the same ending again. Two runs agreeing is not
/// evidence when both are guessing at the same cut-off point, so the tail stays
/// provisional until real audio pushes it inward.
const UNSTABLE_TAIL_WORDS: usize = 2;

const TRANSCRIPT_EVENT: &str = "asr://transcript";
/// A segment that never reached the translator because it was too far behind.
const SKIPPED_EVENT: &str = "translate://skipped";

/// Segments a downstream stage may fall behind by.
///
/// Translation is slower than recognition, so this is where a backlog builds,
/// and segments arrive at roughly twice the rate rows used to. Overflowing this
/// is not silent: the segment is reported skipped so the row it belongs to
/// stops waiting for a translation that is never coming.
const SUBSCRIBER_CAPACITY: usize = 64;

#[derive(Debug, thiserror::Error)]
pub enum AsrError {
    #[error("recognition is already running")]
    AlreadyRunning,
    #[error("recognition is not running")]
    NotRunning,
    #[error("audio capture must be started before recognition")]
    CaptureNotRunning,
    #[error("whisper failed: {0}")]
    Whisper(String),
    #[error("{0}")]
    Other(String),
}

impl Serialize for AsrError {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.to_string())
    }
}

impl From<whisper_rs::WhisperError> for AsrError {
    fn from(value: whisper_rs::WhisperError) -> Self {
        Self::Whisper(value.to_string())
    }
}

#[derive(Debug, Clone)]
pub struct AsrConfig {
    pub model_path: PathBuf,
    pub vad_model_path: PathBuf,
    pub model_id: String,
    /// ISO code, or `None` to let whisper detect the language.
    pub language: Option<String>,
    /// Feed recent captions back to whisper as context. Helps with names and
    /// terminology, but a garbled caption biases the next window towards more
    /// of the same.
    pub use_prompt: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AsrState {
    pub running: bool,
    #[serde(flatten)]
    pub phase: WorkerPhase,
    pub model_id: Option<String>,
    pub language: Option<String>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct TranscriptEvent {
    /// Identifies the phrase being built, so the UI updates a line in place
    /// instead of appending duplicates.
    line: u64,
    /// How many translation segments this row was cut into. Only meaningful on
    /// a finished row, and it is what lets the interface tell "still coming"
    /// from "never arriving".
    segments: u32,
    /// Words two consecutive runs agreed on. These never change again.
    text: String,
    /// Words seen once. Shown dimmed, and may still be revised.
    tentative: String,
    tentative_separator: &'static str,
    #[serde(rename = "final")]
    is_final: bool,
    inference_ms: u64,
    window_seconds: f32,
    #[serde(skip_serializing_if = "Option::is_none")]
    timing: Option<SourceTiming>,
}

struct Running {
    stop: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
    phase: Arc<Mutex<WorkerPhase>>,
    model_id: String,
    language: Option<String>,
}

/// A piece of committed text, ready for translation.
///
/// Several of these make up one row of the transcript: `line` says which row it
/// belongs to and `seq` where in that row it goes, so the translations can be
/// appended in order as they come back.
#[derive(Debug, Clone)]
pub struct Caption {
    pub line: u64,
    pub seq: u32,
    pub text: String,
    pub queued_at: Instant,
    pub timing: Option<SourceTiming>,
}

static NEXT_ROW_BASE: AtomicU64 = AtomicU64::new(0);

#[derive(Default)]
pub struct AsrEngine {
    lifecycle: Mutex<()>,
    running: Mutex<Option<Running>>,
    subscribers: Arc<Mutex<Vec<Sender<Caption>>>>,
}

impl AsrEngine {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn state(&self) -> AsrState {
        let running = self.running.lock();
        let phase = running
            .as_ref()
            .map(|r| r.phase.lock().clone())
            .unwrap_or_default();
        AsrState {
            running: phase.is_running(),
            phase,
            model_id: running.as_ref().map(|r| r.model_id.clone()),
            language: running.as_ref().and_then(|r| r.language.clone()),
        }
    }

    /// Receives every finished caption from now on. Dropping the receiver
    /// unsubscribes.
    pub fn subscribe(&self) -> Receiver<Caption> {
        let (sender, receiver) = bounded(SUBSCRIBER_CAPACITY);
        self.subscribers.lock().push(sender);
        receiver
    }

    pub fn start(
        &self,
        app: AppHandle,
        audio: AudioReader,
        config: AsrConfig,
    ) -> Result<(), AsrError> {
        let _lifecycle = self.lifecycle.lock();
        let mut running = self.running.lock();
        if running.is_some() {
            return Err(AsrError::AlreadyRunning);
        }

        let stop = Arc::new(AtomicBool::new(false));
        let phase = Arc::new(Mutex::new(WorkerPhase::Loading));
        let handle = spawn_worker(
            app,
            audio,
            config.clone(),
            Arc::clone(&self.subscribers),
            Arc::clone(&stop),
            Arc::clone(&phase),
        )?;

        *running = Some(Running {
            stop,
            handle: Some(handle),
            phase,
            model_id: config.model_id,
            language: config.language,
        });

        Ok(())
    }

    pub fn stop(&self) -> Result<(), AsrError> {
        let _lifecycle = self.lifecycle.lock();
        let Some(mut running) = self.running.lock().take() else {
            return Err(AsrError::NotRunning);
        };

        running.stop.store(true, Ordering::Relaxed);
        if let Some(handle) = running.handle.take() {
            let _ = handle.join();
        }
        log::info!("recognition stopped");
        Ok(())
    }
}

impl Drop for AsrEngine {
    fn drop(&mut self) {
        let _ = self.stop();
    }
}

fn spawn_worker(
    app: AppHandle,
    audio: AudioReader,
    config: AsrConfig,
    subscribers: Arc<Mutex<Vec<Sender<Caption>>>>,
    stop: Arc<AtomicBool>,
    phase: Arc<Mutex<WorkerPhase>>,
) -> Result<JoinHandle<()>, AsrError> {
    std::thread::Builder::new()
        .name("marswind-asr".into())
        .spawn(move || {
            let test_pcm = audio.is_test_pcm();
            let result = run(&app, audio, &config, &subscribers, &stop, &phase);
            if !stop.load(Ordering::Relaxed) {
                let error = match result {
                    Ok(()) if test_pcm => {
                        WorkerPhase::Idle.publish(&app, &phase);
                        return;
                    }
                    Ok(()) => "audio capture ended".into(),
                    Err(error) => error.to_string(),
                };
                log::error!("recognition stopped with an error: {error}");
                WorkerPhase::Failed { error }.publish(&app, &phase);
            }
        })
        .map_err(|e| AsrError::Other(format!("could not start the recognition thread: {e}")))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AudioContextMode {
    Full,
    Conservative,
    Balanced,
    Compact,
}

impl AudioContextMode {
    fn for_model(model_id: &str) -> Self {
        if cfg!(all(
            target_os = "macos",
            target_arch = "aarch64",
            not(feature = "coreml")
        )) && matches!(model_id, "large-v3-turbo-q5_0" | "large-v3-turbo")
        {
            Self::Balanced
        } else {
            Self::Full
        }
    }

    fn selftest_override() -> Result<Option<Self>, AsrError> {
        let selection = std::env::var("MARSWIND_SELFTEST_AUDIO_CONTEXT").ok();
        let mode = match selection.as_deref() {
            None => return Ok(None),
            Some("full") => return Ok(Some(Self::Full)),
            Some("conservative") => Self::Conservative,
            Some("balanced") => Self::Balanced,
            Some("compact") => Self::Compact,
            Some(other) => {
                return Err(AsrError::Other(format!(
                    "unknown self-test audio context '{other}'; expected full, conservative, balanced or compact"
                )))
            }
        };
        if cfg!(feature = "coreml") {
            return Err(AsrError::Other(
                "shortened self-test audio contexts require a build without Core ML".into(),
            ));
        }
        Ok(Some(mode))
    }

    fn frames(self, samples: usize, model_frames: i32) -> i32 {
        let (minimum_frames, padding_seconds) = match self {
            Self::Full => return 0,
            Self::Conservative => (1024, 2),
            Self::Balanced => (768, 2),
            Self::Compact => (512, 1),
        };
        let padded_samples = samples + padding_seconds * TARGET_SAMPLE_RATE as usize;
        let frames = padded_samples
            .div_ceil(SAMPLES_PER_ENCODER_FRAME)
            .max(minimum_frames)
            .next_multiple_of(ENCODER_FRAME_BLOCK);
        if frames < model_frames as usize {
            frames as i32
        } else {
            0
        }
    }
}

fn run(
    app: &AppHandle,
    mut audio: AudioReader,
    config: &AsrConfig,
    subscribers: &Arc<Mutex<Vec<Sender<Caption>>>>,
    stop: &AtomicBool,
    phase: &Mutex<WorkerPhase>,
) -> Result<(), AsrError> {
    let loading = Instant::now();
    let selftest = std::env::var_os("MARSWIND_SELFTEST").is_some();
    // Grapheme-level agreement changes where Whisper's audio window is
    // trimmed. Keep phrase-level recognition for compact scripts until the
    // incremental policy preserves quality.
    let split_compact =
        selftest && std::env::var("MARSWIND_SELFTEST_COMPACT_ASR").as_deref() == Ok("1");
    let default_audio_context = AudioContextMode::for_model(&config.model_id);
    let context_override = if selftest {
        AudioContextMode::selftest_override()?
    } else {
        None
    };
    let audio_context = context_override.unwrap_or(default_audio_context);
    let spoken = config
        .language
        .as_deref()
        .filter(|language| !language.is_empty() && *language != "auto");
    let check_detected_language =
        context_override.is_none() && spoken.is_none() && audio_context != AudioContextMode::Full;
    let english_id = whisper_rs::get_lang_id("en");
    let mut use_short_context =
        context_override.is_some() || spoken.is_none_or(|lang| lang == "en");
    let (flash_override, step_override, flush_override) = if selftest {
        (
            std::env::var("MARSWIND_SELFTEST_FLASH_ATTENTION").ok(),
            std::env::var("MARSWIND_SELFTEST_STEP_MS")
                .ok()
                .and_then(|ms| ms.parse::<u32>().ok())
                .filter(|ms| (100..=5000).contains(ms)),
            std::env::var("MARSWIND_SELFTEST_FLUSH_MS")
                .ok()
                .and_then(|ms| ms.parse::<u32>().ok())
                .filter(|ms| (300..=2000).contains(ms)),
        )
    } else {
        (None, None, None)
    };
    let flash_attention = match flash_override.as_deref() {
        Some("0") => false,
        Some("1") => true,
        _ => cfg!(all(target_os = "macos", target_arch = "aarch64")),
    };
    let mut context_params = WhisperContextParameters::default();
    context_params.flash_attn(flash_attention);
    let context = WhisperContext::new_with_params(&config.model_path, context_params)?;
    let model_frames = context.n_audio_ctx();
    let mut state = context.create_state()?;

    let mut vad_context_params = WhisperVadContextParams::new();
    vad_context_params.set_use_gpu(false);
    if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
        vad_context_params.set_n_threads(1);
    }
    let mut vad =
        WhisperVadContext::new(&config.vad_model_path.to_string_lossy(), vad_context_params)?;

    crate::selftest::delay_recognition(loading.elapsed(), stop);
    if stop.load(Ordering::Relaxed) {
        return Ok(());
    }
    WorkerPhase::Ready.publish(app, phase);
    log::info!(
        "recognition started with model {} in {:?} (flash attention: {flash_attention})",
        config.model_id,
        loading.elapsed()
    );

    let threads = recommended_threads();
    let log_vad_timing = log::log_enabled!(log::Level::Debug);
    let min_samples = (MIN_INFER_SECONDS * SAMPLE_RATE_F) as usize;
    let step_seconds = step_override.map_or(STEP_SECONDS, |ms| f64::from(ms) / 1000.0);
    let step_samples = (step_seconds * SAMPLE_RATE_F) as usize;
    let flush_silence = flush_override.map_or(FLUSH_SILENCE_SECONDS, |ms| ms as f32 / 1000.0);
    let max_samples = (MAX_WINDOW_SECONDS * SAMPLE_RATE_F) as usize;

    let mut window: Vec<f32> = Vec::with_capacity(max_samples + step_samples);
    let mut agreement = LocalAgreement::new();
    let trace = perf::enabled();
    let mut row = Row {
        id: NEXT_ROW_BASE.fetch_add(1 << 32, Ordering::Relaxed),
        early_first_segment: selftest
            && std::env::var("MARSWIND_SELFTEST_SEGMENTS").as_deref() == Ok("early"),
        ..Row::default()
    };
    let mut history: Vec<String> = Vec::new();
    let mut fresh_samples = 0usize;
    // How much of the window, from its start, has already become committed
    // words. Trimming deliberately leaves a margin of captioned audio in place,
    // so this says both that the next hypothesis will re-read something and how
    // much of the window may be discarded without losing anything.
    let mut captioned_until = 0.0f64;
    // The last few committed words, kept past the caption line they went into,
    // so a re-read can still be recognized after the line has closed.
    let mut recent: Vec<Word> = Vec::new();

    while !stop.load(Ordering::Relaxed) {
        let previous = window.len();
        let limit = MAX_READ_SAMPLES.min(max_samples.saturating_sub(previous).max(step_samples));
        let Some((received, skipped)) = audio.read(limit, Duration::from_millis(100), &mut window)
        else {
            break;
        };
        if skipped > 0 {
            // Start the window after the gap. A hypothesis spanning missing
            // audio can commit words the speaker never said.
            close_rows(
                app,
                subscribers,
                &mut row,
                &mut history,
                0,
                seconds(previous),
                true,
            );
            window.drain(..previous);
            agreement.reset();
            recent.clear();
            captioned_until = 0.0;
            fresh_samples = 0;
        }
        fresh_samples += received;

        let overlong = window.len() >= max_samples;
        if window.len() < min_samples || fresh_samples < step_samples {
            continue;
        }
        fresh_samples = 0;
        let delivered_ms = trace.then(|| audio.delivered_at_cursor_ms()).flatten();

        // A window of digital silence cannot start a phrase. Skip the VAD
        // while idle and keep it responsible for pauses during speech.
        let nothing_pending = row.words.is_empty() && agreement.tentative().is_empty();
        let speech = if nothing_pending && window.iter().all(|sample| *sample == 0.0) {
            Speech {
                total_seconds: 0.0,
                trailing_silence: seconds(window.len()),
            }
        } else {
            let vad_started = log_vad_timing.then(Instant::now);
            let speech = detect_speech(&mut vad, &window)?;
            if let Some(started) = vad_started {
                log::debug!("vad_elapsed_us={}", started.elapsed().as_micros());
            }
            speech
        };

        // Silence with nothing part-said behind it: drop all but the tail of the
        // window and wait. Silence with a row still open has to go to whisper -
        // that is how the row gets finished.
        if speech.total_seconds < MIN_SPEECH_SECONDS && nothing_pending {
            let keep = (SILENCE_KEEP_SECONDS * SAMPLE_RATE_F) as usize;
            if window.len() > keep {
                window.drain(..window.len() - keep);
            }
            continue;
        }

        let prompt = if config.use_prompt {
            prompt_from(&history, &row.words)
        } else {
            String::new()
        };

        let mut audio_ctx_frames = if use_short_context {
            audio_context.frames(window.len(), model_frames)
        } else {
            0
        };
        let started = Instant::now();
        let asr_started_ms = trace.then(perf::now_ms);
        let mut hypothesis = transcribe(
            &mut state,
            &window,
            config.language.as_deref(),
            &prompt,
            threads,
            audio_ctx_frames,
            split_compact,
        )?;
        if check_detected_language {
            let detected_id = state.full_lang_id_from_state();
            use_short_context = english_id == Some(detected_id);
            if audio_ctx_frames > 0 && !use_short_context {
                // Keep the live benefit for English. On the first non-English
                // window, discard the shortened hypothesis and retry with
                // the detected language and its full context.
                log::debug!("using full audio context for detected language {detected_id}");
                audio_ctx_frames = 0;
                hypothesis = transcribe(
                    &mut state,
                    &window,
                    whisper_rs::get_lang_str(detected_id),
                    &prompt,
                    threads,
                    audio_ctx_frames,
                    split_compact,
                )?;
            }
        }
        let inference_ms = started.elapsed().as_millis() as u64;
        log::debug!(
            "inference={inference_ms}ms window={:.1}s speech={:.1}s hypothesis={} silence={:.2}s audio_ctx_frames={audio_ctx_frames}",
            seconds(window.len()),
            speech.total_seconds,
            hypothesis.len(),
            speech.trailing_silence
        );

        // The head of the window is audio that has already been captioned, kept
        // only so a word straddling the boundary is not cut in half. Whisper
        // reads it again, and those words have to come off before the
        // hypothesis is compared with anything: LocalAgreement lines the tail of
        // the last hypothesis up against the head of this one, and a re-read
        // word at the front pushes the two out of step - which is how a word
        // ends up committed twice and the caption reads "Good Good evening".
        let mut hypothesis = drop_repeat_of(&recent, hypothesis, captioned_until);
        let window_seconds = window.len() as f64 / SAMPLE_RATE_F;
        if trace {
            for word in &mut hypothesis {
                word.timing = Some(SourceTiming {
                    audio_end_ms: delivered_ms.map(|delivered| {
                        delivered - (window_seconds - word.end.clamp(0.0, window_seconds)) * 1000.0
                    }),
                    asr_started_ms,
                    ..SourceTiming::default()
                });
            }
        }

        // A window that loops the same phrase back at us is whisper failing,
        // not the speaker repeating themselves. Feeding it into the committed
        // text would poison the prompt and make the next window worse.
        if looks_degenerate(&hypothesis) {
            log::warn!(
                "discarding a degenerate hypothesis of {} words over {:.1}s",
                hypothesis.len(),
                seconds(window.len())
            );
            // Only the audio that has already been captioned may go. Clearing
            // the whole window here used to take the words nobody had read yet
            // with it, and a sentence would simply vanish from the transcript.
            let captioned = (captioned_until * SAMPLE_RATE_F) as usize;
            window.drain(..captioned.min(window.len()));
            captioned_until = 0.0;
            agreement.reset();
            continue;
        }

        let stable_len = hypothesis.len().saturating_sub(UNSTABLE_TAIL_WORDS);
        let (stable, tail) = hypothesis.split_at(stable_len);

        let mut newly = agreement.advance(stable);
        mark_stable(&mut newly);
        row.words.extend(newly.iter().cloned());
        if let Some(last) = newly.last() {
            captioned_until = captioned_until.max(last.end);
        }
        remember(&mut recent, &newly);

        let mut provisional = agreement.tentative().to_vec();
        provisional.extend_from_slice(tail);

        // A pause ends the phrase whether or not anything is waiting to be
        // shown. The window must be cleared either way: audio that has already
        // been captioned and then goes quiet would otherwise sit there and be
        // transcribed a second time when speech resumes.
        let phrase_ended = speech.trailing_silence >= flush_silence;

        if phrase_ended || overlong {
            // Nothing more is coming for this phrase, so the tail that was held
            // back is as good as it will get.
            let mut flushed = agreement.flush();
            let mut tail = tail.to_vec();
            mark_stable(&mut flushed);
            mark_stable(&mut tail);
            remember(&mut recent, &flushed);
            remember(&mut recent, &tail);
            row.words.extend(flushed);
            row.words.extend(tail);
            close_rows(
                app,
                subscribers,
                &mut row,
                &mut history,
                inference_ms,
                seconds(window.len()),
                true,
            );

            agreement.reset();
            window.clear();
            captioned_until = 0.0;
            continue;
        }

        // Committed audio must leave the window before the next run, or whisper
        // transcribes it again and LocalAgreement, which compares the tail of
        // the last hypothesis against the head of the new one, finds no overlap
        // and commits the same words twice.
        //
        // Only words committed in this round may drive the trim: their
        // timestamps come from the window as it is right now. Earlier words
        // carry timestamps of windows that no longer exist.
        let trim_to = newly.last().map(|word| word.end);

        // Rows that have reached a boundary are closed, and then everything
        // committed since the last segment goes to the translator whether the
        // row it belongs to is finished or not.
        close_rows(
            app,
            subscribers,
            &mut row,
            &mut history,
            inference_ms,
            seconds(window.len()),
            false,
        );
        let committed = row.words.len();
        send_segments(
            subscribers,
            &mut row,
            committed,
            false,
            &mut skip_reporter(app),
        );

        let text = join(&row.words);
        let tentative_separator = provisional
            .first()
            .map_or("", |word| separator(&text, word));
        emit(
            app,
            TranscriptEvent {
                line: row.id,
                segments: row.seq,
                text,
                tentative: join(&provisional),
                tentative_separator,
                is_final: false,
                inference_ms,
                window_seconds: seconds(window.len()),
                timing: row
                    .words
                    .last()
                    .or_else(|| provisional.last())
                    .and_then(|word| word.timing),
            },
        );

        if let Some(boundary) = trim_to {
            let cut = ((boundary - TRIM_MARGIN_SECONDS).max(0.0) * SAMPLE_RATE_F) as usize;
            // Never cut the whole window: a badly placed timestamp would throw
            // away audio nobody has read yet.
            let cut = cut.min(window.len() * 4 / 5);
            if cut > 0 {
                window.drain(..cut);
                captioned_until = (captioned_until - cut as f64 / SAMPLE_RATE_F).max(0.0);
            }
        }
    }

    Ok(())
}

/// The row of the transcript currently being built.
#[derive(Default)]
struct Row {
    /// Committed words of this row. They never change; the row is open only in
    /// the sense that more may be added.
    words: Vec<Word>,
    /// How many of `words` have already gone to the translator.
    sent: usize,
    /// Which segment of this row comes next.
    seq: u32,
    /// Matches the `line` of the transcript events, so the UI can attach
    /// translations to the right row.
    id: u64,
    early_first_segment: bool,
}

fn mark_stable(words: &mut [Word]) {
    if words.first().is_some_and(|word| word.timing.is_some()) {
        let stable_ms = Some(perf::now_ms());
        for timing in words.iter_mut().filter_map(|word| word.timing.as_mut()) {
            timing.stable_ms = stable_ms;
        }
    }
}

/// Hands the translator every segment of `row.words[..limit]` that is ready.
///
/// This is what stops the translation lagging a row behind: it runs on every
/// pass, on committed text, without waiting for the row to be finished. With
/// `force` the whole range goes, however short the last piece is - used when the
/// row is closing and nothing more is coming.
fn send_segments(
    subscribers: &Arc<Mutex<Vec<Sender<Caption>>>>,
    row: &mut Row,
    limit: usize,
    force: bool,
    on_skip: &mut dyn FnMut(u64, u32),
) {
    while row.sent < limit {
        let available = &row.words[row.sent..limit];
        let boundary = if !force && row.seq == 0 && row.early_first_segment {
            early_segment_break(available).or_else(|| segment_break(available))
        } else {
            segment_break(available)
        };
        let end = match boundary {
            Some(end) => end,
            None if force => available.len() - 1,
            None => break,
        };

        let text = join(&available[..=end]);
        let mut timing = available[end].timing;
        row.sent += end + 1;
        if text.is_empty() {
            continue;
        }

        let queued_at = Instant::now();
        if let Some(timing) = &mut timing {
            timing.queued_ms = Some(perf::now_ms());
        }
        let delivered = broadcast(
            subscribers,
            Caption {
                line: row.id,
                seq: row.seq,
                text,
                queued_at,
                timing,
            },
        );
        if !delivered {
            on_skip(row.id, row.seq);
        }
        row.seq += 1;
    }
}

/// Closes every row that has reached a boundary and starts the next one. With
/// `force`, whatever is left becomes a row of its own - a pause has ended the
/// phrase, so there is nothing left to wait for.
fn close_rows(
    app: &AppHandle,
    subscribers: &Arc<Mutex<Vec<Sender<Caption>>>>,
    row: &mut Row,
    history: &mut Vec<String>,
    inference_ms: u64,
    window_seconds: f32,
    force: bool,
) {
    while let Some(end) = next_break(&row.words) {
        // On a forced close the whole phrase is already in hand, so a break
        // that would leave two words behind is not worth taking - they would go
        // out as a row of their own.
        let trailing = &row.words[end + 1..];
        if force
            && !trailing.is_empty()
            && at_content_size(trailing, MIN_WORDS_PER_LINE, 2)
                .next()
                .is_none()
        {
            break;
        }
        finish_row(
            app,
            subscribers,
            row,
            end + 1,
            history,
            inference_ms,
            window_seconds,
        );
    }

    if force && !row.words.is_empty() {
        let all = row.words.len();
        finish_row(
            app,
            subscribers,
            row,
            all,
            history,
            inference_ms,
            window_seconds,
        );
    }
}

/// Emits the first `count` words of `row` as a finished row and moves on to the
/// next one. Anything in them the translator has not seen goes first, so closing
/// a row never loses a segment.
#[allow(clippy::too_many_arguments)]
fn finish_row(
    app: &AppHandle,
    subscribers: &Arc<Mutex<Vec<Sender<Caption>>>>,
    row: &mut Row,
    count: usize,
    history: &mut Vec<String>,
    inference_ms: u64,
    window_seconds: f32,
) {
    send_segments(subscribers, row, count, true, &mut skip_reporter(app));

    let segments = row.seq;
    let text = join(&row.words[..count]);
    let timing = row.words[count - 1].timing;
    row.words.drain(..count);
    row.sent = row.sent.saturating_sub(count);
    row.seq = 0;

    if text.is_empty() {
        return;
    }

    emit(
        app,
        TranscriptEvent {
            line: row.id,
            segments,
            text: text.clone(),
            tentative: String::new(),
            tentative_separator: "",
            is_final: true,
            inference_ms,
            window_seconds,
            timing,
        },
    );
    history.push(text);
    if history.len() > 3 {
        history.remove(0);
    }
    row.id += 1;
}

/// Index of the last word of the next translation segment, if enough has been
/// committed to be worth translating.
fn segment_break(words: &[Word]) -> Option<usize> {
    boundary_of(
        words,
        MIN_SEGMENT_SENTENCE_WORDS,
        MIN_SEGMENT_CLAUSE_WORDS,
        MAX_SEGMENT_WORDS,
    )
}

fn early_segment_break(words: &[Word]) -> Option<usize> {
    let sentence = boundary_at_or_after(words, EARLY_SEGMENT_SENTENCE_WORDS, |word| {
        safe_early_boundary(word) && ends_sentence(std::slice::from_ref(word))
    });
    let clause = boundary_at_or_after(words, EARLY_SEGMENT_CLAUSE_WORDS, |word| {
        safe_early_boundary(word) && ends_clause(&word.text)
    });
    [sentence, clause].into_iter().flatten().min()
}

fn safe_early_boundary(word: &Word) -> bool {
    if !word.boundary_confirmed {
        return false;
    }
    let mut content = word.text.chars().rev().filter(|c| c.is_alphanumeric());
    let Some(last) = content.next() else {
        return false;
    };
    // Let the longer segment handle ambiguous decimal stops and initials.
    !last.is_numeric()
        && (terminal_punctuation(&word.text) != Some('.') || content.next().is_some())
}

/// Index of the last word of the next caption, if the committed text has
/// reached somewhere it can be cut.
///
/// A full stop is the best place and a comma is the next best; the word count
/// is a valve for speech that has neither. Whichever comes first wins, because
/// the point is to hand the translator something as soon as there is something
/// worth handing over.
fn next_break(words: &[Word]) -> Option<usize> {
    boundary_of(
        words,
        MIN_WORDS_PER_LINE,
        MIN_CLAUSE_WORDS,
        MAX_WORDS_PER_LINE,
    )
}

/// Where a run of committed words may be cut, given how long each kind of
/// boundary has to wait. Rows and segments differ only in these numbers.
fn boundary_of(
    words: &[Word],
    min_sentence: usize,
    min_clause: usize,
    max_words: usize,
) -> Option<usize> {
    let sentence = boundary_at_or_after(words, min_sentence, |word| {
        ends_sentence(std::slice::from_ref(word))
    });
    let clause = boundary_at_or_after(words, min_clause, |word| ends_clause(&word.text));

    match (sentence, clause) {
        (Some(a), Some(b)) => Some(a.min(b)),
        (found, other) => found.or(other),
    }
    .or_else(|| {
        at_content_size(words, max_words, 3)
            .next()
            .map(|(index, _)| index)
    })
}

/// The first word past a minimum length that satisfies `is_boundary`.
fn boundary_at_or_after(
    words: &[Word],
    min_words: usize,
    is_boundary: impl Fn(&Word) -> bool,
) -> Option<usize> {
    at_content_size(words, min_words, 2)
        .find(|(_, word)| is_boundary(word))
        .map(|(index, _)| index)
}

/// A grapheme is a smaller unit than a space-delimited word. Allow longer
/// runs of graphemes before cutting phrases without spaces.
fn at_content_size(
    words: &[Word],
    min_words: usize,
    graphemes_per_word: usize,
) -> impl Iterator<Item = (usize, &Word)> {
    let mut size = 0;
    words.iter().enumerate().skip_while(move |(_, word)| {
        size += if word.compact { 1 } else { graphemes_per_word };
        size < min_words * graphemes_per_word
    })
}

/// Whether a word closes a clause. A dash is left out deliberately: whisper
/// uses it for hesitation as often as for punctuation, and cutting on it splits
/// mid-thought.
fn ends_clause(text: &str) -> bool {
    matches!(
        terminal_punctuation(text.trim_end()),
        Some(',' | ';' | ':' | '、' | '，' | '；' | '：' | '،' | '؛')
    )
}

/// Removes the leading words of a hypothesis that repeat the end of what has
/// already been captioned.
///
/// The longest overlap wins, so a whole re-read clause comes off in one piece
/// rather than leaving its tail behind. Timestamps look like the obvious way to
/// do this and are not: whisper's word times shift by a tenth of a second
/// between windows, which is the width of a short word, so cutting on them
/// takes real words with it - measured, and it cost "by **a** failure".
///
/// Matching text alone is not enough to call a word a re-read - a speaker may
/// genuinely repeat themselves - so the words must also sit inside the audio
/// that was captioned before, `captioned_until` seconds of it, with slack for
/// the timestamp drift that makes timing useless on its own.
fn drop_repeat_of(recent: &[Word], hypothesis: Vec<Word>, captioned_until: f64) -> Vec<Word> {
    if captioned_until <= 0.0 || recent.is_empty() {
        return hypothesis;
    }

    let limit = captioned_until + RE_READ_SLACK_SECONDS;
    let longest = recent.len().min(hypothesis.len());
    for overlap in (1..=longest).rev() {
        if hypothesis[overlap - 1].end > limit {
            continue;
        }
        let tail = &recent[recent.len() - overlap..];
        let head = &hypothesis[..overlap];
        if tail.iter().zip(head).all(|(a, b)| same_spoken_unit(a, b)) {
            return hypothesis[overlap..].to_vec();
        }
    }

    hypothesis
}

/// Keeps the tail of what has been captioned, bounded.
fn remember(recent: &mut Vec<Word>, words: &[Word]) {
    recent.extend_from_slice(words);
    if recent.len() > RECENT_WORDS {
        recent.drain(..recent.len() - RECENT_WORDS);
    }
}

/// Hands a segment to every downstream stage. A stage that has fallen behind
/// loses the segment rather than stalling recognition - stale subtitles are
/// worse than missing ones.
///
/// Returns false if any subscriber had to drop it, so the caller can say so.
/// Dropping quietly is what left rows on screen waiting forever for a
/// translation that was never sent.
fn broadcast(subscribers: &Arc<Mutex<Vec<Sender<Caption>>>>, caption: Caption) -> bool {
    let mut delivered = true;
    let mut subscribers = subscribers.lock();
    subscribers.retain(|sender| match sender.try_send(caption.clone()) {
        Ok(()) => true,
        Err(TrySendError::Full(_)) => {
            log::warn!(
                "translation is behind; skipped segment {}.{}",
                caption.line,
                caption.seq
            );
            delivered = false;
            true
        }
        Err(TrySendError::Disconnected(_)) => false,
    });
    delivered
}

/// Reports a skipped segment to the interface.
pub(crate) fn skip_reporter(app: &AppHandle) -> impl FnMut(u64, u32) + '_ {
    |line, seq| {
        let _ = app.emit(SKIPPED_EVENT, SkippedEvent { line, seq });
    }
}

/// Tells the interface a segment is not coming, so the row it belongs to can
/// settle instead of showing "translating…" for the rest of the session.
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct SkippedEvent {
    line: u64,
    seq: u32,
}

/// Titles and abbreviations that end in a period without ending a sentence.
const ABBREVIATIONS: [&str; 12] = [
    "mr", "mrs", "ms", "dr", "prof", "st", "vs", "etc", "inc", "ltd", "jr", "sr",
];

/// Whether the committed text has reached a full stop.
fn ends_sentence(words: &[Word]) -> bool {
    let Some(last) = words.last() else {
        return false;
    };
    let text = last.text.trim_end();

    if matches!(
        terminal_punctuation(text),
        Some('!' | '?' | '…' | '。' | '．' | '！' | '？' | '؟' | '।' | '॥')
    ) {
        return true;
    }
    if terminal_punctuation(text) != Some('.') {
        return false;
    }

    let core = text.trim_end_matches(|c| matches!(c, '.' | '"' | '\'' | '”' | '’' | '»'));
    let letters: String = core
        .chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(|c| c.to_lowercase())
        .collect();

    if ABBREVIATIONS.contains(&letters.as_str()) {
        return false;
    }

    // Dotted initialisms such as "U.S." or "e.g." - a period inside a very
    // short word means the word is not over.
    !(core.contains('.') && letters.len() <= 4)
}

fn transcribe(
    state: &mut whisper_rs::WhisperState,
    samples: &[f32],
    language: Option<&str>,
    prompt: &str,
    threads: i32,
    audio_ctx_frames: i32,
    split_compact: bool,
) -> Result<Vec<Word>, AsrError> {
    let mut params = FullParams::new(SamplingStrategy::Greedy { best_of: 1 });
    params.set_n_threads(threads);
    params.set_audio_ctx(audio_ctx_frames);
    params.set_language(language);
    params.set_translate(false);
    params.set_print_special(false);
    params.set_print_progress(false);
    params.set_print_realtime(false);
    params.set_print_timestamps(false);
    params.set_token_timestamps(true);
    params.set_suppress_blank(true);
    // Each run re-reads the whole window, so whisper's own carry-over context
    // would be duplicated work; the prompt below does that job explicitly.
    params.set_no_context(true);
    // Temperature fallback re-decodes a window several times. For live captions
    // a single fast pass beats a slow perfect one.
    params.set_temperature_inc(0.0);
    if !prompt.is_empty() {
        params.set_initial_prompt(prompt);
    }

    state.full(params, samples)?;

    let mut words = WordBuilder {
        split_compact,
        ..WordBuilder::default()
    };
    for index in 0..state.full_n_segments() {
        let Some(segment) = state.get_segment(index) else {
            continue;
        };
        for token_index in 0..segment.n_tokens() {
            let Some(token) = segment.get_token(token_index) else {
                continue;
            };
            let Ok(bytes) = token.to_bytes() else {
                continue;
            };
            if is_special(bytes) {
                continue;
            }
            let data = token.token_data();
            // Token timestamps are in centiseconds from the window start.
            words.push(bytes, data.t1 as f64 / 100.0);
        }
    }

    Ok(words.finish())
}

/// Join raw pieces before decoding because a single character can span
/// multiple Whisper tokens. Keep token ends for splitting compact scripts.
#[derive(Default)]
struct WordBuilder {
    words: Vec<Word>,
    bytes: Vec<u8>,
    end: f64,
    token_ends: Vec<(usize, f64)>,
    split_compact: bool,
}

impl WordBuilder {
    fn push(&mut self, piece: &[u8], end: f64) {
        if piece.is_empty() {
            return;
        }

        if piece.starts_with(b" ") {
            self.finish_word();
        }
        self.bytes.extend_from_slice(piece);
        self.end = end;
        if self.split_compact {
            self.token_ends.push((self.bytes.len(), end));
        }
    }

    fn finish(mut self) -> Vec<Word> {
        self.finish_word();
        self.words
    }

    fn finish_word(&mut self) {
        if self.bytes.is_empty() {
            return;
        }
        let text = String::from_utf8_lossy(&self.bytes);
        let last_end = self.end;
        if self.split_compact && text.chars().any(uses_compact_units) {
            let mut offset = 0;
            for part in text.split_inclusive(char::is_whitespace) {
                let span = part.trim_end_matches(char::is_whitespace);
                if !span.is_empty() {
                    split_spoken_units(span, |start, stop, compact| {
                        let end = if matches!(text, std::borrow::Cow::Borrowed(_)) {
                            let index = self
                                .token_ends
                                .partition_point(|&(position, _)| position < offset + stop);
                            self.token_ends.get(index).map_or(last_end, |end| end.1)
                        } else {
                            last_end
                        };
                        self.words.push(Word {
                            text: span[start..stop].to_string(),
                            end,
                            compact,
                            joins_previous: start != 0,
                            ..Word::default()
                        });
                    });
                }
                offset += part.len();
            }
        } else if !text.trim().is_empty() {
            self.words.push(Word {
                text: text.trim_start().to_string(),
                end: last_end,
                ..Word::default()
            });
        }
        self.token_ends.clear();
        self.bytes.clear();
    }
}

fn split_spoken_units(span: &str, mut emit: impl FnMut(usize, usize, bool)) {
    if !span.chars().any(uses_compact_units) {
        emit(0, span.len(), false);
        return;
    }

    let mut start = 0;
    let mut compact = false;
    for (index, grapheme) in span.grapheme_indices(true) {
        let next_compact = grapheme.chars().next().is_some_and(uses_compact_units);
        if index > start
            && (next_compact || (compact && !grapheme.chars().all(is_suffix_punctuation)))
        {
            emit(start, index, compact);
            start = index;
        }
        if index == start {
            compact = next_compact;
        }
    }
    emit(start, span.len(), compact);
}

/// Scripts commonly written without a space between each word. Other text,
/// including adjacent Latin names and numbers, stays grouped as written.
fn uses_compact_units(c: char) -> bool {
    c.is_alphabetic()
        && matches!(
            c,
            '\u{0e00}'..='\u{0eff}' // Thai and Lao
                | '\u{1000}'..='\u{109f}' // Myanmar
                | '\u{1780}'..='\u{17ff}' // Khmer
                | '\u{3040}'..='\u{30ff}' // Kana
                | '\u{31f0}'..='\u{31ff}' // Katakana extensions
                | '\u{3400}'..='\u{4dbf}' | '\u{4e00}'..='\u{9fff}'
                | '\u{f900}'..='\u{faff}' | '\u{20000}'..='\u{323af}' // Han
                | '\u{ff66}'..='\u{ff9f}' // Halfwidth Katakana
        )
}

struct Speech {
    /// Total speech in the window.
    total_seconds: f32,
    /// Silence between the last speech and the end of the window.
    trailing_silence: f32,
}

fn detect_speech(vad: &mut WhisperVadContext, window: &[f32]) -> Result<Speech, AsrError> {
    let mut params = WhisperVadParams::new();
    params.set_min_silence_duration(100);
    params.set_speech_pad(0);

    let segments = vad.segments_from_samples(params, window)?;

    let mut total = 0.0f32;
    let mut last_end = 0.0f32;
    for index in 0..segments.num_segments() {
        // Segment timestamps are centiseconds.
        let start = segments.get_segment_start_timestamp(index).unwrap_or(0.0) / 100.0;
        let end = segments.get_segment_end_timestamp(index).unwrap_or(0.0) / 100.0;
        total += (end - start).max(0.0);
        last_end = last_end.max(end);
    }

    Ok(Speech {
        total_seconds: total,
        trailing_silence: (seconds(window.len()) - last_end).max(0.0),
    })
}

/// Detects whisper's repetition failure, where it loops a phrase until it runs
/// out of tokens.
///
/// The loop always sits at the end of the hypothesis, so this looks for a block
/// of any length that the tail repeats: "and he could get out of the ground"
/// three times over is the model stuck, not the speaker.
fn looks_degenerate(words: &[Word]) -> bool {
    const MIN_REPEATS: usize = 3;
    const MAX_PERIOD: usize = 12;
    /// A single word said over and over is common enough in speech ("no no
    /// no") that it takes more evidence.
    const MIN_SINGLE_WORD_REPEATS: usize = 5;

    let normalized: Vec<String> = words.iter().map(|word| word.text.to_lowercase()).collect();
    let length = normalized.len();

    for period in 1..=MAX_PERIOD.min(length / 2) {
        let needed = if period == 1 {
            MIN_SINGLE_WORD_REPEATS
        } else {
            MIN_REPEATS
        };

        let mut repeats = 1;
        let mut end = length;
        while end >= 2 * period
            && normalized[end - period..end] == normalized[end - 2 * period..end - period]
        {
            repeats += 1;
            end -= period;
            if repeats >= needed {
                return true;
            }
        }
    }

    false
}

/// Recent text handed back to whisper so it keeps names and terminology
/// consistent across windows.
fn prompt_from(history: &[String], committed: &[Word]) -> String {
    let mut words: Vec<&str> = Vec::new();
    for line in history.iter().rev().take(3) {
        words.extend(line.split_whitespace());
    }
    let committed = join(committed);
    words.extend(committed.split_whitespace());

    let start = words.len().saturating_sub(PROMPT_WORDS);
    words[start..].join(" ")
}

fn is_special(bytes: &[u8]) -> bool {
    bytes.starts_with(b"[_") || bytes.starts_with(b"<|") || bytes.starts_with(b"[BLANK")
}

fn seconds(samples: usize) -> f32 {
    samples as f32 / TARGET_SAMPLE_RATE as f32
}

/// Whisper scales poorly past a handful of threads and we share the machine
/// with the audio pipeline and the browser being transcribed.
fn recommended_threads() -> i32 {
    let cores = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4);
    cores.saturating_sub(2).clamp(2, 8) as i32
}

fn emit(app: &AppHandle, mut event: TranscriptEvent) {
    if let Some(timing) = &mut event.timing {
        timing.emitted_ms = Some(perf::now_ms());
    }
    let _ = app.emit(TRANSCRIPT_EVENT, event);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shortened_context_grows_with_the_window_and_preserves_right_padding() {
        let rate = TARGET_SAMPLE_RATE as usize;
        assert_eq!(AudioContextMode::Full.frames(2 * rate, 1500), 0);
        assert_eq!(AudioContextMode::Balanced.frames(2 * rate, 1500), 768);
        assert_eq!(AudioContextMode::Compact.frames(2 * rate, 1500), 512);
        assert_eq!(AudioContextMode::Compact.frames(10 * rate, 1500), 768);
        assert_eq!(AudioContextMode::Balanced.frames(20 * rate, 1500), 1280);
        assert_eq!(AudioContextMode::Compact.frames(29 * rate, 1500), 0);
        assert_eq!(AudioContextMode::Balanced.frames(2 * rate, 768), 0);
    }

    #[test]
    fn unbenchmarked_models_retain_the_full_context() {
        assert_eq!(AudioContextMode::for_model("small"), AudioContextMode::Full);
        assert_eq!(
            AudioContextMode::for_model("medium"),
            AudioContextMode::Full
        );
    }

    fn words_from_tokens(tokens: &[(&[u8], f64)]) -> Vec<Word> {
        let mut words = WordBuilder {
            split_compact: true,
            ..WordBuilder::default()
        };
        for &(piece, end) in tokens {
            words.push(piece, end);
        }
        words.finish()
    }

    #[test]
    fn special_tokens_are_filtered() {
        assert!(is_special(b"[_BEG_]"));
        assert!(is_special(b"<|endoftext|>"));
        assert!(!is_special(b"market"));
        assert!(!is_special(b"[laughs]"));
    }

    #[test]
    fn thread_count_leaves_room_for_the_rest_of_the_app() {
        let threads = recommended_threads();
        assert!((2..=8).contains(&threads));
    }

    #[test]
    fn prompt_uses_the_most_recent_words() {
        let history = vec!["one two three".to_string()];
        let committed = vec![
            Word {
                text: "four".into(),
                end: 1.0,
                ..Word::default()
            },
            Word {
                text: "five".into(),
                end: 1.2,
                ..Word::default()
            },
        ];

        let prompt = prompt_from(&history, &committed);

        assert!(prompt.ends_with("four five"));
        assert!(prompt.contains("one"));
    }

    #[test]
    fn prompt_is_bounded() {
        let history = vec![(0..500)
            .map(|i| i.to_string())
            .collect::<Vec<_>>()
            .join(" ")];

        let prompt = prompt_from(&history, &[]);

        assert!(prompt.split_whitespace().count() <= PROMPT_WORDS);
    }

    #[test]
    fn empty_history_produces_no_prompt() {
        assert!(prompt_from(&[], &[]).is_empty());
    }

    #[test]
    fn seconds_conversion_matches_the_pipeline_rate() {
        assert!((seconds(TARGET_SAMPLE_RATE as usize) - 1.0).abs() < 1e-6);
    }

    #[test]
    fn subword_tokens_are_glued_back_into_words() {
        let tokens: &[(&[u8], f64)] = &[
            (b" the", 0.30),
            (b" eastern", 0.60),
            (b" se", 0.80),
            (b"ab", 0.90),
            (b"oard", 1.05),
        ];

        let words = words_from_tokens(tokens);

        assert_eq!(words.len(), 3);
        assert_eq!(words[2].text, "seaboard");
        // A word ends when its last piece ends.
        assert!((words[2].end - 1.05).abs() < 1e-9);
    }

    #[test]
    fn split_utf8_tokens_preserve_japanese_and_cyrillic_words() {
        let tokens: &[(&[u8], f64)] = &[
            (b"\xe6", 0.1),
            (b"\x9d", 0.2),
            (b"\xb1\xe4\xba", 0.3),
            (b"\xac", 0.4),
            (b" \xd0", 0.5),
            (b"\x96\xd0", 0.6),
            (b"\xb0", 0.7),
        ];

        let words = words_from_tokens(tokens);
        assert_eq!(join(&words), "東京 Жа");
        assert_eq!(words.len(), 3);
        assert_eq!(words[0].end, 0.3);
        assert_eq!(words[1].end, 0.4);
        assert_eq!(words[2].end, 0.7);
    }

    #[test]
    fn compact_script_keeps_graphemes_numbers_and_native_punctuation() {
        let text = "か\u{3099}日本で12.5万円、台北へ。";
        let words = words_from_tokens(&[(text.as_bytes(), 2.0)]);
        assert_eq!(join(&words), text);
        assert_eq!(words[0].text, "か\u{3099}");
        assert!(words.iter().any(|word| word.text == "12.5"));
        assert!(words.iter().any(|word| word.text == "円、"));
        assert!(ends_sentence(&words));
        assert_eq!(separator("台", words.last().unwrap()), "");
    }

    #[test]
    fn default_compact_script_keeps_the_recognition_phrase_together() {
        let mut builder = WordBuilder::default();
        builder.push("東京".as_bytes(), 0.3);
        builder.push("都の天気です。".as_bytes(), 1.0);
        let words = builder.finish();
        assert_eq!(words.len(), 1);
        assert_eq!(join(&words), "東京都の天気です。");
        assert_eq!(words[0].end, 1.0);
    }

    #[test]
    fn compact_scripts_can_commit_the_prefix_of_a_growing_hypothesis() {
        let first = words_from_tokens(&[("この会議".as_bytes(), 1.0)]);
        let next = words_from_tokens(&[("この会議では".as_bytes(), 1.5)]);
        let mut agreement = LocalAgreement::new();
        agreement.advance(&first);
        assert_eq!(join(&agreement.advance(&next)), "この会議");

        let first = words_from_tokens(&[("か".as_bytes(), 1.0)]);
        let next = words_from_tokens(&[("か\u{3099}".as_bytes(), 1.0)]);
        agreement.reset();
        agreement.advance(&first);
        assert!(agreement.advance(&next).is_empty());
    }

    #[test]
    fn early_segment_requires_the_same_punctuation_on_both_passes() {
        let first = words_of("yes absolutely");
        let next = words_of("yes absolutely.");
        let mut agreement = LocalAgreement::new();
        agreement.advance(&first);
        assert_eq!(early_segment_break(&agreement.advance(&next)), None);

        agreement.reset();
        agreement.advance(&next);
        let stable = agreement.advance(&next);
        assert_eq!(early_segment_break(&stable), Some(1));
        assert_eq!(segment_break(&stable), None);
    }

    #[test]
    fn a_number_or_initial_does_not_trigger_early_translation() {
        for text in ["It was 12.", "Report from A."] {
            let words = words_of(text);
            let mut agreement = LocalAgreement::new();
            agreement.advance(&words);
            assert_eq!(early_segment_break(&agreement.advance(&words)), None);
        }
    }

    #[test]
    fn punctuation_attaches_to_the_word_before_it() {
        let tokens: &[(&[u8], f64)] = &[(b" evening", 0.4), (b",", 0.4), (b" everyone", 0.9)];

        let words = words_from_tokens(tokens);

        assert_eq!(words.len(), 2);
        assert_eq!(words[0].text, "evening,");
    }

    #[test]
    fn ordinary_speech_is_not_flagged_as_degenerate() {
        let words: Vec<Word> =
            "the central bank left interest rates unchanged for the third consecutive meeting"
                .split_whitespace()
                .enumerate()
                .map(|(i, text)| Word {
                    text: text.to_string(),
                    end: i as f64 * 0.3,
                    ..Word::default()
                })
                .collect();

        assert!(!looks_degenerate(&words));
    }

    #[test]
    fn a_looping_hypothesis_is_flagged() {
        let words: Vec<Word> = "good evening everyone "
            .repeat(6)
            .split_whitespace()
            .enumerate()
            .map(|(i, text)| Word {
                text: text.to_string(),
                end: i as f64 * 0.3,
                ..Word::default()
            })
            .collect();

        assert!(looks_degenerate(&words));
    }

    fn words_of(text: &str) -> Vec<Word> {
        text.split_whitespace()
            .enumerate()
            .map(|(i, word)| Word {
                text: word.to_string(),
                end: i as f64 * 0.3,
                ..Word::default()
            })
            .collect()
    }

    #[test]
    fn a_full_stop_ends_a_sentence() {
        assert!(ends_sentence(&words_of(
            "service will be restored by Friday."
        )));
        assert!(ends_sentence(&words_of("are you sure?")));
        assert!(!ends_sentence(&words_of("service will be restored by")));
    }

    #[test]
    fn abbreviations_do_not_end_a_sentence() {
        assert!(!ends_sentence(&words_of("a report from the U.S.")));
        assert!(!ends_sentence(&words_of("the meeting with Mr.")));
        assert!(!ends_sentence(&words_of("batteries, cables, etc.")));
        assert!(ends_sentence(&words_of("that is what the report says.")));
    }

    #[test]
    fn an_empty_line_never_ends_a_sentence() {
        assert!(!ends_sentence(&[]));
    }

    #[test]
    fn a_full_stop_closes_a_caption_before_a_later_comma() {
        let words = words_of("service will be restored by Friday. The officials said,");

        // The full stop at index 5 wins over the comma at index 8.
        assert_eq!(next_break(&words), Some(5));
    }

    #[test]
    fn a_comma_closes_a_caption_when_no_full_stop_has_arrived() {
        let words = words_of(
            "in economic news the central bank left interest rates unchanged, citing steady inflation",
        );

        assert_eq!(next_break(&words), Some(9));
    }

    #[test]
    fn a_short_clause_waits_for_more_words() {
        assert_eq!(next_break(&words_of("good evening,")), None);
        assert_eq!(next_break(&words_of("so, anyway, the committee met")), None);
    }

    #[test]
    fn speech_without_any_punctuation_is_cut_by_length() {
        let words = words_of(&"word ".repeat(MAX_WORDS_PER_LINE + 3));

        assert_eq!(next_break(&words), Some(MAX_WORDS_PER_LINE - 1));
    }

    #[test]
    fn a_caption_that_has_not_reached_a_boundary_is_not_closed() {
        assert_eq!(
            next_break(&words_of("the committee met on Monday to")),
            None
        );
    }

    /// Runs `words` through the segmenter the way the loop does, committing
    /// them a few at a time, and returns the segments handed to the translator.
    fn segments_of(words: &[Word], commit_batch: usize) -> Vec<String> {
        let (sender, receiver) = bounded(256);
        let subscribers = Arc::new(Mutex::new(vec![sender]));
        let mut row = Row::default();

        for batch in words.chunks(commit_batch) {
            row.words.extend_from_slice(batch);
            let committed = row.words.len();
            send_segments(&subscribers, &mut row, committed, false, &mut |_, _| {});
        }

        drop(subscribers);
        receiver.try_iter().map(|caption| caption.text).collect()
    }

    #[test]
    fn a_segment_goes_out_before_its_row_is_finished() {
        // The row this belongs to is nowhere near a boundary - 8 words, no
        // punctuation - and the translator has work anyway.
        let words = words_of("So the thing everyone keeps missing about this");

        let segments = segments_of(&words, 2);

        assert_eq!(
            segments,
            vec!["So the thing everyone keeps missing about this"]
        );
    }

    #[test]
    fn a_segment_ends_at_a_comma_rather_than_at_the_word_count() {
        let words = words_of("the central bank left rates unchanged, citing steady inflation");

        let segments = segments_of(&words, 9);

        assert_eq!(segments[0], "the central bank left rates unchanged,");
    }

    #[test]
    fn a_comma_too_early_in_a_segment_is_not_a_boundary() {
        // Three words is not enough to place a translation, so the segment runs
        // on to the length valve instead.
        let words = words_of("In economic news, the central bank left rates");

        assert_eq!(
            segments_of(&words, 8)[0],
            "In economic news, the central bank left rates"
        );
    }

    #[test]
    fn nothing_is_sent_until_there_is_enough_to_translate() {
        assert!(segments_of(&words_of("So the thing"), 1).is_empty());
    }

    #[test]
    fn committed_words_are_sent_once_and_in_order() {
        let words = words_of(
            "the committee met on Monday to review the proposal and the numbers did not add up at all and the vote was postponed again",
        );

        let segments = segments_of(&words, 3);

        // Whatever the cuts are, joining them back must give the words that went
        // in, in order and with nothing repeated or lost.
        let sent = segments.join(" ");
        assert!(join(&words).starts_with(&sent), "{sent:?}");
        assert!(segments.len() >= 3);
    }

    #[test]
    fn closing_a_row_sends_the_words_that_were_still_short_of_a_segment() {
        let (sender, receiver) = bounded(256);
        let subscribers = Arc::new(Mutex::new(vec![sender]));
        let mut row = Row {
            words: words_of("and that was all"),
            ..Default::default()
        };

        // Four words: below the six that make a segment on their own.
        let committed = row.words.len();
        send_segments(&subscribers, &mut row, committed, false, &mut |_, _| {});
        assert_eq!(receiver.try_iter().count(), 0);

        send_segments(&subscribers, &mut row, committed, true, &mut |_, _| {});
        drop(subscribers);
        let sent: Vec<String> = receiver.try_iter().map(|c| c.text).collect();
        assert_eq!(sent, vec!["and that was all"]);
    }

    #[test]
    fn a_segment_the_translator_cannot_take_is_reported_skipped() {
        // A queue of one, already full: the next segment has nowhere to go.
        let (sender, _receiver) = bounded(1);
        let subscribers = Arc::new(Mutex::new(vec![sender]));
        let mut row = Row {
            words: words_of(
                "one two three four five six seven eight nine ten eleven twelve thirteen fourteen fifteen sixteen",
            ),
            ..Default::default()
        };

        let mut skipped = Vec::new();
        let committed = row.words.len();
        send_segments(
            &subscribers,
            &mut row,
            committed,
            false,
            &mut |line, seq| skipped.push((line, seq)),
        );

        // The first fills the queue, the second is skipped - and says so, so the
        // row does not sit waiting for a translation nobody is writing.
        assert_eq!(skipped, vec![(0, 1)]);
    }

    #[test]
    fn segments_are_numbered_within_their_row() {
        let (sender, receiver) = bounded(256);
        let subscribers = Arc::new(Mutex::new(vec![sender]));
        let mut row = Row {
            words: words_of(
                "one two three four five six seven eight nine ten eleven twelve thirteen fourteen fifteen sixteen",
            ),
            ..Default::default()
        };

        let committed = row.words.len();
        send_segments(&subscribers, &mut row, committed, false, &mut |_, _| {});
        drop(subscribers);

        let seqs: Vec<u32> = receiver.try_iter().map(|c| c.seq).collect();
        assert_eq!(seqs, vec![0, 1]);
    }

    #[test]
    fn a_re_read_word_is_taken_off_the_front() {
        let recent = words_of("say the power outage that hit");
        // `words_of` puts the first word at 0.0 and each next one 0.3 later.
        let hypothesis = words_of("hit the eastern seaboard on Tuesday");

        let kept = drop_repeat_of(&recent, hypothesis, 0.3);

        assert_eq!(join(&kept), "the eastern seaboard on Tuesday");
    }

    #[test]
    fn the_longest_re_read_run_comes_off_in_one_piece() {
        let recent = words_of("caused by a failure at a single substation");
        let hypothesis = words_of("at a single substation. Officials expect service");

        let kept = drop_repeat_of(&recent, hypothesis, 0.6);

        assert_eq!(join(&kept), "Officials expect service");
    }

    #[test]
    fn punctuation_does_not_hide_a_re_read() {
        let recent = words_of("restored by Friday");
        let hypothesis = vec![
            Word {
                text: "Friday,".into(),
                end: 0.3,
                ..Word::default()
            },
            Word {
                text: "morning".into(),
                end: 0.7,
                ..Word::default()
            },
        ];

        assert_eq!(join(&drop_repeat_of(&recent, hypothesis, 0.3)), "morning");
    }

    #[test]
    fn nothing_comes_off_a_window_with_no_captioned_audio_in_it() {
        let recent = words_of("and the market");
        let hypothesis = words_of("the market fell again");

        // The window was cleared, so the repeat is the speaker's, not whisper's.
        assert_eq!(drop_repeat_of(&recent, hypothesis.clone(), 0.0), hypothesis);
    }

    #[test]
    fn a_repeat_too_late_in_the_window_to_be_a_re_read_is_kept() {
        let recent = words_of("we asked the finance team");
        // The same words, but spoken again well past the captioned audio.
        let hypothesis = words_of("the finance team checked the numbers");

        assert_eq!(
            join(&drop_repeat_of(&recent, hypothesis, 0.05)),
            "the finance team checked the numbers"
        );
    }

    #[test]
    fn unrelated_words_are_left_alone() {
        let recent = words_of("interest rates unchanged");
        let hypothesis = words_of("citing steady inflation");

        assert_eq!(drop_repeat_of(&recent, hypothesis.clone(), 0.5), hypothesis);
    }

    #[test]
    fn a_forced_close_does_not_leave_a_stub_caption_behind() {
        // "…until next month" - breaking at the length valve would send "month"
        // out on its own.
        let words = words_of(&"word ".repeat(MAX_WORDS_PER_LINE + 1));

        assert_eq!(next_break(&words), Some(MAX_WORDS_PER_LINE - 1));
        assert!((1..MIN_WORDS_PER_LINE).contains(&(words.len() - MAX_WORDS_PER_LINE)));
    }

    #[test]
    fn the_remembered_tail_stays_bounded() {
        let mut recent = Vec::new();
        for _ in 0..5 {
            remember(&mut recent, &words_of("one two three"));
        }

        assert_eq!(recent.len(), RECENT_WORDS);
        assert_eq!(recent.last().unwrap().text, "three");
    }

    #[test]
    fn a_short_loop_is_flagged() {
        // Seen live: whisper stuck on one clause for several seconds.
        let words = words_of(
            "he could get out of the ground and he could get out of the ground and he could get out of the ground and",
        );

        assert!(looks_degenerate(&words));
    }

    #[test]
    fn a_repeated_word_pair_is_not_enough_to_flag() {
        let words: Vec<Word> = "so so so it goes and so it goes again"
            .split_whitespace()
            .enumerate()
            .map(|(i, text)| Word {
                text: text.to_string(),
                end: i as f64 * 0.3,
                ..Word::default()
            })
            .collect();

        assert!(!looks_degenerate(&words));
    }
}
