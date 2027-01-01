"""Tries a branch and its faults on GitHub instead of this machine, and prints what came out.

    python -I .claude/try.py <branch> "<arguments of cargo>" [<faults.json>] [--groups 2]

The branch is one already pushed: its head of this moment is tried, even if it is merged meanwhile. `faults.json` is a list of `{"name", "file", "old", "new"}`: each
is put in alone, `old` being there exactly once. They are cut into groups which run side by side: two, as the
tests of the pull requests wait for the same machines of GitHub. For the same reason nothing starts while
four other tries run or a check of a pull request or of `main` waits for a machine, for 40 minutes at most.
Every fault must make a test fail. Ends with 0 if all is as it should be.
"""

import json
import re
import subprocess
import sys
import time
import uuid

REPO = "BlazerodMC/BlazerodMC"


def gh(*args, data=None):
    done = subprocess.run(["gh", *args], input=data, capture_output=True, text=True, encoding="utf-8")
    if done.returncode:
        sys.exit(done.stderr.strip() or f"gh {args[0]} failed")
    return done.stdout


def wait_for_room():
    for minute in range(40):
        runs = json.loads(gh("run", "list", "--repo", REPO, "--limit", "60", "--json", "status,workflowName"))
        tries = sum(r["workflowName"] == "Try" and r["status"] != "completed" for r in runs)
        waiting = sum(r["workflowName"] != "Try" and r["status"] == "queued" for r in runs)
        if tries < 4 and not waiting:
            return
        if minute == 0:
            print(f"waits: {tries} tries under way, {waiting} runs of checks without a machine", flush=True)
        time.sleep(60)


def main():
    args = sys.argv[1:]
    groups = 2
    if "--groups" in args:
        at = args.index("--groups")
        groups = int(args[at + 1])
        del args[at : at + 2]
    if len(args) not in (2, 3):
        sys.exit(__doc__)
    branch, command = args[:2]
    faults = json.load(open(args[2], encoding="utf-8")) if len(args) == 3 else []
    if faults and command.split()[:1] != ["test"]:
        sys.exit(f"faults are caught by tests: the arguments of cargo begin with `test`, not: {command}")
    groups = max(1, min(groups, len(faults)))
    for fault in faults:
        if set(fault) != {"name", "file", "old", "new"}:
            sys.exit(f"a fault has name, file, old and new: {fault}")
    cut = [json.dumps(faults[i::groups]) for i in range(groups)]
    name = f"try {branch} {uuid.uuid4().hex[:8]}"
    inputs = {"name": name, "branch": branch, "command": command, "faults": json.dumps(cut)}
    head = json.loads(gh("api", f"repos/{REPO}/git/ref/heads/{branch}"))["object"]["sha"]
    inputs["branch"] = head
    print(f"{branch} at {head[:8]}", flush=True)
    wait_for_room()
    gh("workflow", "run", "try.yml", "--repo", REPO, "--ref", "main", "--json", data=json.dumps(inputs))
    run = None
    for _ in range(30):
        time.sleep(4)
        runs = gh("run", "list", "--repo", REPO, "--workflow", "try.yml", "--limit", "30", "--json", "databaseId,displayTitle")
        if run := next((r["databaseId"] for r in json.loads(runs) if r["displayTitle"] == name), None):
            break
    else:
        sys.exit("the run did not start")
    print(f"https://github.com/{REPO}/actions/runs/{run}", flush=True)
    while True:
        # All agents share the 5,000 requests an hour of one account.
        time.sleep(60)
        state = json.loads(gh("run", "view", str(run), "--repo", REPO, "--json", "status,conclusion,jobs"))
        if state["status"] == "completed":
            break
    said = re.compile(r"(as it is: |.*: (caught by|SEEN BY NO TEST|NOT PUT IN|DOES NOT COMPILE))")
    for job in state["jobs"]:
        log = gh("run", "view", "--repo", REPO, "--job", str(job["databaseId"]), "--log")
        lines = [line.split("\t")[-1].split(" ", 1)[-1] for line in log.splitlines()]
        found = [line for line in lines if said.match(line)]
        print("\n".join(found) if found else f"{job['name']}: {job['conclusion']}\n" + "\n".join(lines[-15:]))
    sys.exit(state["conclusion"] != "success")


if __name__ == "__main__":
    main()
