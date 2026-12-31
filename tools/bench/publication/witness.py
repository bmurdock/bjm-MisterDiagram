#!/usr/bin/env python3
"""Build and run the same small command observer in both copies. MIT OR Apache-2.0."""
import os
import shutil
import subprocess

from build import HERE, OUT


def run(label):
    source = OUT / label
    shutil.copyfile(HERE / 'witness.rs', source / 'crates/engine/examples/publication-witness.rs')
    env = dict(os.environ, CRAFT_FONTS_DIR='', CARGO_TARGET_DIR=str(source / 'target'),
               MD39_DETAIL='1', MD39_WITNESS='1')
    subprocess.run(['cargo', 'build', '--locked', '--release', '-p', 'misterdiagram-engine',
                    '--example', 'publication-witness'], cwd=source, env=env, check=True)
    binary = source / 'target/release/examples/publication-witness'
    output = OUT / f'{label}-witness'
    with output.with_suffix('.stdout').open('x') as stdout, output.with_suffix('.stderr').open('x') as stderr:
        subprocess.run([binary, output], cwd=source, env=env, stdout=stdout, stderr=stderr, check=True)


if __name__ == '__main__':
    for label in ('reference', 'probe'):
        run(label)
