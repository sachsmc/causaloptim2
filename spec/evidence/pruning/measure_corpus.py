#!/usr/bin/env python3
"""Reproduce instrumented P3/P4 corpus measurements from the repository root.

Creates isolated archived source copies and Cargo targets under target/pruning/measure;
never changes tracked source. Output JSONL is written to the indicated fresh path.
Usage: python3 spec/evidence/pruning/measure_corpus.py OUTPUT.jsonl
"""
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import tarfile
import time

ROOT = Path.cwd().resolve()
WORK = Path(os.environ.get('PRUNING_MEASURE_WORK', str(ROOT / 'target/pruning/measure'))).resolve()
OUT = Path(sys.argv[1])
if OUT.exists():
    raise SystemExit('refusing to overwrite existing output: ' + str(OUT))
WORK.mkdir(parents=True, exist_ok=True)
COMMITS = {'p3': 'ba3ec20668cb0e363971cd407a0dd462cfbe79de',
           'p4': '996666cde23e111ac7acedfbbca831d2223bac71'}

def replace_one(s, a, b):
    assert s.count(a) == 1, (s.count(a), a)
    return s.replace(a, b)

def instrument(path, new):
    s = path.read_text()
    probe = '''
// Benchmark-only instrumentation, not part of production source.
struct PruningProbe {
    start: std::time::Instant, sub_ns: u128, witness_ns: u128,
    pair_ns: u128, lp_ns: u128, terms: usize,
    feas: usize, dom: Vec<usize>, pair: Vec<usize>,
}
impl Drop for PruningProbe {
    fn drop(&mut self) {
        eprintln!("PRUNE_MEASURE {{\\"terms\\":{},\\"total_ns\\":{},\\"sub_ns\\":{},\\"witness_ns\\":{},\\"pair_ns\\":{},\\"lp_ns\\":{},\\"feas\\":{},\\"dom\\":{:?},\\"pair\\":{:?}}}",
            self.terms, self.start.elapsed().as_nanos(), self.sub_ns, self.witness_ns,
            self.pair_ns, self.lp_ns, self.feas, self.dom, self.pair);
    }
}
'''
    s = replace_one(s, '/// Prune sequentially, testing each term', probe + '\n/// Prune sequentially, testing each term')
    s = replace_one(s, '    if bound.terms.is_empty() {', '''    let mut probe = PruningProbe { start: std::time::Instant::now(), sub_ns: 0,
        witness_ns: 0, pair_ns: 0, lp_ns: 0, terms: bound.terms.len(),
        feas: 0, dom: Vec::new(), pair: Vec::new() };
    if bound.terms.is_empty() {''')
    s = replace_one(s, '    let mut affine = Vec::with_capacity(bound.terms.len());', '    let timer = std::time::Instant::now();\n    let mut affine = Vec::with_capacity(bound.terms.len());')
    s = replace_one(s, '    // Exact feasible witnesses can certify strict activity without any LP.', '    probe.sub_ns += timer.elapsed().as_nanos();\n    // Exact feasible witnesses can certify strict activity without any LP.')
    s = replace_one(s, '    let (active, feasible) = simplex_witnesses(bound.kind, &affine, problem);', '    let timer = std::time::Instant::now();\n    let (active, feasible) = simplex_witnesses(bound.kind, &affine, problem);\n    probe.witness_ns += timer.elapsed().as_nanos();')
    s = replace_one(s, '        match backend.lp(&base, &zero_objective, true)? {', '''        probe.feas += 1;
        let timer = std::time::Instant::now();
        let result = backend.lp(&base, &zero_objective, true);
        probe.lp_ns += timer.elapsed().as_nanos();
        match result? {''')
    s = replace_one(s, '        match backend.lp(&h, &zero_objective, true)? {', '''        probe.dom.push(i);
        let timer = std::time::Instant::now();
        let result = backend.lp(&h, &zero_objective, true);
        probe.lp_ns += timer.elapsed().as_nanos();
        match result? {''')
    if new:
        s = replace_one(s, '        let dominated = kept.iter().copied().any(|j| {', '        let timer = std::time::Instant::now();\n        let dominated = kept.iter().copied().any(|j| {')
        s = replace_one(s, '        if dominated {\n            kept.remove(pos);', '        probe.pair_ns += timer.elapsed().as_nanos();\n        if dominated {\n            probe.pair.push(i);\n            kept.remove(pos);')
    path.write_text(s)

for label, commit in COMMITS.items():
    dest = WORK / (label + '-src')
    if dest.exists():
        raise SystemExit('refusing to overwrite source copy: ' + str(dest))
    dest.mkdir()
    archive = WORK / (label + '.tar')
    with archive.open('wb') as f:
        subprocess.run(['git', 'archive', commit], cwd=ROOT, stdout=f, check=True)
    with tarfile.open(archive) as tf:
        tf.extractall(dest, filter='data')
    archive.unlink()
    instrument(dest / 'crates/co-bounds/src/dominance.rs', label == 'p4')
    env = dict(os.environ, CARGO_TARGET_DIR=str(WORK / (label + '-target')),
               CARGO_BUILD_JOBS='4')
    build = subprocess.run(['cargo', 'build', '--release', '--locked', '-p', 'co-cli'],
                           cwd=dest, env=env, stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
                           text=True)
    (WORK / (label + '-build.log')).write_text(build.stdout)
    if build.returncode:
        raise SystemExit(label + ' build failed; see ' + str(WORK / (label + '-build.log')))

cases = ROOT / 'corpus/cases'
fixtures = ROOT / 'crates/co-bounds/tests/data'
selected = []
for expected in sorted(cases.glob('*.expected.json')):
    exp = json.loads(expected.read_text())
    ident = exp['case']
    if ident in ('iv_contaminated', 'iv_treated_nonlinear'):
        continue
    named = exp.get('model', {}).get('cobound')
    model = cases / named if named else fixtures / (ident + '.cobound')
    if not model.exists():
        raise RuntimeError('missing model for ' + ident)
    selected.append((ident, model))
assert len(selected) == 40, len(selected)

with OUT.open('x') as f:
    def emit(record):
        f.write(json.dumps(record, sort_keys=True) + '\n')
        f.flush()
    emit({'record': 'metadata', 'commits': COMMITS,
          'rustc': subprocess.check_output(['rustc', '--version'], text=True).strip(),
          'cargo': subprocess.check_output(['cargo', '--version'], text=True).strip(),
          'start': time.strftime('%Y-%m-%dT%H:%M:%S%z'),
          'command': 'causaloptim2 solve MODEL --format json --prune',
          'cases': len(selected), 'repetitions': 1, 'timeout_seconds_per_command': 180})
    for index, (ident, model) in enumerate(selected):
        results = {}
        # Alternate order to avoid confounding execution order and algorithm.
        for label in (('p3', 'p4') if index % 2 == 0 else ('p4', 'p3')):
            exe = WORK / (label + '-target/release/causaloptim2')
            command = [str(exe), 'solve', str(model), '--format', 'json', '--prune']
            start = time.monotonic_ns()
            try:
                p = subprocess.run(command, stdout=subprocess.PIPE, stderr=subprocess.PIPE,
                                   timeout=180, text=True)
            except subprocess.TimeoutExpired as e:
                emit({'record': 'failure', 'case': ident, 'version': label, 'timeout': True,
                      'stderr': str(e.stderr)})
                raise
            wall_ns = time.monotonic_ns() - start
            lines = p.stderr.splitlines()
            metrics = [json.loads(x.removeprefix('PRUNE_MEASURE ')) for x in lines
                       if x.startswith('PRUNE_MEASURE ')]
            if p.returncode:
                emit({'record': 'failure', 'case': ident, 'version': label,
                      'returncode': p.returncode, 'stderr': p.stderr})
                raise RuntimeError(ident + ' ' + label + ' failed')
            doc = json.loads(p.stdout)
            if not doc['provenance']['options']['prune'] or len(metrics) != 2:
                emit({'record': 'failure', 'case': ident, 'version': label,
                      'provenance': doc['provenance'], 'stderr': p.stderr})
                raise RuntimeError(ident + ': pruning did not execute on both sides')
            value = json.dumps([doc['lower'], doc['upper']], sort_keys=True,
                               separators=(',', ':')).encode()
            results[label] = {'metrics': metrics, 'wall_ns': wall_ns,
                              'bounds_sha256': hashlib.sha256(value).hexdigest(),
                              'other_stderr': [x for x in lines if not x.startswith('PRUNE_MEASURE ')]}
        emit({'record': 'case', 'case': ident, 'model': str(model.relative_to(ROOT)),
              'execution_order': list(results), 'results': results})
        assert results['p3']['bounds_sha256'] == results['p4']['bounds_sha256'], ident
        for old, new in zip(results['p3']['metrics'], results['p4']['metrics']):
            assert old['feas'] == new['feas'], ident
            # Each old dominance call is either retained or directly pairwise certified.
            assert sorted(old['dom']) == sorted(new['dom'] + new['pair']), ident
            assert not old['pair'], ident
        print(f'{index+1}/{len(selected)} {ident}', flush=True)
    emit({'record': 'complete', 'cases': len(selected), 'end': time.strftime('%Y-%m-%dT%H:%M:%S%z')})
