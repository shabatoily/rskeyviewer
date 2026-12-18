"""Convert the three macOS load logs and ps samples to measurements.csv."""

import argparse
import csv
from bisect import bisect_right
from pathlib import Path

PHASES = ("startup", "idle", "fade_off", "fade_150ms", "cooldown")


def scenario(folder, name, keys, kps):
    events = [line.split() for line in (folder / f"{name}.log").read_text().splitlines()]
    if not events or events[-1][1] != "END":
        raise ValueError(f"{name}: incomplete run")
    markers = [row for row in events if row[1] in ("IDLE", "LOAD")]
    if [row[1] for row in markers] != ["IDLE", "LOAD", "LOAD"]:
        raise ValueError(f"{name}: missing phase markers")
    total = 2 * int(markers[-1][2])
    last = next(row for row in events if row[1:3] == ["PROGRESS", str(total)])
    boundaries = [float(row[0]) for row in markers + [last]]
    if boundaries != sorted(boundaries):
        raise ValueError(f"{name}: invalid phase order")

    rows = []
    for line in (folder / f"{name}.tsv").read_text().splitlines():
        elapsed, rss_kib, cpu = line.split()
        minutes, seconds = cpu.split(":")
        phase = PHASES[bisect_right(boundaries, float(elapsed))]
        rows.append([keys, kps, float(elapsed), phase, int(rss_kib) / 1024,
                     round(60 * int(minutes) + float(seconds), 2)])
    for phase in PHASES[1:4]:
        samples = [row for row in rows if row[3] == phase]
        if len(samples) < 2:
            raise ValueError(f"{name}: insufficient samples for {phase}")
        first, last = samples[0], samples[-1]
        cpu = 100 * (last[5] - first[5]) / (last[2] - first[2])
        peak = max(row[4] for row in samples)
        print(f"{keys:2} keys {kps:3} KPS {phase:10} CPU {cpu:6.2f}%  RSS {peak:.2f} MiB")
    return rows


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("folder", type=Path, help="Directory containing .log and .tsv files")
    args = parser.parse_args()
    rows = []
    for name, keys, kps in [("heavy", 77, 100), ("normal", 77, 10), ("four", 4, 10)]:
        rows.extend(scenario(args.folder, name, keys, kps))
    with (args.folder / "measurements.csv").open("x", newline="") as file:
        writer = csv.writer(file, lineterminator="\n")
        writer.writerow(["visible_keys", "target_kps", "elapsed_sec", "phase", "rss_mib", "cpu_seconds"])
        writer.writerows(rows)


if __name__ == "__main__":
    main()
