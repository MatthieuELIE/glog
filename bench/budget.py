"""The budgets of the bench and the failures of a measure."""
import math

KEY_TIMEOUT = 2
LATENCY_BUDGET_MS = 16
MEMORY_BUDGET_MB = 250
FIRST_FRAME_BUDGET_MS = 3000
ENTER_BUDGET_MS = 200


def percentile_95(values):
    return sorted(values)[math.ceil(0.95 * len(values)) - 1]


def no_frame(key, timeout):
    return f"{key} got no frame within {timeout * 1000} ms"


def key_failure(kind, name, ms, budget, timeout):
    """The failure of one timed key, or None when it answered under its budget."""
    if ms is None:
        return no_frame(f"{kind} key {name}", timeout)

    if ms >= budget:
        return f"{kind} key {name} took {ms:.1f} ms, over {budget} ms"

    return None


def search_over_budget(timings):
    failures = []
    for name, ms in timings:
        budget = ENTER_BUDGET_MS if name == "Enter" else LATENCY_BUDGET_MS
        failure = key_failure("search", name, ms, budget, KEY_TIMEOUT)
        if failure is not None:
            failures.append(failure)

    return failures


def panel_over_budget(timings):
    failures = []
    for name, ms in timings:
        failure = key_failure("panel", name, ms, LATENCY_BUDGET_MS, KEY_TIMEOUT)
        if failure is not None:
            failures.append(failure)

    return failures


def dead_keys(measure):
    failures = []
    if measure.timed_out:
        failures.append(no_frame("key latency", KEY_TIMEOUT))

    for name, ms in measure.searches:
        if ms is None:
            failures.append(no_frame(f"search key {name}", KEY_TIMEOUT))

    for name, ms in measure.panel:
        if ms is None:
            failures.append(no_frame(f"panel key {name}", KEY_TIMEOUT))

    return failures


def answered(timings):
    return [(name, ms) for name, ms in timings if ms is not None]


def over_budget(measure):
    failures = []
    if measure.first_frame_ms >= FIRST_FRAME_BUDGET_MS:
        failures.append(f"first frame over {FIRST_FRAME_BUDGET_MS} ms")

    if measure.timed_out or percentile_95(measure.latencies_ms) >= LATENCY_BUDGET_MS:
        failures.append(f"p95 key latency over {LATENCY_BUDGET_MS} ms")

    if measure.memory_mb >= MEMORY_BUDGET_MB:
        failures.append(f"memory over {MEMORY_BUDGET_MB} MB")

    slow_searches = search_over_budget(answered(measure.searches))
    slow_panel = panel_over_budget(answered(measure.panel))

    return failures + slow_searches + slow_panel


def failures_of(measure, check):
    dead = dead_keys(measure)
    if not check:
        return dead

    return list(dict.fromkeys(dead + over_budget(measure)))
