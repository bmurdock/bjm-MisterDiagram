#!/usr/bin/env python3
"""Live heap snapshots of the replay child only. MIT OR Apache-2.0."""
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import pairs

HERE = pairs.BENCH / 'inheritance'
OUT = pairs.OUT / 'heap'
FILES = ('rectangles-100', 'data-40', 'shapes-377', 'ports-1900', 'san-large')
BOUNDARIES = ('before', 'indexed', 'enumerated', 'after')


def build():
    for label in pairs.LABELS:
        source = pairs.OUT / label
        shutil.copyfile(HERE / 'heap.rs', source / 'crates/engine/examples/inheritance-heap.rs')
        env = dict(os.environ, CRAFT_FONTS_DIR='', CARGO_TARGET_DIR=str(source / 'target'))
        subprocess.run(['cargo', 'build', '--locked', '--release', '-p', 'misterdiagram-engine', '--example', 'inheritance-heap'],
                       cwd=source, env=env, check=True)


def snapshot(case, label):
    """Observe our own paused child. Avoid object contents, addresses and system-wide tracing."""
    OUT.mkdir(exist_ok=True)
    binary = pairs.OUT / label / 'target/release/examples/inheritance-heap'
    document = pairs.OUT / 'seed/reference' / f'{case}.vsdx'
    with subprocess.Popen([binary, document], stdin=subprocess.PIPE, stdout=subprocess.PIPE) as child:
        for phase in ('warm', *BOUNDARIES):
            pairs.check(child.stdout.readline().decode().strip() == phase, 'missing heap boundary')
            if phase != 'warm':
                path = OUT / f'{case}-{label}-{phase}.txt'
                with path.open('x') as output:
                    subprocess.run(['/usr/bin/heap', '-q', '--noContent', str(child.pid)],
                                   stdout=output, stderr=output, check=True, timeout=90)
            child.stdin.write(b'1')
            child.stdin.flush()
        pairs.check(child.wait(timeout=30) == 0, 'heap replay failure')
    print(case, label, flush=True)


def sizes(path):
    line = re.search(r'^All zones:\s+([\d,]+) nodes \(([\d,]+) bytes\)$', path.read_text(), re.M)
    pairs.check(line, f'unrecognized heap summary in {path}')
    return [int(n.replace(',', '')) for n in line.groups()]


def collect():
    rows = []
    for case in FILES:
        for label in pairs.LABELS:
            row = dict(case=case, variant=label)
            for phase in BOUNDARIES:
                blocks, size = sizes(OUT / f'{case}-{label}-{phase}.txt')
                row[phase + '_blocks'] = blocks
                row[phase + '_bytes'] = size
                if phase != 'before':
                    row[phase + '_delta_blocks'] = blocks - row['before_blocks']
                    row[phase + '_delta_bytes'] = size - row['before_bytes']
            rows.append(row)
    pairs.write_csv(pairs.OUT / 'heap.csv', rows)


if __name__ == '__main__':
    if sys.argv[1:] == ['build']:
        build()
    elif sys.argv[1:] == ['collect']:
        collect()
    else:
        for case in sys.argv[1:] or FILES:
            pairs.check(case in FILES, 'unknown workload')
            for label in pairs.LABELS:
                snapshot(case, label)
