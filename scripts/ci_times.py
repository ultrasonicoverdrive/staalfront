#!/usr/bin/env python3
"""Read CI job logs: seconds and test counts per step and per test program (WP0.114).

Standard library only: run with `python -I`. A job log is what the GitHub API returns:

    gh api repos/<owner>/<repo>/actions/jobs/<job id>/logs > job.log

    python -I scripts/ci_times.py job.log...
        Per log every step with its seconds, and under it every test program with its seconds,
        passed and ignored tests.
    python -I scripts/ci_times.py --totals job.log...
        One line per system: the summed passed, failed and ignored tests of all the logs. Two runs
        of the same sources that ran the same tests have the same totals, however the jobs are cut.
    python -I scripts/ci_times.py --counts job.log...
        One line per system, build profile and test program with its passed and ignored tests,
        summed over the jobs (a program split over two jobs is one line): compare two runs with diff.
    python -I scripts/ci_times.py --costs RUN job.log...
        The rows of `scripts/test-costs.tsv` (read by `pick_tests.py --budget`), made from the
        logs of the run named RUN. Release-mode steps are left out.

Cargo's `Running ... (target/...)` lines (stderr) and the output of the test programs (stdout) can
swap places in a log, so the n-th `running N tests` line belongs to the n-th `Running` line. The
crate of a program is the only `-p` of the step's command, else the last crate root (`src/lib.rs`,
`src/main.rs`) that ran. In a test
program of several modules (`tests/<program>/main.rs`) a module's seconds are the gaps before its
result lines: the modules add up to the program, but tests run in parallel, so one module's share
is an indication. Exit code 1 when a test program has no result line (it crashed or was cut off).
"""

import argparse
import re
import sys
from collections import OrderedDict
from datetime import datetime, timedelta

ANSI_RE = re.compile(r"\x1b\[[0-9;]*[A-Za-z]")
LINE_RE = re.compile(r"^(\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d)(?:\.(\d+))?Z ?(.*)$")
STEP = "##[group]Run "
STEP_END = "Post job cleanup."
IMAGE_RE = re.compile(r"^Image: (ubuntu|windows)")
RUNNING_RE = re.compile(r"^\s+Running (unittests )?(\S+) \((\S+)\)$")
DOC_RE = re.compile(r"^\s+Doc-tests (\S+)$")
RESULT_RE = re.compile(
    r"^test result: \S+ (\d+) passed; (\d+) failed; (\d+) ignored; .*finished in ([\d.]+)s$"
)
BEGIN_RE = re.compile(r"^running \d+ tests?$")
TEST_RE = re.compile(r"^test (\S+)(?: - should panic)? \.\.\. ")
FINISHED_RE = re.compile(r"^\s+Finished .* in (?:(\d+)m )?([\d.]+)s$")
PACKAGE_RE = re.compile(r"(?:^|\s)(?:-p|--package)[ =](\S+)")


class Program:
    """One run of one test program (or of the doc tests of a crate)."""

    def __init__(self, crate, unit, modular):
        self.crate, self.unit, self.modular = crate, unit, modular
        self.last = None
        self.seconds = None  # None until its result line
        self.passed = self.failed = self.ignored = 0
        self.gaps = OrderedDict()  # module -> seconds

    def result_line(self, name, at):
        if self.modular and "::" in name:
            module = name.split("::", 1)[0]
            self.gaps[module] = self.gaps.get(module, 0.0) + (at - self.last).total_seconds()
            self.last = at

    def units(self):
        """`(unit, seconds)` pairs that add up to the seconds of the program."""
        total = sum(self.gaps.values())
        if not self.gaps:
            return [(self.unit, self.seconds)]
        if total <= 0:
            return [(f"{self.unit}::{m}", self.seconds / len(self.gaps)) for m in self.gaps]
        return [(f"{self.unit}::{m}", self.seconds * s / total) for m, s in self.gaps.items()]


class Step:
    def __init__(self, title, started):
        self.title, self.started, self.ended = title, started, started
        self.command = [title]
        self.programs = []
        self.compile = 0.0

    @property
    def release(self):
        return any(re.search(r"\bcargo test\b.*--release", c) for c in self.command)

    @property
    def seconds(self):
        return (self.ended - self.started).total_seconds()


class Job:
    def __init__(self):
        self.os = None
        self.steps = []


def parse_time(whole, fraction):
    at = datetime.strptime(whole, "%Y-%m-%dT%H:%M:%S")
    return at + timedelta(microseconds=int((fraction or "0")[:6].ljust(6, "0")))


def program_of(line, step, crate):
    """The `Program` a `Running` or `Doc-tests` line starts, or None."""
    m = DOC_RE.match(line)
    if m:
        return Program(m.group(1), "doc", False)
    m = RUNNING_RE.match(line)
    if not m:
        return None
    unit_tests, src, exe = m.group(1), m.group(2).replace("\\", "/"), m.group(3).replace("\\", "/")
    name = re.sub(r"-[0-9a-f]{16}(\.exe)?$", "", exe.rsplit("/", 1)[-1])
    named = {p for c in step.command for p in PACKAGE_RE.findall(c)}
    if len(named) == 1:
        crate = named.pop()
    elif unit_tests and src in ("src/lib.rs", "src/main.rs"):
        crate = name
    if unit_tests:
        unit = "lib" if src == "src/lib.rs" else "examples" if src.startswith("examples/") else "bins"
        return Program(crate, unit, False)
    return Program(crate, name, src.endswith("/main.rs"))


def parse_log(text):
    job = Job()
    step = program = crate = None
    waiting = []  # programs announced by cargo whose output has not begun
    early = []  # programs whose output began before cargo announced them (stderr and stdout swap)
    in_command = False
    for raw in text.lstrip("\ufeff").splitlines():
        m = LINE_RE.match(raw)
        if not m:
            continue
        at = parse_time(m.group(1), m.group(2))
        line = ANSI_RE.sub("", m.group(3)).rstrip()
        image = IMAGE_RE.match(line)
        if image and job.os is None:
            job.os = {"ubuntu": "linux", "windows": "windows"}[image.group(1)]
        if line.startswith(STEP) or line == STEP_END:
            if step:
                step.ended = at
            step = program = None
            waiting, early = [], []
            if line != STEP_END:
                step = Step(line[len(STEP):], at)
                job.steps.append(step)
                in_command = True
            continue
        if step is None:
            continue
        step.ended = at
        if in_command:
            if line == "##[endgroup]":
                in_command = False
            else:
                step.command.append(line)
            continue
        m = FINISHED_RE.match(line)
        if m:
            step.compile += int(m.group(1) or 0) * 60 + float(m.group(2))
            continue
        started = program_of(line, step, crate)
        if started:
            crate = started.crate
            step.programs.append(started)
            if early:
                # Its output came first: take what was counted so far.
                first = early.pop(0)
                started.last, started.seconds = first.last, first.seconds
                started.passed, started.failed, started.ignored = first.passed, first.failed, first.ignored
                started.gaps = first.gaps
                if program is first:
                    program = started
            else:
                waiting.append(started)
            continue
        if BEGIN_RE.match(line) and (waiting or program is None):
            program = waiting.pop(0) if waiting else Program(crate, "?", False)
            if program.unit == "?":
                early.append(program)
            program.last = at
            continue
        if program is None:
            continue
        m = TEST_RE.match(line)
        if m:
            program.result_line(m.group(1), at)
            continue
        m = RESULT_RE.match(line)
        if m:
            program.passed, program.failed, program.ignored = (int(m.group(i)) for i in (1, 2, 3))
            program.seconds = float(m.group(4))
            program = None
    return job


def programs(jobs):
    for job in jobs:
        for step in job.steps:
            for p in step.programs:
                yield job, step, p


def totals(jobs):
    """system -> [passed, failed, ignored]"""
    out = {}
    for job, _, p in programs(jobs):
        row = out.setdefault(job.os or "unknown", [0, 0, 0])
        for i, n in enumerate((p.passed, p.failed, p.ignored)):
            row[i] += n
    return out


def counts(jobs):
    """(system, profile, crate, unit) -> [passed, ignored]"""
    out = {}
    for job, step, p in programs(jobs):
        key = (job.os or "unknown", "release" if step.release else "dev", p.crate or "?", p.unit)
        row = out.setdefault(key, [0, 0])
        row[0] += p.passed
        row[1] += p.ignored
    return out


def costs(jobs):
    """(crate, unit) -> {system: seconds}, dev profile only."""
    out = {}
    for job, step, p in programs(jobs):
        if step.release or p.seconds is None or p.unit == "examples":
            continue
        for unit, seconds in p.units():
            row = out.setdefault((p.crate or "?", unit), {})
            row[job.os] = row.get(job.os, 0.0) + seconds
    return out


COSTS_HEADER = """\
# Seconds per test unit on CI (WP0.114), read by `scripts/pick_tests.py --budget`.
# Written by `python -I scripts/ci_times.py --costs RUN <job logs>`; do not edit by hand.
# Source: CI run {run}. A unit without a row counts as a small default, so a new test needs no row;
# regenerate when the estimate of the picker drifts from what a run takes.
# unit: a test target, `<program>::<module>`, or the `lib`, `bins` (all together) or `doc` tests.
"""


def costs_text(jobs, run):
    rows = [COSTS_HEADER.format(run=run) + "crate\tunit\tlinux_s\twindows_s"]
    for (crate, unit), row in sorted(costs(jobs).items()):
        cells = [f"{row[s]:.1f}" if s in row else "-" for s in ("linux", "windows")]
        rows.append("\t".join([crate, unit] + cells))
    return "\n".join(rows) + "\n"


def print_times(name, job):
    print(f"== {name} ({job.os or 'unknown'})")
    for s in job.steps:
        compiled = f"  (compile {s.compile:.0f})" if s.compile else ""
        print(f"{s.seconds:8.0f} s  {s.title}{compiled}")
        for p in s.programs:
            seconds = "no result" if p.seconds is None else f"{p.seconds:.1f} s"
            print(f"{'':14}{seconds:>10}  {p.crate}/{p.unit}  {p.passed} passed, {p.ignored} ignored")


def main(argv=None):
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("logs", nargs="+")
    mode = ap.add_mutually_exclusive_group()
    mode.add_argument("--totals", action="store_true")
    mode.add_argument("--counts", action="store_true")
    mode.add_argument("--costs", metavar="RUN")
    a = ap.parse_args(argv)
    jobs = []
    for path in a.logs:
        with open(path, encoding="utf-8", errors="replace") as f:
            jobs.append(parse_log(f.read()))
    if a.totals:
        for system, (passed, failed, ignored) in sorted(totals(jobs).items()):
            print(f"{system}: {passed} passed, {failed} failed, {ignored} ignored")
    elif a.counts:
        for key, (passed, ignored) in sorted(counts(jobs).items()):
            print("\t".join(key) + f"\t{passed}\t{ignored}")
    elif a.costs:
        sys.stdout.write(costs_text(jobs, a.costs))
    else:
        for path, job in zip(a.logs, jobs):
            print_times(path, job)
    cut = [f"{p.crate}/{p.unit}" for _, _, p in programs(jobs) if p.seconds is None]
    if cut:
        print("no result line for: " + ", ".join(cut), file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
