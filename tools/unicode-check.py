"""Compare 153 cursor replies against Ghostty 1.4.0 with default configuration.

Launch as a terminal child on a fresh grid of at least 12 x 2.
Pass a new file path to record success. Uses the alternate screen.
"""
import os
import select
import sys
import termios
import time
import tty

# Sample, Unicode width, legacy width
CASES = [
    ('a', 1, 1),
    ('→', 1, 1),
    ('中', 2, 2),
    ('🤔', 2, 2),
    ('❤', 1, 1),
    ('❤️', 2, 1),
    ('❤︎', 1, 1),
    ('☀️', 2, 1),
    ('☀︎', 1, 1),
    ('©️', 2, 1),
    ('🏳️\u200d🌈', 2, 3),
    ('1️⃣', 2, 1),
    ('1⃣', 1, 1),
    ('🙂︎', 2, 2),
    ('👩🏽\u200d💻', 2, 6),
    ('🇷', 2, 2),
    ('🇷🇴', 2, 4),
    ('🫠', 2, 2),
    ('🤝🏿', 2, 4),
    ('é', 1, 1),
    ('का', 2, 2),
    ('क्ष', 2, 2),
    ('क्षि', 2, 3),
    ('நீ', 1, 1),
    ('한', 2, 2),
    ('שָׁ', 1, 1),
    ('اَل', 2, 2),
    ('ก้', 1, 1),
    ('กำ', 2, 2),
    ('🌏\u200d🦁', 2, 4),
    ('🏴\U000e0067\U000e0062\U000e007f', 2, 2),
    ('🕵️\u200d♂️', 2, 2),
    ('a\u200db', 2, 2),
    ('a️', 1, 1),
    ('ᄀᄁ', 2, 4),
    ('각ᆨ', 2, 2),
    ('क्\u200dष', 2, 2),
    ('🦄︎', 2, 2),
    ('⌚︎', 1, 2),
    ('☕︎', 1, 2),
    ('✅︎', 1, 2),
    ('☔︎', 1, 2),
    ('✈', 1, 1),
    ('✈️', 2, 1),
    ('🖥️', 2, 1),
]

MARGINS = [("❤️", None), ("✈️", None), ("👨🏽‍💻", 7), ("中", 3), ("🇷🇴", 5)]


def check(seq, answer):
    os.write(1, seq.encode())
    expected = answer.encode()
    actual = b""
    until = time.monotonic() + 2
    while len(actual) < len(expected) and time.monotonic() < until:
        if select.select([0], [], [], 0.1)[0]:
            actual += os.read(0, 128)
    if actual != expected:
        raise RuntimeError(f"{seq!r}, expected {expected!r}, received {actual!r}")


if __name__ == "__main__":
    with open(sys.argv[1], "x") as log:
        saved = termios.tcgetattr(0)
        try:
            tty.setraw(0)
            os.write(1, b"\033[?1049h")
            time.sleep(.35)
            cols, rows = os.get_terminal_size()
            if cols < 12 or rows < 2:
                raise RuntimeError("Need at least 12 columns and two rows")
            for mode, legacy in [("", False), ("\033[?2027l", True), ("\033[?2027h", False)]:
                check(mode + "\033[?2027$p", f"\033[?2027;{1+legacy}$y")
                for word, normal, old in CASES:
                    check("\033[H\033[2K" + word + "\033[6n",
                          f"\033[1;{1+(old if legacy else normal)}R")
                for word, end in MARGINS:
                    expected = f"\033[1;{cols}R" if legacy and end is None else (
                        f"\033[2;{end if legacy else 3}R")
                    check(f"\033[2J\033[1;{cols}H{word}\033[6n", expected)
            print("153 replies OK", file=log)
        except Exception as error:
            print(error, file=log)
            raise
        finally:
            os.write(1, b"\033[?2027h\033[?1049l")
            termios.tcsetattr(0, termios.TCSANOW, saved)
