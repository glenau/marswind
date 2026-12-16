//! Headless checks driven by `MARSWIND_SELFTEST`.
//!
//! The app can exercise its own pipeline against real audio without a human
//! clicking through the UI, which is how capture, recognition and translation
//! get verified against real audio and what the scripts in `tests/` drive.
//!
//! Modes:
//!   `list`             - print the available audio sources
//!   `capture:<sec>`    - record system audio to a WAV and report its level
//!   `download:<id>`    - install a model from the catalog
//!   `retry-download:<id>` - cancel an in-progress download and retry it
//!   `asr:<sec>`        - capture and transcribe, printing every phrase
//!   `pipeline:<sec>`   - capture, transcribe and translate, printing both
//!   `quit:<sec>`       - start everything and then exit with it still running
//!
//! A bare number is shorthand for `capture:<sec>`.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use parking_lot::Mutex;
use tauri::{AppHandle, Listener, Manager};

use crate::asr::{AsrConfig, AsrEngine, Caption};
use crate::audio::{AudioEngine, TARGET_SAMPLE_RATE};
use crate::history::recorder::Recorder;
use crate::history::Meta;
use crate::models::{catalog, ModelError, ModelStore};
use crate::perf;
use crate::translate::{language, Engine, TranslateConfig, TranslationEngine};

/// One finished translation, with the two numbers that matter: when its first
/// word reached the screen and when the sentence was complete.
struct Translated {
    #[allow(dead_code)]
    text: String,
    total_ms: u64,
    first_word_ms: u64,
}

fn median(values: &[u64]) -> u64 {
    if values.is_empty() {
        return 0;
    }
    let mut sorted = values.to_vec();
    sorted.sort_unstable();
    let upper = sorted.len() / 2;
    let lower = (sorted.len() - 1) / 2;
    sorted[lower] + (sorted[upper] - sorted[lower]) / 2
}

/// Keeps the recognition worker from consuming audio for a repeatable startup
/// benchmark. Model loading is measured separately from the injected delay.
pub(crate) fn delay_recognition(model_load: Duration, stop: &AtomicBool) {
    if std::env::var_os("MARSWIND_SELFTEST").is_none() {
        return;
    }
    let injected_ms = std::env::var("MARSWIND_SELFTEST_ASR_DELAY_MS")
        .ok()
        .and_then(|ms| ms.parse::<u64>().ok())
        .filter(|ms| *ms <= 30_000)
        .unwrap_or(0);
    println!(
        "SELFTEST recognition startup model_load_ms={} injected_delay_ms={injected_ms}",
        model_load.as_millis()
    );
    let delay = Duration::from_millis(injected_ms);
    let started = Instant::now();
    while !stop.load(Ordering::Relaxed) {
        let remaining = delay.saturating_sub(started.elapsed());
        if remaining.is_zero() {
            break;
        }
        std::thread::sleep(remaining.min(Duration::from_millis(25)));
    }
}

pub fn spawn(app: AppHandle, mode: String) {
    std::thread::spawn(move || {
        let code = match dispatch(&app, &mode) {
            Ok(()) => 0,
            Err(message) => {
                eprintln!("SELFTEST FAIL {message}");
                1
            }
        };
        app.exit(code);
    });
}

fn dispatch(app: &AppHandle, mode: &str) -> Result<(), String> {
    let (kind, argument) = match mode.split_once(':') {
        Some(parts) => parts,
        None if matches!(mode, "list" | "mt-restart") => (mode, ""),
        None => ("capture", mode),
    };
    match kind {
        "list" => list_sources(app),
        "capture" => capture(app, parse_seconds(argument)?),
        "download" => download(app, argument),
        "retry-download" => retry_download(app, argument),
        "asr" => transcribe(app, parse_seconds(argument)?, false),
        "pipeline" => transcribe(app, parse_seconds(argument)?, true),
        "mt-restart" => translation_restart(app),
        "quit" => quit_while_running(app, parse_seconds(argument)?),
        other => Err(format!("unknown self-test mode '{other}'")),
    }
}

fn translation_restart(app: &AppHandle) -> Result<(), String> {
    let translation = app.state::<TranslationEngine>();
    let store = app.state::<Arc<ModelStore>>();
    let config = benchmark_translation_config(&store)?;
    let (finished, replies) = crossbeam_channel::bounded(2);
    let listener = app.listen("translate://line", move |event| {
        if let Ok(payload) = serde_json::from_str::<serde_json::Value>(event.payload()) {
            let _ = finished.try_send(payload);
        }
    });
    let result = (|| {
        let mut results = Vec::new();
        for line in 0..2 {
            let (send, receive) = crossbeam_channel::bounded(1);
            let started = Instant::now();
            translation
                .start(app.clone(), receive, config.clone())
                .map_err(|error| error.to_string())?;
            send.send(Caption {
                line,
                seq: 0,
                text: "The meeting starts at eleven forty on Thursday.".into(),
                queued_at: Instant::now(),
                timing: None,
            })
            .map_err(|error| error.to_string())?;
            let reply = replies
                .recv_timeout(Duration::from_secs(30))
                .map_err(|error| format!("translation restart {line}: {error}"))?;
            if reply["line"].as_u64() != Some(line) {
                return Err(format!(
                    "unexpected translation from a previous session on run {line}"
                ));
            }
            let text = reply["text"].as_str().filter(|text| !text.is_empty());
            results.push(
                text.ok_or("translation restart returned empty text")?
                    .to_owned(),
            );
            println!(
                "SELFTEST translation restart run={} start_to_final_ms={}",
                line + 1,
                started.elapsed().as_millis()
            );
            translation.stop().map_err(|error| error.to_string())?;
        }
        if results[0] != results[1] {
            return Err("translation changed between identical fresh sessions".into());
        }
        println!("SELFTEST PASS");
        Ok(())
    })();
    translation.shutdown();
    app.unlisten(listener);
    result
}

fn parse_seconds(value: &str) -> Result<f32, String> {
    value
        .parse::<f32>()
        .map_err(|_| format!("'{value}' is not a number of seconds"))
}

fn list_sources(app: &AppHandle) -> Result<(), String> {
    let engine = app.state::<AudioEngine>();
    for source in engine.list_sources().map_err(|e| e.to_string())? {
        println!(
            "SOURCE {} active={} name={} detail={}",
            source.id,
            source.active,
            source.name,
            source.detail.unwrap_or_default()
        );
    }
    Ok(())
}

fn retry_download(app: &AppHandle, id: &str) -> Result<(), String> {
    let spec = catalog::find(id).ok_or_else(|| format!("unknown model '{id}'"))?;
    let store = app.state::<Arc<ModelStore>>();
    if std::env::var_os("MARSWIND_SELFTEST_MODELS_DIR").is_none() || store.is_installed(spec) {
        return Err(
            "retry-download requires an isolated directory and an uninstalled model".into(),
        );
    }

    let partial = store.directory().join(format!("{}.part", spec.file_name));
    let worker_store = Arc::clone(&store);
    let worker_app = app.clone();
    let task =
        tauri::async_runtime::spawn(
            async move { worker_store.download(spec.id, worker_app).await },
        );
    let deadline = Instant::now() + Duration::from_secs(10);
    while !partial.is_file() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(5));
    }
    let had_partial = partial.is_file();
    store.cancel(spec.id);
    let result = tauri::async_runtime::block_on(task).map_err(|error| error.to_string())?;
    if !had_partial || !matches!(result, Err(ModelError::Cancelled)) || partial.exists() {
        return Err(format!(
            "could not cancel and clean the partial download: {result:?}"
        ));
    }

    println!("SELFTEST cancelled {id}; partial file removed");
    download(app, id)
}

fn download(app: &AppHandle, model_id: &str) -> Result<(), String> {
    let store = Arc::clone(&app.state::<Arc<ModelStore>>());
    let handle = app.clone();

    println!("SELFTEST download {model_id}");
    let path = tauri::async_runtime::block_on(store.download(model_id, handle))
        .map_err(|e| e.to_string())?;

    println!("SELFTEST PASS installed {}", path.display());
    Ok(())
}

fn capture(app: &AppHandle, seconds: f32) -> Result<(), String> {
    let engine = app.state::<AudioEngine>();
    let source = source_from_env();
    let output = output_path(app, "selftest.wav");

    println!(
        "SELFTEST start source={source} seconds={seconds} output={}",
        output.display()
    );

    let format = engine
        .start(app.clone(), &source)
        .map_err(|e| e.to_string())?;
    println!(
        "SELFTEST format sample_rate={} channels={}",
        format.sample_rate, format.channels
    );

    engine
        .record_wav(seconds, output.clone())
        .map_err(|e| e.to_string())?;

    let mut playback = start_playback()?;

    let deadline = Instant::now() + Duration::from_secs_f32(seconds + 5.0);
    while Instant::now() < deadline && engine.state().recording {
        std::thread::sleep(Duration::from_millis(200));
    }

    if let Some(child) = playback.as_mut() {
        let _ = child.kill();
    }

    let state = engine.state();
    let still_recording = state.recording;
    engine.stop().map_err(|e| e.to_string())?;

    if still_recording {
        return Err("recording did not complete - no audio reached the pipeline".into());
    }

    report_wav(&output, state.dropped_samples)
}

fn transcribe(app: &AppHandle, seconds: f32, with_translation: bool) -> Result<(), String> {
    let audio = app.state::<AudioEngine>();
    let asr = app.state::<AsrEngine>();
    let store = Arc::clone(&app.state::<Arc<ModelStore>>());

    let model_id = std::env::var("MARSWIND_SELFTEST_MODEL")
        .unwrap_or_else(|_| catalog::recommended_asr(crate::models::total_memory_bytes()).into());
    let model_path = benchmark_model_path(&store, &model_id, "MARSWIND_SELFTEST_ASR_MODEL_PATH")?;
    let vad_model_path = store
        .installed_path(catalog::VAD_MODEL_ID)
        .map_err(|e| e.to_string())?;

    let pcm = std::env::var_os("MARSWIND_SELFTEST_PCM")
        .map(PathBuf::from)
        .map(|path| read_fixture_pcm(&path))
        .transpose()?;
    let is_pcm = pcm.is_some();
    let source = if is_pcm {
        "pcm".into()
    } else {
        source_from_env()
    };
    let spoken_language =
        std::env::var("MARSWIND_SELFTEST_LANGUAGE").unwrap_or_else(|_| "en".into());
    let mut meta = Meta {
        source: source.clone(),
        asr_model: model_id.clone(),
        spoken_language: spoken_language.clone(),
        ..Meta::default()
    };
    println!("SELFTEST asr source={source} model={model_id} seconds={seconds}");

    // Collected from the transcript events the UI also consumes, so this checks
    // the real path rather than a private shortcut.
    let phrases = Arc::new(Mutex::new(Vec::<String>::new()));
    let updates = Arc::new(AtomicU64::new(0));
    let slowest = Arc::new(AtomicU64::new(0));
    let expected_segments = Arc::new(AtomicU64::new(0));
    // Set once playback starts, so every caption can be timed against the audio
    // that produced it.
    let playback_start: Arc<Mutex<Option<Instant>>> = Arc::new(Mutex::new(None));

    {
        let phrases = Arc::clone(&phrases);
        let updates = Arc::clone(&updates);
        let slowest = Arc::clone(&slowest);
        let expected_segments = Arc::clone(&expected_segments);
        let playback_start = Arc::clone(&playback_start);
        app.listen("asr://transcript", move |event| {
            let elapsed = playback_start
                .lock()
                .map(|start| start.elapsed().as_secs_f32())
                .unwrap_or(0.0);
            updates.fetch_add(1, Ordering::Relaxed);
            let Ok(payload) = serde_json::from_str::<serde_json::Value>(event.payload()) else {
                return;
            };

            let inference = payload["inferenceMs"].as_u64().unwrap_or(0);
            slowest.fetch_max(inference, Ordering::Relaxed);

            let text = payload["text"].as_str().unwrap_or_default();
            let tentative = payload["tentative"].as_str().unwrap_or_default();
            if !tentative.trim().is_empty() {
                trace_event("asr_draft", &payload);
            }
            if !text.trim().is_empty() {
                trace_event("asr_stable", &payload);
            }

            if payload["final"].as_bool().unwrap_or(false) {
                expected_segments
                    .fetch_add(payload["segments"].as_u64().unwrap_or(0), Ordering::Relaxed);
                println!("SELFTEST phrase t={elapsed:.2} [{inference} ms] {text}");
                phrases.lock().push(text.to_string());
            } else if !text.is_empty() || !tentative.is_empty() {
                println!("SELFTEST partial t={elapsed:.2} [{inference} ms] {text} | {tentative}");
            }
        });
    }

    let translations = Arc::new(Mutex::new(Vec::<Translated>::new()));
    let skipped = Arc::new(AtomicU64::new(0));
    if with_translation {
        let skipped = Arc::clone(&skipped);
        app.listen("translate://skipped", move |_| {
            skipped.fetch_add(1, Ordering::Relaxed);
        });
        // The first word of a translation is when the reader stops waiting, so
        // it is timed separately from the finished sentence.
        let started_lines = Arc::new(Mutex::new(Vec::<(u64, u64)>::new()));
        {
            let started_lines = Arc::clone(&started_lines);
            let playback_start = Arc::clone(&playback_start);
            app.listen("translate://partial", move |event| {
                let Ok(payload) = serde_json::from_str::<serde_json::Value>(event.payload()) else {
                    return;
                };
                let line = payload["line"].as_u64().unwrap_or(0);
                let seq = payload["seq"].as_u64().unwrap_or(0);
                let text = payload["text"].as_str().unwrap_or_default();
                if text.trim().is_empty() {
                    return;
                }
                let mut started_lines = started_lines.lock();
                if started_lines.contains(&(line, seq)) {
                    return;
                }
                started_lines.push((line, seq));

                let elapsed = playback_start
                    .lock()
                    .map(|start| start.elapsed().as_secs_f32())
                    .unwrap_or(0.0);
                trace_event("mt_first", &payload);
                println!("SELFTEST translating t={elapsed:.2} line={line}.{seq} {text}");
            });
        }

        let translations = Arc::clone(&translations);
        let playback_start = Arc::clone(&playback_start);
        app.listen("translate://line", move |event| {
            let Ok(payload) = serde_json::from_str::<serde_json::Value>(event.payload()) else {
                return;
            };
            let elapsed = playback_start
                .lock()
                .map(|start| start.elapsed().as_secs_f32())
                .unwrap_or(0.0);
            let line = payload["line"].as_u64().unwrap_or(0);
            let seq = payload["seq"].as_u64().unwrap_or(0);
            let source = payload["source"].as_str().unwrap_or_default().to_string();
            let text = payload["text"].as_str().unwrap_or_default().to_string();
            let ms = payload["translationMs"].as_u64().unwrap_or(0);
            let first_word_ms = payload["firstWordMs"].as_u64().unwrap_or(0);
            trace_event("mt_final", &payload);
            println!(
                "SELFTEST translated t={elapsed:.2} line={line}.{seq} [{first_word_ms} ms to first word, {ms} ms total] {source}  ->  {text}"
            );
            translations.lock().push(Translated {
                text,
                total_ms: ms,
                first_word_ms,
            });
        });
    }

    let capture_started = Instant::now();
    let format = match pcm {
        Some(samples) => audio.start_test_pcm(samples),
        None => audio.start(app.clone(), &source),
    }
    .map_err(|e| e.to_string())?;
    println!(
        "SELFTEST capture startup start_ms={} sample_rate={} channels={}",
        capture_started.elapsed().as_millis(),
        format.sample_rate,
        format.channels
    );

    if with_translation {
        let translation = app.state::<TranslationEngine>();
        let config = benchmark_translation_config(&store)?;
        meta.mt_model = config.model_id.clone();
        meta.target_language = config.target.code.into();
        println!(
            "SELFTEST translate model={} target={}",
            config.model_id, config.target.code
        );
        translation
            .start(app.clone(), asr.subscribe(), config)
            .map_err(|e| e.to_string())?;
    }

    // Recorded like a real session, so the self-test covers the history path
    // rather than leaving it to be discovered broken by a user.
    let recorder = app.state::<Recorder>();
    let session = recorder
        .start(app, "self-test".to_string(), meta)
        .map_err(|e| e.to_string())?;
    println!("SELFTEST session {session}");

    if is_pcm {
        println!("SELFTEST unpaced PCM");
        *playback_start.lock() = Some(Instant::now());
    }
    asr.start(
        app.clone(),
        audio.subscribe().map_err(|e| e.to_string())?,
        AsrConfig {
            model_path,
            vad_model_path,
            model_id,
            language: Some(spoken_language),
            use_prompt: std::env::var("MARSWIND_SELFTEST_NO_PROMPT").is_err(),
        },
    )
    .map_err(|e| e.to_string())?;

    // Playing the reference audio from here means the clock starts at a known
    // instant, which is what makes the reported lag meaningful.
    if is_pcm {
        let timeout = Duration::from_secs_f32(seconds + 10.0);
        if !audio.wait_for_test_pcm(timeout) {
            return Err("recognition did not drain the PCM fixture".into());
        }
    } else {
        let mut playback = start_playback()?;
        if playback.is_some() {
            *playback_start.lock() = Some(Instant::now());
        }
        std::thread::sleep(Duration::from_secs_f32(seconds));
        if let Some(child) = playback.as_mut() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }

    if with_translation {
        if is_pcm {
            let expected = expected_segments.load(Ordering::Relaxed);
            let deadline = Instant::now() + Duration::from_secs(10);
            while (translations.lock().len() as u64 + skipped.load(Ordering::Relaxed)) < expected {
                if Instant::now() >= deadline {
                    return Err("translation did not drain the PCM fixture".into());
                }
                std::thread::sleep(Duration::from_millis(10));
            }
        } else {
            // Give the last caption time to come back translated.
            std::thread::sleep(Duration::from_secs(5));
        }
        let _ = app.state::<TranslationEngine>().stop();
        println!(
            "SELFTEST translation skips={}",
            skipped.load(Ordering::Relaxed)
        );
    }
    let _ = asr.stop();
    let _ = audio.stop();
    let capture = audio.state();

    match app.state::<Recorder>().stop(app) {
        Ok(Some(id)) => println!("SELFTEST session saved {id}"),
        Ok(None) => println!("SELFTEST session empty"),
        Err(e) => println!("SELFTEST session failed {e}"),
    }

    let phrases = phrases.lock().clone();
    let words: usize = phrases.iter().map(|p| p.split_whitespace().count()).sum();

    println!(
        "SELFTEST result phrases={} words={} updates={} slowest_inference_ms={} dropped={} downstream_dropped_samples={}",
        phrases.len(),
        words,
        updates.load(Ordering::Relaxed),
        slowest.load(Ordering::Relaxed),
        capture.dropped_samples,
        capture.downstream_dropped_samples
    );

    if phrases.is_empty() {
        return Err("no phrases were transcribed".into());
    }

    if with_translation {
        let translations = translations.lock();
        let slowest = translations.iter().map(|t| t.total_ms).max().unwrap_or(0);
        println!(
            "SELFTEST translation lines={} slowest_ms={slowest} first_word_ms median={} worst={}",
            translations.len(),
            median(
                &translations
                    .iter()
                    .map(|t| t.first_word_ms)
                    .collect::<Vec<_>>()
            ),
            translations
                .iter()
                .map(|t| t.first_word_ms)
                .max()
                .unwrap_or(0),
        );
        if translations.is_empty() {
            return Err("nothing was translated".into());
        }
        if translations.iter().all(|t| t.first_word_ms == t.total_ms) {
            return Err("no translation arrived in pieces - streaming is not working".into());
        }
    }

    println!("SELFTEST PASS");
    Ok(())
}

fn trace_event(stage: &str, payload: &serde_json::Value) {
    if let Some(timing) = payload.get("timing") {
        perf::print_record(
            "event",
            &serde_json::json!({
                "stage": stage,
                "line": payload["line"],
                "seq": payload["seq"],
                "timing": timing,
            }),
        );
    }
}

fn read_fixture_pcm(path: &std::path::Path) -> Result<Vec<f32>, String> {
    let mut wave = hound::WavReader::open(path).map_err(|error| error.to_string())?;
    let format = wave.spec();
    if format.channels != 1
        || format.sample_rate != TARGET_SAMPLE_RATE
        || format.bits_per_sample != 16
        || format.sample_format != hound::SampleFormat::Int
    {
        return Err("PCM replay needs a mono, signed 16-bit, 16 kHz WAV file".into());
    }
    let mut samples = wave
        .samples::<i16>()
        .map(|sample| sample.map(|sample| f32::from(sample) / 32768.0))
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| error.to_string())?;
    samples.resize(samples.len() + 2 * TARGET_SAMPLE_RATE as usize, 0.0);
    Ok(samples)
}

fn benchmark_translation_config(store: &ModelStore) -> Result<TranslateConfig, String> {
    let model_id = std::env::var("MARSWIND_SELFTEST_MT_MODEL")
        .unwrap_or_else(|_| catalog::recommended_mt(crate::models::total_memory_bytes()).into());
    let model_path = benchmark_model_path(store, &model_id, "MARSWIND_SELFTEST_MT_MODEL_PATH")?;
    let target_code = std::env::var("MARSWIND_SELFTEST_TARGET").unwrap_or_else(|_| "ru".into());
    let target = *language::find(&target_code)
        .ok_or_else(|| format!("unknown target language '{target_code}'"))?;
    Ok(TranslateConfig {
        engine: Engine::Llm,
        model_path,
        model_id,
        target,
    })
}

/// Benchmark compatible weights before deciding whether to add them to the
/// model catalog. Normal sessions still use the verified model store.
fn benchmark_model_path(store: &ModelStore, id: &str, variable: &str) -> Result<PathBuf, String> {
    let Some(path) = std::env::var_os(variable).map(PathBuf::from) else {
        return store.installed_path(id).map_err(|e| e.to_string());
    };
    if path.is_file() {
        Ok(path)
    } else {
        Err(format!("{variable} must point to a model file"))
    }
}

/// Starts the whole pipeline and then quits with all of it still running -
/// which is what closing the window while listening does.
///
/// Nothing is stopped here on purpose. The exit handler has to bring the stages
/// down in the right order; without it the audio tap is still calling into a
/// ring buffer, and whisper still has work on the GPU, while the state they
/// belong to is dropped around them, and the app dies on the way out.
fn quit_while_running(app: &AppHandle, seconds: f32) -> Result<(), String> {
    let audio = app.state::<AudioEngine>();
    let asr = app.state::<AsrEngine>();
    let store = Arc::clone(&app.state::<Arc<ModelStore>>());

    let model_id = std::env::var("MARSWIND_SELFTEST_MODEL")
        .unwrap_or_else(|_| catalog::recommended_asr(crate::models::total_memory_bytes()).into());
    let model_path = store.installed_path(&model_id).map_err(|e| e.to_string())?;
    let vad_model_path = store
        .installed_path(catalog::VAD_MODEL_ID)
        .map_err(|e| e.to_string())?;

    let source = source_from_env();
    audio
        .start(app.clone(), &source)
        .map_err(|e| e.to_string())?;

    let translation = app.state::<TranslationEngine>();
    let mt_model_id = std::env::var("MARSWIND_SELFTEST_MT_MODEL")
        .unwrap_or_else(|_| catalog::recommended_mt(crate::models::total_memory_bytes()).into());
    if let Ok(mt_model_path) = store.installed_path(&mt_model_id) {
        let target = *language::find("ru").ok_or("unknown target language")?;
        translation
            .start(
                app.clone(),
                asr.subscribe(),
                TranslateConfig {
                    engine: Engine::Llm,
                    model_path: mt_model_path,
                    model_id: mt_model_id,
                    target,
                },
            )
            .map_err(|e| e.to_string())?;
    }

    let recorder = app.state::<Recorder>();
    recorder
        .start(
            app,
            "quit-test".to_string(),
            Meta {
                source,
                asr_model: model_id.clone(),
                ..Meta::default()
            },
        )
        .map_err(|e| e.to_string())?;

    asr.start(
        app.clone(),
        audio.subscribe().map_err(|e| e.to_string())?,
        AsrConfig {
            model_path,
            vad_model_path,
            model_id,
            language: Some("en".to_string()),
            use_prompt: true,
        },
    )
    .map_err(|e| e.to_string())?;

    let mut playback = start_playback()?;
    std::thread::sleep(Duration::from_secs_f32(seconds));
    if let Some(child) = playback.as_mut() {
        let _ = child.kill();
    }

    println!("SELFTEST quitting with the pipeline still running");
    println!("SELFTEST PASS");
    Ok(())
}

fn report_wav(path: &PathBuf, dropped: u64) -> Result<(), String> {
    let mut reader = hound::WavReader::open(path).map_err(|e| format!("cannot read wav: {e}"))?;
    let samples: Vec<f32> = reader
        .samples::<i16>()
        .filter_map(Result::ok)
        .map(|s| s as f32 / i16::MAX as f32)
        .collect();

    if samples.is_empty() {
        return Err("recorded file is empty".into());
    }

    let level = crate::audio::level::Level::measure(&samples);
    let seconds = samples.len() as f32 / TARGET_SAMPLE_RATE as f32;
    let silent_ratio =
        samples.iter().filter(|s| s.abs() < 1e-4).count() as f32 / samples.len() as f32;

    println!(
        "SELFTEST result seconds={seconds:.2} peak={:.4} rms={:.4} silent_ratio={silent_ratio:.3} dropped={dropped}",
        level.peak, level.rms
    );

    if level.rms < 1e-4 {
        return Err("captured audio is silent - the tap produced no signal".into());
    }

    println!("SELFTEST PASS {}", path.display());
    Ok(())
}

/// Plays the reference recording named by `MARSWIND_SELFTEST_PLAY`, if any.
fn start_playback() -> Result<Option<std::process::Child>, String> {
    let Ok(path) = std::env::var("MARSWIND_SELFTEST_PLAY") else {
        return Ok(None);
    };

    let child = std::process::Command::new("afplay")
        .arg(&path)
        .spawn()
        .map_err(|e| format!("could not play {path}: {e}"))?;
    println!("SELFTEST playing {path}");
    Ok(Some(child))
}

fn source_from_env() -> String {
    std::env::var("MARSWIND_SELFTEST_SOURCE").unwrap_or_else(|_| "system".into())
}

fn output_path(app: &AppHandle, name: &str) -> PathBuf {
    if let Ok(path) = std::env::var("MARSWIND_SELFTEST_OUT") {
        return PathBuf::from(path);
    }
    app.path()
        .app_data_dir()
        .unwrap_or_else(|_| std::env::temp_dir())
        .join("recordings")
        .join(name)
}
