//! Opt-in timings for the local performance harness. Timestamps on both sides
//! of the WebView bridge use the same process-relative monotonic clock.

use std::sync::OnceLock;
use std::time::Instant;

use serde::{Deserialize, Serialize};

pub(crate) fn enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        std::env::var("MARSWIND_PERFORMANCE").as_deref() == Ok("1")
            || (std::env::var_os("MARSWIND_SELFTEST").is_some()
                && std::env::var("MARSWIND_SELFTEST_PROFILE").as_deref() == Ok("1"))
    })
}

pub(crate) fn now_ms() -> f64 {
    static ORIGIN: OnceLock<Instant> = OnceLock::new();
    ORIGIN.get_or_init(Instant::now).elapsed().as_secs_f64() * 1_000.0
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceTiming {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub audio_end_ms: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub asr_started_ms: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stable_ms: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub queued_ms: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub emitted_ms: Option<f64>,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Stage {
    AsrDraft,
    AsrStable,
    MtFirst,
    MtFinal,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Frame {
    stage: Stage,
    line: u64,
    seq: Option<u32>,
    received_at_ms: f64,
    dom_at_ms: f64,
    frame_at_ms: f64,
    clock_error_ms: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    audio_end_ms: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    event_at_ms: Option<f64>,
}

#[tauri::command]
pub(crate) fn performance_clock() -> Option<f64> {
    enabled().then(now_ms)
}

#[tauri::command]
pub(crate) fn report_performance_frames(frames: Vec<Frame>) {
    if !enabled() {
        return;
    }
    for frame in frames {
        if frame.received_at_ms <= frame.dom_at_ms
            && frame.dom_at_ms <= frame.frame_at_ms
            && frame.clock_error_ms >= 0.0
        {
            print_record("frame", &frame);
        }
    }
}

pub(crate) fn print_record(label: &str, value: &impl Serialize) {
    if let Ok(json) = serde_json::to_string(value) {
        println!("PERF {label} {json}");
    }
}
