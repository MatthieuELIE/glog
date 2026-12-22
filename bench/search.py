"""The keys of the searches the bench plays."""
import session

QUERIES = ["number 1 with", "zzzz"]
JUMPS = 20
ESCAPE = b"\x1b"


def script(query):
    """The keys of one search as (name, bytes) pairs: the input, `Enter`, then jumps and moves."""
    keys = [("/", b"/")]
    keys += [(f"character {char!r} of {query!r}", char.encode()) for char in query]
    keys.append(("Enter", session.ENTER))
    for _ in range(JUMPS):
        keys += [("n", b"n"), ("N", b"N")]

    keys += [("j", b"j"), ("k", b"k"), ("Esc", ESCAPE)]

    return keys
