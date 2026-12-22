"""The budgets of the bench and the failures of a measure."""
import math

KEY_TIMEOUT = 2
LATENCY_BUDGET_MS = 16
MEMORY_BUDGET_MB = 250
FIRST_FRAME_BUDGET_MS = 3000
ENTER_BUDGET_MS = 200


def percentile_95(values):
    return sorted(values)[math.ceil(0.95 * len(values)) - 1]


def search_over_budget(timings):
    failures = []
    for name, ms in timings:
        budget = ENTER_BUDGET_MS if name == "Enter" else LATENCY_BUDGET_MS
        if ms is None:
            failures.append(f"search key {name} got no frame within {KEY_TIMEOUT * 1000} ms")
        elif ms >= budget:
            failures.append(f"search key {name} took {ms:.1f} ms, over {budget} ms")

    return failures


def panel_over_budget(timings):
    failures = []
    for name, ms in timings:
        if ms is None:
            failures.append(f"panel key {name} got no frame within {KEY_TIMEOUT * 1000} ms")
        elif ms >= LATENCY_BUDGET_MS:
            failures.append(f"panel key {name} took {ms:.1f} ms, over {LATENCY_BUDGET_MS} ms")

    return failures


def dead_keys(measure):
    failures = []
    if measure.timed_out:
        failures.append(f"key latency got no frame within {KEY_TIMEOUT * 1000} ms")

    for name, ms in measure.searches:
        if ms is None:
            failures.append(f"search key {name} got no frame within {KEY_TIMEOUT * 1000} ms")

    for name, ms in measure.panel:
        if ms is None:
            failures.append(f"panel key {name} got no frame within {KEY_TIMEOUT * 1000} ms")

    return failures


def over_budget(measure):
    failures = []
    if measure.first_frame_ms >= FIRST_FRAME_BUDGET_MS:
        failures.append(f"first frame over {FIRST_FRAME_BUDGET_MS} ms")

    if measure.timed_out or percentile_95(measure.latencies_ms) >= LATENCY_BUDGET_MS:
        failures.append(f"p95 key latency over {LATENCY_BUDGET_MS} ms")

    if measure.memory_mb >= MEMORY_BUDGET_MB:
        failures.append(f"memory over {MEMORY_BUDGET_MB} MB")

    return failures + search_over_budget(measure.searches) + panel_over_budget(measure.panel)


def failures_of(measure, check):
    dead = dead_keys(measure)
    if not check:
        return dead

    return list(dict.fromkeys(dead + over_budget(measure)))
