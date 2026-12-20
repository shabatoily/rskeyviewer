"""Compare visible counters, hidden counters and stopped statistics on macOS."""
import csv
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
binary = ROOT / "target/release/rskeyviewer"
modes = ["visible", "hidden", "viewer"]
with Path(sys.argv[1]).open("x", newline="") as file:
    writer = csv.writer(file, lineterminator="\n")
    writer.writerow(["run", "kps", "mode", "fade_ms", "seconds", "cpu_pct", "frames", "count"])
    for run in range(3):
        for scenario, rate in [("normal", 10), ("heavy", 100)]:
            for mode in modes[run:] + modes[:run]:
                result = subprocess.check_output(
                    [binary, "--check-latency", scenario, mode],
                    text=True, timeout=45,
                )
                lines = result.splitlines()
                rows = [line.split()[1:] for line in lines if line.startswith("SAMPLE ")]
                expected = 0 if mode == "viewer" else rate * 12
                if (f"TOTAL {expected}" not in lines or
                        [r[0] for r in rows] != ["0", "150"] or
                        any(int(r[3]) == 0 for r in rows)):
                    raise ValueError(result)
                for row in rows:
                    writer.writerow([run + 1, rate, mode, *row, expected])
                file.flush()
                print(run + 1, rate, mode, rows, flush=True)
