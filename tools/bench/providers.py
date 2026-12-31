#!/usr/bin/env python3
"""Measure the pinned engine and its inherited providers in disposable archives. MIT OR Apache-2.0."""
import csv
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys

import pairs

HERE = pairs.BENCH / 'inheritance'
STAGES = 'source copy_source links resolve parent style sections locals charge memo clear install rows cleanup'.split()
ACCESS = ('named_calls named_entries named_inherited resolved_calls cell_calls cell_hits cell_inherited '
          'key_calls key_hits key_inherited origin_calls').split()
DOMAINS = ('all', 'page')
GROUPS = ('shapes empty distinct_nonempty shareable_shapes repeat_shapes largest_table_group '
          'logical_entries unique_entries overlapping_keys overlapping_shapes').split()


def replay(source):
    shutil.copyfile(HERE / 'replay.rs', source / 'crates/engine/examples/inheritance-replay.rs')


def instrument(source):
    """Coarse, mutually exclusive construction clocks and separate access counters."""
    evaluate = source / 'crates/vsdx/src/evaluate.rs'
    inherit = source / 'crates/vsdx/src/evaluate/inherit.rs'
    engine = source / 'crates/engine/src/lib.rs'
    replay(source)
    shutil.copyfile(HERE / 'meter.rs', evaluate.parent / 'evaluate/meter.rs')
    census = inherit.parent / 'inherit/census.rs'
    census.parent.mkdir(exist_ok=True)
    shutil.copyfile(HERE / 'census.rs', census)

    def replace(file, old, new):
        text = file.read_text()
        pairs.check(text.count(old) == 1, f'{file}: ambiguous site {old}')
        file.write_text(text.replace(old, new))

    def before(file, site, extra):
        replace(file, site, extra + '\n' + site)

    def after(file, site, extra):
        replace(file, site, site + '\n' + extra)

    after(source / 'crates/engine/examples/inheritance-replay.rs', 'let doc = misterdiagram_vsdx::read(file)?;',
          'let _md_flush = misterdiagram_vsdx::evaluate::meter::Flush;')
    after(evaluate, 'mod inherit;', 'pub mod meter;')
    after(evaluate, 'lookup_ready: bool,', 'md_inherited: BTreeMap<Scope, usize>,')
    after(evaluate, 'lookup_ready: false,', 'md_inherited: BTreeMap::new(),')
    after(evaluate, 'fn with_cell_caps(document: &\'a Document, effective_cell_cap: usize, indexed_cell_cap: usize) -> Result<Self, BuildError> {',
          'let _md_clock = meter::clock(meter::Stage::Source);')
    after(engine, 'pub fn execute(&mut self, id: &str, params: &Value) -> Result<Value> {',
          'let _md_flush = misterdiagram_vsdx::evaluate::meter::Flush;')
    after(inherit, 'use super::construction::{Bound, INHERIT_STAGE};', 'use super::meter::{self, Stage};\nmod census;')
    after(inherit, 'pub(super) fn install_inheritance(&mut self) -> Result<(), BuildError> {',
          'let _md_install = meter::clock(Stage::CopySource);')
    before(inherit, 'self.master_links()?;', 'meter::change(Stage::Links);')
    before(inherit, 'let mut count = ConstructionBudget::default();', 'meter::change(Stage::Resolve);')
    before(inherit, 'self.indexing_effective = true;', 'meter::change(Stage::Clear);')
    before(inherit, 'let Some(effective) = resolved.remove(&scope) else { continue };',
           'meter::change(Stage::Install);\nlet mut inherited = 0usize;')
    after(inherit, 'for entry in effective.cells.into_values() {', 'inherited += usize::from(entry.origin != scope);')
    after(inherit, 'self.names.insert(scope, names);', 'self.md_inherited.insert(scope, inherited);\nmeter::change(Stage::Rows);')
    before(inherit, '        Ok(())\n    }\n    fn master_links', '''
        meter::change(Stage::Cleanup);
        meter::build(self.inheritance.local_cells.len(), self.cells.len(), self.indexed_name_bytes, (count.cells, count.name_bytes));
        census::report();''')
    before(inherit, 'let mut effective = if let Some(master) = self.inheritance.masters.get(&scope).copied() {',
           'let _md_effective = meter::clock(Stage::Parent);')
    before(inherit, '\n        for cat in [Category::Line, Category::Fill, Category::Text] {',
           '\n        meter::change(Stage::Style);')
    before(inherit, 'if let Some(sheet) = self.sheets.get(&scope).copied() {',
           'meter::change(Stage::Sections);\ncensus::observe("pre", scope, &effective, locals.get(&scope));')
    before(inherit, 'if let Some(names) = locals.get(&scope) {',
           'meter::change(Stage::Locals);\ncensus::observe("base", scope, &effective, locals.get(&scope));')
    charge = 'count.charge(&effective, self.effective_cell_cap, self.sheets.len())?;'
    before(inherit, charge, 'census::observe("visible", scope, &effective, locals.get(&scope));\nmeter::change(Stage::Charge);')
    after(inherit, charge, 'meter::change(Stage::Memo);')

    # Extra provenance probes occur only outside the timed construction stages.
    replace(inherit, 'origins: BTreeMap<Key, Scope>,', 'pub(super) origins: BTreeMap<Key, Scope>,')
    after(inherit, "pub(crate) fn formula_origin(&self, scope: Scope, name: &str) -> Option<Scope> {",
          'if self.lookup_ready { meter::origin(scope); }')
    replace(evaluate, 'self.names.get(&scope).map(Vec::as_slice).unwrap_or(&[])', '''
        let names = self.names.get(&scope).map(Vec::as_slice).unwrap_or(&[]);
        if self.lookup_ready {
            meter::names(scope, names.len(), self.md_inherited.get(&scope).copied().unwrap_or_default());
        }
        names''')
    after(evaluate, "pub fn resolved_named_cells(&self, scope: Scope) -> Vec<NamedCell<'a>> {",
          'if self.lookup_ready { meter::resolved(scope); }')
    for suffix, canonical in (('.and_then(|key| self.cells.get(&key).copied())', 'false'), ('.or_else(|| self.baseline_cell(scope, name).map', 'true')):
        replace(evaluate, 'indexed_key(&self.cells, scope, name)' + suffix, '''
        let indexed = indexed_key(&self.cells, scope, name);
        if self.lookup_ready {
            meter::point(scope, ''' + canonical + ''', indexed.as_ref().and_then(|k| self.inheritance.origins.get(k)).copied());
        }
        indexed''' + suffix)


def metrics(lines):
    total = {}
    for line in lines:
        if not line.startswith('B metrics '):
            continue
        builds, local, effective, size, charged, names, stages, access = json.loads(line[10:])
        row = dict(builds=builds, local=local, effective=effective, indexed_bytes=size,
                   charged_cells=charged, charged_bytes=names)
        row.update(zip((s + '_ns' for s in STAGES), stages, strict=True))
        for domain, counts in zip(DOMAINS, access, strict=True):
            row.update(zip((domain + '_' + k for k in ACCESS), counts, strict=True))
        for k, v in row.items():
            total[k] = total.get(k, 0) + v
    pairs.check(total and total['builds'], 'missing construction metrics')
    return total


def checkpoints():
    for case in pairs.SMALL + pairs.LARGE:
        for i in range(1, 11 if case == 'shapes-377' else 2):
            name = f'{case}-chunk-{i}.vsdx' if case == 'shapes-377' else f'{case}.vsdx'
            yield case, i, name


def invoke(label, path, mode, reps, tables=False):
    env = dict(os.environ)
    env.pop('MD39_TABLES', None)
    if tables:
        env['MD39_TABLES'] = '1'
    result = subprocess.run([pairs.OUT / label / 'target/release/examples/inheritance-replay', path, mode, str(reps)],
                            env=env, check=True, text=True, capture_output=True)
    fields = result.stdout.split()
    pairs.check(fields[:2] == [mode, str(reps)], f'bad replay {path}')
    data = dict(zip(('build_ns', 'query_ns', 'drop_ns', 'calls', 'hits_or_entries'), map(int, fields[2:]), strict=True))
    return data, result.stderr.splitlines()


def census():
    tables = []
    stages = []
    for case, i, name in checkpoints():
        source = pairs.OUT / 'seed/reference' / name
        _, lines = invoke('profile', source, 'build', 1, tables=True)
        counts = metrics(lines)
        pairs.check(counts['builds'] == 1, 'more than one index in a census')
        observed = set()
        for line in lines:
            if line.startswith('B tables '):
                _, _, domain, phase, *values = line.split()
                pairs.check((domain, phase) not in observed, 'duplicate table observation')
                observed.add((domain, phase))
                row = dict(case=case, invocation=i, domain=domain, phase=phase, **dict(zip(GROUPS, map(int, values), strict=True)))
                pairs.check(row['distinct_nonempty'] + row['repeat_shapes'] + row['empty'] == row['shapes'], 'table accounting')
                tables.append(row)
        pairs.check(all(('page', phase) in observed for phase in ('pre', 'base', 'visible')), f'missing census {name}')
        # Measure without the table census. This is diagnostic, never an end-to-end timing.
        data, lines = invoke('profile', source, 'build', 12)
        stats = metrics(lines)
        pairs.check(stats['builds'] == 12 and stats['effective'] == counts['effective'] * 12, 'unstable index size')
        stages.append(dict(case=case, invocation=i, **data, **{k: v for k, v in stats.items() if not k.startswith(('all_', 'page_'))}))
    pairs.write_csv(pairs.OUT / 'tables.csv', tables)
    pairs.write_csv(pairs.OUT / 'checkpoint-stages.csv', stages)


def collect():
    rows = []
    trial = pairs.OUT / 'strict'
    with (pairs.OUT / 'strict.csv').open() as f:
        reference = {(r['case'], int(r['invocation'])): r for r in csv.DictReader(f) if r['variant'] == 'reference'}
    for case, i, name in checkpoints():
        folder = trial / 'reference'
        row = metrics((folder / f'{case}-{i-1}.stderr').read_text().splitlines())
        for key in ('builds', 'effective', 'indexed_bytes', 'charged_cells', 'charged_bytes'):
            recorded = reference[case, i]['indexed' if key == 'effective' else key]
            pairs.check(row[key] == int(recorded), f'incomplete profile: {name} {key}')
        left = pairs.OUT / 'large-01' / 'reference' if case in pairs.LARGE else pairs.OUT / 'small-01' / 'reference'
        pairs.packages(left / name, folder / name)
        pairs.packages(pairs.OUT / 'seed/reference' / name, folder / name)
        rows.append(dict(case=case, invocation=i, **row))
    pairs.write_csv(pairs.OUT / 'access.csv', rows)


if __name__ == '__main__':
    if sys.argv[1:] == ['build']:
        pairs.build('profile', instrument=instrument)
        pairs.build('reference', instrument=replay)
    elif sys.argv[1:] == ['seed']:
        pairs.run('seed', ('reference',), pairs.SMALL + pairs.LARGE)
    elif sys.argv[1:] == ['census']:
        census()
    elif sys.argv[1:] == ['collect']:
        collect()
    else:
        raise SystemExit('usage: providers.py build|seed|census|collect')
