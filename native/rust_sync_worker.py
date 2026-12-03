#!/usr/bin/env python3
"""Short-lived bridge to the existing provider adapters and private local auth."""
import pathlib
import sys


def main():
    if len(sys.argv) != 3 or sys.argv[1] not in {"calendar", "github", "codeforces", "leetcode"}:
        return 2
    root = pathlib.Path(sys.argv[2]).resolve(strict=True)
    sys.path.insert(0, str(root))
    try:
        import backend
        if sys.argv[1] == "calendar":
            backend.synchronize()
        else:
            backend.synchronize(sys.argv[1])
    except Exception:
        print("Sync unavailable; existing cache retained", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
