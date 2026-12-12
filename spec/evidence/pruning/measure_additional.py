#!/usr/bin/env python3
"""Probe all auxiliary corpus/relaxation and sensitivity cases and expected errors.

Run measure_corpus.py first to build isolated instrumented P3/P4 binaries.
Usage: python3 spec/evidence/pruning/measure_additional.py OUTPUT.jsonl
"""
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
import time

root = Path.cwd().resolve()
work = Path(os.environ.get('PRUNING_MEASURE_WORK', str(root / 'target/pruning/measure'))).resolve()
out = Path(sys.argv[1])
models = sorted((root / 'corpus/relaxation').glob('*.cobound'))
models += sorted((root / 'corpus/sensitivity').glob('*.cobound'))
models += [root / 'corpus/cases/iv_contaminated.cobound', root / 'corpus/cases/iv_treated_nonlinear.cobound']
assert len(models) == 9, len(models)
models += [root / name for name in sys.argv[2:]]
with out.open('x') as f:
    for i, model in enumerate(models):
        rec = {'case': str(model.relative_to(root)), 'results': {}}
        for label in (('p3','p4') if i % 2 == 0 else ('p4','p3')):
            exe = work / (label + '-target/release/causaloptim2')
            cmd = [str(exe), 'solve', str(model), '--format', 'json', '--prune']
            start = time.monotonic_ns()
            try:
                p = subprocess.run(cmd, stdout=subprocess.PIPE, stderr=subprocess.PIPE,
                                   timeout=180, text=True)
            except subprocess.TimeoutExpired as e:
                rec['results'][label] = {'timeout': True, 'stderr': str(e.stderr)}
                continue
            lines = p.stderr.splitlines()
            metrics = [json.loads(x.removeprefix('PRUNE_MEASURE ')) for x in lines if x.startswith('PRUNE_MEASURE ')]
            r = {'exit': p.returncode, 'wall_ns': time.monotonic_ns() - start,
                 'metrics': metrics, 'stderr': [x for x in lines if not x.startswith('PRUNE_MEASURE ')]}
            try:
                doc = json.loads(p.stdout)
                r['provenance_options'] = doc.get('provenance', {}).get('options')
                if 'lower' in doc and 'upper' in doc:
                    bounds = json.dumps([doc['lower'], doc['upper']], sort_keys=True, separators=(',', ':')).encode()
                    r['bounds_sha256'] = hashlib.sha256(bounds).hexdigest()
                elif 'diagnostics' in doc:
                    r['diagnostics'] = doc['diagnostics']
            except json.JSONDecodeError:
                r['stdout'] = p.stdout
            rec['results'][label] = r
        f.write(json.dumps(rec, sort_keys=True) + '\n'); f.flush()
        print(model.name, [(k, v.get('exit'), len(v.get('metrics', []))) for k,v in rec['results'].items()], flush=True)
