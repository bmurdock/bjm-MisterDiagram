#!/usr/bin/env python3
"""Serial paired measurements for issue 39. Run only on generated inputs. MIT OR Apache-2.0."""
import argparse
import csv
import json
import os
from pathlib import Path
import re
import shutil
import statistics
import subprocess
import sys
import zipfile

import compare
import measure

BENCH = Path(__file__).resolve().parent
ROOT = BENCH.parents[1]
OUT = ROOT / 'target/exp2'
BASE = '9c9a8af84a6347c0d9b0f0d041c1b61e77e2b3c0'
WITNESS = '2941e3aa185cd3efe6d3d03a00e289e2e36d992a:tools/bench/publication/witness.rs'
SMALL = ('rectangles-25', 'rectangles-50', 'rectangles-100', 'data-40')
LARGE = ('shapes-377', 'large-edit', 'ports-1900', 'san-large')
CLI = ('shapes-377', 'large-edit')
LABELS = ('reference', 'candidate')


def check(ok, message):
    if not ok:
        raise ValueError(message)


def build(label, files=(), instrument=None):
    """Only an explicit, reviewable list of source files can differ from the pinned tree."""
    source = OUT / label
    source.mkdir(parents=True, exist_ok=False)
    archive = source / 'source.tar'
    subprocess.run(['git', 'archive', '--format=tar', '-o', archive, BASE], cwd=ROOT, check=True)
    subprocess.run(['tar', '-xf', archive], cwd=source, check=True)
    archive.unlink()
    for name in files:
        shutil.copyfile(ROOT / name, source / name)
    examples = source / 'crates/engine/examples'
    shutil.copyfile(source / 'tools/bench/authoring.rs', examples / 'authoring-bench.rs')
    (examples / 'publication-witness.rs').write_bytes(subprocess.check_output(['git', 'show', WITNESS], cwd=ROOT))
    if instrument:
        instrument(source)
    env = dict(os.environ, CRAFT_FONTS_DIR='', CARGO_TARGET_DIR=str(source / 'target'))
    subprocess.run(['cargo', 'build', '--release', '--locked', '-p', 'misterdiagram-engine',
                    '--example', 'authoring-bench', '--example', 'publication-witness',
                    '-p', 'misterdiagram-cli', '--bin', 'misterdiagram'], cwd=source, env=env, check=True)


def generate():
    workload = OUT / 'workloads'
    workload.mkdir(parents=True, exist_ok=False)
    for script in ('generate.py', 'large.py'):
        subprocess.run([sys.executable, BENCH / script, workload], cwd=ROOT, check=True)


def run(name, labels, cases):
    """Keep a pair adjacent. Each large edit uses the same variant's own last checkpoint."""
    trial = OUT / name
    trial.mkdir(exist_ok=False)
    (trial / 'order.json').write_text(json.dumps(labels) + '\n')
    for label in labels:
        (trial / label).mkdir()
    for case in cases:
        for label in labels:
            release = OUT / label / 'target/release'
            print(name, label, case, flush=True)
            subprocess.run([sys.executable, BENCH / 'measure.py', '--cli', release / 'misterdiagram',
                            '--harness', release / 'examples/authoring-bench', '--workloads', OUT / 'workloads',
                            '--output', trial / label, '--cases', case], cwd=ROOT, check=True)


def read_lines(path):
    return [json.loads(line) for line in path.read_text().splitlines() if line.startswith('{')]


def packages(a, b):
    check(compare.compare(a, b) == 0, f'different packages {a}, {b}')
    with zipfile.ZipFile(a) as left, zipfile.ZipFile(b) as right:
        changes = {p: right.getinfo(p).compress_size - left.getinfo(p).compress_size
                   for p in left.namelist() if left.getinfo(p).compress_size != right.getinfo(p).compress_size}
        check(b.stat().st_size - a.stat().st_size == sum(changes.values()), f'unexplained package length {a}')
        return len(left.infolist()), changes


def validate_save(reply, path):
    check(reply['bytes'] == path.stat().st_size, f'wrong save length {path}')
    return {k: v for k, v in reply.items() if k != 'bytes'}


def stats(path):
    raw = path.read_text()
    user, system = re.search(r'([\d.]+) user\s+([\d.]+) sys', raw).groups()
    row = {'user_s': float(user), 'system_s': float(system)}
    for key, pattern in [('rss_bytes', 'maximum resident set size'), ('instructions', 'instructions retired'),
                         ('cycles', 'cycles elapsed'), ('footprint_bytes', 'peak memory footprint')]:
        found = re.search(r'^\s*(\d+)\s+' + pattern + '$', raw, re.M)
        row[key] = int(found[1]) if found else None
    check(row['rss_bytes'], f'missing process accounting {path}')
    return row


def collect(trial, case):
    order = json.loads((trial / 'order.json').read_text())
    commands = measure.read_commands(OUT / 'workloads' / f'{case}.json')
    chunks = [commands[i:i + 250] for i in range(0, len(commands), 250)] if case in CLI else [commands]
    receipt = {k: json.loads((trial / k / f'{case}-receipts.json').read_text()) for k in order}
    check(all(len(items) == len(chunks) for items in receipt.values()), f'missing invocation {trial}/{case}')
    rows = []
    for i, chunk in enumerate(chunks):
        filename = f'{case}-chunk-{i+1}.vsdx' if case == 'shapes-377' else f'{case}.vsdx'
        results = []
        for label in order:
            folder = trial / label
            part = folder / filename
            event = receipt[label][i]
            check((event['case'], event['slice'], event['commands'], event['exit']) == (case, i, len(chunk), 0),
                  f'bad receipt {folder}/{case}-{i}')
            output = read_lines(folder / f'{case}-{i}.stdout')
            row = dict(trial=trial.name, first=order[0], case=case, invocation=i+1, variant=label, commands=len(chunk),
                       assignments=sum(cid == 'shape.data.set' for cid, _ in chunk), wall_s=round(event['wall_seconds'], 9),
                       **stats(folder / f'{case}-{i}.stderr'), bytes=part.stat().st_size)
            if case in CLI:
                events = [r for r in output if 'command' in r]
                check([r['command'] for r in events] == [c for c, _ in chunk] + ['file.save'], f'bad reply sequence {folder}/{case}')
                events[-1]['result'] = validate_save(events[-1]['result'], part)
                results.append(events)
            else:
                items = [r for r in output if r['kind'] == 'command']
                check([(r['index'], r['id']) for r in items] == list(enumerate((c for c, _ in chunk), 1)), f'bad stream {folder}/{case}')
                check(output[-1]['kind'] == 'total' and output[-1]['commands'] == len(chunk), f'bad total {folder}/{case}')
                results.append([{k: v for k, v in r.items() if k != 'seconds'} for r in output])
                row.update(shapes=output[-1]['shapes'], harness_s=output[-1]['seconds'],
                           assignment_s=round(sum(r['seconds'] for r in items if r['id'] == 'shape.data.set'), 9),
                           other_s=round(sum(r['seconds'] for r in items if r['id'] != 'shape.data.set'), 9))
            rows.append(row)
        check(len(order) == 2 and results[0] == results[1], f'different results {trial}/{case}-{i}')
        ref = next(k for k in order if k.endswith('reference'))
        left, right = trial / ref / filename, trial / next(k for k in order if k != ref) / filename
        parts, changes = packages(left, right)
        for row in rows[-2:]:
            if row['variant'] != ref:
                row.update(parts=parts, compressed_deltas=json.dumps(changes, sort_keys=True, separators=(',', ':')))
    return rows


def write_csv(path, rows):
    fields = list(dict.fromkeys(k for row in rows for k in row))
    with path.open('w', newline='') as f:
        writer = csv.DictWriter(f, fields, lineterminator='\n')
        writer.writeheader()
        writer.writerows(rows)


def witness():
    results = []
    folders = []
    for label in LABELS:
        folder = OUT / (label + '-witness')
        folders.append(folder)
        path = folder.with_suffix('.stdout')
        with path.open('x') as log:
            subprocess.run([OUT / label / 'target/release/examples/publication-witness', folder], check=True, stdout=log)
        events = read_lines(path)
        for event in events:
            if event.get('command') == 'file.save':
                event['reply'] = validate_save(event['reply'], folder / (event['label'] + '.vsdx'))
        results.append(events)
    check(len(results[0]) == 120 and results[0] == results[1], 'witness mismatch')
    names = [sorted(p.name for p in f.glob('*.vsdx')) for f in folders]
    check(len(names[0]) == 8 and names[0] == names[1], 'witness packages missing')
    for name in names[0]:
        packages(*(f / name for f in folders))
    print(f'{len(results[0])} equal observations, {len(names[0])} equal packages')


def summarize(rows):
    """Use the median within-pair change. A multi-process drawing is one observation."""
    results = []
    for case in SMALL + LARGE:
        observations = [r for r in rows if r['case'] == case and not r['trial'].startswith('warm')]
        trials = sorted({r['trial'] for r in observations})
        if not trials:
            continue
        result = dict(case=case, pairs=len(trials))
        for metric in ('wall_s', 'instructions', 'cycles', 'rss_bytes', 'assignment_s', 'other_s'):
            if any(r.get(metric) is None for r in observations):
                continue
            agg = max if metric == 'rss_bytes' else sum
            values = [[agg(r[metric] for r in observations if r['trial'] == t and r['variant'] == k)
                       for t in trials] for k in LABELS]
            if not all(values[0]):
                continue
            pct = [100 * (1 - b / a) for a, b in zip(*values)]
            for label, group in zip(LABELS, values):
                result[f'{label}_{metric}'] = round(statistics.median(group), 6)
            result[f'{metric}_saved_pct'] = round(statistics.median(pct), 4)
            if metric == 'wall_s':
                result.update(min_saved_pct=round(min(pct), 4), max_saved_pct=round(max(pct), 4),
                              faster=sum(p > 0 for p in pct))
        results.append(result)
    return results


def slices():
    """CLI slices include reopen/save. Harness slices exclude the final save."""
    rows = []
    for trial in sorted(OUT.glob('large-[0-9][0-9]')):
        for case in LARGE:
            ids = [item[0] for item in measure.read_commands(OUT / 'workloads' / f'{case}.json')]
            for label in LABELS:
                folder = trial / label
                if case in CLI:
                    times = [r['wall_seconds'] for r in json.loads((folder / f'{case}-receipts.json').read_text())]
                else:
                    events = read_lines(folder / f'{case}-0.stdout')
                    times = [r['seconds'] for r in events if r['kind'] == 'slice']
                    commands = [r for r in events if r['kind'] == 'command']
                check(len(times) == (len(ids) + 249) // 250, f'wrong slice count {case}')
                for i, elapsed in enumerate(times):
                    start = 250 * i
                    chunk = ids[start:start + 250]
                    row = dict(trial=trial.name, case=case, variant=label, end=start+len(chunk),
                               commands=len(chunk), assignments=chunk.count('shape.data.set'), seconds=round(elapsed, 9))
                    if case not in CLI:
                        values = [r['seconds'] for r in commands[start:start + 250] if r['id'] == 'shape.data.set']
                        row.update(assignment_s=round(sum(values), 9))
                    rows.append(row)
    return rows


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('action', choices=('generate', 'warm', 'small', 'large', 'witness', 'collect'))
    parser.add_argument('--pairs', type=int, choices=range(1, 17), default=1)
    parser.add_argument('--start', type=int, choices=range(1, 17), default=1)
    args = parser.parse_args()
    if args.action == 'generate':
        generate()
    elif args.action == 'witness':
        witness()
    elif args.action == 'collect':
        rows = []
        for suite, cases in [('warm', SMALL), ('small', SMALL), ('large', LARGE)]:
            for trial in sorted(OUT.glob(f'{suite}-[0-9][0-9]')):
                for case in cases:
                    rows.extend(collect(trial, case))
        check(rows, 'no trials')
        write_csv(OUT / 'invocations.csv', rows)
        with (OUT / 'totals.jsonl').open('w') as totals:
            for r in rows:
                if 'harness_s' in r:
                    record = {key: r[key] for key in ('trial', 'case', 'variant', 'commands', 'shapes')}
                    print(json.dumps(dict(record, kind='total', seconds=r['harness_s']), separators=(',', ':')), file=totals)
        if summary := summarize(rows):
            write_csv(OUT / 'summary.csv', summary)
        if chunks := slices():
            write_csv(OUT / 'slices.csv', chunks)
        print(f'{len(rows)} processes in {len(rows)//2} pairs (including warm-ups)')
    else:
        cases = LARGE if args.action == 'large' else SMALL
        for i in range(args.start, args.start + args.pairs):
            run(f'{args.action}-{i:02}', LABELS if i % 2 else LABELS[::-1], cases)


if __name__ == '__main__':
    main()
