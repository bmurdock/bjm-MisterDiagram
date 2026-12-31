#!/usr/bin/env python3
"""Run the unchanged macOS harness sequentially. MIT OR Apache-2.0."""
import argparse
import os
import subprocess
import sys

from build import BENCH, OUT, ROOT

SMALL = ('rectangles-25', 'rectangles-50', 'rectangles-100', 'data-40')
LARGE = ('shapes-377', 'ports-1900', 'large-edit', 'san-large')
# Additional warm pairs to check order effects without repeating a large case.
PAIRS = {i: ('reference', 'probe') if i % 2 == 0 else ('probe', 'reference') for i in range(4, 8)}


def run(label, number, cases):
    binary = 'probe' if label == 'detail' else label
    env = dict(os.environ)
    for key in ('MD39_DETAIL', 'MD39_WITNESS'):
        env.pop(key, None)
    if label == 'detail':
        env['MD39_DETAIL'] = '1'
    release = OUT / binary / 'target/release'
    output = OUT / f'{label}-{number}'
    output.mkdir(exist_ok=False)
    subprocess.run([sys.executable, BENCH / 'measure.py', '--cli', release / 'misterdiagram',
                    '--harness', release / 'examples/authoring-bench',
                    '--workloads', OUT / 'workloads', '--output', output, '--cases', *cases],
                   cwd=ROOT, check=True, env=env)


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('label', choices=('reference', 'probe', 'detail', 'controls'))
    args = parser.parse_args()
    if args.label == 'controls':
        for repeat, order in PAIRS.items():
            for mode in order:
                run(mode, repeat, SMALL)
    else:
        for repeat in ((3,) if args.label == 'detail' else range(1, 4)):
            run(args.label, repeat, SMALL + (LARGE if repeat == 3 else ()))
