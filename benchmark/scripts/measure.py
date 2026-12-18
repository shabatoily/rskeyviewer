"""Build and run the macOS synthetic-input benchmarks."""

import argparse
import csv
import subprocess
import sys
import threading
import time
from datetime import datetime
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]


def measure(binary, output, name, quick):
    args = [binary, "--check-latency", name]
    if quick:
        args.append("--quick")
    with (output / f"{name}.log").open("x") as log, (output / f"{name}.tsv").open("x") as samples:
        process = subprocess.Popen(args, stdout=subprocess.PIPE, text=True)
        start = time.monotonic()

        def record():
            for line in process.stdout:
                log.write(f"{time.monotonic() - start:.3f} {line}")
                log.flush()
                if not line.startswith("PROGRESS"):
                    print(name, line.strip(), flush=True)

        reader = threading.Thread(target=record)
        reader.start()
        try:
            while process.poll() is None:
                elapsed = time.monotonic() - start
                if elapsed > 180:
                    raise TimeoutError(name)
                result = subprocess.run(
                    ["ps", "-p", str(process.pid), "-o", "rss=,time="],
                    text=True, capture_output=True, timeout=5,
                )
                if result.returncode:
                    if process.poll() is not None:
                        break
                    result.check_returncode()
                print(f"{elapsed:.3f}", result.stdout.strip(), file=samples, flush=True)
                time.sleep(0.5)
            if process.returncode:
                raise subprocess.CalledProcessError(process.returncode, args)
        finally:
            if process.poll() is None:
                process.kill()
            process.wait()
            reader.join()
            process.stdout.close()


def latency(binary, output, repeats):
    with (output / "latency.csv").open("x", newline="") as file:
        writer = csv.writer(file, lineterminator="\n")
        writer.writerow(["run", "fade_ms", "callback_p99_ns", "appkit_draw_p99_us"])
        for run in range(1, repeats + 1):
            text = subprocess.check_output(
                [binary, "--check-latency", "macbook"], text=True, timeout=60
            )
            rows = [line.split() for line in text.splitlines() if line.startswith("LATENCY ")]
            if [row[1] for row in rows] != ["0", "150"]:
                raise ValueError(f"Unexpected latency results: {text}")
            for _, fade, callback_ns, draw_ns in rows:
                writer.writerow([run, fade, int(callback_ns), f"{int(draw_ns) / 1000:.3f}"])


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--quick", action="store_true", help="Short smoke test only")
    parser.add_argument("--output", type=Path, help="New directory for logs and CSV files")
    args = parser.parse_args()
    if sys.platform != "darwin":
        parser.error("A macOS graphical session is required")
    target = ROOT / "target" / "benchmark"
    prefix = "quick" if args.quick else "macos"
    output = args.output or target / f"{prefix}-{datetime.now():%Y%m%d-%H%M%S}"
    output.mkdir(parents=True, exist_ok=False)
    print(output.resolve(), flush=True)
    subprocess.run(
        ["cargo", "build", "--release", "--locked", "--features", "latency-check",
         "--target-dir", target / "build"], cwd=ROOT, check=True
    )
    binary = target / "build" / "release" / "rskeyviewer"
    for name in ("heavy", "normal", "four"):
        measure(binary, output, name, args.quick)
    latency(binary, output, 1 if args.quick else 3)
    subprocess.run([sys.executable, Path(__file__).with_name("report.py"), output], check=True)


if __name__ == "__main__":
    main()
