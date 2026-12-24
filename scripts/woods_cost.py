"""What a wood costs on the GPU, per cure of WP11.20w-1 (docs/rules/foliage_look.md "What a wood costs").

Runs a built `sf_game` over and over on the bench match `assets/bench/m2_wood.ron`, each run with another list of
cures (`--woods`), and prints the shadow pass, the scene pass and the whole frame of each list as a Markdown table.
The runs alternate: every round plays every list once, and every other round plays them backwards, so that a GPU that
warms up or a clock that drifts is spread over all of them.

    python -I scripts/woods_cost.py --game target/release/sf_game --view wood --rounds 4

Views: `wood` (the two pine woods at the start zoom), `bare` (open ground on the same map, the reference a wood is
measured against) and `fight` (the wood with the waves of `m2_wood_fight.ron` beside it). It starts nothing but the
game it is given, one at a time, and needs a screen. The whole map is shown (`--reveal`), and `--seconds` counts from the
first frame, not from the start of the program. A run that drew no model or gave few GPU samples ends the script with an
error: it measured the wrong thing.
"""

import argparse
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
MATCH = "assets/bench/m2_wood.ron"
WAVES = "assets/bench/m2_wood_fight.ron"
CURES = ["levels", "skip", "shadow", "taps", "order"]
# Where the camera looks, metres.
FOCUS = {"wood": "300,72", "fight": "300,72", "bare": "72,132"}
PARTS = ["shadow", "scene", "frame"]
LINE = re.compile(
    r"^summary: GPU (shadow|scene|frame) ms avg ([\d.]+) p99 ([\d.]+) max ([\d.]+) \((\d+) samples\)", re.M
)

MODELS = re.compile(r"^summary: last frame (\d+) models ", re.M)
# The fewest GPU samples a run must give (after the 30 the game skips).
LEAST_SAMPLES = 300


def lists(which):
    """The values of `--woods` to compare: `single` = none, each cure alone, all; `without` = all, all but one."""
    if which == "single":
        return ["none", *CURES, "all"]
    if which == "without":
        return ["all", *(",".join(c for c in CURES if c != left) for left in CURES), "none"]
    return which.split("/")


def order(names, rounds):
    """The runs in the order they are played: every list once a round, every other round backwards."""
    runs = []
    for r in range(rounds):
        runs += names if r % 2 == 0 else list(reversed(names))
    return runs


def command(game, view, woods, seconds, zoom):
    line = [str(game), "--match", MATCH, "--focus", FOCUS[view], "--zoom", str(zoom), "--woods", woods]
    line += ["--resolution", "1920x1080", "--present", "uncapped", "--gpu-times", "--reveal"]
    line += ["--exit-after", str(seconds)]
    if view == "fight":
        line += ["--waves", WAVES]
    return line


def parse(output):
    """`{part: (avg, p99)}` of one run's summary. Refuses a run that did not measure all three, long enough, with models."""
    lines = LINE.findall(output)
    found = {m[0]: (float(m[1]), float(m[2])) for m in lines}
    missing = [p for p in PARTS if p not in found]
    if missing:
        raise ValueError(f"no GPU time of the {', '.join(missing)} in the summary (too short a run, or no timestamps)")
    few = min(int(m[4]) for m in lines)
    if few < LEAST_SAMPLES:
        raise ValueError(f"only {few} GPU samples, at least {LEAST_SAMPLES} are needed: play longer (--seconds)")
    models = MODELS.search(output)
    if not models or int(models[1]) == 0:
        raise ValueError("no model was drawn in the last frame: the view is empty or in the fog")
    return found


def table(results, base):
    """The Markdown table: per list the mean of the runs' averages, the spread between the runs, the difference from
    `base` and the worst p99 of the frame."""
    out = [
        "| cures on | runs | shadow ms | scene ms | frame ms | spread of the frame | frame against "
        f"`{base}` | worst frame p99 |",
        "|---|---|---|---|---|---|---|---|",
    ]

    def mean(runs, part):
        return sum(r[part][0] for r in runs) / len(runs)

    zero = mean(results[base], "frame")
    for name, runs in results.items():
        frames = [r["frame"][0] for r in runs]
        out.append(
            f"| `{name}` | {len(runs)} | "
            + " | ".join(f"{mean(runs, p):.2f}" for p in PARTS)
            + f" | {max(frames) - min(frames):.2f} | {mean(runs, 'frame') - zero:+.2f}"
            + f" | {max(r['frame'][1] for r in runs):.2f} |"
        )
    return "\n".join(out)


def main(argv=None):
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("--game", required=True, help="the built sf_game (release)")
    p.add_argument("--view", choices=sorted(FOCUS), default="wood")
    p.add_argument("--lists", default="single", help="single, without, or lists of cures with / between them")
    p.add_argument("--rounds", type=int, default=4)
    p.add_argument("--seconds", type=float, default=12.0, help="how long one run plays")
    p.add_argument("--zoom", type=float, default=0.30)
    a = p.parse_args(argv)
    names = lists(a.lists)
    results = {n: [] for n in names}
    game = Path(a.game).resolve()
    for woods in order(names, a.rounds):
        line = command(game, a.view, woods, a.seconds, a.zoom)
        run = subprocess.run(line, cwd=ROOT, capture_output=True, text=True, errors="replace", timeout=a.seconds + 120)
        if run.returncode != 0:
            print(run.stdout[-2000:], run.stderr[-2000:], sep="\n", file=sys.stderr)
            return f"sf_game ended with {run.returncode} (--woods {woods})"
        if any(f in run.stderr for f in ("--woods", "--waves", "--reveal")):
            return f"sf_game did not take the flags: {run.stderr[-500:]}"
        try:
            got = parse(run.stdout)
        except ValueError as e:
            return f"--view {a.view} --woods {woods}: {e}"
        results[woods].append(got)
        print(f"{a.view} {woods}: " + ", ".join(f"{p} {got[p][0]:.2f}" for p in PARTS), file=sys.stderr, flush=True)
    print(f"View `{a.view}`, zoom {a.zoom:.2f}, {a.rounds} alternating rounds of {a.seconds:g} s:\n")
    print(table(results, names[0]))
    return 0


if __name__ == "__main__":
    sys.exit(main())
