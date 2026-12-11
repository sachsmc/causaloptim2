#!/usr/bin/env python3
"""Compare canonical term JSON with an old and a new causaloptim2 CLI.

Usage: python3 spec/evidence/pruning/compare_terms.py OLD_CLI NEW_CLI
Run from the repository root. The old binary must contain the P3 implementation.
"""
import hashlib
import json
from pathlib import Path
import subprocess
import sys
import time

old, new = sys.argv[1:]
cases = Path('corpus/cases')
fixtures = Path('crates/co-bounds/tests/data')
passed = 0
for expected in sorted(cases.glob('*.expected.json')):
    exp = json.loads(expected.read_text())
    ident = exp['case']
    if ident in ('iv_contaminated', 'iv_treated_nonlinear'):
        continue
    named = exp.get('model', {}).get('cobound')
    model = cases / named if named else fixtures / (ident + '.cobound')
    if not model.exists():
        print(f'SKIP {ident}: missing model', flush=True)
        continue
    values = []
    for exe in (old, new):
        start = time.monotonic()
        p = subprocess.run([exe, 'solve', str(model), '--format', 'json', '--prune'],
                           stdout=subprocess.PIPE, stderr=subprocess.PIPE, timeout=180, check=True)
        doc = json.loads(p.stdout)
        if doc['provenance']['options']['prune'] is not True:
            raise RuntimeError(f'{ident}: pruning did not run on {exe}: {p.stderr.decode()}')
        value = json.dumps([doc['lower'], doc['upper']], sort_keys=True, separators=(',', ':')).encode()
        values.append(value)
    if values[0] != values[1]:
        raise AssertionError(f'{ident}: term mismatch')
    passed += 1
    print(f'PASS {ident} {hashlib.sha256(values[0]).hexdigest()}', flush=True)
print(f'PASS total={passed}', flush=True)
