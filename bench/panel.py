"""The keys the bench plays on the detail panel."""
import session

MOVES = 20
LOADING_MOVES = 40
LOADING_PAUSE = 0.005


def script():
    """The keys of one panel as (name, bytes) pairs: `Enter`, runs of `j`, `J` and `K`, then `Enter`."""
    keys = [("Enter", session.ENTER)]
    for name in ("j", "J", "K"):
        keys += [(name, name.encode())] * MOVES

    keys.append(("Enter", session.ENTER))

    return keys


def loading_script():
    """The keys pressed from the opening of a panel, while it loads: `Enter`, then a run of `j`."""
    return [("Enter", session.ENTER)] + [("j", b"j")] * LOADING_MOVES
