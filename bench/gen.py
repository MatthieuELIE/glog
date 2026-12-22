"""Write a git fast-import stream: a main line with regular merges, plus open branches."""
import itertools
import random
import sys

commits, branches = int(sys.argv[1]), int(sys.argv[2])
random.seed(1)
out = sys.stdout
marks = itertools.count(1)
AUTHORS = ["Ada Lovelace", "Linus T", "Grace Hopper", "Jean-Baptiste Emmanuel Zorg"]


def commit(ref, parent, merged=None):
    mark = next(marks)
    clock = 1_500_000_000 + 60 * mark
    author = AUTHORS[mark % len(AUTHORS)]
    message = f"feat(scope{mark % 50}): change number {mark} with a subject of ordinary length"
    out.write(f"commit {ref}\nmark :{mark}\n")
    out.write(f"committer {author} <a@example.com> {clock} +0000\n")
    out.write(f"data {len(message)}\n{message}\n")
    if parent:
        out.write(f"from :{parent}\n")

    if merged:
        out.write(f"merge :{merged}\n")

    out.write("\n")

    return mark


def side_branch(main):
    """A new side branch of two commits for every 20th commit of the main line to merge, or None."""
    if len(main) <= 10 or len(main) % 20 != 0:
        return None

    side = main[-5]
    for _ in range(2):
        side = commit("refs/heads/side-tmp", side)

    return side


main = []
tip = None
while len(main) < commits:
    tip = commit("refs/heads/main", tip, side_branch(main))
    main.append(tip)

for index in range(branches):
    parent = random.choice(main)
    for _ in range(3):
        parent = commit(f"refs/heads/feature/branch-{index}", parent)

    if index % 10 == 0:
        out.write(f"reset refs/tags/v0.{index}\nfrom :{parent}\n\n")
