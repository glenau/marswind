#!/usr/bin/env python3
"""Sample device activity and app/worker process usage during fixture playback."""

import argparse
import json
from pathlib import Path
import re
import statistics
import subprocess
import sys
import threading
import time
import wave


GPU_FIELDS = {
    "gpu_device_percent": "Device Utilization %",
    "gpu_renderer_percent": "Renderer Utilization %",
    "gpu_memory_bytes": "In use system memory",
}
INTERVAL_SECONDS = 0.7


def command_output(*args):
    try:
        return subprocess.check_output(args, text=True, stderr=subprocess.DEVNULL, timeout=2)
    except (OSError, subprocess.SubprocessError):
        return ""


def device_usage():
    output = command_output("/usr/sbin/ioreg", "-r", "-d", "1", "-w", "0", "-c", "IOAccelerator")
    values = {}
    for key, name in GPU_FIELDS.items():
        if match := re.search(r'"' + re.escape(name) + r'"=(\d+)', output):
            values[key] = int(match[1])
    return values


def process_usage(app_pid):
    output = command_output("/bin/ps", "-axo", "pid=,ppid=,pcpu=,rss=,comm=")
    values = {}
    for line in output.splitlines():
        pid, parent, cpu, rss, executable = line.split(maxsplit=4)
        if int(pid) == app_pid:
            role = "app"
        elif int(parent) == app_pid and Path(executable).name == "marswind-translator":
            role = "worker"
        else:
            continue
        values[f"{role}_cpu_percent"] = float(cpu)
        values[f"{role}_rss_kib"] = int(rss)
    return values


def profile(audio, app):
    with wave.open(str(audio)) as clip:
        duration = clip.getnframes() / clip.getframerate()
    playback = None
    samples = []
    with subprocess.Popen([app], stdout=subprocess.PIPE, stderr=subprocess.STDOUT) as process:
        def relay_log():
            nonlocal playback
            for line in process.stdout:
                if line.startswith(b"SELFTEST playing "):
                    playback = time.monotonic()
                sys.stdout.buffer.write(line)
                sys.stdout.buffer.flush()

        relay = threading.Thread(target=relay_log)
        relay.start()
        deadline = time.monotonic() + duration + 40
        while process.poll() is None and time.monotonic() < deadline:
            started = time.monotonic()
            samples.append({"t": started, **device_usage(), **process_usage(process.pid)})
            time.sleep(max(0, INTERVAL_SECONDS - (time.monotonic() - started)))
        if process.poll() is None:
            process.terminate()
            try:
                process.wait(timeout=5)
            except subprocess.TimeoutExpired:
                process.kill()
                process.wait()
        relay.join()
        status = process.returncode

    active = []
    if playback is not None:
        for sample in samples:
            sample["t"] = round(sample["t"] - playback, 3)
        # Skip startup and the last fraction of playback. Use the same
        # clock and interval for before/after comparisons.
        active = [sample for sample in samples if 2 <= sample["t"] < duration]
    means = {}
    peaks = {}
    for key in sorted({key for sample in active for key in sample if key != "t"}):
        values = [sample[key] for sample in active if key in sample]
        means[key] = round(statistics.mean(values), 2)
        peaks[key] = max(values)
    return status, {
        "audio_seconds": duration,
        "sample_interval_seconds": INTERVAL_SECONDS,
        "playback_marker_seen": playback is not None,
        "active_samples": len(active),
        "active_mean": means,
        "active_peak": peaks,
        "samples": samples,
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output", type=Path)
    parser.add_argument("audio", type=Path)
    parser.add_argument("app")
    args = parser.parse_args()
    status, data = profile(args.audio, args.app)
    args.output.write_text(json.dumps(data, indent=2) + "\n", encoding="utf-8")
    return status


if __name__ == "__main__":
    sys.exit(main())
