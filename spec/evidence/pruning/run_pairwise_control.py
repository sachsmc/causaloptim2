#!/usr/bin/env python3
"""Build and run the synthetic control in the instrumented archived copies."""
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys

root=Path.cwd().resolve()
work=Path(os.environ.get('PRUNING_MEASURE_WORK', str(root/'target/pruning/measure'))).resolve()
with Path(sys.argv[1]).open('x') as out:
    for label in ('p3','p4'):
        src=work/(label+'-src')
        dest=src/'crates/co-bounds/examples/pairwise_control.rs'
        shutil.copyfile(root/'spec/evidence/pruning/pairwise_control.rs',dest)
        env=dict(os.environ,CARGO_TARGET_DIR=str(work/(label+'-target')),CARGO_BUILD_JOBS='4')
        cmd=['cargo','run','--release','--locked','-p','co-bounds','--features','cdd','--example','pairwise_control']
        p=subprocess.run(cmd,cwd=src,env=env,stdout=subprocess.PIPE,stderr=subprocess.PIPE,text=True,timeout=180)
        out.write(json.dumps({'version':label,'exit':p.returncode,'stdout':p.stdout,'stderr':p.stderr},sort_keys=True)+'\n');out.flush()
        print(label,p.returncode,p.stdout,p.stderr)
        if p.returncode: raise SystemExit(p.returncode)
