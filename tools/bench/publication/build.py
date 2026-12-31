#!/usr/bin/env python3
"""Build issue #39 research binaries in fresh, pinned source trees. MIT OR Apache-2.0."""
import argparse
import os
from pathlib import Path
import shutil
import subprocess
import sys
import time

HERE = Path(__file__).resolve().parent
BENCH = HERE.parent
ROOT = BENCH.parents[1]
BASE = '9c9a8af84a6347c0d9b0f0d041c1b61e77e2b3c0'
OUT = ROOT / 'target/exp1'


def extract(source):
    source.mkdir(parents=True, exist_ok=False)
    archive = source / 'baseline.tar'
    subprocess.run(['git', 'archive', '--format=tar', '-o', archive, BASE], cwd=ROOT, check=True)
    subprocess.run(['tar', '-xf', archive], cwd=source, check=True)
    archive.unlink()


def build(label):
    source = OUT / label
    extract(source)
    # Register the existing harness as an example without changing the manifest or lock.
    examples = source / 'crates/engine/examples'
    shutil.copyfile(source / 'tools/bench/authoring.rs', examples / 'authoring-bench.rs')
    if label == 'probe':
        subprocess.run([sys.executable, HERE / 'instrument.py'], cwd=source, check=True)
    env = dict(os.environ, CRAFT_FONTS_DIR='', CARGO_TARGET_DIR=str(source / 'target'))
    start = time.monotonic()
    subprocess.run(['cargo', 'build', '--locked', '--release', '-p', 'misterdiagram-engine',
                    '--example', 'authoring-bench', '-p', 'misterdiagram-cli', '--bin', 'misterdiagram'],
                   env=env, cwd=source, check=True)
    print(f'{label} release build {time.monotonic() - start:.3f} seconds', flush=True)


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('label', choices=('reference', 'probe'))
    args = parser.parse_args()
    build(args.label)
