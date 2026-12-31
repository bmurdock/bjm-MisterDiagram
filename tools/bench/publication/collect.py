#!/usr/bin/env python3
"""Reduce private local benchmark receipts to reviewable aggregates. MIT OR Apache-2.0."""
from collections import Counter, defaultdict
import csv
import json
import re
from statistics import median
import sys
import zipfile

from build import BENCH, HERE, OUT
from run import SMALL, LARGE, PAIRS
import styles

sys.path.insert(0, str(BENCH))
import compare
import measure

CASES = SMALL + LARGE
CLI = ('shapes-377', 'large-edit')
PHASES = ('direct', 'prepare', 'import', 'net')
SLICE_SPANS = ('HandlerWall', 'DataTypeIndexWall', 'GlueWall', 'RouteWall', 'WriteWall', 'ImportWall',
               'IndexWall', 'SourceWall', 'SerializeWall', 'ShapeLookupNs')
# Separate diagnostics add comparisons, never change any of the work counts.
DETAIL_ONLY = set('''EligibleSources AdmittedSources EligibleSheets SameSheet PlainCandidates PositionPairs
                     SourceShapeTrees EqualShapeTrees SourceCellOutputs ExactCellOutputs SingleEdges MultiEdges
                     FormulaFields DistinctSyntax PageShapeVisits SameSelectors LayoutCandidates ShortParsed RepeatedShort
                     StyleProviders MasterProviders PositionedSeeds RepeatedLayouts
                     ClippedGraphs NumericEntries NumericPairs FormulaChanges ProviderChanges InputChanges SameNumber
                     SameNumberChangedFormula SameNumberChangedProvider SameNumberChangedInputs SameNumberChangedEvidence
                     NewParts ExistingParts RemovedParts NetPartChanges'''.split())
OUTPUT = OUT / 'results'


def check(ok, issue):
    if not ok:
        raise ValueError(issue)


def write_csv(name, rows):
    fields = list(dict.fromkeys(k for row in rows for k in row))
    with (OUTPUT / f'{name}.csv').open('w', newline='') as f:
        writer = csv.DictWriter(f, fieldnames=fields, lineterminator='\n')
        writer.writeheader()
        writer.writerows(rows)


def write_json(name, data):
    (OUTPUT / f'{name}.json').write_text(json.dumps(data, indent=2, sort_keys=True, allow_nan=False) + '\n')


def read_lines(path):
    # Generated logs only. Keep at most one invocation in memory.
    with path.open('rb') as handle:
        for _ in range(100_000):
            raw = handle.readline(1024 * 1024 + 1)
            if not raw:
                return
            check(len(raw) <= 1024 * 1024, f'overlong benchmark line in {path.name}')
            if raw.startswith(b'{'):
                yield json.loads(raw)
        raise ValueError(f'excessive log lines in {path.name}')


def parsed_work(path, detail):
    phases, children = {}, []
    for row in read_lines(path):
        kind = row.pop('kind')
        if kind in PHASES:
            check(detail and kind not in phases and not row['delta']['incomplete'], f'bad delta {path.name}: {kind}')
            phases[kind] = row['delta']
            continue
        check(kind == 'work', f'unexpected record {kind}')
        command, depth = row.pop('id'), row.pop('depth')
        check(all(type(v) is int and v >= 0 for v in row.values()), 'invalid work metric')
        published = row.get('Publications', 0)
        check(published in (0, 1), 'unexpected publications per leaf')
        check(tuple(phases) == (PHASES if detail and published else ()), f'incomplete publication {path.name}: {command}')
        children.append((command, depth, Counter(row), phases))
        phases = {}
        if not depth:
            yield children
            children = []
    check(not phases and not children, f'incomplete log: {path.name}')


def elapsed(ns):
    return sum(v for k, v in ns.items() if k.endswith('Ns'))


def counters(values):
    return {k: v for k, v in values.items() if k not in DETAIL_ONLY and not k.endswith(('Ns', 'Wall'))}


def verify_groups(timed, detailed, ids):
    check(len(timed) == len(detailed) == len(ids), 'unexpected top-level count')
    for group, diag, expected in zip(timed, detailed, ids):
        check(group[-1][0] == expected, f'top-level trace mismatch {group[-1][0]}, expected {expected}')
        check(len(group) == len(diag), 'different internal command count')
        for (command, level, work, _), (name, depth, other, stages) in zip(group, diag):
            check((command, level) == (name, depth), 'different nested calls')
            check(counters(work) == counters(other), f'work counts differ: {command} {set(counters(work).items()) ^ set(counters(other).items())}')
            if stages:
                check(other['NetPartChanges'] <= work['Parts'], 'invalid part count')
                check(work['CurrentSheets'] == stages['prepare']['sheets'], 'scope census mismatch')
                check(work['WriterShapes'] == stages['prepare']['shapes'], 'shape census mismatch')
                check(work['ZipAdmissions'] == 1 and work['Attempts'] == 1, 'unexpected retry/zip admission')
                check(other['EligibleSheets'] <= work['SourceShapeSheets'], 'source count mismatch')
                check(other['SameSheet'] <= other['EligibleSheets'], 'same sheet count mismatch')
                check(other['EqualShapeTrees'] <= other['SourceShapeTrees'], 'shape comparison mismatch')
                check(other['ExactCellOutputs'] <= other['SourceCellOutputs'], 'cell comparison mismatch')
                check(other['RepeatedShort'] <= other['ShortParsed'] <= work['Formulas'], 'invalid syntax counts')
                check(other['RepeatedLayouts'] <= other['LayoutCandidates'] <= other['PageShapeVisits'], 'invalid layout counts')
                check(other['StyleProviders'] + other['MasterProviders'] <= work['IndexedEffective'], 'invalid provider counts')
                owners = ('Handler', 'Glue', 'Route', 'Write')
                for name in ('Evaluators', 'Formulas', 'IndexWall'):
                    check(sum(work[owner + name] for owner in owners) <= work[name], f'overlap: {name}')
                check(work['WriteEvaluators'] == 1, 'unexpected writer build count')
                calc = sum(work[key] for key in ('EvaluateNs','FormulaNs','ParseNs','EdgeNs','ClosureNs'))
                check(sum(work[owner + 'CalcWall'] for owner in owners) <= calc, 'calculation overlap')
                check(stages['net']['shapes'] == stages['direct']['shapes'] + stages['prepare']['created']
                      - stages['prepare']['deleted'] + stages['import']['created'] - stages['import']['deleted'], 'shape delta mismatch')


def invocation(folder, case, r):
    stem = folder / f"{case}-{r['slice']}"
    stdout = list(read_lines(stem.with_suffix('.stdout')))
    tail = stem.with_suffix('.stderr')
    with tail.open('rb') as f:
        f.seek(max(0, tail.stat().st_size - 4096))
        log = f.read().decode(errors='replace')
    rss = re.search(r'(\d+)\s+maximum resident set size', log)
    cpu = re.search(r'([\d.]+) real\s+([\d.]+) user\s+([\d.]+) sys', log)
    check(r['exit'] == 0 and rss and cpu and r['wall_seconds'] > 0, f'missing receipt {stem}')
    package = f"{case}-chunk-{r['slice']+1}.vsdx" if case == 'shapes-377' else f'{case}.vsdx'
    record = dict(case=case, run=folder.name, invocation=r['slice']+1, commands=r['commands'],
                  wall_s=round(r['wall_seconds'], 9), rss_bytes=int(rss[1]), user_s=float(cpu[2]), system_s=float(cpu[3]),
                  saved_bytes=(folder / package).stat().st_size)
    if case not in CLI:
        total = stdout[-1]
        check(total['kind'] == 'total' and total['commands'] == r['commands'], 'harness total missing')
        record.update(harness_s=total['seconds'], root_shapes=total['shapes'])
    return record, stdout, tail


def read_run(label, number, case):
    directory = OUT / f'{label}-{number}'
    data = json.loads((directory / f'{case}-receipts.json').read_text())
    check([r['slice'] for r in data] == list(range(10 if case == 'shapes-377' else 1)), 'missing invocation')
    return [invocation(directory, case, r) for r in data]


def command_id(item):
    cmd, args = item
    if cmd == 'sheet.set':
        return 'sheet.set.formula' if 'formula' in args else 'sheet.set.literal'
    return cmd


def compare_stdout(case, a, b):
    if case not in CLI:
        # The standard harness prints timing, not return values.
        def events(rows):
            return [{k: v for k, v in row.items() if k != 'seconds'} for row in rows]
        check(events(a) == events(b), f'harness mismatch {case}')
        return {}
    check(len(a) == len(b) and a[-1]['command'] == b[-1]['command'] == 'file.save', f'bad CLI output {case}')
    check(a[:-1] == b[:-1], f'CLI command mismatch {case}')
    lengths = [r['result']['bytes'] for r in (a[-1], b[-1])]
    saves = [{k: v for k, v in r['result'].items() if k != 'bytes'} for r in (a[-1], b[-1])]
    check(saves[0] == saves[1], f'CLI warnings/results mismatch {case}')
    return dict(equal_command_replies=len(a)-1, save_bytes=lengths, equal_save_reply=a[-1] == b[-1])


def package(left, right):
    check(compare.compare(left, right) == 0, f'package mismatch {left.name}')
    return len(compare.parts(left))


def compressed_deltas(left, right):
    # Only after compare.py has admitted and checked both archives. Keep the
    # observable save length separate from equivalence of uncompressed parts.
    with zipfile.ZipFile(left) as a, zipfile.ZipFile(right) as b:
        delta = {k: b.getinfo(k).compress_size - a.getinfo(k).compress_size for k in a.namelist()}
    return {k: v for k, v in delta.items() if v}


def verify_files(case, label, number, baseline, other):
    a, b = OUT / f'reference-{number}', OUT / f'{label}-{number}'
    packages = [f'{case}.vsdx']
    if case == 'shapes-377':
        packages.extend(f'{case}-chunk-{i}.vsdx' for i in range(1, 11))
    pieces = [package(a / name, b / name) for name in packages]
    replies = [compare_stdout(case, x[1], y[1]) for x, y in zip(baseline, other)]
    if case in CLI:
        for i, reply in enumerate(replies):
            name = packages[i+1] if case == 'shapes-377' else packages[0]
            check(reply['save_bytes'] == [(folder / name).stat().st_size for folder in (a, b)], 'wrong reported save length')
            reply['compressed_deltas'] = compressed_deltas(a / name, b / name)
    return dict(case=case, run=b.name, parts=pieces, cli=replies if case in CLI else [])


def totals(group):
    out = Counter()
    for _, _, work, _ in group:
        out.update(work)
    return out


def aggregate(counter, work, diag):
    counter.update(work)
    counter.update({k: diag[k] for k in DETAIL_ONLY})
    counter['exclusive_ns'] += elapsed(work)


def family_summary(work, deltas):
    result = dict(calls=work['calls'], pubs=work['Publications'], timed_s=round(work['exclusive_ns']/1e9, 9))
    for k in ('Evaluators', 'HandlerEvaluators', 'GlueEvaluators', 'RouteEvaluators', 'WriteEvaluators', 'DataTypeBuilds',
              'IndexedEffective', 'CurrentCells', 'ChangedKeys', 'Formulas', 'Executions', 'LocalProbes', 'LocalAffected',
              'InheritedProbes', 'InheritedKept', 'Edges', 'WriterShapes', 'ShapeTests', 'WriterCells', 'TreeBytes', 'NumericPairs', 'SameNumber', 'SameNumberChangedEvidence', 'ExactCellOutputs', 'EqualShapeTrees',
              'GlueSkips', 'RouteConnectors', 'RouteWrites', 'PaletteAdds', 'NetPartChanges', 'NewParts', 'RemovedParts'):
        result[k] = work[k]
    for k in ('HandlerWall', 'HandlerIndexWall', 'AddressIndexWall', 'DataTypeIndexWall', 'IndexWall', 'EvaluateNs', 'FormulaNs', 'ParseNs', 'EdgeNs', 'ClosureNs',
              'SerializeWall', 'SourceWall', 'GlueWall', 'RouteWall', 'LocalKeptWall', 'InheritedKeptWall'):
        result[k.removesuffix('Ns') + '_s'] = round(work[k] / 1e9, 9)
    for stage in ('direct', 'prepare', 'import', 'net'):
        d = deltas[stage]
        for key in ('created', 'deleted', 'modified', 'cell_add', 'cell_drop', 'cell_edit'):
            result[stage+'_'+key] = d[key]
    for key in ('outside_direct', 'connector_geometry', 'connection_lists', 'stored', 'formula', 'override_add', 'override_drop'):
        result['net_'+key] = deltas['net'][key]
    return result

# Each row is an independent deletion experiment in arithmetic only.
# Wall counters overlap other rows. Never add them to their children.
ENVELOPES = {
    'evaluator for property type': 'DataTypeIndexWall',
    'property address and type on same document': 'AddressIndexWall DataTypeIndexWall',
    'source shape parse': 'ShapeParseNs',
    'all source comparison': 'SourceWall',
    'index incl inheritance': 'IndexWall',
    'inheritance construction': 'InheritanceNs',
    'observed graph bookkeeping': 'EdgeNs ClosureNs',
    'formula parsing': 'ParseNs',
    'negative writer dependency decisions incl evaluation': 'LocalKeptWall InheritedKeptWall',
    'shape sibling lookup': 'ShapeLookupNs',
    'evaluation and graph': 'EvaluateNs FormulaNs ParseNs EdgeNs ClosureNs',
    'index plus evaluation and graph': 'IndexNs InheritanceNs EvaluateNs FormulaNs ParseNs EdgeNs ClosureNs',
    'palette': 'PaletteNs',
    'copy on write': 'CowNs ShapeVectorNs',
    'shared shape vector detach': 'ShapeVectorNs',
    'old page canonical check': 'PriorTreeWall',
    'instance processing': 'InstanceWall',
    'XML assembly residual': 'BuildXmlNs',
    'XML serialization incl preflight': 'SerializeWall',
    'admission and validation subset': 'ValidateNs PreflightNs ImportChargeNs',
    'full import': 'ImportWall',
    'package bytes and reread subset': 'PackageNs CompareNs SerializeNs PreflightNs PreserveNs ImportXmlNs ImportChargeNs',
    'write and reimport': 'WriteWall ImportWall',
    'publication glue and route': 'GlueWall RouteWall',
    'placement residual and obstacle lookups': 'PlacementNs ObstaclesNs',
    'retention census': 'AccountNs',
}


def limits(case, strict, wall, assignments):
    rows = []
    for group, keys in ENVELOPES.items():
        data_only = group == 'property address and type on same document'
        work = assignments if data_only else strict
        seconds = sum(work[key] for key in keys.split()) / 1e9
        f = seconds / wall
        check(0 <= f < 1, f'invalid envelope {group}')
        rows.append(dict(case=case, region=group, scope='self shape.data.set' if data_only else 'published',
                         measured_s=round(seconds, 9), probe_wall_s=wall, share=round(f, 8),
                         ceiling_x=round(1/(1-f), 6), metrics=keys))
    return rows


def distribution(samples):
    result = {}
    for name, values in samples.items():
        ordered = sorted(values)
        result[name+'_median'] = median(ordered)
        result[name+'_p95'] = ordered[(95 * len(ordered) - 1) // 100]
        result[name+'_max'] = ordered[-1]
    return result


def rows_for_case(case, runs, verified, slices, families, states, work_rows, bounds):
    commands = measure.read_commands(OUT / 'workloads' / f'{case}.json')
    selected = {}
    for label in ('reference', 'probe', 'detail'):
        candidates = {}
        for i in (range(1, 4) if case in SMALL and label != 'detail' else (3,)):
            invs = read_run(label, i, case)
            check(sum(r['commands'] for r, _, _ in invs) == len(commands), 'missing commands')
            if label != 'reference':
                verified.append(verify_files(case, label, i, read_run('reference', i, case), invs))
            candidates[i] = invs
            runs.extend(r for r, _, _ in invs)
        seconds = {i: sum(r['wall_s'] for r, _, _ in invs) for i, invs in candidates.items()}
        chosen = sorted(seconds, key=seconds.get)[len(seconds)//2]
        selected[label] = candidates[chosen]

    strict, all_calls = Counter(), Counter()
    grain, deltas = defaultdict(Counter), defaultdict(lambda: defaultdict(Counter))
    stage_all = defaultdict(Counter)
    samples = defaultdict(lambda: defaultdict(list))
    total = 0
    for (base, out, _), (_, _, timing), (_, _, detailed) in zip(*selected.values(), strict=True):
        n = base['commands']
        chunk = commands[total:total+n]
        opens = int(case == 'large-edit' or (case == 'shapes-377' and total != 0))
        ids = ['file.open'] * opens + list(map(command_id, chunk)) + ['file.save']
        timed = list(parsed_work(timing, False))
        diag = list(parsed_work(detailed, True))
        verify_groups(timed, diag, ids)
        if case in CLI:
            check([r['command'] for r in out] == [i[0] for i in chunk] + ['file.save'], 'unexpected CLI workload')
        else:
            check([r['id'] for r in out if r['kind'] == 'command'] == [i[0] for i in chunk], 'unexpected harness workload')
        spans = defaultdict(Counter)
        for idx, (group, detail) in enumerate(zip(timed, diag)):
            top = ('top', group[-1][0])
            grain[top]['calls'] += 1
            position = idx - opens
            is_command = 0 <= position < n
            if is_command:
                span = spans[position // 250]
                span['commands'] += 1
                span['s'] += elapsed(totals(group)) / 1e9
            for (cmd, _, work, _), (_, _, extra, stages) in zip(group, detail):
                leaf = ('self', cmd)
                grain[leaf]['calls'] += 1
                aggregate(all_calls, work, extra)
                for group_key in (leaf, top):
                    aggregate(grain[group_key], work, extra)
                if work['Publications']:
                    check(is_command, 'unexpected dirty boundary outside command list')
                    aggregate(strict, work, extra)
                    span.update({k: work[k] for k in SLICE_SPANS + ('Publications', 'WriterShapes', 'ShapeTests', 'WriterCells',
                                 'CurrentCells', 'LocalProbes', 'LocalAffected', 'Formulas', 'Edges', 'TreeBytes', 'IndexedEffective',
                                 'Evaluators', 'GlueSkips', 'RouteWrites')})
                    span['same_xml'] += extra['EqualShapeTrees']
                    span['changed_cells'] += sum(stages['net'][k] for k in ('cell_add', 'cell_drop', 'cell_edit'))
                    span['changed_shapes'] += sum(stages['net'][k] for k in ('created', 'modified', 'deleted'))
                    span['end_shapes'] = stages['net']['shapes']
                    for phase, delta in stages.items():
                        stage_all[phase].update(delta)
                        for group_key in (leaf, top):
                            deltas[group_key][phase].update(delta)
                        if delta['outside_direct']:
                            stage_all[phase]['with_nonlocal'] += 1
                        for category, fields in [('cell', ('cell_add', 'cell_drop', 'cell_edit')),
                                                 ('shape', ('created', 'deleted', 'modified'))]:
                            size = sum(delta[k] for k in fields)
                            samples[phase][category+'_delta'].append(size)
                            stage_all[phase]['zero_'+category+'_delta'] += int(size == 0)
                            stage_all[phase]['one_'+category+'_delta'] += int(size == 1)
                        samples[phase]['outside_direct'].append(delta['outside_direct'])
        ref_slices = [r for r in out if r.get('kind') == 'slice']
        check(case in CLI or len(ref_slices) == len(spans), 'incomplete baseline slices')
        for ix, span in spans.items():
            end = min(n, (ix+1)*250)
            if case not in CLI:
                check(ref_slices[ix]['end'] == end, 'bad slice boundary')
            slices.append(dict(case=case, end=total+end, commands=span['commands'], publications=span['Publications'],
                               baseline_s=base['wall_s'] if case in CLI else ref_slices[ix]['seconds'],
                               clock='CLI process' if case in CLI else 'harness slice', probe_command_s=round(span['s'], 9),
                               **{k:span[k] for k in ('end_shapes','WriterShapes','ShapeTests','WriterCells','CurrentCells','LocalProbes','LocalAffected',
                                                   'Formulas','Edges','TreeBytes','IndexedEffective','same_xml','changed_cells','changed_shapes',
                                                   'Evaluators','GlueSkips','RouteWrites')},
                               **{k.removesuffix('Ns') + '_s':round(span[k]/1e9,9) for k in SLICE_SPANS}))
        total += n

    check(total == len(commands), 'wrong workload length')
    for level in ('top', 'self'):
        check(sum(v['exclusive_ns'] for (part, _), v in grain.items() if part == level) == all_calls['exclusive_ns'], 'time counted twice')
        check(sum(v['Publications'] for (part, _), v in grain.items() if part == level) == strict['Publications'], 'publication counted twice')
    for (level, cmd), count in sorted(grain.items()):
        families.append(dict(case=case, level=level, command=cmd, **family_summary(count, deltas[level, cmd])))
    for stage in PHASES:
        check(len(samples[stage]['cell_delta']) == strict['Publications'], 'state sample count mismatch')
        states.append(dict(case=case, phase=stage, publications=strict['Publications'],
                           **{k:stage_all[stage][k] for k in sorted(set(stage_all[stage]) | {'with_nonlocal'})},
                           **distribution(samples[stage])))
    keys = re.search(r'metrics!\((.*?)\);', (HERE/'meter.rs').read_text(), re.S)[1]
    metrics = re.findall(r'\w+', keys)
    for scope, values in [('all', all_calls), ('published', strict)]:
        check(not (values.keys() - set(metrics) - {'exclusive_ns'}), 'unknown counter')
        work_rows.append(dict(case=case, scope=scope, exclusive_ns=values['exclusive_ns'], **{key:values[key] for key in metrics}))
    wall = {key:round(sum(r['wall_s'] for r, _, _ in invs),9) for key, invs in selected.items()}
    assignments = grain.get(('self', 'shape.data.set'), Counter())
    check(assignments['DataTypeBuilds'] == assignments['calls'] == assignments['Publications'], 'property build mismatch')
    bounds.extend(limits(case, strict, wall['probe'], assignments))
    check(0 < strict['exclusive_ns'] <= all_calls['exclusive_ns'] < wall['probe'] * 1e9, 'unbalanced execution clocks')
    ref = selected['reference']
    return dict(case=case, commands=len(commands), publications=strict['Publications'], invocations=len(ref),
                reference=ref[0][0]['run'], probe=selected['probe'][0][0]['run'], reference_s=wall['reference'],
                harness_s=ref[0][0].get('harness_s',''), rss_bytes=max(r['rss_bytes'] for r, _, _ in ref), probe_s=wall['probe'],
                overhead_pct=round(100*(wall['probe']/wall['reference']-1),4), detail_s=wall['detail'],
                strict_s=round(strict['exclusive_ns']/1e9, 9), other_calls_s=round((all_calls['exclusive_ns']-strict['exclusive_ns'])/1e9,9),
                outside_s=round(wall['probe']-all_calls['exclusive_ns']/1e9,9))


def witness():
    left, right = (OUT / (label + '-witness') for label in ('reference', 'probe'))
    a, b = (list(read_lines(folder.with_suffix('.stdout'))) for folder in (left, right))
    verifications = []
    calls = iter(read_lines(right.with_suffix('.stderr')))
    for ref, obs in zip(a, b, strict=True):
        if ref.get('command') == 'file.save':
            name = ref['label'] + '.vsdx'
            lengths = [row['reply'].pop('bytes') for row in (ref, obs)]
            check(lengths == [(directory/name).stat().st_size for directory in (left, right)], f'bad length for {name}')
            verifications.append(dict(name=name, parts=package(left/name, right/name), bytes=lengths,
                                      compressed_deltas=compressed_deltas(left/name, right/name)))
        check(ref == obs, f'witness command differs: {ref} / {obs}')
        if 'command' not in ref:
            continue
        work, providers, net = Counter(), {}, Counter()
        for event in calls:
            if event['kind'] == 'work':
                for key in ('Publications', 'Attempts', 'RecoveryScans', 'ChangedKeys', 'LocalProbes', 'LocalAffected',
                            'InheritedProbes', 'InheritedKept', 'Edges', 'PositionPairs', 'PlainCandidates'):
                    work[key] += event.get(key, 0)
                if not event['depth']:
                    check(event['id'].split('.literal')[0].split('.formula')[0] == ref['command'], 'misaligned witness')
                    break
            elif event['kind'] == 'choice':
                ref['choice_inputs'] = event['targets']
            elif event['kind'] == 'provider':
                providers[event['cell']] = event['origin']
            elif event['kind'] == 'net':
                check(not event['delta']['incomplete'], 'incomplete synthetic delta')
                net.update(event['delta'])
        else:
            raise ValueError('missing witness work event')
        if work['Attempts'] or work['Publications']:
            ref['work'] = dict(+work)
        if providers and ref['label'] in ('placement', 'resize', 'inherit', 'connector', 'local pin', 'initial', 'away', 'back'):
            ref['providers'] = providers
        if net:
            ref['internal_net'] = {k:v for k, v in net.items() if v and k not in ('shapes','sheets','same_page_vectors')}
    check(not list(calls), 'trailing witness events')
    for directory in (left, right):
        package(directory / 'before-rollback.vsdx', directory / 'after-rollback.vsdx')
    check(sum(bool(row.get('rollback')) for row in a) == 3, 'missing failed command')
    write_json('witness', a)
    return verifications


def baseline_families(case, stdout, commands):
    summaries = defaultdict(list)
    events = [r for r in stdout if r.get('kind') == 'command']
    for item, ev in zip(commands, events, strict=True):
        summaries[command_id(item)].append(ev['seconds'])
    last = command_id(commands[-1])
    start = len(commands) - 1
    while start and command_id(commands[start - 1]) == last:
        start -= 1
    trailing_s = round(sum(r['seconds'] for r in events[start:]), 9)
    return [dict(case=case, command=cmd, count=len(v), total_s=round(sum(v),9), median_s=round(median(v),9),
                 first_s=round(v[0],9), last_s=round(v[-1],9), first5_mean_s=round(sum(v[:5])/min(5,len(v)),9),
                 last5_mean_s=round(sum(v[-5:])/min(5,len(v)),9),
                 trailing_calls=len(commands)-start if cmd == last else 0, trailing_s=trailing_s if cmd == last else 0)
            for cmd, v in sorted(summaries.items())]


def check_small_repeats(case):
    commands = measure.read_commands(OUT / 'workloads' / f'{case}.json')
    ids = [command_id(item) for item in commands] + ['file.save']
    diagnostic = list(parsed_work(OUT / 'detail-3' / f'{case}-0.stderr', True))
    runs = (1, 2, 3, *PAIRS)
    for n in runs:
        timed = list(parsed_work(OUT / f'probe-{n}' / f'{case}-0.stderr', False))
        verify_groups(timed, diagnostic, ids)
    return len(runs)


def controls(runs, verified):
    rows = []
    for number, order in PAIRS.items():
        for case in SMALL:
            samples = {name: read_run(name, number, case) for name in order}
            verified.append(verify_files(case, 'probe', number, samples['reference'], samples['probe']))
            runs.extend(v[0][0] for v in samples.values())
            a, b = (samples[mode][0][0]['wall_s'] for mode in ('reference', 'probe'))
            rows.append(dict(case=case, pair=number, first=order[0], reference_s=a, probe_s=b,
                             overhead_pct=round(100*(b/a-1), 4)))
    return rows


def main():
    OUTPUT.mkdir(exist_ok=False)
    runs, verified, slices, families, states, work, bounds, unmodified, summaries = [], [], [], [], [], [], [], [], []
    for case in CASES:
        row = rows_for_case(case, runs, verified, slices, families, states, work, bounds)
        summaries.append(row)
        if case not in CLI:
            commands = measure.read_commands(OUT / 'workloads' / f'{case}.json')
            unmodified.extend(baseline_families(case, list(read_lines(OUT/row['reference']/f'{case}-0.stdout')), commands))
        print(case, row['reference_s'], row['probe_s'], row['publications'])
    write_csv('controls', controls(runs, verified))
    write_csv('checkpoints', list(styles.rows()))
    repeats = {case: [package(OUT/'reference-1'/f'{case}.vsdx', OUT/f'reference-{r}'/f'{case}.vsdx')
                      for r in (2, 3)] for case in SMALL}
    write_json('verification', dict(workloads=verified, witness=witness(), rollback_pairs=2, reference_repeats=repeats,
                                    matching_small_work_traces={case: check_small_repeats(case) for case in SMALL}))
    for name, data in [('summary', summaries), ('invocations', runs), ('slices', slices), ('baseline-families', unmodified),
                       ('families', families), ('deltas', states), ('work', work), ('ceilings', bounds)]:
        write_csv(name, data)


if __name__ == '__main__':
    main()
