#!/usr/bin/env python3
"""Distinguish listing a sheet from materializing its slice. Candidate diagnostics only. MIT OR Apache-2.0."""
import collections
import json
import sys

import pairs
import providers
import strict
import variants

FIELDS = ('sheets with_base individual_entries bases base_entries requests returned '
          'created created_entries created_inherited created_bytes').split()

COUNTERS = '''
pub mod lists {
    use std::cell::RefCell;
    use std::collections::BTreeMap;
    thread_local! {
        static COUNTS: RefCell<[[u64; 11]; 2]> = const { RefCell::new([[0; 11]; 2]) };
        static CALLERS: RefCell<BTreeMap<&'static str, [u64; 2]>> = const { RefCell::new(BTreeMap::new()) };
    }

    pub(super) fn resolved(page: bool, file: &'static str) {
        CALLERS.with_borrow_mut(|m| {
            let values = m.entry(file).or_default();
            values[0] += 1;
            values[1] += u64::from(page);
        });
    }

    pub(super) fn note(page: bool, start: usize, values: &[usize]) {
        COUNTS.with_borrow_mut(|m| {
            for domain in m.iter_mut().take(1 + usize::from(page)) {
                for (total, value) in domain[start..].iter_mut().zip(values) {
                    *total += *value as u64;
                }
            }
        });
    }

    pub struct Flush;
    impl Drop for Flush {
        fn drop(&mut self) {
            let counts = COUNTS.take();
            if counts[0] != [0; 11] {
                eprintln!("B lists {counts:?}");
            }
            for (file, [all, page]) in CALLERS.take() {
                eprintln!("B caller {all} {page} {file}");
            }
        }
    }
}
'''


def instrument(source):
    strict.instrument(source)

    def replace(file, site, new):
        path = source / file
        data = path.read_text()
        pairs.check(data.count(site) == 1, f'ambiguous site {file}: {site}')
        path.write_text(data.replace(site, new))

    evaluate, _, index = variants.FILES[:3]
    replace(evaluate, 'mod inherit;', 'mod inherit;\n' + COUNTERS)
    resolved = "pub fn resolved_named_cells(&self, scope: Scope) -> Vec<NamedCell<'a>> {"
    replace(evaluate, resolved, '#[track_caller]\n' + resolved + '''
        lists::resolved(matches!(scope, Scope::PageShape { .. }), std::panic::Location::caller().file());''')
    execute = 'pub fn execute(&mut self, id: &str, params: &Value) -> Result<Value> {'
    replace('crates/engine/src/lib.rs', execute, execute + '\nlet _md_lists = misterdiagram_vsdx::evaluate::lists::Flush;')
    # Only page shapes can create a shared base. Count the first allocation once.
    base = 'let entries = std::mem::take(&mut sheet.cells).into_iter().collect();'
    replace(index, base, 'super::super::lists::note(true, 3, &[1, sheet.cells.len()]);\n' + base)
    insert = 'self.sheets.insert(scope, Table {'
    replace(index, insert, '''
        super::super::lists::note(matches!(scope, Scope::PageShape { .. }), 0,
            &[1, usize::from(base.is_some()), entries.len()]);
        ''' + insert)
    lookup = 'let Some(table) = self.sheets.get(&scope) else { return &[] };'
    replace(index, lookup, '''
        let page = matches!(scope, Scope::PageShape { .. });
        super::super::lists::note(page, 5, &[1]);
        ''' + lookup)
    get = 'table.names.get_or_init(|| merged(&table.base, table.entries.iter().map(|(k, e)| (k, e))).map(|e| (*e.named).clone()).collect())'
    replace(index, get, '''
        let first = table.names.get().is_none();
        let names = ''' + get + ''';
        super::super::lists::note(page, 6, &[names.len()]);
        if first {
            let inherited = merged(&table.base, table.entries.iter().map(|(k, e)| (k, e))).filter(|e| e.origin != scope).count();
            super::super::lists::note(page, 7, &[1, names.len(), inherited, names.iter().map(|n| n.name.len()).sum()]);
        }
        names''')


def collect():
    rows = []
    by_file = []
    for case, i, name in providers.checkpoints():
        folder = pairs.OUT / 'lists/candidate'
        base = pairs.OUT / 'strict'
        log = f'{case}-{i-1}.stderr'
        expected = strict.events(base / 'candidate' / log, base / 'candidate' / name)
        actual = strict.events(folder / log, folder / name)
        pairs.check(actual == expected, f'different list trace {name}')
        pairs.packages(base / 'candidate' / name, folder / name)
        reference = providers.metrics((base / 'reference' / log).read_text().splitlines())
        counters = [collections.Counter(), collections.Counter()]
        callers = collections.defaultdict(collections.Counter)
        for line in (folder / log).read_text().splitlines():
            if line.startswith('B lists '):
                for counts, values in zip(counters, json.loads(line[8:]), strict=True):
                    counts.update(dict(zip(FIELDS, values, strict=True)))
            if line.startswith('B caller '):
                total, page, path = line[9:].split(' ', 2)
                _, found, relative = path.rpartition('crates/')
                caller = 'crates/' + relative
                pairs.check(found and '..' not in caller and (pairs.ROOT / caller).is_file(), 'unexpected caller')
                callers[caller].update(all=int(total), page=int(page))
        for caller, counts in sorted(callers.items()):
            by_file.append(dict(case=case, invocation=i, caller=caller, **counts))
        for domain, counts in zip(providers.DOMAINS, counters):
            pairs.check(counts['sheets'] > 0, f'absent sheets {name}')
            resolved = sum(totals[domain] for totals in callers.values())
            pairs.check(resolved == reference[domain + '_resolved_calls'], f'changed resolved calls {name}')
            pairs.check(counts['requests'] == reference[domain + '_named_calls'], f'changed requests {name}')
            pairs.check(counts['returned'] == reference[domain + '_named_entries'], f'changed entries {name}')
            pairs.check(counts['created'] <= counts['sheets'] and counts['created'] <= counts['requests'], 'bad slice count')
            pairs.check(counts['created_inherited'] <= reference[domain + '_named_inherited'], 'bad provider count')
            rows.append(dict(case=case, invocation=i, domain=domain, **counts))
    pairs.write_csv(pairs.OUT / 'lists.csv', rows)
    pairs.write_csv(pairs.OUT / 'callers.csv', by_file)


if __name__ == '__main__':
    if sys.argv[1:] == ['build']:
        pairs.build('lists-candidate', variants.FILES, instrument)
    elif sys.argv[1:] == ['run']:
        pairs.run('lists', ('candidate',), pairs.SMALL + pairs.LARGE, prefix='lists-')
    elif sys.argv[1:] == ['collect']:
        collect()
    else:
        raise SystemExit('usage: lists.py build|run|collect')
