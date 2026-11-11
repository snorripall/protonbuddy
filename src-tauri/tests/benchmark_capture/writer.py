"""Actual-schema file writer, held open by exact stdin barriers; never a game."""
import os
import sys
from pathlib import Path


def main() -> None:
    """Announce readiness before accepting creation, and close before completion."""
    destination = Path(sys.argv[1])
    source = Path(sys.argv[2])
    print("ARMED", flush=True)
    if sys.stdin.readline() != "CREATE\n":
        return
    with destination.open("wb") as stream:
        stream.write(source.read_bytes())
        stream.flush()
        os.fsync(stream.fileno())
        print("OPEN", flush=True)
        if sys.stdin.readline() != "CLOSE\n":
            return
    print("CLOSED", flush=True)


if __name__ == "__main__":
    main()
