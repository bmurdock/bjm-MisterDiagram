#!/usr/bin/env python3
"""Describe the final 500 SAN assignments from completed runs. MIT OR Apache-2.0."""
import csv
from pathlib import Path
import statistics
import sys

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import pairs


def collect():
    with (pairs.OUT / 'invocations.csv').open() as source:
        runs = [r for r in csv.DictReader(source) if r['case'] == 'san-large']
    rows = []
    for run in runs:
        trial, label = run['trial'], run['variant']
        events = pairs.read_lines(pairs.OUT / trial / label / 'san-large-0.stdout')
        commands = [r for r in events if r['kind'] == 'command']
        pairs.check([r['index'] for r in commands] == list(range(1, 2501)), 'incomplete SAN run')
        tail = commands[2000:]
        pairs.check(all(r['id'] == 'shape.data.set' for r in tail), 'changed command mix')
        durations = [r['seconds'] for r in tail]
        cpu = float(run['user_s']) + float(run['system_s'])
        wall = float(run['wall_s'])
        rows.append(dict(trial=trial, variant=label, wall_s=wall, cpu_s=round(cpu, 2),
                         wall_minus_cpu_s=round(wall - cpu, 6), instructions=int(run['instructions']),
                         first_2000_s=round(sum(r['seconds'] for r in commands[:2000]), 6),
                         last_500_s=round(sum(durations), 6), median_s=round(statistics.median(durations), 6),
                         max_s=round(max(durations), 6), slowest_command=tail[durations.index(max(durations))]['index'],
                         over_one_second=sum(t > 1 for t in durations)))
    pairs.check(rows, 'no SAN measurements')
    pairs.write_csv(pairs.OUT / 'san-tail.csv', rows)


if __name__ == '__main__':
    collect()
