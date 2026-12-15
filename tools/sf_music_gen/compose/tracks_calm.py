"""Four original, expressive, human-performed Calm compositions for Staalfront."""

from __future__ import annotations

import math
from engine import NoteEvent, PartSpec, TempoMap, n


def _phrase_cc11(base: float, amp: float, phrase_bars: float = 4.0) -> callable:
    """Smooth musical phrasing curve (swell up over phrase, gentle breathe at cadence)."""
    def curve(beat: float) -> float:
        p = (beat / (4.0 * phrase_bars)) % 1.0
        arc = math.sin(math.pi * p) ** 0.8
        micro = 0.08 * math.sin(2.0 * math.pi * (beat / 4.0))
        return max(30.0, min(124.0, base + amp * (arc + micro)))
    return curve


def _add_voice_leading_pad(
    part: PartSpec,
    chords: list[tuple[float, float, list[int], int]],
    rearticulate: bool = True,
) -> None:
    """Schedule chords with natural slight note-length overlap for smooth legato joins."""
    for beat, dur, pitches, vel in chords:
        ov = 0.08 if rearticulate else 0.0
        for i, p in enumerate(pitches):
            part.add(beat + i * 0.015, dur + ov, p, vel)


# ---------------------------------------------------------------------------
# CALM 01: Cold Dawn (76 BPM, D minor, 36 bars = 144 beats, ~115 s)
# ---------------------------------------------------------------------------

def build_calm_01() -> dict:
    bpm = 76.0
    total_beats = 36 * 4.0
    tempo = TempoMap([
        (0.0, 74.0),
        (16.0, 76.0),
        (64.0, 77.5),
        (80.0, 75.5),
        (112.0, 77.0),
        (136.0, 73.0),
        (144.0, 69.0),
    ])

    contrabass = PartSpec(
        "contrabass", "sf3", 50, 49, gain=0.85, pan=0.42, width=0.25,
        hp_hz=42, lp_hz=3200, reverb_send=0.35, timing_bias_ms=-15, jitter_ms=9,
        vibrato=0.25, cc11_curve=_phrase_cc11(76, 26, 4.0),
    )
    celli = PartSpec(
        "celli_ens", "sf3", 40, 49, gain=0.92, pan=0.36, width=0.45,
        hp_hz=65, mid_dip_db=-1.5, presence_db=1.0, reverb_send=0.48, timing_bias_ms=-14, jitter_ms=8,
        vibrato=0.35, cc11_curve=_phrase_cc11(74, 32, 4.0),
    )
    violas = PartSpec(
        "violas", "sf3", 30, 49, gain=0.82, pan=0.12, width=0.45,
        hp_hz=95, mid_dip_db=-1.5, reverb_send=0.50, timing_bias_ms=-14, jitter_ms=8,
        vibrato=0.35, cc11_curve=_phrase_cc11(72, 32, 4.0),
    )
    violins1 = PartSpec(
        "violins1", "sf3", 20, 49, gain=0.90, pan=-0.48, width=0.50,
        hp_hz=120, presence_db=1.5, air_db=1.8, reverb_send=0.55, timing_bias_ms=-14, jitter_ms=8,
        vibrato=0.45, cc11_curve=_phrase_cc11(70, 36, 4.0),
    )
    violins2 = PartSpec(
        "violins2", "sf3", 25, 49, gain=0.78, pan=-0.24, width=0.45,
        hp_hz=120, reverb_send=0.55, timing_bias_ms=-14, jitter_ms=8,
        vibrato=0.40, cc11_curve=_phrase_cc11(70, 34, 4.0),
    )
    solo_cello = PartSpec(
        "solo_cello", "sf3", 0, 42, gain=0.88, pan=0.20, width=0.10,
        hp_hz=85, presence_db=2.0, air_db=1.2, reverb_send=0.52, timing_bias_ms=-8, jitter_ms=9,
        vibrato=0.65, pitch_drift_cents=7.0, cc11_curve=_phrase_cc11(84, 32, 2.0),
    )
    piano = PartSpec(
        "piano", "sf3", 8, 0, gain=0.72, pan=-0.16, width=0.20,
        hp_hz=85, air_db=1.5, reverb_send=0.48, timing_bias_ms=0, jitter_ms=10, vel_jitter=6,
    )
    harp = PartSpec(
        "harp", "sf3", 0, 46, gain=0.68, pan=0.32, width=0.15,
        hp_hz=110, air_db=2.0, reverb_send=0.55, timing_bias_ms=2, jitter_ms=9, vel_jitter=5,
    )
    horn = PartSpec(
        "french_horn", "sf3", 0, 60, gain=0.76, pan=-0.22, width=0.25,
        hp_hz=90, lp_hz=6500, mid_dip_db=-1.5, reverb_send=0.55, timing_bias_ms=-12, jitter_ms=8,
        vibrato=0.40, pitch_drift_cents=5.0, cc11_curve=_phrase_cc11(74, 34, 4.0),
    )
    oboe = PartSpec(
        "oboe", "sf3", 0, 68, gain=0.65, pan=-0.10, width=0.10,
        hp_hz=160, presence_db=1.2, reverb_send=0.52, timing_bias_ms=-6, jitter_ms=8,
        vibrato=0.55, pitch_drift_cents=6.0, cc11_curve=_phrase_cc11(82, 28, 2.0),
    )
    timpani = PartSpec(
        "timpani", "sf3", 0, 47, gain=0.65, pan=-0.28, width=0.10,
        hp_hz=45, lp_hz=4500, reverb_send=0.50, timing_bias_ms=0, jitter_ms=8, vel_jitter=5,
    )

    # Harmonic grid: (bar_start, bars, root, bass, mid_voicing, hi_voicing)
    prog = [
        # Sec 0: Intro (bars 0..3)
        (0, 2, "D2", ["D3", "A3", "E4"], ["F4", "A4"]),
        (2, 2, "D2", ["D3", "A3", "F4"], ["E4", "A4"]),
        # Sec 1: Theme A (bars 4..11)
        (4, 2, "D2", ["D3", "A3", "F4"], ["A4", "D5"]),
        (6, 2, "Bb1", ["F3", "Bb3", "D4"], ["A4", "D5"]),
        (8, 2, "G2", ["D3", "G3", "Bb3"], ["F4", "A4"]),
        (10, 1, "A2", ["E3", "A3", "D4"], ["G4", "A4"]),
        (11, 1, "A2", ["E3", "A3", "C#4"], ["E4", "G4"]),
        # Sec 2: Theme B (bars 12..19)
        (12, 2, "F2", ["C3", "F3", "A3"], ["E4", "A4"]),
        (14, 2, "E2", ["C3", "G3", "C4"], ["E4", "G4"]),
        (16, 2, "D2", ["D3", "A3", "F4"], ["C5", "E5"]),
        (18, 2, "Bb1", ["F3", "Bb3", "D4"], ["A4", "D5"]),
        # Sec 3: Bridge (bars 20..27)
        (20, 2, "G2", ["D3", "G3", "Bb3"], ["F4", "Bb4"]),
        (22, 2, "Eb2", ["G3", "Bb3", "Eb4"], ["G4", "Bb4"]),
        (24, 2, "A2", ["E3", "A3", "D4"], ["A4", "D5"]),
        (26, 2, "A2", ["E3", "A3", "C#4"], ["G4", "A4"]),
        # Sec 4: Return & Coda (bars 28..35)
        (28, 2, "D2", ["D3", "A3", "F4"], ["A4", "D5"]),
        (30, 2, "Bb1", ["F3", "Bb3", "D4"], ["A4", "F5"]),
        (32, 1.5, "G2", ["D3", "G3", "Bb3"], ["F4", "Bb4"]),
        (33.5, 0.5, "A2", ["E3", "A3", "C#4"], ["E4", "G4"]),
        (34, 2, "D2", ["D3", "A3", "E4"], ["F4", "A4"]),
    ]

    for b0, nb, r_name, mid_v, hi_v in prog:
        beat = b0 * 4.0
        dur = nb * 4.0
        sec_vel = 58 if b0 < 4 else (74 if b0 < 12 else (86 if b0 < 20 else (76 if b0 < 28 else 82)))
        if b0 >= 34:
            sec_vel = 56
        contrabass.add(beat, dur + 0.12, n(r_name), sec_vel)
        celli.add(beat, dur + 0.12, n(mid_v[0]), sec_vel)
        celli.add(beat, dur + 0.12, n(mid_v[1]), sec_vel - 4)
        violas.add(beat, dur + 0.12, n(mid_v[1]), sec_vel - 2)
        violas.add(beat, dur + 0.12, n(mid_v[2]), sec_vel - 4)
        if b0 >= 12 and b0 < 34:
            violins2.add(beat, dur + 0.12, n(hi_v[0]), sec_vel - 4)
            violins1.add(beat, dur + 0.12, n(hi_v[1]), sec_vel)

    # Sparse atmospheric piano chords & delicate arpeggios across the piece
    piano_bars = [
        (0, ["D3", "A3", "E4", "A4"], 52),
        (2, ["D3", "A3", "F4", "A4"], 54),
        (4, ["D3", "A3", "F4", "E5"], 64),
        (6, ["Bb2", "F3", "D4", "A4"], 62),
        (8, ["G2", "D3", "Bb3", "F4"], 64),
        (10, ["A2", "E3", "D4", "G4"], 66),
        (12, ["F2", "C3", "A3", "E4"], 70),
        (14, ["E2", "C3", "G3", "E4"], 68),
        (16, ["D2", "A2", "F3", "C4"], 72),
        (18, ["Bb1", "F2", "D3", "A3"], 68),
        (28, ["D3", "A3", "F4", "D5"], 68),
        (30, ["Bb2", "F3", "D4", "A4"], 66),
        (34, ["D3", "A3", "E4", "F4"], 52),
    ]
    for bar, notes_list, v in piano_bars:
        b = bar * 4.0
        piano.sustain_pedal_beats.append((b, b + 7.7))
        for i, nm in enumerate(notes_list):
            piano.add(b + i * 0.5, 4.2, n(nm), v - i * 3)
        # Gentle answer notes in second bar
        if bar < 34:
            piano.add(b + 5.5, 2.2, n(notes_list[-1]), v - 10)
            piano.add(b + 6.5, 1.8, n(notes_list[-2]) + 12, v - 14)

    # Solo Cello expressive Theme A (bars 4..12) + counter-phrase at return (bars 28..34)
    cello_melody = [
        # (beat_offset_from_0, dur, note, vel)
        (16.0, 2.5, "D4", 78), (18.5, 1.5, "E4", 74), (20.0, 3.0, "F4", 84), (23.0, 1.0, "E4", 72),
        (24.0, 2.5, "D4", 82), (26.5, 1.5, "C4", 76), (28.0, 4.0, "D4", 80),
        (32.0, 2.0, "G3", 76), (34.0, 1.0, "A3", 78), (35.0, 1.0, "Bb3", 82),
        (36.0, 3.0, "A3", 86), (39.0, 1.0, "G3", 76),
        (40.0, 2.0, "F3", 78), (42.0, 2.0, "E3", 74), (44.0, 3.6, "E3", 72),
        # Return duet (bars 28..34)
        (112.0, 2.5, "F4", 84), (114.5, 1.5, "G4", 80), (116.0, 3.5, "A4", 88), (119.5, 0.5, "G4", 78),
        (120.0, 3.0, "F4", 86), (123.0, 1.0, "E4", 78), (124.0, 4.0, "D4", 82),
        (128.0, 3.0, "Bb3", 76), (131.0, 1.0, "C4", 74), (132.0, 2.0, "C#4", 76), (134.0, 2.0, "A3", 72),
        (136.0, 6.5, "D4", 66),
    ]
    for b, dur, nm, v in cello_melody:
        solo_cello.add(b, dur + 0.08, n(nm), v)

    # French Horn warm answers & Theme B lift (bars 12..19 & 28..33)
    horn_lines = [
        (48.0, 3.0, "A4", 74), (51.0, 1.0, "G4", 70), (52.0, 4.0, "F4", 76),
        (56.0, 2.5, "E4", 72), (58.5, 1.5, "G4", 75), (60.0, 4.0, "E4", 70),
        (64.0, 3.0, "D4", 78), (67.0, 1.0, "E4", 76), (68.0, 4.0, "F4", 82),
        (72.0, 2.5, "A4", 84), (74.5, 1.5, "G4", 78), (76.0, 4.0, "F4", 76),
        (112.0, 4.0, "D4", 74), (116.0, 4.0, "F4", 78),
        (120.0, 4.0, "D4", 76), (124.0, 4.0, "Bb3", 72),
        (128.0, 3.0, "G3", 70), (131.0, 1.0, "A3", 72), (132.0, 4.0, "A3", 70),
    ]
    for b, dur, nm, v in horn_lines:
        horn.add(b, dur + 0.06, n(nm), v)

    # Oboe & Harp in Bridge (bars 20..27)
    oboe_lines = [
        (80.0, 2.0, "Bb4", 74), (82.0, 1.0, "A4", 70), (83.0, 1.0, "G4", 68),
        (84.0, 3.5, "A4", 76), (88.0, 2.0, "G4", 74), (90.0, 2.0, "Bb4", 78),
        (92.0, 3.8, "G4", 72), (96.0, 2.5, "E4", 70), (98.5, 1.5, "F4", 72),
        (100.0, 3.5, "E4", 74), (104.0, 3.0, "D4", 68), (107.0, 1.0, "C#4", 66),
    ]
    for b, dur, nm, v in oboe_lines:
        oboe.add(b, dur + 0.06, n(nm), v)

    harp_bars = [
        (20, ["G3", "Bb3", "D4", "G4", "Bb4", "D5"]),
        (22, ["Eb3", "G3", "Bb3", "Eb4", "G4", "Bb4"]),
        (24, ["A2", "E3", "A3", "D4", "E4", "A4"]),
        (26, ["A2", "E3", "A3", "C#4", "E4", "A4"]),
    ]
    for bar, arp in harp_bars:
        for rep in range(2):
            b0 = (bar + rep) * 4.0
            for idx, nm in enumerate(arp):
                harp.add(b0 + idx * 0.5, 2.2, n(nm), 62 + idx * 2)

    # Gentle timpani punctuation on section transitions
    for bar, pitch, vel in [
        (4, "D2", 62), (12, "F2", 68), (16, "D2", 72), (20, "G2", 66),
        (24, "A2", 68), (28, "D2", 74), (34, "D2", 52),
    ]:
        timpani.add(bar * 4.0, 2.8, n(pitch), vel)
    # Soft roll into bar 28
    for s in range(8):
        timpani.add(27 * 4.0 + s * 0.5, 0.45, n("A2"), 34 + s * 5)

    return {
        "track_id": "calm_01_cold_dawn",
        "bank_name": "music.calm.01",
        "file": "calm_01_cold_dawn.ogg",
        "bpm": int(bpm),
        "key": "D minor",
        "bars": 36,
        "character": "misty dawn: expressive solo cello, divisi strings, acoustic piano, oboe, harp and distant French horn",
        "tempo": tempo,
        "total_beats": total_beats,
        "parts": [contrabass, celli, violas, violins1, violins2, solo_cello, piano, harp, horn, oboe, timpani],
        "seed": 1101,
        "target_rms": 0.248,
        "hall_rt60": 2.25,
    }


# ---------------------------------------------------------------------------
# CALM 02: Supply Lines (86 BPM, A minor, 42 bars = 168 beats, ~118 s)
# ---------------------------------------------------------------------------

def build_calm_02() -> dict:
    bpm = 86.0
    total_beats = 42 * 4.0
    tempo = TempoMap([
        (0.0, 84.5),
        (16.0, 86.0),
        (80.0, 87.0),
        (112.0, 85.5),
        (152.0, 84.0),
        (168.0, 80.0),
    ])

    pizz_bass = PartSpec(
        "pizz_bass", "sf3", 50, 45, gain=0.88, pan=0.30, width=0.15,
        hp_hz=45, lp_hz=3500, reverb_send=0.35, timing_bias_ms=0, jitter_ms=8, vel_jitter=6,
    )
    pizz_celli = PartSpec(
        "pizz_celli", "sf3", 40, 45, gain=0.92, pan=0.38, width=0.25,
        hp_hz=75, presence_db=1.5, reverb_send=0.45, timing_bias_ms=0, jitter_ms=8, vel_jitter=6,
    )
    pizz_violas = PartSpec(
        "pizz_violas", "sf3", 30, 45, gain=0.82, pan=-0.22, width=0.25,
        hp_hz=110, presence_db=1.2, reverb_send=0.45, timing_bias_ms=2, jitter_ms=8, vel_jitter=6,
    )
    finger_bass = PartSpec(
        "finger_bass", "sf2", 0, 33, gain=0.68, pan=0.0, width=0.0,
        hp_hz=38, lp_hz=2400, sat=0.12, reverb_send=0.15, timing_bias_ms=0, jitter_ms=6, vel_jitter=5,
    )
    strings_leg = PartSpec(
        "strings_legato", "sf3", 0, 49, gain=0.88, pan=-0.10, width=0.55,
        hp_hz=95, mid_dip_db=-1.8, air_db=1.5, reverb_send=0.52, timing_bias_ms=-14, jitter_ms=8,
        vibrato=0.38, cc11_curve=_phrase_cc11(72, 34, 4.0),
    )
    violins_fast = PartSpec(
        "violins_melody", "sf3", 20, 48, gain=0.84, pan=-0.42, width=0.40,
        hp_hz=140, presence_db=1.8, air_db=1.5, reverb_send=0.50, timing_bias_ms=-10, jitter_ms=7,
        vibrato=0.45, cc11_curve=_phrase_cc11(76, 32, 4.0),
    )
    clarinet = PartSpec(
        "clarinet", "sf3", 0, 71, gain=0.72, pan=0.16, width=0.10,
        hp_hz=150, presence_db=1.0, reverb_send=0.48, timing_bias_ms=-5, jitter_ms=8,
        vibrato=0.45, pitch_drift_cents=5.0, cc11_curve=_phrase_cc11(80, 28, 2.0),
    )
    oboe = PartSpec(
        "oboe", "sf3", 0, 68, gain=0.68, pan=-0.16, width=0.10,
        hp_hz=160, presence_db=1.4, reverb_send=0.50, timing_bias_ms=-5, jitter_ms=8,
        vibrato=0.50, pitch_drift_cents=5.0, cc11_curve=_phrase_cc11(82, 26, 2.0),
    )
    harp = PartSpec(
        "harp", "sf3", 0, 46, gain=0.70, pan=0.34, width=0.20,
        hp_hz=100, air_db=2.2, reverb_send=0.52, timing_bias_ms=2, jitter_ms=8, vel_jitter=5,
    )
    piano = PartSpec(
        "piano", "sf3", 0, 0, gain=0.68, pan=-0.18, width=0.20,
        hp_hz=85, mid_dip_db=-1.2, air_db=1.5, reverb_send=0.44, timing_bias_ms=0, jitter_ms=9, vel_jitter=6,
    )
    horn = PartSpec(
        "french_horn", "sf3", 0, 60, gain=0.72, pan=-0.22, width=0.25,
        hp_hz=90, lp_hz=6000, reverb_send=0.52, timing_bias_ms=-10, jitter_ms=8,
        vibrato=0.35, cc11_curve=_phrase_cc11(76, 32, 4.0),
    )
    brush_kit = PartSpec(
        "brush_kit", "sf2", 128, 40, gain=0.55, pan=0.0, width=0.20,
        hp_hz=65, air_db=1.8, sat=0.10, reverb_send=0.22, room_send=0.42,
        timing_bias_ms=0, jitter_ms=7, vel_jitter=6, is_drums=True,
    )

    # Chord progression per 2 bars: Am Fmaj7 Dm9 E7sus4 | Am G6 Fmaj7 E | Fmaj7 G Em7 Am | Dm7 Am/C Bm7b5 E7 ...
    chords_2bar = [
        # Intro (0..3)
        (0, "A1", ["A2", "E3", "B3"], ["C4", "E4"]),
        (2, "A1", ["A2", "E3", "C4"], ["E4", "G4"]),
        # Sec 1 (4..11)
        (4, "A1", ["A2", "E3", "C4"], ["E4", "A4"]),
        (6, "F1", ["F2", "C3", "A3"], ["E4", "A4"]),
        (8, "D2", ["D3", "A3", "E4"], ["F4", "A4"]),
        (10, "E2", ["E3", "A3", "D4"], ["G#4", "B4"]),
        # Sec 2 (12..19)
        (12, "F1", ["F2", "C3", "A3"], ["C4", "E4"]),
        (14, "G1", ["G2", "D3", "B3"], ["D4", "G4"]),
        (16, "E2", ["E3", "B3", "G4"], ["D4", "G4"]),
        (18, "A1", ["A2", "E3", "C4"], ["E4", "A4"]),
        # Sec 3 (20..27)
        (20, "C2", ["C3", "G3", "E4"], ["G4", "B4"]),
        (22, "G1", ["B2", "D3", "G3"], ["D4", "G4"]),
        (24, "D2", ["D3", "A3", "F4"], ["E4", "A4"]),
        (26, "E2", ["E3", "B3", "G#4"], ["D4", "E4"]),
        # Sec 4 (28..37)
        (28, "A1", ["A2", "E3", "C4"], ["E4", "A4"]),
        (30, "F1", ["F2", "C3", "A3"], ["C4", "E4"]),
        (32, "G1", ["G2", "D3", "B3"], ["D4", "G4"]),
        (34, "E2", ["E3", "B3", "G4"], ["D4", "G4"]),
        (36, "D2", ["D3", "A3", "F4"], ["E4", "A4"]),
        # Coda (38..41)
        (38, "E2", ["E3", "A3", "D4"], ["G#4", "B4"]),
        (40, "A1", ["A2", "E3", "B3"], ["C4", "E4"]),
    ]

    for bar0, root_n, mid, hi in chords_2bar:
        b0 = bar0 * 4.0
        # Pizzicato groove every bar (bars 0..39)
        if bar0 < 40:
            for bar_off in range(2):
                bb = b0 + bar_off * 4.0
                # Syncopated supply-convoy pulse: beats 0, 1.5, 2.5, 3.5
                pizz_bass.add(bb + 0.0, 0.8, n(root_n) + 12, 84)
                pizz_bass.add(bb + 2.5, 0.7, n(root_n) + 12, 74)
                pizz_celli.add(bb + 0.0, 0.5, n(mid[0]), 78)
                pizz_celli.add(bb + 1.5, 0.5, n(mid[1]), 72)
                pizz_celli.add(bb + 2.5, 0.5, n(mid[2]), 74)
                pizz_celli.add(bb + 3.5, 0.4, n(mid[1]), 68)
                if bar0 >= 4:
                    for off in [0.5, 1.5, 2.0, 3.0]:
                        pizz_violas.add(bb + off, 0.35, n(hi[int(off) % 2]), 62 if off in (1.5, 3.0) else 54)
        # Sustained pads from bar 4..39
        if 4 <= bar0 < 40:
            v = 66 if bar0 < 12 else (76 if bar0 < 28 else 82)
            for nm in mid:
                strings_leg.add(b0, 8.15, n(nm), v)
        if bar0 >= 12 and bar0 < 40:
            finger_bass.add(b0, 3.8, n(root_n) + 12, 76)
            finger_bass.add(b0 + 4.0, 3.8, n(root_n) + 12, 72)

    # Harp arpeggios across intro & bridge
    for bar0, _, mid, hi in chords_2bar:
        if bar0 in (0, 2, 12, 14, 20, 22, 38, 40):
            arp = [n(mid[0]), n(mid[1]), n(mid[2]), n(hi[0]), n(hi[1]), n(hi[0]), n(mid[2]), n(mid[1])]
            for rep in range(2):
                bb = (bar0 + rep) * 4.0
                for idx, p in enumerate(arp):
                    if bar0 == 40 and rep == 1 and idx > 4:
                        continue
                    harp.add(bb + idx * 0.5, 1.8, p, 64 + (idx % 4) * 3)

    # Clarinet & Oboe call-and-response in Sec 1 & Sec 2
    clar_phrases = [
        (16.0, 1.5, "E4", 78), (17.5, 0.5, "G4", 76), (18.0, 2.0, "A4", 84),
        (20.0, 1.5, "G4", 80), (21.5, 0.5, "E4", 74), (22.0, 1.5, "D4", 72),
        (24.0, 1.5, "C4", 78), (25.5, 0.5, "D4", 76), (26.0, 2.0, "E4", 82),
        (28.0, 1.5, "A3", 74), (29.5, 0.5, "C4", 76), (30.0, 2.0, "D4", 78),
        (32.0, 2.5, "F4", 82), (34.5, 1.5, "E4", 78), (36.0, 3.0, "D4", 76),
        (40.0, 2.0, "B3", 74), (42.0, 2.0, "E4", 78), (44.0, 3.5, "E4", 72),
        # Reply in Sec 3
        (80.0, 1.5, "G4", 80), (81.5, 0.5, "A4", 82), (82.0, 2.0, "B4", 86),
        (84.0, 2.5, "G4", 80), (86.5, 1.5, "D4", 74),
        (88.0, 2.0, "B4", 82), (90.0, 2.0, "A4", 78), (92.0, 3.5, "G4", 76),
    ]
    for b, dur, nm, v in clar_phrases:
        clarinet.add(b, dur + 0.05, n(nm), v)

    oboe_phrases = [
        (48.0, 1.5, "A4", 78), (49.5, 0.5, "B4", 80), (50.0, 2.0, "C5", 84),
        (52.0, 2.0, "B4", 80), (54.0, 2.0, "G4", 76),
        (56.0, 1.5, "G4", 78), (57.5, 0.5, "A4", 80), (58.0, 2.0, "B4", 82),
        (60.0, 3.5, "E4", 76),
        (64.0, 2.0, "G4", 78), (66.0, 2.0, "F#4", 76), (68.0, 3.5, "E4", 78),
        (72.0, 2.0, "C5", 84), (74.0, 2.0, "B4", 80), (76.0, 3.5, "A4", 76),
        # Final thematic turn in Sec 4
        (128.0, 2.0, "B4", 82), (130.0, 2.0, "C5", 86), (132.0, 3.5, "D5", 88),
        (136.0, 2.5, "B4", 80), (138.5, 1.5, "G4", 76), (140.0, 4.0, "E4", 74),
    ]
    for b, dur, nm, v in oboe_phrases:
        oboe.add(b, dur + 0.05, n(nm), v)

    # Violins soaring melodic line in Sec 4 (bars 28..37)
    vln_lines = [
        (112.0, 2.5, "A4", 80), (114.5, 1.5, "B4", 82), (116.0, 3.5, "C5", 88), (119.5, 0.5, "B4", 80),
        (120.0, 3.0, "A4", 84), (123.0, 1.0, "G4", 78), (124.0, 4.0, "F4", 80),
        (128.0, 3.0, "G4", 82), (131.0, 1.0, "A4", 84), (132.0, 4.0, "B4", 86),
        (136.0, 3.0, "E5", 88), (139.0, 1.0, "D5", 82), (140.0, 4.0, "B4", 80),
        (144.0, 3.0, "A4", 78), (147.0, 1.0, "G4", 74), (148.0, 4.0, "F4", 72),
    ]
    for b, dur, nm, v in vln_lines:
        violins_fast.add(b, dur + 0.08, n(nm), v)
        horn.add(b, dur + 0.08, n(nm) - 12, v - 8)

    # Piano syncopated tactical chords in Sec 3 & Sec 4
    for bar in range(20, 38):
        bb = bar * 4.0
        # Look up chord
        match = [c for c in chords_2bar if c[0] <= bar < c[0] + 2][0]
        _, _, mid, hi = match
        piano.sustain_pedal_beats.append((bb, bb + 3.8))
        piano.add_chord(bb + 0.0, 1.4, [n(mid[0]), n(mid[1]), n(hi[0])], 66)
        piano.add_chord(bb + 1.5, 1.2, [n(mid[1]), n(mid[2]), n(hi[1])], 58)
        piano.add_chord(bb + 3.0, 0.9, [n(mid[0]), n(hi[0])], 54)

    # Gentle brush kit tactical groove (bars 2..39)
    for bar in range(2, 39):
        bb = bar * 4.0
        if bar % 4 == 0:
            brush_kit.add(bb, 0.4, 36, 72)
        brush_kit.add(bb + 2.0, 0.3, 37, 58)  # rim/sidestick
        if bar >= 12:
            brush_kit.add(bb + 0.0, 0.4, 36, 78)
            brush_kit.add(bb + 2.5, 0.35, 36, 60)
            for eighth in range(8):
                v = 52 if eighth % 2 == 0 else 38
                brush_kit.add(bb + eighth * 0.5, 0.25, 42, v)
        if bar >= 20:
            brush_kit.add(bb + 1.0, 0.3, 38, 52)
            brush_kit.add(bb + 3.0, 0.3, 38, 56)

    return {
        "track_id": "calm_02_supply_lines",
        "bank_name": "music.calm.02",
        "file": "calm_02_supply_lines.ogg",
        "bpm": int(bpm),
        "key": "A minor",
        "bars": 42,
        "character": "watchful logistics: pizzicato strings, harp, clarinet and oboe call-and-response, soft brush pulse and piano",
        "tempo": tempo,
        "total_beats": total_beats,
        "parts": [pizz_bass, pizz_celli, pizz_violas, finger_bass, strings_leg, violins_fast,
                  clarinet, oboe, harp, piano, horn, brush_kit],
        "seed": 1102,
        "target_rms": 0.250,
        "hall_rt60": 1.95,
    }


# ---------------------------------------------------------------------------
# CALM 03: Iron Horizon (72 BPM, C minor, 36 bars = 144 beats, ~121 s)
# ---------------------------------------------------------------------------

def build_calm_03() -> dict:
    bpm = 72.0
    total_beats = 36 * 4.0
    tempo = TempoMap([
        (0.0, 70.5),
        (16.0, 72.0),
        (48.0, 73.0),
        (80.0, 71.5),
        (112.0, 72.5),
        (136.0, 68.5),
        (144.0, 65.0),
    ])

    basses = PartSpec(
        "contrabass", "sf3", 50, 49, gain=0.80, pan=0.40, width=0.25,
        hp_hz=38, lp_hz=2800, reverb_send=0.35, timing_bias_ms=-15, jitter_ms=8,
        vibrato=0.20, cc11_curve=_phrase_cc11(76, 30, 4.0),
    )
    celli = PartSpec(
        "celli", "sf3", 40, 49, gain=0.90, pan=0.32, width=0.45,
        hp_hz=62, mid_dip_db=-1.5, presence_db=1.0, reverb_send=0.50, timing_bias_ms=-14, jitter_ms=8,
        vibrato=0.40, cc11_curve=_phrase_cc11(74, 34, 4.0),
    )
    tremolo = PartSpec(
        "tremolo_strings", "sf3", 0, 44, gain=0.72, pan=-0.20, width=0.55,
        hp_hz=150, air_db=3.5, reverb_send=0.60, timing_bias_ms=-12, jitter_ms=8,
        cc11_curve=_phrase_cc11(64, 36, 4.0),
    )
    violins = PartSpec(
        "violins_slow", "sf3", 20, 49, gain=0.88, pan=-0.42, width=0.45,
        hp_hz=130, presence_db=2.5, air_db=3.5, reverb_send=0.55, timing_bias_ms=-14, jitter_ms=8,
        vibrato=0.50, cc11_curve=_phrase_cc11(72, 36, 4.0),
    )
    horn = PartSpec(
        "french_horn", "sf3", 0, 60, gain=0.84, pan=-0.20, width=0.25,
        hp_hz=85, lp_hz=6500, mid_dip_db=-1.2, reverb_send=0.58, timing_bias_ms=-10, jitter_ms=8,
        vibrato=0.40, pitch_drift_cents=6.0, cc11_curve=_phrase_cc11(78, 34, 4.0),
    )
    trombone = PartSpec(
        "trombone", "sf3", 0, 57, gain=0.72, pan=0.25, width=0.20,
        hp_hz=75, lp_hz=5500, reverb_send=0.55, timing_bias_ms=-10, jitter_ms=8,
        cc11_curve=_phrase_cc11(70, 32, 4.0),
    )
    bassoon = PartSpec(
        "bassoon", "sf3", 0, 70, gain=0.72, pan=0.14, width=0.10,
        hp_hz=90, presence_db=1.0, reverb_send=0.50, timing_bias_ms=-6, jitter_ms=8,
        vibrato=0.45, cc11_curve=_phrase_cc11(76, 30, 2.0),
    )
    choir = PartSpec(
        "choir_aahs", "sf3", 0, 52, gain=0.62, pan=0.0, width=0.65,
        hp_hz=140, lp_hz=12000, air_db=2.0, reverb_send=0.65, timing_bias_ms=-18, jitter_ms=10,
        cc11_curve=_phrase_cc11(62, 32, 4.0),
    )
    piano = PartSpec(
        "piano", "sf3", 0, 0, gain=0.74, pan=-0.16, width=0.15,
        hp_hz=80, presence_db=1.4, air_db=3.2, reverb_send=0.52, timing_bias_ms=0, jitter_ms=9, vel_jitter=6,
    )
    concert_bd = PartSpec(
        "concert_bd", "sf3", 8, 116, gain=0.70, pan=-0.06, width=0.10,
        hp_hz=32, lp_hz=2200, sat=0.12, reverb_send=0.52, timing_bias_ms=0, jitter_ms=7, vel_jitter=5,
    )
    orch_cym = PartSpec(
        "orch_kit", "sf3", 128, 48, gain=0.68, pan=0.15, width=0.35,
        hp_hz=220, air_db=3.5, reverb_send=0.62, timing_bias_ms=0, jitter_ms=6, is_drums=True,
    )
    brush_cym = PartSpec(
        "brush_cym", "sf2", 128, 40, gain=0.40, pan=0.22, width=0.45,
        hp_hz=1200, air_db=4.5, reverb_send=0.72, room_send=0.25,
        timing_bias_ms=0, jitter_ms=8, vel_jitter=6, is_drums=True,
    )

    prog = [
        # Intro (0..3): dark C minor drone
        (0, 4, "C2", ["C3", "G3", "D4"], None),
        # Sec 1 (4..11): Cm - Abmaj7 - Fm9 - G7sus4
        (4, 2, "C2", ["C3", "G3", "Eb4"], ["G4", "C5"]),
        (6, 2, "Ab1", ["Eb3", "Ab3", "C4"], ["G4", "Eb5"]),
        (8, 2, "F1", ["C3", "F3", "G3"], ["Ab4", "C5"]),
        (10, 2, "G1", ["D3", "G3", "C4"], ["F4", "B4"]),
        # Sec 2 (12..19): Abmaj7 - Bb - Cm9 - G/B
        (12, 2, "Ab1", ["Eb3", "Ab3", "C4"], ["G4", "Eb5"]),
        (14, 2, "Bb1", ["F3", "Bb3", "D4"], ["F4", "D5"]),
        (16, 2, "C2", ["G3", "C4", "D4"], ["Eb4", "G4"]),
        (18, 2, "B1", ["D3", "G3", "D4"], ["G4", "B4"]),
        # Sec 3 (20..27): Fm9 - Cm/Eb - DbMaj7 - G7
        (20, 2, "F1", ["C3", "F3", "G3"], ["Ab4", "C5"]),
        (22, 2, "Eb2", ["G3", "C4", "Eb4"], ["G4", "C5"]),
        (24, 2, "Db2", ["Ab2", "Db3", "F3"], ["C4", "F4"]),
        (26, 2, "G1", ["D3", "G3", "B3"], ["F4", "D5"]),
        # Sec 4 (28..35): Cm - Ab - Fm - G - Cm
        (28, 2, "C2", ["C3", "G3", "Eb4"], ["G4", "C5"]),
        (30, 2, "Ab1", ["Eb3", "Ab3", "C4"], ["Eb4", "C5"]),
        (32, 1, "F1", ["C3", "F3", "Ab3"], ["C4", "F4"]),
        (33, 1, "G1", ["D3", "G3", "B3"], ["D4", "G4"]),
        (34, 2, "C2", ["C3", "G3", "D4"], ["Eb4", "G4"]),
    ]

    for b0, nb, r_n, mid, hi in prog:
        beat = b0 * 4.0
        dur = nb * 4.0
        v = 56 if b0 < 4 else (74 if b0 < 12 else (82 if b0 < 28 else 72))
        if b0 >= 34:
            v = 52
        basses.add(beat, dur + 0.15, n(r_n), v)
        for nm in mid:
            celli.add(beat, dur + 0.15, n(nm), v - 4)
        if b0 >= 4 and hi is not None:
            trem_v = v - 18 if b0 < 12 else v - 14
            for nm in hi:
                tremolo.add(beat, dur + 0.12, n(nm), trem_v)
        if b0 in (12, 16, 20, 24, 28) and hi is not None:
            for nm in hi:
                choir.add(beat, dur + 0.2, n(nm), v - 16)
        if b0 >= 20 and b0 < 34:
            trombone.add(beat, dur + 0.1, n(r_n) + 12, v - 10)
            trombone.add(beat, dur + 0.1, n(mid[1]), v - 14)

    # Sparse crystalline piano bell-tones across intro, section entries & coda
    for bar, notes_p, v in [
        (0, ["G4", "D5", "Eb5"], 58),
        (2, ["G4", "C5", "D5"], 56),
        (4, ["G4", "D5", "G5"], 60),
        (8, ["C5", "Eb5", "G5"], 62),
        (12, ["Ab4", "Eb5", "G5"], 64),
        (16, ["C4", "G4", "D5"], 62),
        (20, ["Ab4", "C5", "F5"], 64),
        (24, ["Ab4", "Db5", "F5"], 60),
        (28, ["G4", "Eb5", "G5"], 62),
        (34, ["G4", "D5", "C5"], 54),
    ]:
        bb = bar * 4.0
        piano.sustain_pedal_beats.append((bb, bb + 7.5))
        for i, nm in enumerate(notes_p):
            piano.add(bb + i * 2.0, 3.0, n(nm), v - i * 4)

    # Solemn French Horn & Bassoon theme (bars 4..12 & 28..34)
    horn_theme = [
        (16.0, 3.0, "G3", 78), (19.0, 1.0, "Bb3", 74), (20.0, 3.0, "C4", 84), (23.0, 1.0, "D4", 80),
        (24.0, 2.5, "Eb4", 86), (26.5, 1.5, "D4", 80), (28.0, 4.0, "C4", 78),
        (32.0, 2.5, "Ab3", 76), (34.5, 1.5, "Bb3", 78), (36.0, 3.5, "G3", 80),
        (40.0, 2.0, "F3", 74), (42.0, 2.0, "G3", 76), (44.0, 3.8, "G3", 72),
        # Return (bars 28..34)
        (112.0, 3.0, "C4", 82), (115.0, 1.0, "D4", 80), (116.0, 3.5, "Eb4", 86), (119.5, 0.5, "D4", 78),
        (120.0, 3.5, "C4", 82), (123.5, 0.5, "Bb3", 76), (124.0, 4.0, "Ab3", 74),
        (128.0, 3.5, "F3", 72), (131.5, 0.5, "G3", 74), (132.0, 4.0, "G3", 70),
    ]
    for b, dur, nm, v in horn_theme:
        horn.add(b, dur + 0.08, n(nm), v)
        if b < 48:
            bassoon.add(b, dur + 0.08, n(nm) - 12 if n(nm) >= 55 else n(nm), v - 10)

    # High Strings lament in Sec 3 (bars 20..27)
    violins_lament = [
        (80.0, 3.0, "Ab4", 80), (83.0, 1.0, "Bb4", 82), (84.0, 3.5, "C5", 88), (87.5, 0.5, "Bb4", 80),
        (88.0, 3.0, "G4", 84), (91.0, 1.0, "Eb4", 76), (92.0, 4.0, "G4", 80),
        (96.0, 3.0, "F4", 82), (99.0, 1.0, "Ab4", 84), (100.0, 4.0, "F4", 78),
        (104.0, 3.0, "D4", 76), (107.0, 1.0, "F4", 78), (108.0, 3.8, "D4", 74),
    ]
    for b, dur, nm, v in violins_lament:
        violins.add(b, dur + 0.1, n(nm), v)

    # Deep Concert Bass Drum heartbeats + distant suspended/ride cymbals + atmospheric brushed air
    for bar in range(0, 35, 2):
        bb = bar * 4.0
        v = 56 if bar < 4 else (68 if bar < 28 else 58)
        concert_bd.add(bb, 1.8, n("C2"), v)
        concert_bd.add(bb + 3.5, 1.2, n("C2"), int(v * 0.65))
    for bar in [4, 8, 12, 16, 20, 24, 28, 32]:
        bb = bar * 4.0
        orch_cym.add(bb, 3.5, 49 if bar in (12, 20, 28) else 51, 56 if bar in (12, 20, 28) else 44)
        orch_cym.add(bb + 4.0, 2.0, 51, 40)
    for bar in range(2, 34):
        bb = bar * 4.0
        brush_cym.add(bb + 0.0, 1.6, 51, 46)
        brush_cym.add(bb + 2.0, 1.6, 42, 40)
        if bar in (4, 12, 20, 28):
            brush_cym.add(bb, 3.0, 49, 56)

    return {
        "track_id": "calm_03_iron_horizon",
        "bank_name": "music.calm.03",
        "file": "calm_03_iron_horizon.ogg",
        "bpm": int(bpm),
        "key": "C minor",
        "bars": 36,
        "character": "grim strategic tension: dark contrabass pedal, noble French horn, bassoon, tremolo strings, choir and heartbeat bass drum",
        "tempo": tempo,
        "total_beats": total_beats,
        "parts": [basses, celli, tremolo, violins, horn, trombone, bassoon, choir, piano, concert_bd, orch_cym, brush_cym],
        "seed": 1103,
        "target_rms": 0.252,
        "hall_rt60": 2.35,
    }


# ---------------------------------------------------------------------------
# CALM 04: Staging Ground (90 BPM, E minor, 44 bars = 176 beats, ~118 s)
# ---------------------------------------------------------------------------

def build_calm_04() -> dict:
    bpm = 90.0
    total_beats = 44 * 4.0
    tempo = TempoMap([
        (0.0, 89.0),
        (16.0, 90.0),
        (112.0, 91.5),
        (156.0, 89.5),
        (176.0, 84.0),
    ])

    violas_motor = PartSpec(
        "violas_fast", "sf3", 30, 48, gain=0.78, pan=0.18, width=0.35,
        hp_hz=120, mid_dip_db=-1.5, presence_db=1.2, air_db=2.5, reverb_send=0.45, timing_bias_ms=-6, jitter_ms=7, vel_jitter=6,
        cc11_curve=_phrase_cc11(72, 28, 4.0),
    )
    celli = PartSpec(
        "celli", "sf3", 40, 49, gain=0.90, pan=0.35, width=0.45,
        hp_hz=65, mid_dip_db=-1.5, reverb_send=0.48, timing_bias_ms=-12, jitter_ms=8,
        vibrato=0.35, cc11_curve=_phrase_cc11(74, 32, 4.0),
    )
    violins = PartSpec(
        "violins", "sf3", 20, 48, gain=0.86, pan=-0.42, width=0.45,
        hp_hz=130, presence_db=1.5, air_db=3.0, reverb_send=0.52, timing_bias_ms=-10, jitter_ms=8,
        vibrato=0.45, cc11_curve=_phrase_cc11(74, 34, 4.0),
    )
    bass = PartSpec(
        "finger_bass", "sf2", 0, 33, gain=0.75, pan=0.0, width=0.0,
        hp_hz=38, lp_hz=2600, sat=0.14, reverb_send=0.15, timing_bias_ms=0, jitter_ms=6, vel_jitter=5,
    )
    horn = PartSpec(
        "french_horn", "sf3", 0, 60, gain=0.82, pan=-0.22, width=0.25,
        hp_hz=85, lp_hz=9500, mid_dip_db=-1.2, reverb_send=0.52, timing_bias_ms=-10, jitter_ms=7,
        vibrato=0.40, pitch_drift_cents=5.0, cc11_curve=_phrase_cc11(78, 32, 4.0),
    )
    trombone = PartSpec(
        "trombone", "sf3", 0, 57, gain=0.70, pan=0.25, width=0.20,
        hp_hz=75, lp_hz=5000, reverb_send=0.50, timing_bias_ms=-10, jitter_ms=7,
        cc11_curve=_phrase_cc11(72, 30, 4.0),
    )
    clarinet = PartSpec(
        "clarinet", "sf3", 0, 71, gain=0.68, pan=-0.12, width=0.10,
        hp_hz=150, presence_db=1.0, reverb_send=0.48, timing_bias_ms=-4, jitter_ms=8,
        vibrato=0.45, cc11_curve=_phrase_cc11(78, 28, 2.0),
    )
    piano = PartSpec(
        "piano", "sf3", 0, 0, gain=0.72, pan=-0.18, width=0.20,
        hp_hz=85, air_db=3.0, reverb_send=0.45, timing_bias_ms=0, jitter_ms=8, vel_jitter=6,
    )
    timpani = PartSpec(
        "timpani", "sf3", 0, 47, gain=0.72, pan=-0.26, width=0.10,
        hp_hz=45, lp_hz=4500, reverb_send=0.48, timing_bias_ms=0, jitter_ms=7, vel_jitter=5,
    )
    marching_snare = PartSpec(
        "marching_snare", "sf3", 128, 56, gain=0.52, pan=0.05, width=0.15,
        hp_hz=180, lp_hz=None, presence_db=2.0, air_db=4.0, reverb_send=0.42, room_send=0.45,
        timing_bias_ms=0, jitter_ms=6, vel_jitter=6, is_drums=True,
    )
    brush_kit = PartSpec(
        "brush_kit", "sf2", 128, 40, gain=0.44, pan=0.14, width=0.25,
        hp_hz=260, air_db=3.2, reverb_send=0.35, room_send=0.35,
        timing_bias_ms=0, jitter_ms=7, vel_jitter=5, is_drums=True,
    )

    chords = [
        # Intro (0..3)
        (0, 4, "E2", ["E3", "B3", "F#4"], ["G4", "B4"]),
        # Sec 1 (4..11): Em - Cmaj7 - Am9 - B7sus4
        (4, 2, "E2", ["E3", "B3", "G4"], ["B4", "E5"]),
        (6, 2, "C2", ["G3", "C4", "E4"], ["B4", "E5"]),
        (8, 2, "A1", ["E3", "A3", "B3"], ["C4", "E4"]),
        (10, 2, "B1", ["F#3", "B3", "E4"], ["A4", "B4"]),
        # Sec 2 (12..19): Gmaj7 - D/F# - Em7 - Bm7 | Cmaj7 - G/B - Am7 - B7
        (12, 2, "G2", ["D3", "G3", "B3"], ["F#4", "B4"]),
        (14, 2, "F#2", ["D3", "A3", "D4"], ["F#4", "A4"]),
        (16, 2, "E2", ["B2", "E3", "G3"], ["D4", "B4"]),
        (18, 2, "B1", ["F#3", "B3", "D#4"], ["A4", "B4"]),
        # Sec 3 (20..27): Cmaj7 - D - Em - Bm - C - Am - F#m7b5 - B7
        (20, 2, "C2", ["G3", "C4", "E4"], ["G4", "B4"]),
        (22, 2, "D2", ["A3", "D4", "F#4"], ["A4", "D5"]),
        (24, 2, "E2", ["B3", "E4", "G4"], ["B4", "E5"]),
        (26, 2, "B1", ["F#3", "B3", "D#4"], ["A4", "D#5"]),
        # Sec 4 (28..39): Em - C - D - Bm - C - Am - B7sus4 - Em
        (28, 2, "E2", ["E3", "B3", "G4"], ["B4", "E5"]),
        (30, 2, "C2", ["G3", "C4", "E4"], ["G4", "C5"]),
        (32, 2, "D2", ["A3", "D4", "F#4"], ["A4", "D5"]),
        (34, 2, "B1", ["F#3", "B3", "D4"], ["A4", "D5"]),
        (36, 2, "A1", ["E3", "A3", "C4"], ["E4", "A4"]),
        (38, 2, "B1", ["F#3", "B3", "D#4"], ["F#4", "B4"]),
        # Coda (40..43)
        (40, 4, "E2", ["E3", "B3", "F#4"], ["G4", "B4"]),
    ]

    for b0, nb, r_n, mid, hi in chords:
        beat = b0 * 4.0
        dur = nb * 4.0
        v = 58 if b0 < 4 else (74 if b0 < 12 else (82 if b0 < 28 else 86))
        if b0 >= 40:
            v = 56
        for nm in mid[:2]:
            celli.add(beat, dur + 0.12, n(nm), v - 4)
        if b0 >= 4 and b0 < 40:
            bass.add(beat, min(4.0, dur) - 0.15, n(r_n), v)
            if nb >= 2:
                bass.add(beat + 4.0, 3.8, n(r_n), v - 6)
        if b0 >= 20 and b0 < 40:
            trombone.add(beat, dur + 0.1, n(r_n) + 12, v - 12)
            trombone.add(beat, dur + 0.1, n(mid[1]), v - 14)

        # Gentle 8th-note viola motor in Sec 0, Sec 1 & Sec 3..4
        if b0 < 12 or (20 <= b0 < 38):
            for bar_off in range(nb):
                bb = (b0 + bar_off) * 4.0
                for eig in range(8):
                    p = n(mid[1]) if eig % 2 == 0 else n(mid[2])
                    ev = 64 if eig % 4 == 0 else (56 if eig % 2 == 0 else 48)
                    violas_motor.add(bb + eig * 0.5, 0.36, p, ev)

    # Soft military snare pulse (restrained, distant) in bars 0..11 and 26..39
    for bar in list(range(0, 11)) + list(range(26, 39)):
        bb = bar * 4.0
        # Classic poised 2-bar military ostinato figure
        marching_snare.add(bb + 0.0, 0.2, 55, 62)
        marching_snare.add(bb + 1.5, 0.15, 55, 44)
        marching_snare.add(bb + 2.0, 0.2, 55, 56)
        marching_snare.add(bb + 3.0, 0.15, 55, 48)
        marching_snare.add(bb + 3.5, 0.12, 50, 42)
        if bar % 2 == 0:
            timpani.add(bb + 0.0, 1.8, n("E2"), 62)
            timpani.add(bb + 2.0, 1.2, n("B1"), 48)

    # Restrained brush/ride pulse & section cymbal taps for poised air
    for bar in range(12, 40):
        bb = bar * 4.0
        for eig in range(8):
            note = 51 if eig in (0, 4) else 42
            v = 50 if eig % 4 == 0 else (42 if eig % 2 == 0 else 36)
            brush_kit.add(bb + eig * 0.5, 0.3, note, v)
    for bar in [4, 12, 20, 28]:
        brush_kit.add(bar * 4.0, 2.5, 51, 56)

    # Noble French Horn theme (bars 4..11 & 28..39)
    horn_mel = [
        (16.0, 2.0, "B3", 78), (18.0, 1.0, "E4", 82), (19.0, 1.0, "F#4", 84),
        (20.0, 3.0, "G4", 88), (23.0, 1.0, "F#4", 80),
        (24.0, 2.5, "E4", 82), (26.5, 1.5, "D4", 76), (28.0, 4.0, "E4", 80),
        (32.0, 2.0, "C4", 78), (34.0, 2.0, "D4", 80), (36.0, 3.5, "E4", 84),
        (40.0, 2.0, "B3", 76), (42.0, 2.0, "D#4", 78), (44.0, 3.5, "B3", 72),
        # Summit (bars 28..39)
        (112.0, 2.0, "E4", 84), (114.0, 1.0, "G4", 86), (115.0, 1.0, "A4", 88),
        (116.0, 3.0, "B4", 92), (119.0, 1.0, "A4", 84),
        (120.0, 3.0, "G4", 86), (123.0, 1.0, "F#4", 80), (124.0, 4.0, "E4", 84),
        (128.0, 3.0, "F#4", 86), (131.0, 1.0, "G4", 84), (132.0, 4.0, "A4", 88),
        (136.0, 3.0, "F#4", 82), (139.0, 1.0, "E4", 78), (140.0, 4.0, "D4", 76),
        (144.0, 3.0, "C4", 78), (147.0, 1.0, "D4", 80), (148.0, 4.0, "E4", 82),
        (152.0, 3.0, "F#4", 80), (155.0, 1.0, "D#4", 76), (156.0, 4.0, "E4", 74),
    ]
    for b, dur, nm, v in horn_mel:
        horn.add(b, dur + 0.08, n(nm), v)
        if b >= 112.0:
            violins.add(b, dur + 0.1, n(nm) + 12 if n(nm) <= 67 else n(nm), v - 4)

    # Clarinet & Piano Sec 2 dialogue (bars 12..27)
    clar_lines = [
        (48.0, 2.0, "B4", 78), (50.0, 2.0, "A4", 74), (52.0, 3.5, "G4", 78),
        (56.0, 2.0, "A4", 80), (58.0, 2.0, "F#4", 76), (60.0, 3.5, "D4", 74),
        (64.0, 2.0, "E4", 76), (66.0, 2.0, "G4", 80), (68.0, 3.5, "B4", 84),
        (72.0, 2.5, "A4", 78), (74.5, 1.5, "G4", 74), (76.0, 3.5, "F#4", 72),
    ]
    for b, dur, nm, v in clar_lines:
        clarinet.add(b, dur + 0.05, n(nm), v)

    for bar in range(12, 28, 2):
        bb = bar * 4.0
        match = [c for c in chords if c[0] <= bar < c[0] + 2][0]
        _, _, r_n, mid, hi = match
        piano.sustain_pedal_beats.append((bb, bb + 7.5))
        arp = [n(r_n) + 12, n(mid[0]), n(mid[1]), n(hi[0]), n(hi[1]), n(hi[0]), n(mid[1]), n(mid[0])]
        for idx, p in enumerate(arp):
            piano.add(bb + idx * 0.75, 2.2, p, 64 + (idx % 3) * 4)

    # Coda piano + timpani tap
    piano.sustain_pedal_beats.append((160.0, 175.0))
    for i, nm in enumerate(["E3", "B3", "F#4", "G4", "B4"]):
        piano.add(160.0 + i * 0.75, 6.0, n(nm), 60 - i * 3)
    timpani.add(160.0, 3.5, n("E2"), 56)

    return {
        "track_id": "calm_04_staging_ground",
        "bank_name": "music.calm.04",
        "file": "calm_04_staging_ground.ogg",
        "bpm": int(bpm),
        "key": "E minor",
        "bars": 44,
        "character": "poised preparation: soft military snare pulse, rhythmic violas, noble French horns, clarinet, piano and violins",
        "tempo": tempo,
        "total_beats": total_beats,
        "parts": [violas_motor, celli, violins, bass, horn, trombone, clarinet, piano, timpani, marching_snare, brush_kit],
        "seed": 1104,
        "target_rms": 0.252,
        "hall_rt60": 2.05,
    }


CALM_BUILDERS = [build_calm_01, build_calm_02, build_calm_03, build_calm_04]
