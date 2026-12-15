"""Humanized multi-stem SoundFont composer, stereo mixing & mastering engine for Staalfront.

Zero third-party IRs or pre-baked audio loops: every track is composed note-by-note in Python,
rendered stem-by-stem through FluidSynth (MIT-licensed MuseScore_General.sf3 + FluidR3_GM.sf2)
with internal FluidSynth reverb/chorus disabled, then mixed with per-stem EQ, orchestral stereo
seating, procedural stereo concert-hall convolution reverb, bus compression, and lookahead
true-peak limiting before encoding to 44.1 kHz stereo Ogg Vorbis.
"""

from __future__ import annotations

import ctypes
import math
import os
import subprocess
import tempfile
from dataclasses import dataclass, field
from typing import Callable

import numpy as np
from scipy.io import wavfile
from scipy.signal import butter, fftconvolve, sosfilt, sosfilt_zi

SAMPLE_RATE = 44_100
SF3_PATH = b"/usr/share/sounds/sf3/MuseScore_General.sf3"
SF2_PATH = b"/usr/share/sounds/sf2/FluidR3_GM.sf2"


# ---------------------------------------------------------------------------
# Musical pitch & scale helpers
# ---------------------------------------------------------------------------

NOTE_MAP = {
    "C": 0, "C#": 1, "Db": 1, "D": 2, "D#": 3, "Eb": 3,
    "E": 4, "F": 5, "F#": 6, "Gb": 6, "G": 7, "G#": 8,
    "Ab": 8, "A": 9, "A#": 10, "Bb": 10, "B": 11,
}


def n(name: str) -> int:
    """Convert e.g. 'D4', 'Bb2', 'F#5' to MIDI note number (C4 = 60)."""
    if len(name) >= 3 and name[1] in ("#", "b"):
        pc, octv = name[:2], int(name[2:])
    else:
        pc, octv = name[0], int(name[1:])
    return 12 * (octv + 1) + NOTE_MAP[pc]


# ---------------------------------------------------------------------------
# FluidSynth direct C-API renderer (loads SF3 + SF2 once per process)
# ---------------------------------------------------------------------------

class FluidEngine:
    """Persistent FluidSynth C library wrapper for fast multi-stem rendering."""

    def __init__(self) -> None:
        lib = ctypes.CDLL("/usr/lib/x86_64-linux-gnu/libfluidsynth.so.3")
        lib.new_fluid_settings.restype = ctypes.c_void_p
        lib.new_fluid_synth.argtypes = [ctypes.c_void_p]
        lib.new_fluid_synth.restype = ctypes.c_void_p
        lib.fluid_settings_setnum.argtypes = [ctypes.c_void_p, ctypes.c_char_p, ctypes.c_double]
        lib.fluid_settings_setint.argtypes = [ctypes.c_void_p, ctypes.c_char_p, ctypes.c_int]
        lib.fluid_synth_sfload.argtypes = [ctypes.c_void_p, ctypes.c_char_p, ctypes.c_int]
        lib.fluid_synth_program_select.argtypes = [
            ctypes.c_void_p, ctypes.c_int, ctypes.c_uint, ctypes.c_uint, ctypes.c_uint
        ]
        lib.fluid_synth_cc.argtypes = [ctypes.c_void_p, ctypes.c_int, ctypes.c_int, ctypes.c_int]
        lib.fluid_synth_pitch_bend.argtypes = [ctypes.c_void_p, ctypes.c_int, ctypes.c_int]
        lib.fluid_synth_noteon.argtypes = [ctypes.c_void_p, ctypes.c_int, ctypes.c_int, ctypes.c_int]
        lib.fluid_synth_noteoff.argtypes = [ctypes.c_void_p, ctypes.c_int, ctypes.c_int]
        lib.fluid_synth_write_float.argtypes = [
            ctypes.c_void_p, ctypes.c_int,
            ctypes.c_void_p, ctypes.c_int, ctypes.c_int,
            ctypes.c_void_p, ctypes.c_int, ctypes.c_int,
        ]
        lib.fluid_synth_system_reset.argtypes = [ctypes.c_void_p]
        lib.delete_fluid_synth.argtypes = [ctypes.c_void_p]
        lib.delete_fluid_settings.argtypes = [ctypes.c_void_p]

        self.lib = lib
        self.settings = lib.new_fluid_settings()
        lib.fluid_settings_setnum(self.settings, b"synth.sample-rate", float(SAMPLE_RATE))
        lib.fluid_settings_setnum(self.settings, b"synth.gain", 0.5)
        lib.fluid_settings_setint(self.settings, b"synth.polyphony", 256)
        lib.fluid_settings_setint(self.settings, b"synth.reverb.active", 0)
        lib.fluid_settings_setint(self.settings, b"synth.chorus.active", 0)
        self.synth = lib.new_fluid_synth(self.settings)

        self.sf3 = lib.fluid_synth_sfload(self.synth, SF3_PATH, 1)
        self.sf2 = lib.fluid_synth_sfload(self.synth, SF2_PATH, 0)
        if self.sf3 < 0 or self.sf2 < 0:
            raise RuntimeError(f"Failed loading SoundFonts: sf3={self.sf3}, sf2={self.sf2}")

    def close(self) -> None:
        if self.synth:
            self.lib.delete_fluid_synth(self.synth)
            self.synth = None
        if self.settings:
            self.lib.delete_fluid_settings(self.settings)
            self.settings = None

    def render_events(
        self,
        sf: str,
        bank: int,
        program: int,
        events: list[tuple[int, str, int, int]],
        total_samples: int,
    ) -> np.ndarray:
        """Render sample-accurate events on a clean synth state.

        `events`: sorted list of (sample_idx, kind, a, b) where kind in:
          'on'   -> (note, vel)
          'off'  -> (note, 0)
          'cc'   -> (ctrl, val)
          'bend' -> (val_0_to_16383, 0)
        """
        lib = self.lib
        synth = self.synth
        lib.fluid_synth_system_reset(synth)
        sfid = self.sf3 if sf == "sf3" else self.sf2
        rc = lib.fluid_synth_program_select(synth, 0, sfid, bank, program)
        if rc != 0:
            raise RuntimeError(f"program_select failed for sf={sf} {bank}:{program}")
        # Ensure clean stereo center inside FluidSynth so our Python panner owns stereo placement
        lib.fluid_synth_cc(synth, 0, 7, 110)
        lib.fluid_synth_cc(synth, 0, 10, 64)
        lib.fluid_synth_cc(synth, 0, 11, 110)
        lib.fluid_synth_cc(synth, 0, 91, 0)
        lib.fluid_synth_cc(synth, 0, 93, 0)

        if not events:
            return np.zeros((total_samples, 2), dtype=np.float64)

        events_sorted = sorted(events, key=lambda e: (e[0], 0 if e[1] in ("cc", "bend", "off") else 1))
        first_note_s = min((e[0] for e in events_sorted if e[1] == "on"), default=0)
        last_off_s = max((e[0] for e in events_sorted if e[1] == "off"), default=total_samples)
        win_start = max(0, first_note_s - 64)
        win_end = min(total_samples, last_off_s + int(3.0 * SAMPLE_RATE))
        win_len = max(1, win_end - win_start)

        left = np.zeros(win_len, dtype=np.float32)
        right = np.zeros(win_len, dtype=np.float32)

        pos = 0
        chunk_max = 8192

        def write_span(start: int, end: int) -> None:
            cur = start
            while cur < end:
                nframes = min(chunk_max, end - cur)
                l_ptr = left[cur:].ctypes.data
                r_ptr = right[cur:].ctypes.data
                lib.fluid_synth_write_float(synth, nframes, l_ptr, 0, 1, r_ptr, 0, 1)
                cur += nframes

        for sample_idx, kind, a, b in events_sorted:
            rel_idx = sample_idx - win_start
            if rel_idx < 0:
                # Apply pre-window CCs/bends at pos=0 without advancing audio
                if kind == "cc":
                    lib.fluid_synth_cc(synth, 0, a, max(0, min(127, b)))
                elif kind == "bend":
                    lib.fluid_synth_pitch_bend(synth, 0, max(0, min(16383, a)))
                continue
            if rel_idx >= win_len:
                continue
            if rel_idx > pos:
                write_span(pos, rel_idx)
                pos = rel_idx
            if kind == "on":
                lib.fluid_synth_noteon(synth, 0, a, max(1, min(127, b)))
            elif kind == "off":
                lib.fluid_synth_noteoff(synth, 0, a)
            elif kind == "cc":
                lib.fluid_synth_cc(synth, 0, a, max(0, min(127, b)))
            elif kind == "bend":
                lib.fluid_synth_pitch_bend(synth, 0, max(0, min(16383, a)))

        if pos < win_len:
            write_span(pos, win_len)

        out = np.zeros((total_samples, 2), dtype=np.float64)
        out[win_start:win_end, 0] = left
        out[win_start:win_end, 1] = right
        return out


# ---------------------------------------------------------------------------
# Tempo map & humanized phrase scheduling
# ---------------------------------------------------------------------------

class TempoMap:
    """Piecewise-linear BPM curve over beats -> exact sample-accurate seconds."""

    def __init__(self, segments: list[tuple[float, float]]) -> None:
        """`segments`: sorted [(beat, bpm), ...], e.g. [(0.0, 78.0), (32.0, 80.0), (144.0, 74.0)]."""
        self.segments = sorted(segments, key=lambda x: x[0])
        self._times = [0.0]
        for i in range(1, len(self.segments)):
            b0, bpm0 = self.segments[i - 1]
            b1, bpm1 = self.segments[i]
            db = b1 - b0
            if db <= 0:
                self._times.append(self._times[-1])
                continue
            avg_spb = 60.0 / (0.5 * (bpm0 + bpm1))
            self._times.append(self._times[-1] + db * avg_spb)

    def sec(self, beat: float) -> float:
        if beat <= self.segments[0][0]:
            b0, bpm0 = self.segments[0]
            return max(0.0, (beat - b0) * 60.0 / bpm0)
        for i in range(1, len(self.segments)):
            b0, bpm0 = self.segments[i - 1]
            b1, bpm1 = self.segments[i]
            if beat <= b1:
                if b1 == b0:
                    return self._times[i]
                frac = (beat - b0) / (b1 - b0)
                local_bpm = bpm0 + frac * (bpm1 - bpm0)
                seg_avg = 0.5 * (bpm0 + local_bpm)
                return self._times[i - 1] + (beat - b0) * (60.0 / seg_avg)
        blast, bpmlast = self.segments[-1]
        return self._times[-1] + (beat - blast) * 60.0 / bpmlast


@dataclass
class NoteEvent:
    beat: float
    dur: float
    pitch: int
    vel: int
    expr: float | None = None


@dataclass
class PartSpec:
    name: str
    sf: str              # "sf3" or "sf2"
    bank: int
    program: int
    gain: float = 1.0
    pan: float = 0.0     # -1.0 (left) .. +1.0 (right)
    width: float = 0.0   # 0.0 = natural, 0.2..0.7 = subtle stereo ensemble spread
    hp_hz: float = 70.0
    lp_hz: float | None = None
    mid_dip_db: float = 0.0
    presence_db: float = 0.0
    air_db: float = 0.0
    sat: float = 0.0
    reverb_send: float = 0.35
    room_send: float = 0.10
    timing_bias_ms: float = 0.0
    jitter_ms: float = 7.0
    vel_jitter: int = 6
    vibrato: float = 0.0
    cc11_curve: Callable[[float], float] | None = None
    sustain_pedal_beats: list[tuple[float, float]] = field(default_factory=list)
    pitch_drift_cents: float = 0.0
    is_drums: bool = False
    notes: list[NoteEvent] = field(default_factory=list)

    def add(self, beat: float, dur: float, pitch: int, vel: int, expr: float | None = None) -> None:
        self.notes.append(NoteEvent(beat, dur, pitch, vel, expr))

    def add_chord(
        self,
        beat: float,
        dur: float,
        pitches: list[int],
        vel: int,
        strum_beats: float = 0.0,
    ) -> None:
        for i, p in enumerate(pitches):
            self.notes.append(NoteEvent(beat + i * strum_beats, dur, p, vel))


# ---------------------------------------------------------------------------
# DSP building blocks (EQ, saturation, procedural stereo convolution reverb)
# ---------------------------------------------------------------------------

def _peaking_sos(freq: float, gain_db: float, q: float, sr: int = SAMPLE_RATE) -> np.ndarray:
    if abs(gain_db) < 0.05:
        return np.array([[1.0, 0.0, 0.0, 1.0, 0.0, 0.0]])
    A = 10.0 ** (gain_db / 40.0)
    w0 = 2.0 * math.pi * freq / sr
    alpha = math.sin(w0) / (2.0 * q)
    cos_w0 = math.cos(w0)
    b0 = 1.0 + alpha * A
    b1 = -2.0 * cos_w0
    b2 = 1.0 - alpha * A
    a0 = 1.0 + alpha / A
    a1 = -2.0 * cos_w0
    a2 = 1.0 - alpha / A
    return np.array([[b0 / a0, b1 / a0, b2 / a0, 1.0, a1 / a0, a2 / a0]])


def _high_shelf_sos(freq: float, gain_db: float, slope: float = 0.7, sr: int = SAMPLE_RATE) -> np.ndarray:
    if abs(gain_db) < 0.05:
        return np.array([[1.0, 0.0, 0.0, 1.0, 0.0, 0.0]])
    A = 10.0 ** (gain_db / 40.0)
    w0 = 2.0 * math.pi * freq / sr
    cos_w0 = math.cos(w0)
    sin_w0 = math.sin(w0)
    alpha = sin_w0 / 2.0 * math.sqrt((A + 1.0 / A) * (1.0 / slope - 1.0) + 2.0)
    t = 2.0 * math.sqrt(A) * alpha
    b0 = A * ((A + 1.0) + (A - 1.0) * cos_w0 + t)
    b1 = -2.0 * A * ((A - 1.0) + (A + 1.0) * cos_w0)
    b2 = A * ((A + 1.0) + (A - 1.0) * cos_w0 - t)
    a0 = (A + 1.0) - (A - 1.0) * cos_w0 + t
    a1 = 2.0 * ((A - 1.0) - (A + 1.0) * cos_w0)
    a2 = (A + 1.0) - (A - 1.0) * cos_w0 - t
    return np.array([[b0 / a0, b1 / a0, b2 / a0, 1.0, a1 / a0, a2 / a0]])


def apply_stem_eq(audio: np.ndarray, part: PartSpec) -> np.ndarray:
    out = audio.copy()
    sos_list = []
    if part.hp_hz and part.hp_hz > 15.0:
        sos_list.append(butter(2, part.hp_hz, btype="highpass", fs=SAMPLE_RATE, output="sos"))
    if part.lp_hz and part.lp_hz < 19_500.0:
        sos_list.append(butter(2, part.lp_hz, btype="lowpass", fs=SAMPLE_RATE, output="sos"))
    if abs(part.mid_dip_db) >= 0.05:
        sos_list.append(_peaking_sos(310.0, part.mid_dip_db, 1.1))
    if abs(part.presence_db) >= 0.05:
        sos_list.append(_peaking_sos(3800.0, part.presence_db, 0.9))
    if abs(part.air_db) >= 0.05:
        sos_list.append(_high_shelf_sos(7200.0, part.air_db))
    if sos_list:
        sos = np.vstack(sos_list)
        for ch in range(2):
            out[:, ch] = sosfilt(sos, out[:, ch])
    return out


def apply_stereo_placement(audio: np.ndarray, pan: float, width: float) -> np.ndarray:
    """Apply constant-power stereo panning + optional natural ensemble Haas/M-S spread."""
    out = audio.copy()
    if width > 0.01:
        delay_s = int(0.011 * SAMPLE_RATE)
        shifted_r = np.zeros_like(out[:, 1])
        shifted_r[delay_s:] = out[:-delay_s, 1]
        side_add = 0.35 * width * (shifted_r - out[:, 0])
        sos_lp = butter(1, 6000.0, btype="lowpass", fs=SAMPLE_RATE, output="sos")
        side_add = sosfilt(sos_lp, side_add)
        out[:, 0] -= side_add
        out[:, 1] += side_add

        mid = 0.5 * (out[:, 0] + out[:, 1])
        side = 0.5 * (out[:, 0] - out[:, 1]) * (1.0 + 0.65 * width)
        out[:, 0] = mid + side
        out[:, 1] = mid - side

    p = max(-1.0, min(1.0, pan))
    angle = (p + 1.0) * (math.pi / 4.0)
    lg = math.cos(angle) * math.sqrt(2.0)
    rg = math.sin(angle) * math.sqrt(2.0)
    mid = 0.5 * (out[:, 0] + out[:, 1])
    diff = 0.5 * (out[:, 0] - out[:, 1])
    out[:, 0] = lg * mid + diff
    out[:, 1] = rg * mid - diff
    return out


def make_hall_ir(rt60: float, predelay_ms: float, brightness_hz: float, seed: int) -> np.ndarray:
    """Generate a warm, silky stereo concert hall / scoring stage impulse response."""
    rng = np.random.default_rng(seed)
    ir_len = int(SAMPLE_RATE * (rt60 * 1.15 + 0.15))
    ir = np.zeros((ir_len, 2), dtype=np.float64)

    early_taps = [
        (13.2, 0.55, 0.20),
        (18.7, 0.18, 0.52),
        (24.5, 0.44, 0.31),
        (31.1, 0.25, 0.43),
        (39.8, 0.36, 0.24),
        (48.3, 0.19, 0.34),
        (58.9, 0.28, 0.22),
        (71.4, 0.16, 0.25),
    ]
    for ms_delay, l_amp, r_amp in early_taps:
        idx_l = int((predelay_ms + ms_delay) * SAMPLE_RATE / 1000.0)
        idx_r = int((predelay_ms + ms_delay + 2.3) * SAMPLE_RATE / 1000.0)
        if idx_l < ir_len:
            ir[idx_l, 0] += l_amp
        if idx_r < ir_len:
            ir[idx_r, 1] += r_amp

    late_start = int((predelay_ms + 28.0) * SAMPLE_RATE / 1000.0)
    n_late = ir_len - late_start
    if n_late > 100:
        t = np.arange(n_late, dtype=np.float64) / SAMPLE_RATE
        decay_low = np.exp(-6.907755 * t / rt60)
        decay_hi = np.exp(-6.907755 * t / (rt60 * 0.58))
        fade_in = np.minimum(1.0, t / 0.040)

        for ch in range(2):
            noise = rng.standard_normal(n_late)
            sos_lo = butter(2, brightness_hz, btype="lowpass", fs=SAMPLE_RATE, output="sos")
            sos_hi = butter(2, brightness_hz, btype="highpass", fs=SAMPLE_RATE, output="sos")
            lo_tail = sosfilt(sos_lo, noise) * decay_low
            hi_tail = sosfilt(sos_hi, noise) * decay_hi * 0.65
            tail = (lo_tail + hi_tail) * fade_in * 0.14
            ir[late_start:, ch] += tail

    sos_hp = butter(2, 95.0, btype="highpass", fs=SAMPLE_RATE, output="sos")
    for ch in range(2):
        ir[:, ch] = sosfilt(sos_hp, ir[:, ch])

    energy = math.sqrt(float(np.sum(ir ** 2)) / 2.0)
    if energy > 0:
        ir /= energy
    return ir


def convolve_stereo(bus: np.ndarray, ir: np.ndarray) -> np.ndarray:
    n = bus.shape[0]
    out = np.zeros_like(bus)
    for ch in range(2):
        conv = fftconvolve(bus[:, ch], ir[:, ch], mode="full")
        out[:, ch] = conv[:n]
    return out


def bus_compress(audio: np.ndarray, threshold: float = 0.35, ratio: float = 2.1,
                 attack_ms: float = 22.0, release_ms: float = 175.0) -> np.ndarray:
    """Fast vectorized stereo-linked soft-knee bus compressor for cohesive orchestral glue."""
    n = audio.shape[0]
    block = 256
    nb = (n + block - 1) // block
    pad_n = nb * block
    mono = np.maximum(np.abs(audio[:, 0]), np.abs(audio[:, 1]))
    if pad_n > n:
        mono = np.pad(mono, (0, pad_n - n))
    blk_peak = mono.reshape(nb, block).max(axis=1)

    att_b = math.exp(-block / (SAMPLE_RATE * attack_ms / 1000.0))
    rel_b = math.exp(-block / (SAMPLE_RATE * release_ms / 1000.0))
    blk_gain = np.ones(nb, dtype=np.float64)
    cur_env = 0.0
    for i in range(nb):
        pk = float(blk_peak[i])
        coef = att_b if pk > cur_env else rel_b
        cur_env = coef * cur_env + (1.0 - coef) * pk
        if cur_env > threshold:
            blk_gain[i] = (cur_env / threshold) ** (1.0 / ratio - 1.0)
    x_blk = np.arange(nb, dtype=np.float64) * block + block * 0.5
    x_smp = np.arange(n, dtype=np.float64)
    gain = np.interp(x_smp, x_blk, blk_gain)
    return audio * gain[:, None]


def lookahead_limit(audio: np.ndarray, ceiling: float = 0.882, release_ms: float = 140.0) -> np.ndarray:
    """Fast vectorized zero-flat-top lookahead peak limiter."""
    n = audio.shape[0]
    block = 64  # ~1.45 ms lookahead blocks
    nb = (n + block - 1) // block
    pad_n = nb * block
    abs_m = np.maximum(np.abs(audio[:, 0]), np.abs(audio[:, 1]))
    if pad_n > n:
        abs_m = np.pad(abs_m, (0, pad_n - n))
    peaks = abs_m.reshape(nb, block).max(axis=1)
    next_peaks = peaks.copy()
    if nb >= 2:
        next_peaks[:-1] = np.maximum(peaks[:-1], peaks[1:])
    if nb >= 3:
        next_peaks[:-2] = np.maximum(next_peaks[:-2], peaks[2:])
    want = np.where(next_peaks > ceiling, ceiling / np.maximum(next_peaks, 1e-12), 1.0)

    rel_b = math.exp(-block / (SAMPLE_RATE * release_ms / 1000.0))
    blk_gain = np.ones(nb, dtype=np.float64)
    cur = 1.0
    for b in range(nb):
        back = 1.0 - (1.0 - cur) * rel_b
        w = float(want[b])
        cur = w if w < back else back
        blk_gain[b] = cur

    x_blk = np.arange(nb, dtype=np.float64) * block + block * 0.5
    x_smp = np.arange(n, dtype=np.float64)
    gain = np.interp(x_smp, x_blk, blk_gain)
    out = audio * gain[:, None]
    over = np.abs(out) > ceiling
    if np.any(over):
        out = ceiling * np.tanh(out / ceiling)
    return out


# ---------------------------------------------------------------------------
# Track assembly, humanization, mastering & OGG export
# ---------------------------------------------------------------------------

def render_track(
    fluid: FluidEngine,
    track_id: str,
    tempo: TempoMap,
    total_beats: float,
    parts: list[PartSpec],
    out_ogg_path: str,
    seed: int,
    target_rms: float,
    hall_rt60: float = 1.8,
    tail_sec: float = 2.0,
    vorbis_q: float = 4.5,
    is_combat: bool = False,
) -> dict:
    """Render all stems of a track, humanize MIDI, mix, master, and encode OGG."""
    rng = np.random.default_rng(seed)
    music_end_sec = tempo.sec(total_beats)
    total_sec = music_end_sec + tail_sec
    total_samples = int(round(total_sec * SAMPLE_RATE))

    hall_bus = np.zeros((total_samples, 2), dtype=np.float64)
    room_bus = np.zeros((total_samples, 2), dtype=np.float64)
    dry_bus = np.zeros((total_samples, 2), dtype=np.float64)
    stem_stats: dict[str, dict] = {}

    for part in parts:
        events: list[tuple[int, str, int, int]] = []
        active_intervals: list[tuple[int, int]] = []

        # Prevent same-pitch noteoff from cutting off a re-triggered note
        by_pitch: dict[int, list[tuple[int, int, int]]] = {}
        for ne in part.notes:
            onset_sec = tempo.sec(ne.beat) + part.timing_bias_ms / 1000.0
            if part.jitter_ms > 0:
                onset_sec += float(rng.normal(0.0, part.jitter_ms / 1000.0))
            onset_sec = max(0.015, onset_sec)
            end_sec = tempo.sec(ne.beat + max(0.03, ne.dur))
            if part.jitter_ms > 0:
                end_sec += float(rng.normal(0.0, part.jitter_ms * 0.6 / 1000.0))
            end_sec = max(onset_sec + 0.025, end_sec)

            s_on = int(round(onset_sec * SAMPLE_RATE))
            s_off = min(total_samples - 2205, int(round(end_sec * SAMPLE_RATE)))
            if s_on >= total_samples - 4410:
                continue

            vel = ne.vel + (int(round(rng.normal(0.0, part.vel_jitter))) if part.vel_jitter > 0 else 0)
            vel = max(12, min(127, vel))
            by_pitch.setdefault(ne.pitch, []).append((s_on, s_off, vel))

        for pitch, spans in by_pitch.items():
            spans.sort(key=lambda x: x[0])
            for idx, (s_on, s_off, vel) in enumerate(spans):
                if idx + 1 < len(spans):
                    next_on = spans[idx + 1][0]
                    if s_off >= next_on:
                        s_off = max(s_on + 440, next_on - 88)
                events.append((s_on, "on", pitch, vel))
                events.append((s_off, "off", pitch, 0))
                active_intervals.append((s_on, s_off))

        for b0, b1 in part.sustain_pedal_beats:
            s0 = max(0, int(round(tempo.sec(b0) * SAMPLE_RATE)))
            s1 = min(total_samples - 2205, int(round(tempo.sec(b1) * SAMPLE_RATE)))
            events.append((s0, "cc", 64, 127))
            events.append((s1, "cc", 64, 0))

        if part.cc11_curve is not None and not part.is_drums:
            step_b = 0.25
            b = 0.0
            last_cc11 = -1
            while b <= total_beats + 0.5:
                s = min(total_samples - 1, int(round(tempo.sec(b) * SAMPLE_RATE)))
                val = max(20, min(127, int(round(part.cc11_curve(b)))))
                if val != last_cc11:
                    events.append((s, "cc", 11, val))
                    last_cc11 = val
                b += step_b

        if part.vibrato > 0.01 and not part.is_drums:
            max_mod = int(round(part.vibrato * 80))
            for s_on, s_off in active_intervals:
                dur_s = (s_off - s_on) / SAMPLE_RATE
                if dur_s >= 0.38:
                    events.append((s_on, "cc", 1, 6))
                    for frac, lvl in [(0.25, 0.35), (0.45, 0.75), (0.65, 1.0), (0.90, 0.7)]:
                        st = s_on + int((s_off - s_on) * frac)
                        events.append((st, "cc", 1, int(round(max_mod * lvl))))
                    events.append((s_off, "cc", 1, 0))

        if part.pitch_drift_cents > 0.1 and not part.is_drums:
            b = 0.0
            while b <= total_beats:
                s = min(total_samples - 1, int(round(tempo.sec(b) * SAMPLE_RATE)))
                cents = float(rng.normal(0.0, part.pitch_drift_cents * 0.45))
                cents = max(-part.pitch_drift_cents, min(part.pitch_drift_cents, cents))
                bend = int(round(8192 + (cents / 200.0) * 8191))
                events.append((s, "bend", bend, 0))
                b += 0.5

        raw = fluid.render_events(part.sf, part.bank, part.program, events, total_samples)
        raw_rms = float(np.sqrt(np.mean(raw ** 2)))

        proc = apply_stem_eq(raw, part)
        if part.sat > 0.01:
            drive = 1.0 + part.sat * 2.2
            proc = np.tanh(proc * drive) / math.tanh(drive)
        proc = apply_stereo_placement(proc, part.pan, part.width)
        proc *= part.gain

        dry_bus += proc
        if part.reverb_send > 0.0:
            hall_bus += proc * part.reverb_send
        if part.room_send > 0.0:
            room_bus += proc * part.room_send

        stem_rms = float(np.sqrt(np.mean(proc ** 2)))
        stem_stats[part.name] = {"raw_rms": raw_rms, "mix_rms": stem_rms, "notes": len(part.notes)}

    # Procedural stereo hall + scoring-stage room reverb (brighter diffuse air)
    hall_ir = make_hall_ir(rt60=hall_rt60, predelay_ms=22.0, brightness_hz=6200.0, seed=seed ^ 0xA5A5)
    room_ir = make_hall_ir(rt60=0.58, predelay_ms=8.0, brightness_hz=7200.0, seed=seed ^ 0x5A5A)
    wet_hall = convolve_stereo(hall_bus, hall_ir)
    wet_room = convolve_stereo(room_bus, room_ir)

    mix = dry_bus + 0.48 * wet_hall + 0.34 * wet_room

    # Studio master EQ: clean sub rumble, carve 330 Hz mud, mood-calibrated presence & air
    pres_db = 1.6 if is_combat else 3.2
    air_freq = 6500.0 if is_combat else 6000.0
    air_shelf_db = 1.5 if is_combat else 5.6
    exc_blend = 0.20 if is_combat else 0.80
    sos_master = np.vstack([
        butter(2, 26.0, btype="highpass", fs=SAMPLE_RATE, output="sos"),
        _peaking_sos(330.0, -3.5, 0.8),
        _peaking_sos(3400.0, pres_db, 0.75),
        _high_shelf_sos(air_freq, air_shelf_db, slope=0.70),
    ])
    for ch in range(2):
        mix[:, ch] = sosfilt(sos_master, mix[:, ch])

    # Silky stereo upper-band harmonic air shimmer (>2.6 kHz -> warm harmonics -> >5.8 kHz)
    sos_exc_in = butter(2, 2600.0, btype="highpass", fs=SAMPLE_RATE, output="sos")
    sos_exc_out = butter(2, 5800.0, btype="highpass", fs=SAMPLE_RATE, output="sos")
    exc = np.empty_like(mix)
    for ch in range(2):
        hi = sosfilt(sos_exc_in, mix[:, ch])
        norm_hi = float(np.sqrt(np.mean(hi ** 2))) + 1e-6
        sat_hi = np.tanh((hi / norm_hi) * 1.65) * norm_hi
        asym_hi = 0.84 * sat_hi + 0.16 * (sat_hi ** 2) / max(norm_hi, 1e-4)
        exc[:, ch] = sosfilt(sos_exc_out, asym_hi - hi)
    mix += exc_blend * exc

    # Roll off ultrasonic harmonics before limiting & Vorbis MDCT encoding so filters never overshoot after limiting
    sos_pre_enc = butter(2, 16500.0, btype="lowpass", fs=SAMPLE_RATE, output="sos")
    for ch in range(2):
        mix[:, ch] = sosfilt(sos_pre_enc, mix[:, ch])

    # Tight sub-120 Hz mono bass center
    sos_sub = butter(2, 120.0, btype="lowpass", fs=SAMPLE_RATE, output="sos")
    sub_l = sosfilt(sos_sub, mix[:, 0])
    sub_r = sosfilt(sos_sub, mix[:, 1])
    sub_mono = 0.5 * (sub_l + sub_r)
    mix[:, 0] = (mix[:, 0] - sub_l) + sub_mono
    mix[:, 1] = (mix[:, 1] - sub_r) + sub_mono

    # Cohesive bus glue compression ONCE on normalized mix
    raw_mono = 0.5 * (mix[:, 0] + mix[:, 1])
    pre_rms = max(1e-6, float(np.sqrt(np.mean(raw_mono ** 2))))
    glued = bus_compress(mix * (0.25 / pre_rms), threshold=0.22, ratio=2.4, attack_ms=14.0, release_ms=130.0)

    # Smooth fade-in and natural tail fade before peak-limiter calibration
    fi = int(0.025 * SAMPLE_RATE)
    glued[:fi] *= np.linspace(0.0, 1.0, fi)[:, None]
    fo_tail = int(min(total_samples // 8, 1.2 * SAMPLE_RATE))
    glued[-fo_tail:] *= (np.linspace(1.0, 0.0, fo_tail) ** 1.4)[:, None]

    # Exact binary search over drive through smooth tape soft-knee + fast lookahead limiter,
    # guarded by decoded Vorbis true-peak verification (no FluidSynth re-run needed).
    os.makedirs(os.path.dirname(out_ogg_path), exist_ok=True)
    knee = 0.810 if is_combat else 0.855
    ceil = 0.745 if is_combat else 0.810
    best_rms = 0.0
    best_pk = 0.0
    for _attempt in range(3):
        lo_d, hi_d = 0.5, 6.0
        best_x = None
        for _ in range(14):
            mid_d = 0.5 * (lo_d + hi_d)
            cand = glued * mid_d
            cand = knee * np.tanh(cand / knee)
            cand = lookahead_limit(cand, ceiling=ceil, release_ms=50.0)
            mono_fold = 0.5 * (cand[:, 0] + cand[:, 1])
            rms_m = float(np.sqrt(np.mean(mono_fold ** 2)))
            best_x = cand
            best_rms = rms_m
            if abs(rms_m - target_rms) < 0.0005:
                break
            if rms_m < target_rms:
                lo_d = mid_d
            else:
                hi_d = mid_d

        assert best_x is not None
        pcm16 = np.clip(np.round(best_x * 32_767.0), -32_767, 32_767).astype(np.int16)

        with tempfile.NamedTemporaryFile(suffix=".wav", delete=False) as tmp:
            tmp_wav = tmp.name
        with tempfile.NamedTemporaryFile(suffix=".wav", delete=False) as tmp_dec:
            dec_wav = tmp_dec.name
        try:
            wavfile.write(tmp_wav, SAMPLE_RATE, pcm16)
            subprocess.run(
                [
                    "ffmpeg", "-y", "-hide_banner", "-loglevel", "error",
                    "-i", tmp_wav,
                    "-c:a", "libvorbis", "-q:a", str(vorbis_q),
                    "-map_metadata", "-1",
                    out_ogg_path,
                ],
                check=True,
            )
            subprocess.run(
                [
                    "ffmpeg", "-y", "-hide_banner", "-loglevel", "error",
                    "-i", out_ogg_path,
                    dec_wav,
                ],
                check=True,
            )
            _sr, dec_data = wavfile.read(dec_wav)
            ogg_arr = dec_data.astype(np.float64) / 32_768.0
            ogg_pk = float(np.max(np.abs(ogg_arr)))
            best_pk = ogg_pk
            mono_ogg = 0.5 * (ogg_arr[:, 0] + ogg_arr[:, 1])
            best_rms = float(np.sqrt(np.mean(mono_ogg ** 2)))
        finally:
            for p in (tmp_wav, dec_wav):
                if os.path.exists(p):
                    os.remove(p)

        if ogg_pk <= 0.895 or ceil <= 0.64:
            break
        ceil = max(0.64, ceil * (0.855 / ogg_pk))

    size_bytes = os.path.getsize(out_ogg_path)
    return {
        "track": track_id,
        "file": os.path.basename(out_ogg_path),
        "duration_s": round(total_sec, 2),
        "size_bytes": size_bytes,
        "mono_rms": round(best_rms, 4),
        "peak": round(best_pk, 4),
        "stems": stem_stats,
    }
