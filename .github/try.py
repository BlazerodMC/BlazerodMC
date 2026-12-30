"""Runs `cargo $COMMAND` as it is (in the first group), then with each fault of $FAULTS put in, one
at a time. Fails if the plain run fails, if a fault cannot be put in, or if no test sees one."""

import json
import os
import shlex
import subprocess
import sys

command = ["cargo", *shlex.split(os.environ["COMMAND"])]
summary = []
bad = False


def run():
    done = subprocess.run(command, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, errors="replace")
    lines = done.stdout.splitlines()
    failed = [line.split()[1] for line in lines if line.startswith("test ") and line.endswith("FAILED")]
    results = [line for line in lines if line.startswith("test result")]
    broken = [line for line in lines if line.startswith("error")] if not results else []
    return done.returncode, failed, results, broken, lines


def say(line):
    print(line, flush=True)
    summary.append(line)


if os.environ["FIRST"] == "true":
    code, failed, results, broken, lines = run()
    print("\n".join(lines[-60:]))
    say(f"as it is: {'passes' if code == 0 else 'FAILS'} {failed or broken or ''} {results[:3]}")
    bad |= code != 0
for fault in json.loads(os.environ["FAULTS"]):
    path, name = os.path.normpath(fault["file"]), fault["name"]
    if os.path.isabs(path) or path.startswith(".."):
        sys.exit(f"{path}: outside the repository")
    with open(path, encoding="utf-8", newline="") as file:
        original = file.read()
    if original.count(fault["old"]) != 1:
        say(f"{name}: NOT PUT IN, its text is there {original.count(fault['old'])} times")
        bad = True
        continue
    with open(path, "w", encoding="utf-8", newline="") as file:
        file.write(original.replace(fault["old"], fault["new"]))
    code, failed, results, broken, lines = run()
    with open(path, "w", encoding="utf-8", newline="") as file:
        file.write(original)
    if broken:
        say(f"{name}: DOES NOT COMPILE {broken[:2]}")
        bad = True
    elif code == 0:
        say(f"{name}: SEEN BY NO TEST")
        bad = True
    else:
        say(f"{name}: caught by {', '.join(failed) or 'a test program which stopped'}")
with open(os.environ["GITHUB_STEP_SUMMARY"], "a", encoding="utf-8") as file:
    file.write("\n".join(f"- {line}" for line in summary) + "\n")
sys.exit(bad)
