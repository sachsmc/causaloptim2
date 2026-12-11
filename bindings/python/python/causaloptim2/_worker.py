"""Subprocess worker for finite-timeout engine calls (`python -m causaloptim2._worker`).

Reads one JSON request on stdin, writes one engine envelope on stdout. A finite
`solve(..., timeout=...)` runs here so the parent can kill it when the timeout
expires (mirrors the R package's isolated worker for finite timeouts).
"""

import json
import sys

from . import _core


def main():
    request = sys.stdin.read()
    try:
        envelope = json.loads(_core.co_api(request))
    except Exception as exc:  # keep the envelope protocol even on a crash
        envelope = {"ok": False,
                    "diagnostics": [{"code": "X001", "severity": "error",
                                     "message": f"engine worker failed: {exc}",
                                     "span": None, "path": None, "fix": None}]}
    sys.stdout.write(json.dumps(envelope))


if __name__ == "__main__":
    main()
