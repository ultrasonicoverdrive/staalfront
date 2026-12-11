"""WP12.7-0: render the spoken lines of the F1-M01 briefing with Piper, then encode them as OGG.

Run by hand, offline; CI never runs it. The OGG files are committed in assets/audio/voice/briefing/.

    python -m venv venv && venv/bin/pip install piper-tts==1.8.0     # a tool only, GPL, not shipped
    venv/bin/python tools/motion_comic/render_voices.py <voices folder> <wav work folder> <out folder>

The voices folder holds en_US-joe-medium.onnx(+.json) for Captain Elian and en_GB-cori-high.onnx(+.json) for
Mira, both from https://huggingface.co/rhasspy/piper-voices at commit e9ab671f2a0e50a701b34361136ba3e6a3a9eb0c
(the licences are in assets/LICENSES.md; default synthesis settings). The lines are the briefing's own, word
for word (a test in sf_cutscene compares them with content/briefings/F1-M01.fountain). Each line gets one
file `f1m01_<nn>_<speaker>.ogg` (Vorbis, mono, quality 1) and its length in milliseconds is printed:
the scene's `duration_ms` is that length plus a short tail.
"""
import subprocess
import sys
import wave
from pathlib import Path

from piper import PiperVoice

LINES = [
    ("elian", "The relay went dark at 04:10. By dawn, every unit north of the ridge was operating on stale orders."),
    ("mira", "Operating on nothing, Captain. The garrison has not acknowledged a message since the relay stopped."),
    ("mira", "Scouts report a small hostile camp around the junction. No heavy armour yet."),
    ("elian", "Then we move before they can reinforce it. Establish a base, secure the junction, and keep the relay road open."),
    ("mira", "We have one construction center and five rifles. Power first, then barracks, or we are a camp ourselves."),
    ("elian", "The ore is on the ridge. Get a harvester working before the fight starts, not during it."),
    ("mira", "One thing I cannot explain. The camp sits on a junction that has no value unless someone knew we were coming here."),
    ("elian", "Note it. Take the junction and we will read what they left behind."),
]
VOICE_FILE = {"elian": "en_US-joe-medium.onnx", "mira": "en_GB-cori-high.onnx"}

voices, work, out = (Path(a) for a in sys.argv[1:4])
work.mkdir(parents=True, exist_ok=True)
out.mkdir(parents=True, exist_ok=True)
loaded = {who: PiperVoice.load(str(voices / f)) for who, f in VOICE_FILE.items()}
for i, (who, text) in enumerate(LINES, 1):
    name = f"f1m01_{i:02d}_{who}"
    wav = work / f"{name}.wav"
    with wave.open(str(wav), "wb") as wf:
        loaded[who].synthesize_wav(text, wf)
    ogg = out / f"{name}.ogg"
    subprocess.run(
        ["ffmpeg", "-y", "-loglevel", "error", "-i", str(wav), "-ac", "1", "-c:a", "libvorbis", "-q:a", "1", str(ogg)],
        check=True,
    )
    with wave.open(str(wav), "rb") as r:
        ms = round(1000 * r.getnframes() / r.getframerate())
    print(f"{name}.ogg {ms} ms {ogg.stat().st_size} bytes")
