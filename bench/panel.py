"""The keys the bench plays on the detail panel."""
import session

MOVES = 20


def script():
    """The keys of one panel as (name, bytes) pairs: `Enter`, runs of `j`, `J` and `K`, then `Enter`."""
    keys = [("Enter", session.ENTER)]
    for name in ("j", "J", "K"):
        keys += [(name, name.encode())] * MOVES

    keys.append(("Enter", session.ENTER))

    return keys
