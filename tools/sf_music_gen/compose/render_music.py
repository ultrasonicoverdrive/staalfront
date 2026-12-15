#!/usr/bin/env python3
"""Render all 9 Staalfront music tracks to assets/audio/music/*.ogg and audit quality.

Usage:
    python3 tools/sf_music_gen/compose/render_music.py [--only TRACK_ID] [--audit-dir /tmp/music_audit]
"""

from __future__ import annotations

import argparse
import os
import subprocess
import sys
import tempfile
import time

import matplotlib
matplotlib.use("Agg")
import matplotlib.pyplot as plt
import numpy as np
from scipy.io import wavfile
from scipy.signal import welch

HERE = os.path.dirname(os.path.abspath(__file__))
REPO = os.path.abspath(os.path.join(HERE, "..", "..", ".."))
OUT_DIR = os.path.join(REPO, "assets", "audio", "music")
sys.path.insert(0, HERE)

from engine import FluidEngine, SAMPLE_RATE, render_track  # noqa: E402
from tracks_calm import CALM_BUILDERS  # noqa: E402
from tracks_combat import COMBAT_BUILDERS  # noqa: E402


def fnv1a_64(data: bytes) -> int:
    h = 0xCBF2_9CE4_8422_2325
    for b in data:
        h = ((h ^ b) * 0x0100_0000_01B3) & 0xFFFF_FFFF_FFFF_FFFF
    return h


def decode_ogg(ogg_path: str) -> tuple[int, np.ndarray]:
    with tempfile.NamedTemporaryFile(suffix=".wav", delete=False) as tmp:
        tmp_wav = tmp.name
    try:
        subprocess.run(
            ["ffmpeg", "-y", "-hide_banner", "-loglevel", "error", "-i", ogg_path, tmp_wav],
            check=True,
        )
        sr, data = wavfile.read(tmp_wav)
        arr = data.astype(np.float64) / 32_768.0
        return sr, arr
    finally:
        if os.path.exists(tmp_wav):
            os.remove(tmp_wav)


def audit_ogg(ogg_path: str, is_combat: bool, plot_path: str | None = None) -> tuple[dict, list[str]]:
    sr, arr = decode_ogg(ogg_path)
    issues: list[str] = []

    if sr != SAMPLE_RATE:
        issues.append(f"sample_rate={sr} != {SAMPLE_RATE}")
    if arr.ndim != 2 or arr.shape[1] != 2:
        issues.append(f"not stereo: shape={arr.shape}")
        return {}, issues

    dur = arr.shape[0] / sr
    if not (105.0 <= dur <= 145.0):
        issues.append(f"duration={dur:.1f}s outside 105..145s")

    if not np.all(np.isfinite(arr)):
        issues.append("contains NaN or Inf")

    peak = float(np.max(np.abs(arr)))
    if peak > 0.91:
        issues.append(f"peak={peak:.4f} too hot (>0.91)")
    if peak < 0.72:
        issues.append(f"peak={peak:.4f} too quiet (<0.72)")

    mono = 0.5 * (arr[:, 0] + arr[:, 1])
    rms_mono = float(np.sqrt(np.mean(mono ** 2)))
    rms_l = float(np.sqrt(np.mean(arr[:, 0] ** 2)))
    rms_r = float(np.sqrt(np.mean(arr[:, 1] ** 2)))
    stereo_diff = float(np.sqrt(np.mean((arr[:, 0] - arr[:, 1]) ** 2)))

    if is_combat:
        if not (0.268 <= rms_mono <= 0.290):
            issues.append(f"combat mono_rms={rms_mono:.4f} outside 0.268..0.290")
    else:
        if not (0.232 <= rms_mono <= 0.270):
            issues.append(f"calm mono_rms={rms_mono:.4f} outside 0.232..0.270")

    if stereo_diff < 0.045:
        issues.append(f"stereo_diff={stereo_diff:.4f} too narrow (<0.045)")

    crest_db = 20.0 * np.log10(max(1e-9, peak) / max(1e-9, rms_mono))
    if not (7.5 <= crest_db <= 15.0):
        issues.append(f"crest_db={crest_db:.2f} outside 7.5..15.0 dB")

    dc = float(np.mean(mono))
    if abs(dc) > 0.005:
        issues.append(f"dc_offset={dc:.5f} too large")

    # 6-band spectral energy breakdown
    freqs, psd = welch(mono, fs=sr, nperseg=8192)
    bands = [
        ("sub(20-80)", 20, 80),
        ("bass(80-250)", 80, 250),
        ("lowmid(250-800)", 250, 800),
        ("mid(800-2.5k)", 800, 2500),
        ("pres(2.5k-6k)", 2500, 6000),
        ("air(6k-16k)", 6000, 16000),
    ]
    total_e = float(np.trapezoid(psd, freqs)) + 1e-18
    band_pct = {}
    for bname, f0, f1 in bands:
        mask = (freqs >= f0) & (freqs < f1)
        be = float(np.trapezoid(psd[mask], freqs[mask]))
        band_pct[bname] = round(100.0 * be / total_e, 2)

    if band_pct["air(6k-16k)"] < 0.25:
        issues.append(f"air(6k-16k)={band_pct['air(6k-16k)']}% too dull (<0.25%)")
    if band_pct["pres(2.5k-6k)"] < 1.5:
        issues.append(f"pres(2.5k-6k)={band_pct['pres(2.5k-6k)']}% too dull (<1.5%)")
    if band_pct["bass(80-250)"] > 72.0:
        issues.append(f"bass(80-250)={band_pct['bass(80-250)']}% overly muddy (>72%)")

    # Check non-silence at start & near end (not counting 1.4s outro decay)
    body_start_rms = float(np.sqrt(np.mean(mono[int(0.5 * sr) : int(3.5 * sr)] ** 2)))
    body_end_rms = float(np.sqrt(np.mean(mono[-int(6.0 * sr) : -int(2.0 * sr)] ** 2)))
    if body_start_rms < 0.02 or body_end_rms < 0.02:
        issues.append(f"silent intro/outro body: start={body_start_rms:.4f}, end={body_end_rms:.4f}")

    if plot_path:
        os.makedirs(os.path.dirname(plot_path), exist_ok=True)
        fig, axes = plt.subplots(2, 1, figsize=(11, 5.5), constrained_layout=True)
        t_ax = np.linspace(0, dur, len(mono))[::200]
        axes[0].plot(t_ax, arr[::200, 0], alpha=0.65, lw=0.6, label="L")
        axes[0].plot(t_ax, arr[::200, 1], alpha=0.65, lw=0.6, label="R")
        axes[0].set_title(
            f"{os.path.basename(ogg_path)} | dur={dur:.1f}s | RMS={rms_mono:.4f} | "
            f"Peak={peak:.3f} | Crest={crest_db:.1f}dB | Width={stereo_diff:.3f}"
        )
        axes[0].set_ylim(-1.0, 1.0)
        axes[0].set_ylabel("Amplitude")
        axes[0].legend(loc="upper right")
        axes[1].specgram(mono + 1e-9, NFFT=2048, Fs=sr, noverlap=1024, cmap="magma", vmin=-95, vmax=-20)
        axes[1].set_ylim(0, 16000)
        axes[1].set_xlabel("Time (s)")
        axes[1].set_ylabel("Freq (Hz)")
        fig.savefig(plot_path, dpi=110)
        plt.close(fig)

    metrics = {
        "dur": round(dur, 2),
        "rms_mono": round(rms_mono, 4),
        "rms_l": round(rms_l, 4),
        "rms_r": round(rms_r, 4),
        "peak": round(peak, 4),
        "crest_db": round(crest_db, 2),
        "stereo_diff": round(stereo_diff, 4),
        "bands": band_pct,
    }
    return metrics, issues


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--only", default="", help="Render only matching track_id substring")
    ap.add_argument("--audit-dir", default="/tmp/music_audit", help="Directory for spectrogram plots")
    args = ap.parse_args()

    builders = [(False, b) for b in CALM_BUILDERS] + [(True, b) for b in COMBAT_BUILDERS]
    if args.only:
        builders = [(c, b) for (c, b) in builders if args.only in b.__name__]

    t_init = time.time()
    fluid = FluidEngine()
    print(f"FluidSynth initialized in {time.time() - t_init:.2f}s")

    total_bytes = 0
    all_issues = 0
    summary_rows = []
    try:
        for is_combat, builder in builders:
            spec = builder()
            tid = spec["track_id"]
            out_ogg = os.path.join(OUT_DIR, spec["file"])
            t0 = time.time()
            res = render_track(
                fluid=fluid,
                track_id=tid,
                tempo=spec["tempo"],
                total_beats=spec["total_beats"],
                parts=spec["parts"],
                out_ogg_path=out_ogg,
                seed=spec["seed"],
                target_rms=spec["target_rms"],
                hall_rt60=spec["hall_rt60"],
                is_combat=is_combat,
            )
            dt = time.time() - t0
            raw_bytes = open(out_ogg, "rb").read()
            h = fnv1a_64(raw_bytes)
            total_bytes += len(raw_bytes)
            plot_p = os.path.join(args.audit_dir, f"{tid}.png") if args.audit_dir else None
            metrics, issues = audit_ogg(out_ogg, is_combat=is_combat, plot_path=plot_p)
            status = "PASS" if not issues else f"WARN({len(issues)})"
            if issues:
                all_issues += len(issues)

            print(
                f"[{status}] {spec['file']} ({dt:.1f}s) | {len(raw_bytes):,} B | hash=0x{h:016x} | "
                f"dur={metrics['dur']}s | rms={metrics['rms_mono']} | pk={metrics['peak']} | "
                f"crest={metrics['crest_db']}dB | width={metrics['stereo_diff']} | bands={metrics['bands']}"
            )
            for sname, st in res["stems"].items():
                if st["mix_rms"] < 1e-4:
                    print(f"   WARNING: stem '{sname}' is nearly silent ({st})")
            for iss in issues:
                print(f"   ISSUE: {iss}")
            summary_rows.append((spec, len(raw_bytes), h, metrics))
    finally:
        fluid.close()

    print(f"\nTotal size of {len(summary_rows)} tracks: {total_bytes:,} bytes ({total_bytes / 1_048_576:.2f} MiB)")
    print("\n--- Rust TRACKS metadata ---")
    for spec, nbytes, h, metrics in summary_rows:
        mood = "Combat" if spec["bank_name"].startswith("music.combat") else "Calm"
        print(
            f'    ("{spec["bank_name"]}", "{spec["file"]}", Mood::{mood}, {spec["bpm"]}, '
            f'"{spec["key"]}", {spec["bars"]}, "{spec["character"]}", {nbytes}, 0x{h:016x}),'
        )
    return 1 if all_issues else 0


if __name__ == "__main__":
    raise SystemExit(main())
