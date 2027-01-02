#!/usr/bin/env python3
"""How long the radio takes to draw a screen in English and in a language pack's language, in ms.

    python3 tools/bench-lang.py [PORT] [--rounds N] [--pin PIN]      # PORT as ferrite_link.py takes it: black, auto, ...

A bench build (tx-bench) with a language pack installed. Each screen is drawn whole in both languages by the terminal's
`lang off` and `lang on`, then DOWN and UP move one line (the knob would change the setting); the times are the radio's own (`draws`).
Nothing is stored or keyed, and the pack's language is on again at the end."""
import argparse
import os
import re
import statistics
import sys
import time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import ferrite_link  # noqa: E402

# what it is called, the keys from home (pages with nothing to confirm), whether DOWN moves a line (on home it would tune)
SCREENS = [("home", "", False), ("MENU 0", "MENU 0", True), ("MENU 0 7", "MENU 0 7", True), ("a long note", "MENU 0 9 6", False)]
ROW = re.compile(r"(.+) new (\d+) (\d+) (\d+) live (\d+) (\d+) (\d+)$")


def draws(radio, name):
    """The longest redraw of the screen `name` since `draws clear`, in ms, or None."""
    for i in range(64):
        said = radio.cmd(f"draws {i}").strip()
        m = ROW.match(said)
        if not m:
            return None
        if m[1] == name:
            return max(int(m[3]), int(m[6])) / 10
    return None


def timed(radio, name, act, wait):
    radio.cmd("draws clear")
    act()
    time.sleep(wait)
    return draws(radio, name)


def measure(radio, rounds, wait=0.8):
    """[(what, {"off": [ms], "on": [ms]})]"""
    out = []
    for what, keys, step in SCREENS:
        radio.press("BACK", long=True)
        time.sleep(wait)
        radio.keys(keys)
        time.sleep(wait)
        name = radio.ui()["screen"]["name"]
        whole, down = {"off": [], "on": []}, {"off": [], "on": []}
        for _ in range(rounds):
            for lang in ("off", "on"):
                whole[lang].append(timed(radio, name, lambda: radio.cmd("lang " + lang), wait))
                if step:
                    down[lang].append(timed(radio, name, lambda: radio.press("DOWN"), wait))
                    radio.press("UP")
                    time.sleep(wait / 2)
        out.append((what, whole))
        if step:
            out.append((what + ", a line down", down))
    return out


def table(results):
    mid = lambda v: statistics.median(v) if v and None not in v else None  # noqa: E731
    ms = lambda v: "-" if v is None else f"{v:.1f}"  # noqa: E731
    lines = [f"{'screen (ms, median)':<24}{'English':>9}{'pack':>9}{'more':>9}"]
    for what, r in results:
        a, b = mid(r["off"]), mid(r["on"])
        lines.append(f"{what:<24}{ms(a):>9}{ms(b):>9}{ms(None if None in (a, b) else b - a):>9}")
    return "\n".join(lines)


def main(argv=None):
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("port", nargs="?", help="as ferrite_link.py takes it")
    p.add_argument("--rounds", type=int, default=5)
    p.add_argument("--pin")
    a = p.parse_args(argv)
    with ferrite_link.Radio(ferrite_link.resolve_port(a.port), pin=a.pin) as radio:
        if not radio.bench:
            sys.exit("not a bench build: tools/mkbtf.sh tx-bench")
        try:
            radio.cmd("lang on")
        except ferrite_link.RadioError as e:
            sys.exit(f"{e} (tools/flash.py ... --language CODE)")
        try:
            r = measure(radio, a.rounds)
        finally:
            radio.cmd("lang on")
            radio.press("BACK", long=True)
        print(f"build {radio.build}, {a.rounds} rounds")
        print(table(r))
        if any(None in v for _, d in r for v in d.values()):
            sys.exit("some redraws weren't timed: is the screen asleep?")


if __name__ == "__main__":
    main()
