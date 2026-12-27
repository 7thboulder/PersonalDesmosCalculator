#!/usr/bin/env python3
"""Save the pictures a failed screenshot test printed as the new saved ones.

The "Screenshot tests" step prints each picture that differs (or has no
saved picture yet) as base64 between "SCREENSHOT <name> BEGIN" and "END"
lines. This reads a job's log and writes them to screenshots/<platform>/.

    python3 tools/screenshots.py JOB_ID            # a GitHub Actions job (needs gh)
    python3 tools/screenshots.py --log FILE        # a log saved to a file
    python3 tools/screenshots.py JOB_ID --only explicit-curves,log-axes
    python3 tools/screenshots.py JOB_ID --platform mac

The job id is the number after /job/ in the step's link. Look at the
pictures before committing them: they become what later changes are
compared with.
"""
import argparse
import base64
import pathlib
import re
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
STAMP = re.compile(r"^\ufeff?\d{4}-\d\d-\d\dT[\d:.]+Z ?")


def main():
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("job", nargs="?", help="GitHub Actions job id")
    ap.add_argument("--log", help="read this log file instead of a job's")
    ap.add_argument("--repo", default="7thboulder/PersonalDesmosCalculator")
    ap.add_argument("--platform", default="windows")
    ap.add_argument("--only", help="comma-separated names to save")
    args = ap.parse_args()
    if args.log:
        text = pathlib.Path(args.log).read_text(encoding="utf-8", errors="replace")
    elif args.job:
        text = subprocess.run(
            ["gh", "api", f"repos/{args.repo}/actions/jobs/{args.job}/logs"],
            check=True, capture_output=True, text=True, encoding="utf-8", errors="replace",
        ).stdout
    else:
        ap.error("give a job id or --log FILE")
    only = set(args.only.split(",")) if args.only else None
    out = ROOT / "screenshots" / args.platform
    out.mkdir(parents=True, exist_ok=True)
    name, chunks, saved = None, [], 0
    for line in text.splitlines():
        line = STAMP.sub("", line).strip()
        m = re.fullmatch(r"SCREENSHOT (\S+) (BEGIN|END)", line)
        if m and m.group(2) == "BEGIN":
            name, chunks = m.group(1), []
        elif m and name:
            if only is None or name in only:
                (out / f"{name}.png").write_bytes(base64.b64decode("".join(chunks)))
                print(f"saved {out / name}.png")
                saved += 1
            name = None
        elif name:
            chunks.append(line)
    if not saved:
        sys.exit("no screenshots in that log")


if __name__ == "__main__":
    main()
