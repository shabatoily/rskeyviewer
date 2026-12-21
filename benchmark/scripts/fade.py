"""macOS 페이드 방식별 앱과 WindowServer CPU 비교."""

import csv
import subprocess
import sys
import time


def output(*args):
    return subprocess.check_output(args, text=True).strip()


def sample(pid):
    value = output("ps", "-p", pid, "-o", "time=")
    days, _, clock = value.rpartition("-")
    seconds = 0.
    for part in clock.split(":"):
        seconds = 60 * seconds + float(part)
    return time.monotonic(), seconds + int(days or 0) * 86400


def percent(start, end):
    return round(100 * (end[1] - start[1]) / (end[0] - start[0]), 3)


def measure(server, kps, mode):
    scenario = "normal" if kps == 10 else "heavy"
    command = ["target/release/rskeyviewer", "--check-latency", scenario, mode]
    draws = fades = 0
    highlight = [""] * 3
    finished = False
    with subprocess.Popen(command, stdout=subprocess.PIPE, text=True) as proc:
        for line in proc.stdout:
            tag, *fields = line.split()
            if tag == "IDLE":
                idle = sample(server)
            elif tag == "IDLE_DONE":
                idle_pct = percent(idle, sample(server))
                assert "delta=0" in fields
            elif tag == "LOAD":
                load = sample(server)
            elif tag == "STOP":
                load_pct = percent(load, sample(server))
                seconds, cpu, frames, p99 = fields
                rss = round(int(output("ps", "-p", str(proc.pid), "-o", "rss=")) / 1024, 2)
            elif tag == "STAGES":
                stages = fields
            elif tag == "HIGHLIGHT":
                highlight = fields
            elif tag == "LAYERS":
                draws, fades = [int(f.split("=")[1]) for f in fields]
            elif tag == "END":
                assert f"total={8*kps}" in fields and "kps=0" in fields
                assert f"counts={[2*kps]*4}" in line
                finished = True
        if proc.wait() or not finished:
            raise RuntimeError(command)
    return kps, mode, seconds, cpu, idle_pct, load_pct, rss, frames, p99, draws, fades, *stages, *highlight


if __name__ == "__main__":
    server = output("pgrep", "-x", "WindowServer")
    sample(server)
    modes = ["standard", "reuse" if "--reuse" in sys.argv else "reduced", "layers"]
    if "--batch" in sys.argv:
        modes = ["standard", "batch"]
    with open(sys.argv[1], "x", newline="") as file:
        writer = csv.writer(file, lineterminator="\n")
        writer.writerow(
            ("run kps mode seconds cpu_pct window_idle_pct window_load_pct "
             "rss_mib canvas_frames callback_p99_ns layer_draws layer_fades "
             "slow_callbacks slow_invalidations decode_p99_ns input_p99_ns "
             "invalidate_p99_ns tail_p99_ns highlight_p50_ns highlight_p99_ns highlight_max_ns").split()
        )
        for run in range(1, 4):
            for rate in (10, 100):
                for mode in modes:
                    row = (run, *measure(server, rate, mode))
                    writer.writerow(row)
                    file.flush()
                    print(*row, flush=True)
            modes.append(modes.pop(0))
