#!/usr/bin/env python3
"""Sample only a new replay child. Keep raw macOS reports in ignored storage. MIT OR Apache-2.0."""
from collections import Counter
from pathlib import Path
import re
import subprocess
import sys

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import pairs

COUNTS = {'shapes-377': 220, 'ports-1900': 480, 'san-large': 480, 'rectangles-100': 900, 'data-40': 1600}
FOLDER = pairs.OUT / 'samples'


def sample(case):
    """The sampler and all its inputs are separate from the release comparison."""
    FOLDER.mkdir(exist_ok=True)
    target = FOLDER / f'{case}.txt'
    binary = pairs.OUT / 'reference/target/release/examples/inheritance-replay'
    drawing = pairs.OUT / 'seed/reference' / f'{case}.vsdx'
    pairs.check(not target.exists(), f'output exists: {target}')
    with (FOLDER / f'{case}.log').open('w') as out:
        with subprocess.Popen([binary, drawing, 'build', str(COUNTS[case])], stdout=out) as child:
            subprocess.run(['/usr/bin/sample', str(child.pid), '12', '1', '-mayDie', '-file', target],
                           check=True, stdout=out, stderr=out)
            pairs.check(child.wait() == 0, f'replay failed: {case}')
    print('Sampled', case, flush=True)


def observations(path):
    """Recover exclusive samples by subtracting direct children, without counting callers twice."""
    graph = path.read_text().split('Call graph:\n', 1)[1].split('\nTotal number in stack', 1)[0]
    counts = Counter()
    stack = []

    def finish():
        _, n, symbol = stack.pop()
        pairs.check(n >= 0, f'negative exclusive sample: {symbol}')
        frames = [s for _, _, s in stack] + [symbol]
        if not any('inheritance_replay::main::' in s for s in frames):
            return
        if any('::Evaluator::new::' in s or '::Evaluator::with_cell_caps::' in s for s in frames):
            counts['build'] += n
        elif any('drop_in_place' in s and 'evaluate..Evaluator$GT$' in s for s in frames):
            counts['drop'] += n
            return
        else:
            counts['other'] += n
            return
        leaf = symbol.split('  (in ')[0]
        if 'memcmp' in leaf or 'bcmp' in leaf:
            bucket = 'compare'
        elif any(k in leaf for k in ('memcpy', 'memmove', 'bcopy')):
            bucket = 'copy'
        elif 'free' in leaf or 'dealloc' in leaf:
            bucket = 'free'
        elif 'malloc' in leaf or 'calloc' in leaf or 'realloc' in leaf:
            bucket = 'allocate'
        elif 'libsystem_malloc' in symbol:
            bucket = 'allocator_other'
        elif 'deduplicated_symbol' in leaf or '???' in leaf:
            bucket = 'unresolved'
        else:
            bucket = 'remaining'
        counts[bucket] += n
        if any('btree' in s.lower() for s in frames):
            counts['btree_stack'] += n
            counts['btree_' + bucket] += n
        if any('::defaults_walk::' in s for s in frames):
            counts['default_stack'] += n
        if any('::category::' in s for s in frames):
            counts['category_stack'] += n

    for line in graph.splitlines():
        if not line.strip():
            continue
        depth, count, symbol = re.fullmatch(r'([^\d]*)(\d+) (.+)', line).groups()
        while stack and stack[-1][0] >= len(depth):
            finish()
        if stack:
            stack[-1][1] -= int(count)
        stack.append([len(depth), int(count), symbol])
    while stack:
        finish()
    pairs.check(counts['build'] > 1000, 'too few visible build frames')
    return counts


def collect():
    rows = [dict(case=case, **observations(FOLDER / f'{case}.txt')) for case in COUNTS]
    pairs.write_csv(pairs.OUT / 'stacks.csv', rows)


if __name__ == '__main__':
    if sys.argv[1:] == ['collect']:
        collect()
    else:
        for case in sys.argv[1:] or COUNTS:
            pairs.check(case in COUNTS, 'unknown workload')
            sample(case)
