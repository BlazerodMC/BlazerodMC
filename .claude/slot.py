"""Runs a command once there is room for it on this machine, and says how long it waited.

    python -I .claude/slot.py build -- cargo test --workspace   one of 5 builds
    python -I .claude/slot.py java -- java -jar server.jar      one of 2 Java servers
    python -I .claude/slot.py quiet -- <measure>                alone: no build, no Java server

First come, first served. `quiet` waits for its turn, then for what runs to end, then for the
processor to calm down, and says how busy it was before and after: nothing else starts
meanwhile, so give it all the runs of a measure at once. What it runs takes no slot of its own.
While it waits, every build behind it waits too: it is refused unless the file `quiet-ok` is in the
folder of the slots, which only the main agent or the maintainer puts there.
The locks are held by this process: Windows gives them back if it dies.
"""

import ctypes
import msvcrt
import os
import shutil
import subprocess
import sys
import tempfile
import time
from pathlib import Path

SLOTS = {"build": 5, "java": 2}
# A processor busier than this, in percent, is not quiet.
QUIET = 20
PLACE = Path(tempfile.gettempdir()) / "blazerod-slots"


def take(name):
    """The lock of this name, or None if another process holds it."""
    file = open(PLACE / name, "a+b")
    file.seek(0)
    try:
        msvcrt.locking(file.fileno(), msvcrt.LK_NBLCK, 1)
    except OSError:
        file.close()
        return None
    return file


def line_up(kinds):
    """A place in the line of each kind: a file named by the time, locked while waiting."""
    name = f"{time.time_ns():020}-{os.getpid()}"
    # Somebody may be looking at the new file, to see whether its owner is alive.
    return [(kind, name, wait_for([f"wait-{kind}-{name}"])) for kind in kinds]


def first(kind, name):
    """Whether nobody alive came before in the line of this kind."""
    for other in sorted(PLACE.glob(f"wait-{kind}-*")):
        if other.name == f"wait-{kind}-{name}":
            return True
        # Its lock is free: who waited there has died.
        try:
            if left := take(other.name):
                left.close()
                other.unlink()
                continue
        except OSError:
            pass
        return False
    return True


def wait_for(names):
    while True:
        for name in names:
            if held := take(name):
                return held
        time.sleep(1)


def take_turn(wanted):
    """Waits to be first in the lines, then takes the slots wanted of each kind."""
    line = line_up(wanted)
    held = []
    for queue, name, _ in line:
        while not first(queue, name):
            time.sleep(1)
        for _ in range(wanted[queue]):
            held.append(wait_for([f"{queue}-{i}" for i in range(SLOTS[queue])]))
    for queue, name, ticket in line:
        ticket.close()
        (PLACE / f"wait-{queue}-{name}").unlink(missing_ok=True)
    return held


def busy(seconds=5):
    """How busy the processor is over a few seconds, in percent."""

    def times():
        idle, kernel, user = (ctypes.c_ulonglong() for _ in range(3))
        ctypes.windll.kernel32.GetSystemTimes(*map(ctypes.byref, (idle, kernel, user)))
        return idle.value, kernel.value + user.value

    idle, total = times()
    time.sleep(seconds)
    idle_after, total_after = times()
    return 100 - 100 * (idle_after - idle) / max(total_after - total, 1)


def say(text):
    print(f"[slot] {text}", file=sys.stderr, flush=True)


def main():
    kind, dashes, *command = sys.argv[1:] or ["", ""]
    if kind not in (*SLOTS, "quiet") or dashes != "--" or not command:
        sys.exit(__doc__)
    program = shutil.which(command[0]) or sys.exit(f"{command[0]}: not found")
    PLACE.mkdir(exist_ok=True)
    if kind == "quiet" and not (PLACE / "quiet-ok").exists():
        say("quiet: not allowed now, nothing was run; count what is done instead of timing it")
        sys.exit(75)
    start = time.monotonic()
    held = take_turn(SLOTS if kind == "quiet" else {kind: 1})
    if kind == "quiet":
        load = busy()
        for _ in range(24):
            if load <= QUIET:
                break
            load = busy()
        else:
            say(f"the processor stays {load:.0f}% busy: not quiet, nothing was run")
            sys.exit(75)
        say(f"processor {load:.0f}% busy before")
    say(f"{kind}: waited {time.monotonic() - start:.0f} s")
    code = subprocess.run([program, *command[1:]], env=os.environ).returncode
    if kind == "quiet":
        say(f"processor {busy():.0f}% busy after")
    sys.exit(code)


if __name__ == "__main__":
    main()
