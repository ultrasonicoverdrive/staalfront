"""Five original, dynamic, human-performed Combat compositions for Staalfront."""

from __future__ import annotations

import math
from engine import PartSpec, TempoMap, n


def _combat_cc11(base: float, amp: float, phrase_bars: float = 4.0) -> callable:
    """Dynamic combat expression curve: forward drive with phrase lifts."""
    def curve(beat: float) -> float:
        p = (beat / (4.0 * phrase_bars)) % 1.0
        arc = 0.55 + 0.45 * math.sin(math.pi * p) ** 0.7
        bar_push = 0.10 * math.sin(2.0 * math.pi * (beat / 4.0))
        return max(45.0, min(126.0, base + amp * (arc + bar_push)))
    return curve


def _add_drum_groove(
    kit: PartSpec,
    bar_start: int,
    bar_end: int,
    style: str = "driving",
    halftime_bars: set[int] | None = None,
) -> None:
    """Human-feeling rock/orchestral drum kit grooves with ghost snares, ride shifts & fills."""
    ht = halftime_bars or set()
    for bar in range(bar_start, bar_end):
        bb = bar * 4.0
        is_fill = (bar % 4 == 3)
        if bar in ht:
            # Heavy halftime stomp: kick on 0, 1.5; snare on 2; sparse ride/hat
            kit.add(bb + 0.0, 0.35, 36, 114)
            kit.add(bb + 1.5, 0.35, 36, 98)
            kit.add(bb + 2.0, 0.35, 38, 118)
            kit.add(bb + 3.5, 0.25, 36, 92)
            for q in range(4):
                kit.add(bb + q * 1.0, 0.25, 51, 78 if q % 2 == 0 else 66)
            if is_fill:
                for i, (off, tom_n, v) in enumerate([(2.75, 48, 86), (3.0, 47, 94), (3.25, 45, 102), (3.5, 43, 108), (3.75, 41, 112)]):
                    kit.add(bb + off, 0.22, tom_n, v)
            continue

        # Standard or intense driving groove
        hat_note = 51 if style == "ride" else 42
        hat_base = 82 if style == "ride" else 74
        # Kick pattern varies subtly every 2nd bar
        kicks = [0.0, 1.5, 2.0] if bar % 2 == 0 else [0.0, 0.75, 2.0, 2.5]
        if style == "sync":
            kicks = [0.0, 1.25, 2.0, 3.25] if bar % 2 == 0 else [0.0, 1.5, 2.25, 3.0]
        for k in kicks:
            kit.add(bb + k, 0.30, 36, 116 if k == 0.0 else 104)

        # Backbeat snare + subtle ghost notes for human pocket
        kit.add(bb + 1.0, 0.30, 38, 114)
        kit.add(bb + 3.0, 0.30, 38, 118 if not is_fill else 110)
        if bar % 2 == 1:
            kit.add(bb + 1.75, 0.15, 38, 46)
            kit.add(bb + 2.75, 0.15, 38, 48)

        # Hats / ride 8ths with accented quarter beats and open-hat lift on 3.5
        for eig in range(8):
            off = eig * 0.5
            if is_fill and eig >= 6:
                continue
            if eig == 7 and bar % 2 == 1 and hat_note == 42:
                kit.add(bb + off, 0.35, 46, 78)  # open hat lift
            else:
                v = hat_base + (12 if eig % 2 == 0 else -12)
                kit.add(bb + off, 0.22, hat_note, v)

        # Crash on every 4-bar / 8-bar boundary
        if bar == bar_start or bar % 8 == 0:
            kit.add(bb + 0.0, 2.2, 49 if (bar // 8) % 2 == 0 else 57, 108)

        # Varied fills at end of 4-bar phrases
        if is_fill:
            if bar % 8 == 7:
                for off, note_t, v in [(3.0, 38, 104), (3.25, 48, 102), (3.5, 45, 108), (3.75, 41, 114)]:
                    kit.add(bb + off, 0.22, note_t, v)
            else:
                kit.add(bb + 3.5, 0.2, 38, 96)
                kit.add(bb + 3.75, 0.2, 45, 104)


# ---------------------------------------------------------------------------
# COMBAT 01: Steel Advance (126 BPM, D minor, 62 bars = 248 beats, ~119 s)
# ---------------------------------------------------------------------------

def build_combat_01() -> dict:
    bpm = 126.0
    total_beats = 62 * 4.0
    tempo = TempoMap([
        (0.0, 125.0),
        (32.0, 126.0),
        (128.0, 125.0),
        (168.0, 128.0),
        (236.0, 125.0),
        (248.0, 119.0),
    ])

    strings_fast = PartSpec(
        "strings_ostinato", "sf3", 40, 48, gain=0.88, pan=0.30, width=0.40,
        hp_hz=90, mid_dip_db=-1.5, presence_db=1.8, reverb_send=0.35, timing_bias_ms=-8, jitter_ms=6,
        vel_jitter=6, cc11_curve=_combat_cc11(84, 30, 4.0),
    )
    violins = PartSpec(
        "violins_melody", "sf3", 20, 48, gain=0.92, pan=-0.38, width=0.45,
        hp_hz=140, presence_db=2.2, air_db=1.8, reverb_send=0.45, timing_bias_ms=-10, jitter_ms=7,
        vibrato=0.45, cc11_curve=_combat_cc11(82, 34, 4.0),
    )
    violas = PartSpec(
        "violas", "sf3", 30, 48, gain=0.78, pan=-0.10, width=0.35,
        hp_hz=110, mid_dip_db=-1.5, reverb_send=0.40, timing_bias_ms=-8, jitter_ms=6,
        cc11_curve=_combat_cc11(80, 28, 4.0),
    )
    tremolo = PartSpec(
        "tremolo_strings", "sf3", 0, 44, gain=0.70, pan=0.0, width=0.55,
        hp_hz=160, air_db=1.5, reverb_send=0.52, timing_bias_ms=-10, jitter_ms=8,
        cc11_curve=_combat_cc11(72, 42, 4.0),
    )
    horn = PartSpec(
        "french_horn", "sf3", 0, 60, gain=0.95, pan=-0.22, width=0.25,
        hp_hz=90, lp_hz=7200, mid_dip_db=-1.5, presence_db=1.5, reverb_send=0.45,
        timing_bias_ms=-10, jitter_ms=7, vibrato=0.35, cc11_curve=_combat_cc11(86, 34, 4.0),
    )
    trombone = PartSpec(
        "trombone", "sf3", 0, 57, gain=0.86, pan=0.25, width=0.25,
        hp_hz=75, lp_hz=6200, mid_dip_db=-1.5, presence_db=1.4, reverb_send=0.42,
        timing_bias_ms=-8, jitter_ms=6, cc11_curve=_combat_cc11(86, 32, 4.0),
    )
    trumpet = PartSpec(
        "trumpet", "sf3", 0, 56, gain=0.78, pan=-0.14, width=0.20,
        hp_hz=180, presence_db=1.5, air_db=1.0, reverb_send=0.45,
        timing_bias_ms=-6, jitter_ms=6, vibrato=0.35, cc11_curve=_combat_cc11(84, 34, 4.0),
    )
    tuba = PartSpec(
        "tuba", "sf3", 0, 58, gain=0.84, pan=0.12, width=0.10,
        hp_hz=42, lp_hz=3200, sat=0.10, reverb_send=0.28, timing_bias_ms=-6, jitter_ms=6,
    )
    bass = PartSpec(
        "picked_bass", "sf2", 0, 34, gain=0.88, pan=0.0, width=0.0,
        hp_hz=38, lp_hz=3200, sat=0.24, presence_db=1.5, reverb_send=0.08,
        timing_bias_ms=0, jitter_ms=5, vel_jitter=5,
    )
    timpani = PartSpec(
        "timpani", "sf3", 0, 47, gain=0.92, pan=-0.26, width=0.15,
        hp_hz=42, lp_hz=4800, sat=0.14, reverb_send=0.42, timing_bias_ms=0, jitter_ms=6, vel_jitter=5,
    )
    taiko = PartSpec(
        "taiko", "sf3", 0, 116, gain=0.82, pan=0.18, width=0.15,
        hp_hz=38, lp_hz=3800, sat=0.22, reverb_send=0.35, room_send=0.35,
        timing_bias_ms=0, jitter_ms=6, vel_jitter=5,
    )
    power_kit = PartSpec(
        "power_kit", "sf2", 128, 16, gain=0.94, pan=0.0, width=0.25,
        hp_hz=38, presence_db=1.8, air_db=0.8, sat=0.28, reverb_send=0.16, room_send=0.44,
        timing_bias_ms=0, jitter_ms=5, vel_jitter=6, is_drums=True,
    )
    marching_snare = PartSpec(
        "marching_snare", "sf3", 128, 56, gain=0.62, pan=0.04, width=0.20,
        hp_hz=160, air_db=1.5, sat=0.18, reverb_send=0.32, room_send=0.48,
        timing_bias_ms=0, jitter_ms=5, vel_jitter=5, is_drums=True,
    )
    orch_cym = PartSpec(
        "orch_kit", "sf3", 128, 48, gain=0.72, pan=0.0, width=0.35,
        hp_hz=40, air_db=1.8, reverb_send=0.48, timing_bias_ms=0, jitter_ms=5, is_drums=True,
    )

    # Chord roots per bar: Phrase A: Dm Dm Bb C | Phrase B: Dm Gm Bb A
    def chord_at(bar: int) -> tuple[str, list[str]]:
        if 32 <= bar < 42:
            table = [
                ("Bb1", ["F3", "Bb3", "D4"]), ("Bb1", ["F3", "Bb3", "D4"]),
                ("G1", ["D3", "G3", "Bb3"]), ("G1", ["D3", "G3", "Bb3"]),
                ("A1", ["E3", "A3", "C#4"]), ("A1", ["E3", "A3", "D4"]),
                ("Bb1", ["F3", "Bb3", "D4"]), ("C2", ["G3", "C4", "E4"]),
                ("A1", ["E3", "A3", "C#4"]), ("A1", ["E3", "A3", "C#4"]),
            ]
            return table[bar - 32]
        sec = bar // 4
        if sec % 2 == 1 or sec in (6, 12, 13):
            roots = [("D2", ["D3", "F3", "A3"]), ("G1", ["D3", "G3", "Bb3"]),
                     ("Bb1", ["F3", "Bb3", "D4"]), ("A1", ["E3", "A3", "C#4"])]
        else:
            roots = [("D2", ["D3", "F3", "A3"]), ("D2", ["D3", "F3", "A3"]),
                     ("Bb1", ["F3", "Bb3", "D4"]), ("C2", ["G3", "C4", "E4"])]
        return roots[bar % 4]

    # Ostinato + Bass + Tuba + Percussion across bars
    for bar in range(62):
        bb = bar * 4.0
        r_n, tri = chord_at(bar)
        breakdown = (32 <= bar < 42)
        outro = (bar >= 58)

        # Driving celli/violas ostinato (skip only quietest intro first 2 bars & breakdown)
        if not breakdown and not outro:
            # 3+3+2 rhythmic accent pattern in 8th notes!
            pat = [(0.0, 0, 96), (0.5, 0, 74), (1.0, 1, 82), (1.5, 0, 94),
                   (2.0, 0, 76), (2.5, 2, 84), (3.0, 0, 92), (3.5, 1, 78)]
            for off, ti, vel in pat:
                v_boost = 10 if bar >= 42 else 0
                strings_fast.add(bb + off, 0.34, n(tri[ti]), vel + v_boost)
                if bar >= 8:
                    violas.add(bb + off, 0.34, n(tri[(ti + 1) % 3]), vel - 8 + v_boost)

        # Picked bass + Tuba
        if not breakdown and not outro and bar >= 4:
            for off, vel, up in [(0.0, 108, 0), (0.75, 86, 0), (1.5, 96, 12), (2.0, 102, 0), (3.0, 96, 7), (3.5, 92, 0)]:
                bass.add(bb + off, 0.45, n(r_n) + up, vel)
            if bar >= 8:
                tuba.add(bb + 0.0, 1.4, n(r_n), 96)
                tuba.add(bb + 2.0, 1.4, n(r_n), 90)
        elif breakdown:
            bass.add(bb + 0.0, 3.8, n(r_n), 78)
            for nm in tri:
                tremolo.add(bb + 0.0, 3.9, n(nm) + 12, 72 + (bar - 32) * 3)

        # Timpani & Taiko accents
        if not breakdown and not outro:
            timpani.add(bb + 0.0, 1.4, n(r_n) + (12 if n(r_n) < 33 else 0), 96 if bar >= 8 else 78)
            if bar >= 16:
                timpani.add(bb + 2.5, 0.9, n(r_n) + (12 if n(r_n) < 33 else 0), 84)
                taiko.add(bb + 0.0, 0.8, 45, 94)
                taiko.add(bb + 1.5, 0.6, 45, 80)
                taiko.add(bb + 3.0, 0.6, 48, 86)
        elif breakdown:
            if bar < 38 and bar % 2 == 0:
                timpani.add(bb + 0.0, 2.2, n(r_n) + 12, 74)
                taiko.add(bb + 0.0, 1.5, 45, 84)

    # Breakdown build: marching snare & timpani crescendo (bars 36..41)
    for bar in range(36, 42):
        bb = bar * 4.0
        lvl = 48 + (bar - 36) * 11
        steps = 8 if bar < 40 else 16
        for s in range(steps):
            off = s * (4.0 / steps)
            acc = 12 if s % 4 == 0 else 0
            marching_snare.add(bb + off, 0.14, 55, min(124, lvl + acc + s))
            if bar >= 40:
                timpani.add(bb + off, 0.25, n("A2"), min(122, 60 + s * 4))
    orch_cym.add(42 * 4.0, 3.8, 49, 118)
    orch_cym.add(42 * 4.0, 2.0, 36, 118)

    # Intro drum build (bars 0..7) + full drum kit grooves (bars 8..31 & 42..57)
    for bar in range(0, 8):
        bb = bar * 4.0
        power_kit.add(bb + 0.0, 0.3, 36, 84 + bar * 3)
        power_kit.add(bb + 2.0, 0.3, 36, 78 + bar * 3)
        if bar >= 4:
            power_kit.add(bb + 1.0, 0.25, 38, 76 + bar * 4)
            power_kit.add(bb + 3.0, 0.25, 38, 82 + bar * 4)
        for eig in range(8):
            power_kit.add(bb + eig * 0.5, 0.2, 42, 54 + bar * 4)
    _add_drum_groove(power_kit, 8, 24, style="driving")
    _add_drum_groove(power_kit, 24, 32, style="ride")
    _add_drum_groove(power_kit, 42, 58, style="ride")

    # Main Brass Theme (bars 8..23) & Heroic Climax (bars 42..57)
    brass_a = [
        (0.0, 1.5, "D4", 94), (1.5, 1.5, "F4", 98), (3.0, 1.0, "G4", 92),
        (4.0, 2.5, "A4", 104), (6.5, 1.5, "G4", 94),
        (8.0, 2.0, "Bb4", 106), (10.0, 2.0, "A4", 100), (12.0, 3.5, "G4", 98),
        (16.0, 1.5, "D4", 96), (17.5, 1.5, "F4", 100), (19.0, 1.0, "A4", 102),
        (20.0, 2.5, "G4", 100), (22.5, 1.5, "E4", 92),
        (24.0, 2.0, "F4", 102), (26.0, 2.0, "E4", 96), (28.0, 3.6, "E4", 92),
    ]
    for start_bar, boost in [(8, 0), (16, 4), (42, 10), (50, 12)]:
        b0 = start_bar * 4.0
        for off, dur, nm, v in brass_a:
            p = n(nm)
            horn.add(b0 + off, dur + 0.05, p, min(124, v + boost))
            trombone.add(b0 + off, dur + 0.05, p - 12, min(122, v - 4 + boost))
            if start_bar >= 42:
                trumpet.add(b0 + off, dur + 0.05, p + 12 if p <= 67 else p, min(122, v + boost))
                violins.add(b0 + off, dur + 0.08, p + 12, min(122, v + boost))

    # Escalation Strings + Trumpet counterpoint (bars 24..31)
    esc = [
        (96.0, 2.0, "D5", 98), (98.0, 1.0, "E5", 94), (99.0, 1.0, "F5", 100),
        (100.0, 3.0, "A5", 106), (103.0, 1.0, "G5", 96),
        (104.0, 2.0, "Bb5", 108), (106.0, 2.0, "A5", 100), (108.0, 3.5, "G5", 98),
        (112.0, 2.0, "F5", 100), (114.0, 1.0, "G5", 96), (115.0, 1.0, "A5", 104),
        (116.0, 2.5, "G5", 102), (118.5, 1.5, "F5", 94),
        (120.0, 2.0, "E5", 98), (122.0, 2.0, "D5", 94), (124.0, 3.6, "C#5", 92),
    ]
    for b, dur, nm, v in esc:
        violins.add(b, dur + 0.06, n(nm), v)
        trumpet.add(b, dur + 0.04, n(nm) - 12, v - 6)

    # Outro cadence (bars 58..61)
    for bar, r_n, tri in [(58, "Bb1", ["F3", "Bb3", "D4"]), (59, "A1", ["E3", "A3", "C#4"]), (60, "D2", ["D3", "F3", "A3"])]:
        bb = bar * 4.0
        dur = 7.2 if bar == 60 else 3.8
        tuba.add(bb, dur, n(r_n), 96 if bar == 60 else 88)
        bass.add(bb, dur, n(r_n), 96 if bar == 60 else 88)
        timpani.add(bb, 3.0, n(r_n) + (12 if n(r_n) < 33 else 0), 106 if bar == 60 else 92)
        for nm in tri:
            horn.add(bb, dur, n(nm) + 12, 92 if bar == 60 else 86)
            trombone.add(bb, dur, n(nm), 88 if bar == 60 else 82)
            violins.add(bb, dur, n(nm) + 24, 88 if bar == 60 else 82)
    orch_cym.add(60 * 4.0, 3.8, 49, 108)

    return {
        "track_id": "combat_01_steel_advance",
        "bank_name": "music.combat.01",
        "file": "combat_01_steel_advance.ogg",
        "bpm": int(bpm),
        "key": "D minor",
        "bars": 62,
        "character": "armored assault: driving string ostinato, harmonized French horns and trombones, live power kit, picked bass, timpani and taiko",
        "tempo": tempo,
        "total_beats": total_beats,
        "parts": [strings_fast, violins, violas, tremolo, horn, trombone, trumpet, tuba, bass,
                  timpani, taiko, power_kit, marching_snare, orch_cym],
        "seed": 2101,
        "target_rms": 0.2795,
        "hall_rt60": 1.45,
    }


# ---------------------------------------------------------------------------
# COMBAT 02: Breakthrough (134 BPM, E minor, 66 bars = 264 beats, ~119 s)
# ---------------------------------------------------------------------------

def build_combat_02() -> dict:
    bpm = 134.0
    total_beats = 66 * 4.0
    tempo = TempoMap([
        (0.0, 133.0),
        (32.0, 134.0),
        (136.0, 132.0),
        (176.0, 136.0),
        (252.0, 134.0),
        (264.0, 128.0),
    ])

    bass_pick = PartSpec(
        "picked_bass", "sf2", 0, 34, gain=0.90, pan=0.0, width=0.0,
        hp_hz=36, lp_hz=3400, sat=0.35, presence_db=1.8, reverb_send=0.08,
        timing_bias_ms=0, jitter_ms=5, vel_jitter=5,
    )
    bass_syn = PartSpec(
        "synth_bass", "sf2", 0, 38, gain=0.58, pan=0.0, width=0.15,
        hp_hz=38, lp_hz=2000, sat=0.25, reverb_send=0.10,
        timing_bias_ms=0, jitter_ms=4, vel_jitter=4,
    )
    gtr_l = PartSpec(
        "dist_gtr_l", "sf2", 0, 30, gain=0.58, pan=-0.58, width=0.10,
        hp_hz=120, lp_hz=5500, mid_dip_db=-2.0, presence_db=1.5, sat=0.22, reverb_send=0.20,
        timing_bias_ms=-3, jitter_ms=6, vel_jitter=6,
    )
    gtr_r = PartSpec(
        "dist_gtr_r", "sf2", 0, 29, gain=0.58, pan=0.58, width=0.10,
        hp_hz=120, lp_hz=5500, mid_dip_db=-2.0, presence_db=1.5, sat=0.25, reverb_send=0.20,
        timing_bias_ms=3, jitter_ms=6, vel_jitter=6,
    )
    celli = PartSpec(
        "celli_fast", "sf3", 40, 48, gain=0.82, pan=0.32, width=0.35,
        hp_hz=90, presence_db=1.5, reverb_send=0.35, timing_bias_ms=-8, jitter_ms=6,
        cc11_curve=_combat_cc11(84, 30, 4.0),
    )
    violins = PartSpec(
        "violins_fast", "sf3", 20, 48, gain=0.88, pan=-0.38, width=0.45,
        hp_hz=140, presence_db=2.2, air_db=1.8, reverb_send=0.45, timing_bias_ms=-10, jitter_ms=6,
        vibrato=0.40, cc11_curve=_combat_cc11(84, 34, 4.0),
    )
    brass_sec = PartSpec(
        "brass_section", "sf3", 0, 61, gain=0.82, pan=0.0, width=0.40,
        hp_hz=100, lp_hz=6800, mid_dip_db=-1.5, presence_db=1.5, reverb_send=0.40,
        timing_bias_ms=-7, jitter_ms=6, cc11_curve=_combat_cc11(86, 32, 4.0),
    )
    horn = PartSpec(
        "french_horn", "sf3", 0, 60, gain=0.84, pan=-0.24, width=0.20,
        hp_hz=90, lp_hz=6200, reverb_send=0.45, timing_bias_ms=-9, jitter_ms=6,
        vibrato=0.35, cc11_curve=_combat_cc11(84, 32, 4.0),
    )
    trombone = PartSpec(
        "trombone", "sf3", 0, 57, gain=0.80, pan=0.24, width=0.20,
        hp_hz=75, lp_hz=5800, reverb_send=0.42, timing_bias_ms=-8, jitter_ms=6,
    )
    choir = PartSpec(
        "choir", "sf3", 0, 52, gain=0.60, pan=0.0, width=0.60,
        hp_hz=150, lp_hz=4800, reverb_send=0.58, timing_bias_ms=-15, jitter_ms=8,
        cc11_curve=_combat_cc11(70, 40, 4.0),
    )
    taiko = PartSpec(
        "taiko", "sf3", 0, 116, gain=0.84, pan=-0.12, width=0.15,
        hp_hz=38, lp_hz=4000, sat=0.22, reverb_send=0.36, room_send=0.32, timing_bias_ms=0, jitter_ms=6,
    )
    kit = PartSpec(
        "power_kit", "sf2", 128, 16, gain=0.96, pan=0.0, width=0.25,
        hp_hz=36, presence_db=2.0, air_db=0.8, sat=0.30, reverb_send=0.15, room_send=0.44,
        timing_bias_ms=0, jitter_ms=5, vel_jitter=6, is_drums=True,
    )

    # Chord progression in E minor: Em C D Bm | Em G C B7 (Bridge: C Am F#m7b5 B7)
    def chord_at(bar: int) -> tuple[str, list[str]]:
        if 34 <= bar < 44:
            t = [("C2", ["C3", "E3", "G3"]), ("C2", ["C3", "E3", "G3"]),
                 ("A1", ["A2", "C3", "E3"]), ("A1", ["A2", "C3", "E3"]),
                 ("F#1", ["F#2", "A2", "C3"]), ("F#1", ["F#2", "A2", "C3"]),
                 ("B1", ["B2", "D#3", "F#3"]), ("B1", ["B2", "D#3", "F#3"]),
                 ("B1", ["B2", "E3", "G3"]), ("B1", ["B2", "D#3", "F#3"])]
            return t[bar - 34]
        sec = bar // 4
        if sec % 2 == 1:
            seq = [("E2", ["E3", "G3", "B3"]), ("G1", ["G2", "B2", "D3"]),
                   ("C2", ["C3", "E3", "G3"]), ("B1", ["B2", "D#3", "F#3"])]
        else:
            seq = [("E2", ["E3", "G3", "B3"]), ("C2", ["C3", "E3", "G3"]),
                   ("D2", ["D3", "F#3", "A3"]), ("B1", ["B2", "D3", "F#3"])]
        return seq[bar % 4]

    for bar in range(66):
        bb = bar * 4.0
        r_n, tri = chord_at(bar)
        bridge = (34 <= bar < 44)
        outro = (bar >= 62)

        # Driving bass + guitars
        if not bridge and not outro:
            # Aggressive syncopated 8th/16th RTS bass riff
            riff = [(0.0, 108, 0), (0.5, 90, 0), (1.0, 96, 0), (1.5, 106, 12),
                    (2.0, 102, 0), (2.5, 88, 0), (3.0, 98, 7), (3.5, 102, 0)]
            for off, vel, up in riff:
                bass_pick.add(bb + off, 0.36, n(r_n) + up, vel)
                if bar >= 8:
                    bass_syn.add(bb + off, 0.32, n(r_n) + up, vel - 12)
            # Guitar chugs & power chords
            if bar >= 8:
                for off, dur, vel in [(0.0, 0.65, 104), (1.5, 0.45, 98), (2.0, 0.45, 92), (3.0, 0.65, 102)]:
                    pc = [n(r_n) + 12, n(r_n) + 19, n(r_n) + 24]
                    gtr_l.add_chord(bb + off, dur, pc, vel)
                    gtr_r.add_chord(bb + off, dur, pc, vel)
            # Celli driving 8ths
            for eig in range(8):
                celli.add(bb + eig * 0.5, 0.32, n(tri[eig % 3]), 88 if eig % 2 == 0 else 74)
        elif bridge:
            bass_pick.add(bb + 0.0, 3.8, n(r_n), 88)
            for nm in tri:
                choir.add(bb, 3.9, n(nm) + 12, 76 + (bar - 34) * 2)
                trombone.add(bb, 3.8, n(nm), 78 + (bar - 34) * 2)
            taiko.add(bb + 0.0, 0.9, 45, 96)
            taiko.add(bb + 2.0, 0.9, 45, 88)

        # Sharp offbeat brass punches in sections 2, 3, 6, 7
        if (8 <= bar < 34) or (44 <= bar < 62):
            if bar % 2 == 0:
                for off in [0.0, 1.5, 2.5]:
                    brass_sec.add_chord(bb + off, 0.35, [n(x) + 12 for x in tri], 96)
            else:
                brass_sec.add_chord(bb + 0.0, 0.9, [n(x) + 12 for x in tri], 100)
                brass_sec.add_chord(bb + 2.5, 0.4, [n(x) + 12 for x in tri], 94)

    # Intro drums (0..7), main groove (8..33), halftime bridge (34..43), blitz (44..61)
    for bar in range(0, 8):
        bb = bar * 4.0
        kit.add(bb + 0.0, 0.3, 36, 90 + bar * 3)
        kit.add(bb + 2.0, 0.3, 36, 86 + bar * 3)
        if bar >= 4:
            kit.add(bb + 1.0, 0.25, 38, 86 + bar * 4)
            kit.add(bb + 3.0, 0.25, 38, 92 + bar * 4)
        for eig in range(8):
            kit.add(bb + eig * 0.5, 0.2, 42, 60 + bar * 4)
    _add_drum_groove(kit, 8, 24, style="driving")
    _add_drum_groove(kit, 24, 34, style="ride")
    _add_drum_groove(kit, 34, 44, style="driving", halftime_bars=set(range(34, 44)))
    _add_drum_groove(kit, 44, 62, style="ride")

    # Snare roll in bridge bar 43 into bar 44 blitz
    for s in range(16):
        kit.add(43 * 4.0 + s * 0.25, 0.14, 38, 52 + s * 4)
    kit.add(44 * 4.0, 2.4, 49, 120)

    # Soaring Violin & Horn Counter-melody (bars 16..33 and 44..61)
    mel = [
        (0.0, 2.0, "E5", 98), (2.0, 1.0, "G5", 96), (3.0, 1.0, "F#5", 94),
        (4.0, 2.5, "G5", 104), (6.5, 1.5, "E5", 94),
        (8.0, 2.0, "F#5", 102), (10.0, 2.0, "D5", 96), (12.0, 3.5, "B4", 94),
        (16.0, 2.0, "E5", 100), (18.0, 1.0, "B5", 106), (19.0, 1.0, "A5", 100),
        (20.0, 2.5, "G5", 104), (22.5, 1.5, "F#5", 96),
        (24.0, 2.0, "E5", 102), (26.0, 2.0, "D#5", 98), (28.0, 3.6, "B4", 94),
    ]
    for start_bar, boost in [(16, 0), (24, 4), (44, 8), (52, 10)]:
        b0 = start_bar * 4.0
        for off, dur, nm, v in mel:
            p = n(nm)
            violins.add(b0 + off, dur + 0.06, p, min(124, v + boost))
            horn.add(b0 + off, dur + 0.06, p - 12, min(122, v - 2 + boost))
            if start_bar >= 44:
                trombone.add(b0 + off, dur + 0.05, p - 24, min(120, v - 8 + boost))

    # Outro hit (bars 62..65)
    for bar, r_n, tri in [(62, "C2", ["C3", "E3", "G3"]), (63, "B1", ["B2", "D#3", "F#3"]), (64, "E2", ["E3", "G3", "B3"])]:
        bb = bar * 4.0
        dur = 6.8 if bar == 64 else 3.8
        bass_pick.add(bb, dur, n(r_n), 104 if bar == 64 else 94)
        gtr_l.add_chord(bb, dur, [n(r_n) + 12, n(r_n) + 19, n(r_n) + 24], 106 if bar == 64 else 94)
        gtr_r.add_chord(bb, dur, [n(r_n) + 12, n(r_n) + 19, n(r_n) + 24], 106 if bar == 64 else 94)
        brass_sec.add_chord(bb, dur, [n(x) + 12 for x in tri], 102 if bar == 64 else 92)
        violins.add(bb, dur, n(tri[2]) + 24, 98 if bar == 64 else 88)
        taiko.add(bb, 1.5, 45, 110 if bar == 64 else 96)
    kit.add(64 * 4.0, 2.5, 49, 114)
    kit.add(64 * 4.0, 0.5, 36, 118)

    return {
        "track_id": "combat_02_breakthrough",
        "bank_name": "music.combat.02",
        "file": "combat_02_breakthrough.ogg",
        "bpm": int(bpm),
        "key": "E minor",
        "bars": 66,
        "character": "mechanized breakthrough: gritty distortion guitars, picked and synth bass, live drum kit, staccato brass and soaring violins",
        "tempo": tempo,
        "total_beats": total_beats,
        "parts": [bass_pick, bass_syn, gtr_l, gtr_r, celli, violins, brass_sec, horn, trombone, choir, taiko, kit],
        "seed": 2102,
        "target_rms": 0.2795,
        "hall_rt60": 1.35,
    }


# ---------------------------------------------------------------------------
# COMBAT 03: Siege Line (118 BPM, C minor, 58 bars = 232 beats, ~119 s)
# ---------------------------------------------------------------------------

def build_combat_03() -> dict:
    bpm = 118.0
    total_beats = 58 * 4.0
    tempo = TempoMap([
        (0.0, 117.0),
        (32.0, 118.0),
        (128.0, 116.5),
        (168.0, 119.5),
        (220.0, 117.5),
        (232.0, 112.0),
    ])

    basses = PartSpec(
        "contrabass", "sf3", 50, 48, gain=0.90, pan=0.35, width=0.25,
        hp_hz=38, lp_hz=2800, sat=0.14, reverb_send=0.30, timing_bias_ms=-8, jitter_ms=6,
    )
    celli = PartSpec(
        "celli", "sf3", 40, 48, gain=0.88, pan=0.28, width=0.40,
        hp_hz=70, mid_dip_db=-1.5, presence_db=1.5, reverb_send=0.40, timing_bias_ms=-8, jitter_ms=6,
        cc11_curve=_combat_cc11(84, 30, 4.0),
    )
    violins = PartSpec(
        "violins", "sf3", 20, 48, gain=0.90, pan=-0.38, width=0.45,
        hp_hz=140, presence_db=2.0, air_db=1.8, reverb_send=0.48, timing_bias_ms=-10, jitter_ms=6,
        vibrato=0.45, cc11_curve=_combat_cc11(84, 34, 4.0),
    )
    tremolo = PartSpec(
        "tremolo", "sf3", 0, 44, gain=0.68, pan=0.0, width=0.55,
        hp_hz=150, air_db=1.5, reverb_send=0.55, timing_bias_ms=-10, jitter_ms=7,
        cc11_curve=_combat_cc11(70, 40, 4.0),
    )
    trombone = PartSpec(
        "trombone", "sf3", 0, 57, gain=0.92, pan=0.24, width=0.25,
        hp_hz=70, lp_hz=6000, mid_dip_db=-1.5, presence_db=1.5, reverb_send=0.44,
        timing_bias_ms=-8, jitter_ms=6, cc11_curve=_combat_cc11(88, 32, 4.0),
    )
    horn = PartSpec(
        "french_horn", "sf3", 0, 60, gain=0.92, pan=-0.22, width=0.25,
        hp_hz=85, lp_hz=6400, mid_dip_db=-1.5, reverb_send=0.46,
        timing_bias_ms=-9, jitter_ms=6, vibrato=0.35, cc11_curve=_combat_cc11(86, 34, 4.0),
    )
    trumpet = PartSpec(
        "trumpet", "sf3", 0, 56, gain=0.80, pan=-0.12, width=0.20,
        hp_hz=180, presence_db=1.6, reverb_send=0.46, timing_bias_ms=-6, jitter_ms=6,
        vibrato=0.35, cc11_curve=_combat_cc11(84, 34, 4.0),
    )
    tuba = PartSpec(
        "tuba", "sf3", 0, 58, gain=0.90, pan=0.08, width=0.10,
        hp_hz=38, lp_hz=3000, sat=0.16, reverb_send=0.28, timing_bias_ms=-6, jitter_ms=6,
    )
    choir = PartSpec(
        "choir", "sf3", 0, 52, gain=0.68, pan=0.0, width=0.65,
        hp_hz=140, lp_hz=4800, reverb_send=0.58, timing_bias_ms=-15, jitter_ms=8,
        cc11_curve=_combat_cc11(76, 36, 4.0),
    )
    concert_bd = PartSpec(
        "concert_bd", "sf3", 8, 116, gain=0.95, pan=-0.06, width=0.10,
        hp_hz=32, lp_hz=2600, sat=0.24, reverb_send=0.40, room_send=0.32, timing_bias_ms=0, jitter_ms=5,
    )
    timpani = PartSpec(
        "timpani", "sf3", 0, 47, gain=0.90, pan=-0.25, width=0.15,
        hp_hz=42, lp_hz=4600, sat=0.16, reverb_send=0.42, timing_bias_ms=0, jitter_ms=5,
    )
    march_snare = PartSpec(
        "march_snare", "sf3", 128, 56, gain=0.72, pan=0.04, width=0.22,
        hp_hz=160, presence_db=1.5, air_db=1.8, sat=0.22, reverb_send=0.34, room_send=0.46,
        timing_bias_ms=0, jitter_ms=5, vel_jitter=5, is_drums=True,
    )
    orch_kit = PartSpec(
        "orch_kit", "sf2", 128, 48, gain=0.78, pan=0.0, width=0.35,
        hp_hz=40, air_db=1.8, sat=0.18, reverb_send=0.46, room_send=0.30,
        timing_bias_ms=0, jitter_ms=5, is_drums=True,
    )

    def chord_at(bar: int) -> tuple[str, list[str]]:
        if 32 <= bar < 42:
            t = [("Ab1", ["Eb3", "Ab3", "C4"]), ("Ab1", ["Eb3", "Ab3", "C4"]),
                 ("F1", ["C3", "F3", "Ab3"]), ("F1", ["C3", "F3", "Ab3"]),
                 ("Bb1", ["F3", "Bb3", "D4"]), ("Bb1", ["F3", "Bb3", "D4"]),
                 ("C2", ["G3", "C4", "F4"]), ("C2", ["G3", "C4", "Eb4"]),
                 ("G1", ["D3", "G3", "B3"]), ("G1", ["D3", "G3", "B3"])]
            return t[bar - 32]
        sec = bar // 4
        if sec % 2 == 1:
            seq = [("C2", ["C3", "Eb3", "G3"]), ("Eb2", ["G3", "Bb3", "Eb4"]),
                   ("Bb1", ["F3", "Bb3", "D4"]), ("G1", ["D3", "G3", "B3"])]
        else:
            seq = [("C2", ["C3", "Eb3", "G3"]), ("Ab1", ["Eb3", "Ab3", "C4"]),
                   ("F1", ["C3", "F3", "Ab3"]), ("G1", ["D3", "G3", "B3"])]
        return seq[bar % 4]

    for bar in range(58):
        bb = bar * 4.0
        r_n, tri = chord_at(bar)
        calm_eye = (32 <= bar < 42)
        outro = (bar >= 54)

        if not calm_eye and not outro:
            # Heavy march pulse: Concert BD + Timpani + Basses + Tuba
            concert_bd.add(bb + 0.0, 1.2, n("C2"), 116 if bar >= 8 else 96)
            concert_bd.add(bb + 2.0, 1.0, n("C2"), 102 if bar >= 8 else 86)
            if bar % 2 == 1:
                concert_bd.add(bb + 3.5, 0.5, n("C2"), 96)
            timpani.add(bb + 0.0, 1.4, n(r_n) + (12 if n(r_n) < 33 else 0), 104)
            timpani.add(bb + 2.5, 0.9, n(r_n) + (12 if n(r_n) < 33 else 0), 86)
            tuba.add(bb + 0.0, 1.6, n(r_n), 104)
            tuba.add(bb + 2.0, 1.6, n(r_n), 96)
            # Marching snare crisp military cadence
            for off, sn_note, vel in [(0.0, 55, 96), (0.5, 50, 70), (0.75, 53, 74),
                                      (1.0, 55, 108), (2.0, 55, 92), (2.5, 50, 74),
                                      (3.0, 55, 112), (3.5, 53, 82), (3.75, 50, 86)]:
                if bar < 4 and off not in (0.0, 1.0, 2.0, 3.0):
                    continue
                march_snare.add(bb + off, 0.16, sn_note, vel)
            # Urgent low strings 8th ostinato
            for eig in range(8):
                basses.add(bb + eig * 0.5, 0.35, n(r_n), 92 if eig % 2 == 0 else 76)
                celli.add(bb + eig * 0.5, 0.35, n(tri[eig % 3]), 90 if eig % 2 == 0 else 78)
            if bar >= 8:
                orch_kit.add(bb + 1.0, 0.4, 38, 96)
                orch_kit.add(bb + 3.0, 0.4, 38, 102)
                if bar % 8 == 0 or bar == 42:
                    orch_kit.add(bb + 0.0, 2.5, 49, 110)
        elif calm_eye:
            for nm in tri:
                tremolo.add(bb, 3.9, n(nm) + 12, 74 + (bar - 32) * 3)
                choir.add(bb, 3.9, n(nm) + 12, 72 + (bar - 32) * 3)
            basses.add(bb, 3.9, n(r_n), 78)
            if bar >= 38:
                for s in range(8):
                    march_snare.add(bb + s * 0.5, 0.14, 55, 52 + (bar - 38) * 14 + s * 3)
                    timpani.add(bb + s * 0.5, 0.35, n("G2"), 56 + (bar - 38) * 12 + s * 3)

        # Choir depth in bars 16..31 & 42..53
        if (16 <= bar < 32) or (42 <= bar < 54):
            for nm in tri:
                choir.add(bb, 3.85, n(nm) + 12, 86)

    # Dark Brass Fanfare Theme (bars 8..23 & 42..53)
    fanfare = [
        (0.0, 2.0, "C4", 104), (2.0, 1.0, "D4", 98), (3.0, 1.0, "Eb4", 106),
        (4.0, 2.5, "C4", 100), (6.5, 1.5, "Ab3", 94),
        (8.0, 2.0, "F3", 96), (10.0, 2.0, "G3", 100), (12.0, 3.6, "G3", 96),
        (16.0, 2.0, "C4", 106), (18.0, 1.0, "Eb4", 108), (19.0, 1.0, "F4", 110),
        (20.0, 2.5, "G4", 112), (22.5, 1.5, "F4", 102),
        (24.0, 2.0, "Eb4", 104), (26.0, 2.0, "D4", 98), (28.0, 3.6, "D4", 94),
    ]
    for sb, boost in [(8, 0), (16, 4), (42, 10)]:
        b0 = sb * 4.0
        for off, dur, nm, v in fanfare:
            p = n(nm)
            horn.add(b0 + off, dur + 0.06, p, min(124, v + boost))
            trombone.add(b0 + off, dur + 0.06, p - 12, min(122, v - 2 + boost))
            if sb >= 42:
                trumpet.add(b0 + off, dur + 0.06, p + 12 if p <= 67 else p, min(122, v + boost))
                violins.add(b0 + off, dur + 0.08, p + 12, min(122, v + boost))

    # Trumpet + Violin call-and-response (bars 24..31 & 50..53)
    barrage = [
        (96.0, 1.5, "G4", 100), (97.5, 0.5, "Ab4", 96), (98.0, 2.0, "C5", 108),
        (100.0, 2.0, "Bb4", 102), (102.0, 2.0, "Ab4", 98),
        (104.0, 1.5, "G4", 100), (105.5, 0.5, "F4", 96), (106.0, 2.0, "Eb4", 102),
        (108.0, 3.6, "D4", 96),
        (112.0, 1.5, "C5", 106), (113.5, 0.5, "D5", 104), (114.0, 2.0, "Eb5", 112),
        (116.0, 2.0, "D5", 104), (118.0, 2.0, "C5", 100),
        (120.0, 2.0, "B4", 104), (122.0, 2.0, "G4", 98), (124.0, 3.6, "G4", 94),
    ]
    for b, dur, nm, v in barrage:
        trumpet.add(b, dur + 0.05, n(nm), v)
        violins.add(b, dur + 0.08, n(nm) + 12, v)
    # Climax upper strings extension (bars 50..53)
    for b, dur, nm, v in [(200.0, 2.0, "Eb5", 108), (202.0, 2.0, "F5", 112), (204.0, 3.5, "G5", 116),
                          (208.0, 2.0, "Ab5", 114), (210.0, 2.0, "G5", 108), (212.0, 3.6, "G5", 104)]:
        violins.add(b, dur + 0.08, n(nm), v)
        trumpet.add(b, dur + 0.05, n(nm) - 12, v - 4)

    # Outro cadence (bars 54..57)
    for bar, r_n, tri in [(54, "Ab1", ["Eb3", "Ab3", "C4"]), (55, "G1", ["D3", "G3", "B3"]), (56, "C2", ["C3", "Eb3", "G3"])]:
        bb = bar * 4.0
        dur = 6.8 if bar == 56 else 3.8
        tuba.add(bb, dur, n(r_n), 102 if bar == 56 else 92)
        basses.add(bb, dur, n(r_n), 98 if bar == 56 else 88)
        concert_bd.add(bb, 2.0, n("C2"), 112 if bar == 56 else 98)
        timpani.add(bb, 2.8, n(r_n) + 12, 108 if bar == 56 else 94)
        for nm in tri:
            horn.add(bb, dur, n(nm) + 12, 98 if bar == 56 else 90)
            trombone.add(bb, dur, n(nm), 96 if bar == 56 else 88)
            violins.add(bb, dur, n(nm) + 24, 94 if bar == 56 else 86)
    orch_kit.add(56 * 4.0, 3.0, 49, 114)

    return {
        "track_id": "combat_03_siege_line",
        "bank_name": "music.combat.03",
        "file": "combat_03_siege_line.ogg",
        "bpm": int(bpm),
        "key": "C minor",
        "bars": 58,
        "character": "artillery siege march: concert bass drum, military marching snare, heavy low brass, choir, urgent strings and timpani",
        "tempo": tempo,
        "total_beats": total_beats,
        "parts": [basses, celli, violins, tremolo, trombone, horn, trumpet, tuba, choir,
                  concert_bd, timpani, march_snare, orch_kit],
        "seed": 2103,
        "target_rms": 0.2795,
        "hall_rt60": 1.60,
    }


# ---------------------------------------------------------------------------
# COMBAT 04: Flank Maneuver (130 BPM, G minor, 64 bars = 256 beats, ~119 s)
# ---------------------------------------------------------------------------

def build_combat_04() -> dict:
    bpm = 130.0
    total_beats = 64 * 4.0
    tempo = TempoMap([
        (0.0, 129.0),
        (32.0, 130.0),
        (136.0, 128.0),
        (176.0, 132.0),
        (244.0, 129.5),
        (256.0, 123.0),
    ])

    bass = PartSpec(
        "finger_bass", "sf2", 0, 33, gain=0.92, pan=0.0, width=0.0,
        hp_hz=36, lp_hz=3200, sat=0.25, presence_db=1.6, reverb_send=0.08,
        timing_bias_ms=0, jitter_ms=5, vel_jitter=5,
    )
    violas = PartSpec(
        "violas_fast", "sf3", 30, 48, gain=0.84, pan=0.22, width=0.35,
        hp_hz=110, mid_dip_db=-1.5, presence_db=1.6, reverb_send=0.36, timing_bias_ms=-7, jitter_ms=6,
        cc11_curve=_combat_cc11(84, 30, 4.0),
    )
    violins1 = PartSpec(
        "violins1", "sf3", 20, 48, gain=0.90, pan=-0.42, width=0.45,
        hp_hz=145, presence_db=2.0, air_db=1.8, reverb_send=0.44, timing_bias_ms=-9, jitter_ms=6,
        vibrato=0.40, cc11_curve=_combat_cc11(84, 34, 4.0),
    )
    pizz = PartSpec(
        "pizz_celli", "sf3", 40, 45, gain=0.78, pan=0.36, width=0.25,
        hp_hz=80, presence_db=1.6, reverb_send=0.34, timing_bias_ms=0, jitter_ms=5,
    )
    trumpet = PartSpec(
        "trumpet", "sf3", 0, 56, gain=0.84, pan=-0.16, width=0.20,
        hp_hz=180, presence_db=1.6, air_db=1.0, reverb_send=0.44, timing_bias_ms=-6, jitter_ms=6,
        vibrato=0.35, cc11_curve=_combat_cc11(86, 32, 4.0),
    )
    horn = PartSpec(
        "french_horn", "sf3", 0, 60, gain=0.88, pan=0.20, width=0.25,
        hp_hz=90, lp_hz=6400, mid_dip_db=-1.5, reverb_send=0.44, timing_bias_ms=-9, jitter_ms=6,
        vibrato=0.35, cc11_curve=_combat_cc11(86, 32, 4.0),
    )
    trombone = PartSpec(
        "trombone", "sf3", 0, 57, gain=0.78, pan=0.28, width=0.20,
        hp_hz=75, lp_hz=5800, reverb_send=0.38, timing_bias_ms=-7, jitter_ms=6,
    )
    bassoon = PartSpec(
        "bassoon", "sf3", 0, 70, gain=0.68, pan=-0.20, width=0.10,
        hp_hz=95, presence_db=1.2, reverb_send=0.38, timing_bias_ms=-5, jitter_ms=6,
    )
    timpani = PartSpec(
        "timpani", "sf3", 0, 47, gain=0.82, pan=-0.26, width=0.12,
        hp_hz=44, lp_hz=4600, sat=0.14, reverb_send=0.38, timing_bias_ms=0, jitter_ms=5,
    )
    kit = PartSpec(
        "power_kit", "sf2", 128, 16, gain=0.96, pan=0.0, width=0.28,
        hp_hz=38, presence_db=1.8, air_db=0.8, sat=0.28, reverb_send=0.15, room_send=0.44,
        timing_bias_ms=0, jitter_ms=5, vel_jitter=6, is_drums=True,
    )

    def chord_at(bar: int) -> tuple[str, list[str]]:
        if 34 <= bar < 44:
            t = [("C2", ["G3", "C4", "Eb4"]), ("C2", ["G3", "C4", "Eb4"]),
                 ("Bb1", ["F3", "Bb3", "D4"]), ("Bb1", ["F3", "Bb3", "D4"]),
                 ("Eb2", ["G3", "Bb3", "Eb4"]), ("Eb2", ["G3", "Bb3", "Eb4"]),
                 ("D2", ["A3", "D4", "F#4"]), ("D2", ["A3", "D4", "F#4"]),
                 ("D2", ["A3", "D4", "F#4"]), ("D2", ["A3", "D4", "F#4"])]
            return t[bar - 34]
        sec = bar // 4
        if sec % 2 == 1:
            seq = [("G1", ["G3", "Bb3", "D4"]), ("F1", ["F3", "A3", "C4"]),
                   ("Eb2", ["G3", "Bb3", "Eb4"]), ("D2", ["F#3", "A3", "D4"])]
        else:
            seq = [("G1", ["G3", "Bb3", "D4"]), ("Eb2", ["G3", "Bb3", "Eb4"]),
                   ("C2", ["G3", "C4", "Eb4"]), ("D2", ["F#3", "A3", "D4"])]
        return seq[bar % 4]

    for bar in range(64):
        bb = bar * 4.0
        r_n, tri = chord_at(bar)
        ambush = (34 <= bar < 44)
        outro = (bar >= 60)

        if not ambush and not outro:
            # Syncopated agile bass groove
            for off, vel, up in [(0.0, 106, 0), (0.75, 92, 0), (1.25, 96, 12),
                                 (2.0, 102, 0), (2.75, 88, 7), (3.25, 98, 12), (3.75, 86, 0)]:
                bass.add(bb + off, 0.34, n(r_n) + up, vel)
            # Agile viola ostinato + pizzicato punctuation
            for eig in range(8):
                p = n(tri[eig % 3])
                violas.add(bb + eig * 0.5, 0.30, p, 90 if eig in (0, 3, 6) else 74)
            for off in [0.0, 1.5, 2.5]:
                pizz.add(bb + off, 0.35, n(r_n) + 12, 86)
            # Staccato trombone punches
            if bar >= 8:
                for off in [0.0, 1.25, 3.0]:
                    trombone.add_chord(bb + off, 0.28, [n(tri[0]), n(tri[2])], 90)
                timpani.add(bb + 0.0, 1.1, n(r_n) + (12 if n(r_n) < 33 else 0), 92)
        elif ambush:
            # Creeping bassoon + pizz + ride-toms ambush
            bass.add(bb + 0.0, 1.8, n(r_n), 82)
            bassoon.add(bb + 0.0, 0.8, n(r_n) + 12, 84)
            bassoon.add(bb + 1.5, 0.8, n(tri[1]), 80)
            bassoon.add(bb + 3.0, 0.8, n(tri[2]), 82)
            for off in [0.0, 1.0, 2.0, 3.0]:
                kit.add(bb + off, 0.3, 51, 74 if off % 2 == 0 else 62)
                if off in (1.5, 2.5):
                    kit.add(bb + off, 0.25, 45, 76)
            if bar >= 40:
                for s in range(8):
                    kit.add(bb + s * 0.5, 0.14, 38, 62 + (bar - 40) * 10 + s * 3)
                    timpani.add(bb + s * 0.5, 0.3, n("D2") + 12, 64 + (bar - 40) * 10)

    # Drums across intro (0..7), main (8..33), encirclement (44..59)
    for bar in range(0, 8):
        bb = bar * 4.0
        kit.add(bb + 0.0, 0.3, 36, 86 + bar * 3)
        kit.add(bb + 2.0, 0.3, 36, 80 + bar * 3)
        if bar >= 4:
            kit.add(bb + 1.0, 0.25, 38, 84 + bar * 4)
            kit.add(bb + 3.0, 0.25, 38, 90 + bar * 4)
        for eig in range(8):
            kit.add(bb + eig * 0.5, 0.2, 42, 58 + bar * 4)
    _add_drum_groove(kit, 8, 24, style="sync")
    _add_drum_groove(kit, 24, 34, style="ride")
    _add_drum_groove(kit, 44, 60, style="ride")
    kit.add(44 * 4.0, 2.2, 49, 118)

    # Agile Trumpet + Horn theme (bars 8..23 & 44..59)
    flank_mel = [
        (0.0, 1.0, "G4", 98), (1.0, 0.5, "A4", 94), (1.5, 1.5, "Bb4", 104), (3.0, 1.0, "D5", 106),
        (4.0, 2.0, "C5", 102), (6.0, 2.0, "Bb4", 96),
        (8.0, 1.5, "G4", 98), (9.5, 0.5, "A4", 94), (10.0, 2.0, "Eb5", 108),
        (12.0, 2.0, "D5", 102), (14.0, 2.0, "A4", 94),
        (16.0, 1.0, "G4", 100), (17.0, 1.0, "Bb4", 102), (18.0, 2.0, "D5", 108),
        (20.0, 1.5, "F5", 110), (21.5, 0.5, "Eb5", 102), (22.0, 2.0, "D5", 104),
        (24.0, 2.0, "C5", 102), (26.0, 2.0, "Bb4", 98), (28.0, 3.6, "A4", 94),
    ]
    for sb, boost in [(8, 0), (16, 4), (44, 8), (52, 10)]:
        b0 = sb * 4.0
        for off, dur, nm, v in flank_mel:
            p = n(nm)
            horn.add(b0 + off, dur + 0.05, p, min(124, v + boost))
            if sb >= 16:
                trumpet.add(b0 + off, dur + 0.05, p, min(122, v - 2 + boost))
            if sb >= 44:
                violins1.add(b0 + off, dur + 0.06, p + 12, min(124, v + boost))

    # Pursuit Violin runs (bars 24..33)
    for bar in range(24, 34):
        bb = bar * 4.0
        _, tri = chord_at(bar)
        scale_up = [n(tri[0]) + 12, n(tri[1]) + 12, n(tri[2]) + 12, n(tri[0]) + 24]
        for eig in range(8):
            idx = eig % 4 if eig < 4 else 3 - (eig % 4)
            violins1.add(bb + eig * 0.5, 0.34, scale_up[idx], 96 if eig % 2 == 0 else 84)
        if bar % 2 == 0:
            trumpet.add(bb + 0.0, 2.0, n(tri[2]) + 12, 100)
            horn.add(bb + 2.0, 2.0, n(tri[1]) + 12, 96)

    # Outro (bars 60..63)
    for bar, r_n, tri in [(60, "Eb2", ["G3", "Bb3", "Eb4"]), (61, "D2", ["F#3", "A3", "D4"]), (62, "G1", ["G3", "Bb3", "D4"])]:
        bb = bar * 4.0
        dur = 6.5 if bar == 62 else 3.8
        bass.add(bb, dur, n(r_n), 102 if bar == 62 else 92)
        timpani.add(bb, 2.5, n(r_n) + 12, 104 if bar == 62 else 90)
        horn.add_chord(bb, dur, [n(x) for x in tri], 96 if bar == 62 else 88)
        trumpet.add(bb, dur, n(tri[2]) + 12, 100 if bar == 62 else 90)
        violins1.add(bb, dur, n(tri[2]) + 12, 98 if bar == 62 else 88)
    kit.add(62 * 4.0, 2.5, 49, 114)
    kit.add(62 * 4.0, 0.5, 36, 116)

    return {
        "track_id": "combat_04_flank_maneuver",
        "bank_name": "music.combat.04",
        "file": "combat_04_flank_maneuver.ogg",
        "bpm": int(bpm),
        "key": "G minor",
        "bars": 64,
        "character": "agile tactical skirmish: syncopated fingered bass, crisp drum groove, brisk violas, heroic horn/trumpet lines and violin runs",
        "tempo": tempo,
        "total_beats": total_beats,
        "parts": [bass, violas, violins1, pizz, trumpet, horn, trombone, bassoon, timpani, kit],
        "seed": 2104,
        "target_rms": 0.2795,
        "hall_rt60": 1.38,
    }


# ---------------------------------------------------------------------------
# COMBAT 05: Iron Front (122 BPM, A minor, 60 bars = 240 beats, ~119 s)
# ---------------------------------------------------------------------------

def build_combat_05() -> dict:
    bpm = 122.0
    total_beats = 60 * 4.0
    tempo = TempoMap([
        (0.0, 121.0),
        (32.0, 122.0),
        (128.0, 120.5),
        (168.0, 124.5),
        (228.0, 122.0),
        (240.0, 115.0),
    ])

    celli = PartSpec(
        "celli", "sf3", 40, 48, gain=0.90, pan=0.30, width=0.40,
        hp_hz=72, mid_dip_db=-1.5, presence_db=1.5, reverb_send=0.42, timing_bias_ms=-8, jitter_ms=6,
        cc11_curve=_combat_cc11(86, 30, 4.0),
    )
    violins1 = PartSpec(
        "violins1", "sf3", 20, 48, gain=0.94, pan=-0.42, width=0.45,
        hp_hz=140, presence_db=2.2, air_db=1.8, reverb_send=0.48, timing_bias_ms=-10, jitter_ms=6,
        vibrato=0.48, cc11_curve=_combat_cc11(84, 34, 4.0),
    )
    violins2 = PartSpec(
        "violins2", "sf3", 25, 48, gain=0.80, pan=-0.20, width=0.40,
        hp_hz=135, reverb_send=0.46, timing_bias_ms=-10, jitter_ms=6,
        vibrato=0.40, cc11_curve=_combat_cc11(82, 32, 4.0),
    )
    horn = PartSpec(
        "french_horn", "sf3", 0, 60, gain=0.94, pan=-0.20, width=0.25,
        hp_hz=88, lp_hz=6600, mid_dip_db=-1.5, presence_db=1.4, reverb_send=0.48,
        timing_bias_ms=-10, jitter_ms=6, vibrato=0.40, cc11_curve=_combat_cc11(88, 32, 4.0),
    )
    trombone = PartSpec(
        "trombone", "sf3", 0, 57, gain=0.88, pan=0.26, width=0.25,
        hp_hz=72, lp_hz=6000, mid_dip_db=-1.5, reverb_send=0.44, timing_bias_ms=-8, jitter_ms=6,
    )
    trumpet = PartSpec(
        "trumpet", "sf3", 0, 56, gain=0.82, pan=-0.12, width=0.20,
        hp_hz=180, presence_db=1.6, air_db=1.0, reverb_send=0.46, timing_bias_ms=-6, jitter_ms=6,
        vibrato=0.38, cc11_curve=_combat_cc11(86, 34, 4.0),
    )
    tuba = PartSpec(
        "tuba", "sf3", 0, 58, gain=0.86, pan=0.10, width=0.10,
        hp_hz=38, lp_hz=3200, sat=0.14, reverb_send=0.28, timing_bias_ms=-6, jitter_ms=6,
    )
    choir = PartSpec(
        "choir", "sf3", 0, 52, gain=0.72, pan=0.0, width=0.65,
        hp_hz=140, lp_hz=5000, reverb_send=0.58, timing_bias_ms=-15, jitter_ms=8,
        cc11_curve=_combat_cc11(76, 38, 4.0),
    )
    bass = PartSpec(
        "finger_bass", "sf2", 0, 33, gain=0.88, pan=0.0, width=0.0,
        hp_hz=36, lp_hz=3000, sat=0.24, reverb_send=0.08, timing_bias_ms=0, jitter_ms=5,
    )
    taiko = PartSpec(
        "taiko", "sf3", 0, 116, gain=0.92, pan=0.12, width=0.18,
        hp_hz=36, lp_hz=4200, sat=0.24, reverb_send=0.40, room_send=0.34, timing_bias_ms=0, jitter_ms=5,
    )
    timpani = PartSpec(
        "timpani", "sf3", 0, 47, gain=0.88, pan=-0.26, width=0.15,
        hp_hz=42, lp_hz=4600, sat=0.16, reverb_send=0.42, timing_bias_ms=0, jitter_ms=5,
    )
    kit = PartSpec(
        "power_kit", "sf2", 128, 16, gain=0.94, pan=0.0, width=0.25,
        hp_hz=36, presence_db=1.8, air_db=0.8, sat=0.28, reverb_send=0.16, room_send=0.44,
        timing_bias_ms=0, jitter_ms=5, vel_jitter=6, is_drums=True,
    )

    def chord_at(bar: int) -> tuple[str, list[str]]:
        if 24 <= bar < 32:
            # Modulating counter-attack through F minor / C minor / E7!
            t = [("F1", ["C3", "F3", "Ab3"]), ("Db2", ["Ab2", "Db3", "F3"]),
                 ("C2", ["G3", "C4", "Eb4"]), ("G1", ["D3", "G3", "B3"]),
                 ("F1", ["C3", "F3", "Ab3"]), ("D2", ["A2", "D3", "F3"]),
                 ("E2", ["B2", "E3", "G#3"]), ("E2", ["B2", "E3", "G#3"])]
            return t[bar - 24]
        if 32 <= bar < 42:
            t = [("A1", ["A2", "E3", "C4"]), ("A1", ["A2", "E3", "C4"]),
                 ("F1", ["F2", "C3", "A3"]), ("F1", ["F2", "C3", "A3"]),
                 ("D2", ["D3", "A3", "F4"]), ("D2", ["D3", "A3", "F4"]),
                 ("E2", ["E3", "B3", "G#4"]), ("E2", ["E3", "B3", "G#4"]),
                 ("E2", ["E3", "A3", "D4"]), ("E2", ["E3", "B3", "G#4"])]
            return t[bar - 32]
        sec = bar // 4
        if sec % 2 == 1:
            seq = [("A1", ["A2", "C3", "E3"]), ("D2", ["A2", "D3", "F3"]),
                   ("F1", ["C3", "F3", "A3"]), ("E2", ["B2", "E3", "G#3"])]
        else:
            seq = [("A1", ["A2", "C3", "E3"]), ("F1", ["C3", "F3", "A3"]),
                   ("C2", ["G3", "C4", "E4"]), ("G1", ["D3", "G3", "B3"])]
        return seq[bar % 4]

    for bar in range(60):
        bb = bar * 4.0
        r_n, tri = chord_at(bar)
        standoff = (32 <= bar < 42)
        outro = (bar >= 56)

        if not standoff and not outro:
            # War drums: Taiko + Timpani + Bass + Celli ostinato
            taiko.add(bb + 0.0, 0.9, 45, 112 if bar >= 8 else 96)
            taiko.add(bb + 1.5, 0.7, 45, 92)
            taiko.add(bb + 2.5, 0.7, 48, 86)
            taiko.add(bb + 3.0, 0.7, 45, 96)
            timpani.add(bb + 0.0, 1.4, n(r_n) + (12 if n(r_n) < 33 else 0), 102)
            if bar >= 8:
                tuba.add(bb + 0.0, 1.8, n(r_n), 98)
                tuba.add(bb + 2.0, 1.8, n(r_n), 92)
            for eig in range(8):
                bass.add(bb + eig * 0.5, 0.36, n(r_n), 102 if eig % 2 == 0 else 82)
                celli.add(bb + eig * 0.5, 0.35, n(tri[eig % 3]), 90 if eig in (0, 3, 6) else 76)
                if bar >= 16:
                    violins2.add(bb + eig * 0.5, 0.34, n(tri[(eig + 1) % 3]) + 12, 84 if eig % 2 == 0 else 72)
        elif standoff:
            bass.add(bb, 3.8, n(r_n), 78)
            for nm in tri:
                choir.add(bb, 3.9, n(nm) + 12, 74 + (bar - 32) * 3)
                trombone.add(bb, 3.8, n(nm), 74 + (bar - 32) * 3)
            if bar >= 38:
                for s in range(8):
                    kit.add(bb + s * 0.5, 0.14, 38, 60 + (bar - 38) * 14 + s * 3)
                    timpani.add(bb + s * 0.5, 0.35, n("E2"), 62 + (bar - 38) * 12)

        if (16 <= bar < 32) or (42 <= bar < 56):
            for nm in tri:
                choir.add(bb, 3.85, n(nm) + 12, 88)

    # Drums across sections
    for bar in range(0, 8):
        bb = bar * 4.0
        kit.add(bb + 0.0, 0.3, 36, 88 + bar * 3)
        kit.add(bb + 2.0, 0.3, 36, 82 + bar * 3)
        if bar >= 4:
            kit.add(bb + 1.0, 0.25, 38, 86 + bar * 4)
            kit.add(bb + 3.0, 0.25, 38, 92 + bar * 4)
    _add_drum_groove(kit, 8, 24, style="driving")
    _add_drum_groove(kit, 24, 32, style="ride")
    _add_drum_groove(kit, 42, 56, style="ride")
    kit.add(42 * 4.0, 2.4, 49, 120)

    # Sweeping Anthem Melody (bars 8..23 & 42..55)
    anthem = [
        (0.0, 2.0, "E4", 102), (2.0, 1.0, "G4", 98), (3.0, 1.0, "A4", 106),
        (4.0, 3.0, "C5", 110), (7.0, 1.0, "B4", 100),
        (8.0, 2.0, "G4", 100), (10.0, 2.0, "E4", 96), (12.0, 3.6, "D4", 94),
        (16.0, 2.0, "E4", 102), (18.0, 1.0, "A4", 106), (19.0, 1.0, "B4", 108),
        (20.0, 3.0, "C5", 112), (23.0, 1.0, "D5", 106),
        (24.0, 2.0, "B4", 104), (26.0, 2.0, "A4", 100), (28.0, 3.6, "G#4", 96),
    ]
    for sb, boost in [(8, 0), (16, 4), (42, 10)]:
        b0 = sb * 4.0
        for off, dur, nm, v in anthem:
            p = n(nm)
            horn.add(b0 + off, dur + 0.06, p, min(124, v + boost))
            violins1.add(b0 + off, dur + 0.08, p + 12, min(124, v + boost))
            trombone.add(b0 + off, dur + 0.06, p - 12, min(120, v - 4 + boost))
            if sb >= 42:
                trumpet.add(b0 + off, dur + 0.05, p + 12 if p <= 69 else p, min(122, v + boost))

    # Chromatic Counter-Attack (bars 24..31) & Climax continuation (bars 50..55)
    mod_theme = [
        (96.0, 2.0, "F4", 102), (98.0, 2.0, "Ab4", 106), (100.0, 3.5, "Db5", 110),
        (104.0, 2.0, "C5", 106), (106.0, 2.0, "Eb5", 110), (108.0, 3.5, "D5", 104),
        (112.0, 2.0, "C5", 106), (114.0, 2.0, "Bb4", 100), (116.0, 3.5, "A4", 102),
        (120.0, 2.0, "G#4", 104), (122.0, 2.0, "B4", 108), (124.0, 3.6, "E5", 112),
    ]
    for b, dur, nm, v in mod_theme:
        trumpet.add(b, dur + 0.05, n(nm), v)
        violins1.add(b, dur + 0.08, n(nm) + 12, v)
        horn.add(b, dur + 0.06, n(nm), v - 4)

    for b, dur, nm, v in [(200.0, 2.0, "E5", 110), (202.0, 2.0, "F5", 112), (204.0, 3.5, "G5", 116),
                          (208.0, 2.0, "A5", 118), (210.0, 2.0, "G5", 110), (212.0, 2.0, "F5", 108),
                          (214.0, 2.0, "E5", 106), (216.0, 3.6, "E5", 104)]:
        violins1.add(b, dur + 0.08, n(nm), v)
        trumpet.add(b, dur + 0.05, n(nm) - 12, v - 4)
        horn.add(b, dur + 0.05, n(nm) - 12, v - 2)

    # Outro (bars 56..59)
    for bar, r_n, tri in [(56, "F1", ["C3", "F3", "A3"]), (57, "E2", ["B2", "E3", "G#3"]), (58, "A1", ["A2", "C3", "E3"])]:
        bb = bar * 4.0
        dur = 6.8 if bar == 58 else 3.8
        tuba.add(bb, dur, n(r_n), 102 if bar == 58 else 92)
        bass.add(bb, dur, n(r_n), 100 if bar == 58 else 90)
        taiko.add(bb, 1.8, 45, 114 if bar == 58 else 98)
        timpani.add(bb, 2.6, n(r_n) + 12, 108 if bar == 58 else 94)
        for nm in tri:
            horn.add(bb, dur, n(nm) + 12, 98 if bar == 58 else 90)
            trombone.add(bb, dur, n(nm), 96 if bar == 58 else 88)
            violins1.add(bb, dur, n(nm) + 24, 96 if bar == 58 else 88)
    kit.add(58 * 4.0, 3.0, 49, 116)
    kit.add(58 * 4.0, 0.5, 36, 118)

    return {
        "track_id": "combat_05_iron_front",
        "bank_name": "music.combat.05",
        "file": "combat_05_iron_front.ogg",
        "bpm": int(bpm),
        "key": "A minor",
        "bars": 60,
        "character": "decisive battle anthem: sweeping violins, bold horns and trumpets, choir, taiko and timpani war drums with chromatic bridge",
        "tempo": tempo,
        "total_beats": total_beats,
        "parts": [celli, violins1, violins2, horn, trombone, trumpet, tuba, choir, bass, taiko, timpani, kit],
        "seed": 2105,
        "target_rms": 0.2795,
        "hall_rt60": 1.55,
    }


COMBAT_BUILDERS = [build_combat_01, build_combat_02, build_combat_03, build_combat_04, build_combat_05]
