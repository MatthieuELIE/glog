"""Play the detail panel in a running glog and time each key against its budget."""
import session

MOVES = 20
KEY_TIMEOUT = 2
ENTER = b"\r"


def script():
    """The keys of one panel as (name, bytes) pairs: `Enter`, runs of `j`, `J` and `K`, then `Enter`."""
    keys = [("Enter", ENTER)]
    for name in ("j", "J", "K"):
        keys += [(name, name.encode())] * MOVES

    keys.append(("Enter", ENTER))

    return keys


def play(master):
    """Time every key of the panel: (name, milliseconds) pairs, the last one None when a key got no frame."""
    timings = []
    for name, key in script():
        latency = session.key_latency(master, key, KEY_TIMEOUT)
        if latency is None:
            return timings + [(name, None)]

        timings.append((name, latency * 1000))

    return timings
