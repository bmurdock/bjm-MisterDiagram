#!/usr/bin/env python3
"""Compare sources, work, logical limits and storage for all generated checkpoints. MIT OR Apache-2.0."""
import csv
import filecmp
import os
import subprocess

import pairs
import providers
import variants

OUT = pairs.OUT / 'audit'
COLUMNS = ('names resolved evaluations effective_charge charged_bytes indexed_bytes '
           'individual_entries base_entries bases shapes_with_base reused_shapes initial_names').split()
STORAGE = '''
#[cfg(test)]
impl Index<'_> {
    pub(in crate::evaluate) fn md39_storage(&self) -> String {
        let mut bases = std::collections::BTreeMap::new();
        let (mut individual, mut with_base, mut initial) = (0, 0, 0);
        for t in self.sheets.values() {
            individual += t.entries.len();
            initial += t.names.get().map_or(0, Vec::len);
            if let Some(base) = &t.base {
                let stats = bases.entry(Rc::as_ptr(base)).or_insert((base.len(), 0));
                stats.1 += 1;
                with_base += 1;
            }
        }
        let entries: usize = bases.values().map(|(n, _)| n).sum();
        let reused: usize = bases.values().filter_map(|(_, uses)| (*uses > 1).then_some(*uses)).sum();
        format!("{individual} {entries} {} {with_base} {reused} {initial}", bases.len())
    }
}
'''


def run(label, cases):
    # Test-only additions. No release binary is rebuilt and all archive sources are restored.
    folder = OUT / label
    folder.mkdir(parents=True)
    source = pairs.OUT / label
    evaluate, inherit, index = [source / path for path in variants.FILES[:3]]
    original = {p: p.read_text() for p in ([evaluate, inherit] if label == 'reference' else [evaluate, inherit, index])}
    site = '        Ok(())\n    }\n    fn master_links'
    pairs.check(original[inherit].count(site) == 1, 'ambiguous install boundary')
    audit = providers.HERE / 'audit.rs'
    try:
        charge = '        #[cfg(test)] super::md39_audit::CHARGE.set((count.cells, count.name_bytes));\n'
        inherit.write_text(original[inherit].replace(site, charge + site))
        storage = 'format!("{} 0 0 0 0 {}", e.cells.len(), e.names.values().map(Vec::len).sum::<usize>())'
        if index in original:
            index.write_text(original[index] + STORAGE)
            storage = 'e.cells.md39_storage()'
        evaluate.write_text(original[evaluate] + f'''
#[cfg(test)]
#[path = "{audit}"]
mod md39_audit;
#[cfg(test)]
fn md39_storage(e: &Evaluator<'_>) -> String {{ {storage} }}
''')
        env = dict(os.environ, CRAFT_FONTS_DIR='', CARGO_TARGET_DIR=str(source / 'target'), MD39_OUT=str(folder),
                   MD39_CASES=cases, MD39_SEED=str(pairs.OUT / 'seed/reference'))
        subprocess.run(['cargo', 'test', '--release', '--locked', '-p', 'misterdiagram-vsdx', '--lib',
                        'md39_audit::compare_checkpoints', '--', '--test-threads=1'], cwd=source, env=env, check=True)
    finally:
        for path, contents in original.items():
            path.write_text(contents)
    return {name: dict(zip(COLUMNS, map(int, fields), strict=True))
            for name, *fields in (r.split() for r in (folder / 'counts').read_text().splitlines())}


def main():
    with (pairs.OUT / 'checkpoint-stages.csv').open() as f:
        profile = {(r['case'], int(r['invocation'])): r for r in csv.DictReader(f)}
    lines = []
    for case, i, name in providers.checkpoints():
        summary = profile[case, i]
        values = []
        for key in ('charged_cells', 'effective', 'indexed_bytes', 'charged_bytes'):
            per_build, remainder = divmod(int(summary[key]), int(summary['builds']))
            pairs.check(remainder == 0, 'unstable checkpoint')
            values.append(str(per_build))
        lines.append(' '.join([name, *values]))
    cases = '\n'.join(lines)
    results = {label: run(label, cases) for label in pairs.LABELS}
    rows = []
    for case, i, name in providers.checkpoints():
        trace = name + '.trace'
        ref = results['reference'][name]
        for label, counts in results.items():
            row = counts[name]
            pairs.check(all(row[k] == ref[k] for k in COLUMNS[:6]), f'logical counts differ {name} {label}')
            if label != 'reference':
                pairs.check(filecmp.cmp(OUT / 'reference' / trace, OUT / label / trace, shallow=False),
                            f'provider or evaluation divergence: {name} {label}')
            rows.append(dict(case=case, invocation=i, variant=label, **row))
    pairs.write_csv(pairs.OUT / 'audit.csv', rows)
    print(f'{len(lines)} traces matched for all variants, including exact admission and two refusals per checkpoint')


if __name__ == '__main__':
    main()
