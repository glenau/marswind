import { tick } from "svelte";
import {
  performanceClock,
  reportPerformanceFrames,
  type CaptionEventTiming,
  type CaptionStage,
  type PerformanceFrame,
} from "./api";

export type PerformanceViewport = {
  shown: (stage?: CaptionStage) => boolean;
  contains: (stage: CaptionStage, line: number) => boolean;
};

type FrameCandidate = {
  stage: CaptionStage;
  line: number;
  seq: number | null;
  receivedAtMs: number;
  domAtMs?: number;
  timing?: CaptionEventTiming;
  isCurrent: () => boolean;
};

async function calibrateClock() {
  let best: { offsetMs: number; errorMs: number } | undefined;
  for (let sample = 0; sample < 3; sample++) {
    const before = performance.now();
    const native = await performanceClock();
    const after = performance.now();
    if (native === null) return;

    // The Rust command ran between the two JS readings. Keep the sample
    // with the narrowest interval and retain its uncertainty in the trace.
    const errorMs = (after - before) / 2;
    if (!best || errorMs < best.errorMs) {
      best = { offsetMs: native - before - errorMs, errorMs };
    }
  }
  return best;
}

export async function createCaptionFrameTrace(viewport: PerformanceViewport) {
  const clock = await calibrateClock().catch(() => undefined);
  if (!clock) return;
  const { offsetMs, errorMs } = clock;

  const rendered = new Map<number, Set<string>>();
  let pending: FrameCandidate[] = [];
  let awaitingDom = false;
  let beforePaint: number | undefined;
  const afterPaint = new Set<number>();
  let stopped = false;

  function shown(stage?: CaptionStage) {
    return document.visibilityState === "visible" && viewport.shown(stage);
  }

  function measureFrame() {
    beforePaint = undefined;
    const measurements: Omit<PerformanceFrame, "frameAtMs">[] = [];
    for (const candidate of pending) {
      const { stage, line, seq, receivedAtMs, domAtMs, timing, isCurrent } = candidate;
      const key = `${stage}:${seq}`;
      if (rendered.get(line)?.has(key) || domAtMs === undefined) continue;
      if (!shown(stage) || !isCurrent() || !viewport.contains(stage, line)) continue;

      const completed = rendered.get(line) ?? new Set<string>();
      completed.add(key);
      rendered.set(line, completed);
      measurements.push({
        stage,
        line,
        seq,
        receivedAtMs: receivedAtMs + offsetMs,
        domAtMs: domAtMs + offsetMs,
        clockErrorMs: errorMs,
        audioEndMs: timing?.audioEndMs,
        eventAtMs: timing?.finishedMs ?? timing?.emittedMs,
      });
    }
    pending = [];
    if (measurements.length === 0) return;

    // The first rAF runs before rendering. The next one confirms there has
    // been a frame opportunity. This estimates paint without assuming access
    // to the compositor's presentation timestamp.
    const request = requestAnimationFrame(() => {
      afterPaint.delete(request);
      const frameAtMs = performance.now() + offsetMs;
      const frames = measurements.filter(({ stage }) => shown(stage));
      if (frames.length > 0) {
        void reportPerformanceFrames(frames.map((frame) => ({ ...frame, frameAtMs }))).catch(() => {});
      }
    });
    afterPaint.add(request);
  }

  return {
    receive() {
      if (shown()) return performance.now();
    },
    mark(
      stage: CaptionStage,
      line: number,
      seq: number | null,
      receivedAtMs: number,
      isCurrent: () => boolean,
      timing?: CaptionEventTiming,
    ) {
      if (!shown(stage) || rendered.get(line)?.has(`${stage}:${seq}`)) return;
      pending.push({ stage, line, seq, receivedAtMs, isCurrent, timing });
      if (awaitingDom) return;
      awaitingDom = true;
      void tick().then(() => {
        awaitingDom = false;
        if (stopped || pending.length === 0) return;
        const now = performance.now();
        for (const candidate of pending) candidate.domAtMs ??= now;
        beforePaint ??= requestAnimationFrame(measureFrame);
      });
    },
    pruneBefore(firstLine: number) {
      for (const line of rendered.keys()) {
        if (line < firstLine) rendered.delete(line);
      }
    },
    stop() {
      stopped = true;
      pending = [];
      if (beforePaint !== undefined) cancelAnimationFrame(beforePaint);
      for (const request of afterPaint) cancelAnimationFrame(request);
      afterPaint.clear();
    },
  };
}
