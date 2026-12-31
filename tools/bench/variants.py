#!/usr/bin/env python3
"""Build the ablation and run single-checkpoint probes. MIT OR Apache-2.0."""
import csv
import os
import shutil
import statistics
import subprocess
import sys

import pairs
import providers

FILES = ('crates/vsdx/src/evaluate.rs', 'crates/vsdx/src/evaluate/inherit.rs',
         'crates/vsdx/src/evaluate/inherit/index.rs', 'crates/vsdx/src/evaluate/inherit/index/tests.rs')
MODES = ('build', 'point', 'evaluate', 'enumerate', 'resolved')


def configure(source):
    providers.replay(source)
    if source.name in ('ordered', 'strict-ordered'):
        # The ablation changes exactly this expression in an isolated archive.
        path = source / FILES[1]
        site = 'let group = self.provider_group(scope);'
        original = path.read_text()
        pairs.check(original.count(site) == 1, 'ambiguous provider site')
        path.write_text(original.replace(site, 'let group = None::<index::Group>;'))


def probe():
    rows = []
    for case, i, name in providers.checkpoints():
        if case == 'large-edit' or (case == 'shapes-377' and i < 10):
            continue
        path = pairs.OUT / 'seed/reference' / name
        for mode in MODES:
            print(case, mode, flush=True)
            # Rotate one warm block and six measured blocks on a single immutable file.
            common = None
            for block in range(7):
                for label in pairs.rotation(block):
                    reps = 1 if block == 0 else 8
                    row, _ = providers.invoke(label, path, mode, reps)
                    if not block:
                        continue
                    work = row['calls'], row['hits_or_entries']
                    if common is None:
                        common = work
                    pairs.check(work == common, f'{case} {mode}: query result divergence')
                    rows.append(dict(case=case, mode=mode, block=block, variant=label, reps=reps, **row))
    pairs.write_csv(pairs.OUT / 'replay.csv', rows)
    summarize()


def summarize():
    with (pairs.OUT / 'replay.csv').open() as f:
        rows = list(csv.DictReader(f))
    output = []
    for case, mode in dict.fromkeys((r['case'], r['mode']) for r in rows):
        group = [r for r in rows if (r['case'], r['mode']) == (case, mode)]
        for label in pairs.LABELS:
            sample = [r for r in group if r['variant'] == label]
            pairs.check(len(sample) == 6, 'incomplete replay block')
            first = sample[0]
            result = dict(case=case, mode=mode, variant=label, blocks=len(sample),
                          calls=int(first['calls']) // int(first['reps']),
                          hits_or_entries=int(first['hits_or_entries']) // int(first['reps']))
            for field in ('build_ns', 'drop_ns', 'query_ns'):
                if field == 'query_ns' and mode == 'build':
                    continue
                values = [int(r[field]) / int(r['reps']) for r in sample]
                result[field] = round(statistics.median(values))
                if field == 'query_ns':
                    result['ns_per_call'] = round(statistics.median(values) / result['calls'], 2)
            output.append(result)
    pairs.write_csv(pairs.OUT / 'replay-summary.csv', output)


def repeat():
    """Compare repeated queries without modifying the earlier replay or any engine code."""
    path = pairs.OUT / 'repeat.csv'
    pairs.check(not path.exists(), 'repeat results already exist')
    with (pairs.OUT / 'replay-summary.csv').open() as f:
        expected = {(r['case'], r['mode']): r for r in csv.DictReader(f) if r['variant'] == 'reference'}
    binaries = {}
    for label in pairs.LABELS:
        source = pairs.OUT / label
        shutil.copyfile(providers.HERE / 'repeat.rs', source / 'crates/engine/examples/inheritance-repeat.rs')
        env = dict(os.environ, CRAFT_FONTS_DIR='', CARGO_TARGET_DIR=str(source / 'target'))
        subprocess.run(['cargo', 'build', '--locked', '--release', '-p', 'misterdiagram-engine',
                        '--example', 'inheritance-repeat'], cwd=source, env=env, check=True)
        binaries[label] = source / 'target/release/examples/inheritance-repeat'
    fields = 'calls sweeps named_entries resolved_entries named_ns cold_ns listed_ns repeat_ns'.split()
    rows = []
    for case in ('shapes-377', 'ports-1900', 'san-large'):
        drawing = pairs.OUT / 'seed/reference' / f'{case}.vsdx'
        for block in range(7):
            reps = 8 if block else 1
            print('repeat', case, block, flush=True)
            for label in pairs.rotation(block):
                out = subprocess.check_output([binaries[label], drawing, str(reps)], text=True)
                data = dict(zip(fields, map(int, out.split()), strict=True))
                named, resolved = (expected[case, k] for k in ('enumerate', 'resolved'))
                pairs.check(data['calls'] == reps * int(resolved['calls']), 'changed scope count')
                pairs.check(data['named_entries'] == reps * data['sweeps'] * int(named['hits_or_entries']), 'changed named count')
                pairs.check(data['resolved_entries'] == reps * int(resolved['hits_or_entries']), 'changed resolved count')
                if block:
                    rows.append(dict(case=case, block=block, variant=label, reps=reps, **data))
    pairs.write_csv(path, rows)


if __name__ == '__main__':
    if sys.argv[1:] == ['build']:
        for variant in pairs.LABELS[1:]:
            pairs.build(variant, FILES, configure)
    elif sys.argv[1:] == ['probe']:
        probe()
    elif sys.argv[1:] == ['summarize']:
        summarize()
    elif sys.argv[1:] == ['repeat']:
        repeat()
    else:
        raise SystemExit('usage: variants.py build|probe|summarize|repeat')
