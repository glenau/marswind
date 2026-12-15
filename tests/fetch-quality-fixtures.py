#!/usr/bin/env python3
"""Prepare the opt-in speech fixtures from checksummed upstream excerpts."""

import argparse
from array import array
import hashlib
import json
import math
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
from urllib.parse import urlencode, urlsplit
from urllib.request import Request, urlopen
import wave


MANIFEST = Path(__file__).with_name("quality-corpus.json")
MAX_DOWNLOAD_BYTES = 2 * 1024 * 1024
USER_AGENT = "Marswind quality fixtures (https://github.com/glenau/marswind)"


def download(url):
    request = Request(url, headers={"User-Agent": USER_AGENT})
    with urlopen(request, timeout=30) as response:
        data = response.read(MAX_DOWNLOAD_BYTES + 1)
    if len(data) > MAX_DOWNLOAD_BYTES:
        raise ValueError(f"{urlsplit(url).hostname}: larger than the 2 MiB fixture download limit")
    return data


def source_file(name, source, cache):
    url = source.get("url")
    extension = Path(urlsplit(url).path).suffix if url else ".wav"
    path = cache / (name + extension)
    if path.is_file():
        data = path.read_bytes()
    else:
        if not url:
            row = source["row"]
            query = urlencode({**row, "length": 1})
            result = json.loads(download(f"https://datasets-server.huggingface.co/rows?{query}"))
            entry = result["rows"][0]
            if entry["row_idx"] != row["offset"]:
                raise ValueError(f"{name}: the dataset viewer returned a different row")
            url = entry["row"]["audio"][0]["src"]
        data = download(url)
    if hashlib.sha256(data).hexdigest() != source["sha256"]:
        raise ValueError(f"{name}: SHA-256 mismatch for {path.name}")
    if not path.is_file():
        with tempfile.NamedTemporaryFile(dir=cache, delete=False) as temp:
            temp.write(data)
        Path(temp.name).replace(path)
    return path


def read_pcm(path):
    with wave.open(str(path), "rb") as source:
        if (source.getnchannels(), source.getsampwidth(), source.getcomptype()) != (1, 2, "NONE"):
            raise ValueError(f"{path.name}: expected mono 16-bit PCM")
        return source.getframerate(), source.readframes(source.getnframes())


def samples(pcm):
    values = array("h")
    values.frombytes(pcm)
    if sys.byteorder == "big":
        values.byteswap()
    return values


def pcm_bytes(values):
    pcm = array("h", values)
    if sys.byteorder == "big":
        pcm.byteswap()
    return pcm.tobytes()


def music_bed(frame_count, sample_rate):
    """Generate an arpeggio with smoothed notes and a second harmonic."""
    notes_hz = (261.63, 329.63, 392.00, 523.25, 220.00, 261.63, 329.63, 440.00,
                174.61, 220.00, 261.63, 349.23, 196.00, 246.94, 293.66, 392.00)
    note_frames = round(sample_rate * 0.375)
    attack_frames = sample_rate * 0.025
    release_frames = sample_rate * 0.060
    music = []
    for frame in range(frame_count):
        note, position = divmod(frame, note_frames)
        frequency = notes_hz[note % len(notes_hz)]
        phase = math.tau * frequency * position / sample_rate
        envelope = min(
            1.0,
            position / attack_frames,
            (note_frames - 1 - position) / release_frames,
            (frame_count - 1 - frame) / release_frames,
        )
        music.append(round(12000 * envelope * (math.sin(phase) + 0.25 * math.sin(phase * 2))))
    return pcm_bytes(music)


def mix_background(speech, noise, snr_db):
    noise = samples(noise.ljust(len(speech), b"\x00")[:len(speech)])
    speech = samples(speech)
    speech_energy = sum(value * value for value in speech)
    noise_energy = sum(value * value for value in noise)
    if not speech_energy or not noise_energy:
        raise ValueError("the speech or background recording is silent")
    gain = math.sqrt(speech_energy / noise_energy) * 10 ** (-snr_db / 20)
    mixed = [voice + gain * ambient for voice, ambient in zip(speech, noise)]
    peak = max(abs(value) for value in mixed)
    headroom = min(1.0, 32767 / peak)
    return pcm_bytes(round(value * headroom) for value in mixed)


def read_background(path, output, sample_rate):
    if path.suffix == ".wav":
        rate, pcm = read_pcm(path)
        if rate == sample_rate:
            return pcm
    subprocess.run(
        ["afconvert", "-f", "WAVE", "-d", f"LEI16@{sample_rate}",
         "-c", "1", str(path), str(output)],
        check=True,
    )
    _, pcm = read_pcm(output)
    return pcm


def write_audio(clip, sources, cache, output):
    speech = [source_file(name, sources[name], cache) for name in clip["speech"]]
    if len(speech) == 1 and "background" not in clip:
        shutil.copyfile(speech[0], output)
        return

    decoded = [read_pcm(path) for path in speech]
    sample_rate = decoded[0][0]
    if any(rate != sample_rate for rate, _ in decoded):
        raise ValueError(f"{clip['name']}: speech clips have different sample rates")
    pause_samples = round(clip.get("pause_ms", 0) * sample_rate / 1000)
    pcm = (b"\x00\x00" * pause_samples).join(data for _, data in decoded)

    if background := clip.get("background"):
        if background.get("music"):
            noise = music_bed(len(pcm) // 2, sample_rate)
        else:
            name = background["source"]
            ambient = source_file(name, sources[name], cache)
            noise = read_background(ambient, output.with_name("background.wav"), sample_rate)
        delay_samples = round(background.get("offset_ms", 0) * sample_rate / 1000)
        pcm = mix_background(pcm, b"\x00\x00" * delay_samples + noise, background["snr_db"])

    with wave.open(str(output), "wb") as target:
        target.setparams((1, 2, sample_rate, 0, "NONE", "not compressed"))
        target.writeframes(pcm)


def main():
    catalog = json.loads(MANIFEST.read_text(encoding="utf-8"))
    clips = {entry["name"]: entry for entry in catalog["clips"]}
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--clip", choices=clips, action="append", help="repeat to select individual clips")
    args = parser.parse_args()
    output = args.out.resolve()
    cache = output / ".sources"
    cache.mkdir(parents=True, exist_ok=True)

    manifest = []
    files = []
    try:
        with tempfile.TemporaryDirectory(dir=output) as temp:
            staging = Path(temp)
            for name in dict.fromkeys(args.clip or clips):
                clip = clips[name]
                if "variant_of" in clip:
                    clip = {**clips[clip["variant_of"]], **clip}
                audio = staging / f"{name}.wav"
                write_audio(clip, catalog["sources"], cache, audio)
                transcript = staging / f"{name}.txt"
                transcript.write_text(clip["reference"] + "\n", encoding="utf-8")
                manifest.append({
                    "name": name, "metric": clip["metric"], "estimate_spoken": False,
                    "sha256": hashlib.sha256(audio.read_bytes()).hexdigest(),
                })
                files.extend((audio, transcript))
            path = staging / "manifest.json"
            path.write_text(json.dumps(manifest, indent=2) + "\n", encoding="utf-8")
            for file in [*files, path]:
                file.replace(output / file.name)
    except (OSError, ValueError, KeyError, IndexError, wave.Error, subprocess.CalledProcessError) as error:
        parser.exit(1, f"Could not prepare quality fixtures: {error}\n")
    print(output)


if __name__ == "__main__":
    main()
