"""Actual nonblocking conflicting writer, controlled by exact stdin barriers."""
import os
import sys
from pathlib import Path


def main() -> None:
    """Request a real kernel lease break, or append and hold the actual file."""
    destination = Path(sys.argv[1])
    source = Path(sys.argv[2])
    print("ARMED", flush=True)
    if sys.stdin.readline() != "CREATE\n":
        return
    try:
        fd = os.open(destination, os.O_WRONLY | os.O_APPEND | os.O_NONBLOCK)
    except BlockingIOError:
        print("BROKEN", flush=True)
        if sys.stdin.readline() != "CLOSE\n":
            return
    else:
        with os.fdopen(fd, "ab") as stream:
            stream.write(source.read_bytes().splitlines()[-1] + b"\n")
            stream.flush()
            os.fsync(stream.fileno())
            print("OPEN", flush=True)
            if sys.stdin.readline() != "CLOSE\n":
                return
    print("CLOSED", flush=True)


if __name__ == "__main__":
    main()
