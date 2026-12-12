#!/usr/bin/env python3
"""Time default and unpruned solves, checking fallback and exact output agreement."""
import json
from pathlib import Path
import subprocess
import sys
import time

cli, model = sys.argv[1:3]
results = []
for mode, flags in [('unpruned', ['--no-prune']), ('default', [])] * 3:
    started = time.monotonic()
    out = subprocess.run([cli, 'solve', model, *flags], capture_output=True, check=True, timeout=180)
    elapsed = time.monotonic() - started
    value = json.loads(out.stdout)
    results.append((mode, elapsed, value, out.stderr.decode()))
    print(json.dumps({'mode': mode, 'seconds': elapsed,
                      'prune': value['provenance']['options']['prune'],
                      'warning_W302': 'W302' in out.stderr.decode(),
                      'terms': [len(value['lower']['terms']), len(value['upper']['terms'])]}), flush=True)
plain = results[0][2]
for mode, _, result, warning in results:
    assert result['lower'] == plain['lower'] and result['upper'] == plain['upper']
    assert result['provenance']['options']['prune'] is False
    if mode == 'default':
        assert result['provenance']['options']['prune_skipped_reason'] == 'budget_exceeded'
        assert 'W302' in warning
