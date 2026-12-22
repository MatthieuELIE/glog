"""Read the text a program shows in a pseudo-terminal: a small screen that applies the cursor and erase sequences ratatui emits."""
import codecs
import re
import select
import time

import session

SEQUENCE = re.compile(rb"\x1b\[([?0-9;]*)([@-~])|\x1b\][^\x07]*\x07|\x1b.")
INCOMPLETE = re.compile(rb"\x1b(\[[?0-9;]*|\][^\x07]*)?$")


def split_unfinished(data):
    """Split `data` before a trailing escape sequence that is not complete yet."""
    unfinished = INCOMPLETE.search(data)
    if unfinished is None:
        return data, b""

    return data[: unfinished.start()], data[unfinished.start() :]


def parameter_number(part):
    if part.isdigit():
        return int(part)

    return 0


def column_parameter(numbers):
    """The column of a cursor position sequence, 1 when it gives only the row."""
    if len(numbers) > 1:
        return numbers[1]

    return 1


class Screen:
    def __init__(self, columns, rows):
        self.columns = columns
        self.rows = rows
        self.cells = [[" "] * columns for _ in range(rows)]
        self.row = 0
        self.column = 0
        self.raw = b""
        self.pending = b""
        self.decoder = codecs.getincrementaldecoder("utf-8")(errors="replace")

    def text(self):
        return "\n".join("".join(line).rstrip() for line in self.cells)

    def feed(self, output):
        self.raw += output
        data, self.pending = split_unfinished(self.pending + output)
        position = 0
        for match in SEQUENCE.finditer(data):
            self.write(self.decoder.decode(data[position : match.start()]))
            position = match.end()
            if match.group(2):
                self.apply(match.group(1).decode(), match.group(2).decode())

        self.write(self.decoder.decode(data[position:]))

    def write(self, text):
        for character in text:
            if character == "\r":
                self.column = 0
                continue

            if character == "\n":
                self.row = min(self.row + 1, self.rows - 1)
                continue

            if character >= " ":
                self.put(character)

    def put(self, character):
        if self.column < self.columns:
            self.cells[self.row][self.column] = character

        self.column += 1

    def apply(self, parameters, final):
        numbers = [parameter_number(part) for part in parameters.lstrip("?").split(";")]
        count = max(numbers[0], 1)
        if final in "Hf":
            self.row = min(max(count - 1, 0), self.rows - 1)
            self.column = max(column_parameter(numbers) - 1, 0)

            return

        if final == "A":
            self.row = max(self.row - count, 0)

            return

        if final == "B":
            self.row = min(self.row + count, self.rows - 1)

            return

        if final == "C":
            self.column += count

            return

        if final == "D":
            self.column = max(self.column - count, 0)

            return

        if final == "J" and numbers[0] == 2:
            self.cells = [[" "] * self.columns for _ in range(self.rows)]

            return

        if final == "K":
            self.erase_line(numbers[0])

    def erase_line(self, mode):
        line = self.cells[self.row]
        start, end = {0: (self.column, self.columns), 1: (0, self.column + 1)}.get(mode, (0, self.columns))
        line[start:end] = [" "] * len(line[start:end])


def wait_for(master, screen, found, timeout):
    """Feed the screen with the output until `found(screen)` holds; false when the output ends or `timeout` seconds pass first."""
    deadline = time.monotonic() + timeout
    while not found(screen):
        readable, _, _ = select.select([master], [], [], max(0, deadline - time.monotonic()))
        if not readable:
            return False

        output = session.read_output(master)
        if not output:
            return False

        screen.feed(output)

    return True


def read_all(master, screen, timeout):
    """Feed the screen with the output until the terminal closes or `timeout` seconds pass."""
    wait_for(master, screen, lambda _: False, timeout)
