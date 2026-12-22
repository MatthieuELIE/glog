"""The lines the bench prints for a measure."""
import statistics

import budget


def latency_line(measure):
    if measure.timed_out:
        return f"key latency   > {budget.KEY_TIMEOUT * 1000} ms on key {len(measure.latencies_ms) + 1}"

    median = statistics.median(measure.latencies_ms)
    worst = budget.percentile_95(measure.latencies_ms)

    return f"key latency   median {median:.1f} ms, p95 {worst:.1f} ms over {len(measure.latencies_ms)} keys"


def report(measure):
    return [
        f"first frame   {measure.first_frame_ms:.1f} ms",
        f"loading done  {measure.loaded_ms:.1f} ms",
        latency_line(measure),
        f"memory        {measure.memory_mb:.0f} MB",
    ] + search_lines(measure.searches) + panel_lines(measure.panel)


def search_lines(timings):
    if not timings:
        return []

    timed = [(name, ms) for name, ms in timings if ms is not None]
    enters = ", ".join(f"{ms:.1f}" for name, ms in timed if name == "Enter")
    slowest = max((ms for name, ms in timed if name != "Enter"), default=0)
    lines = [f"search Enter  {enters} ms", f"search keys   slowest {slowest:.1f} ms over {len(timed)} keys"]
    if timings[-1][1] is None:
        lines.append(f"search keys   > {budget.KEY_TIMEOUT * 1000} ms on {timings[-1][0]}")

    return lines


def panel_lines(timings):
    if not timings:
        return []

    timed = [(name, ms) for name, ms in timings if ms is not None]
    slowest = max((ms for name, ms in timed), default=0)
    lines = [f"panel keys    slowest {slowest:.1f} ms over {len(timed)} keys"]
    if timings[-1][1] is None:
        lines.append(f"panel keys    > {budget.KEY_TIMEOUT * 1000} ms on {timings[-1][0]}")

    return lines
