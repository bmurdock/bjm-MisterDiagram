#!/usr/bin/env python3
"""Observe every successful command and every index build outside timing trials. MIT OR Apache-2.0."""
import json
import sys

import pairs
import providers
import variants


def instrument(source):
    if source.name == 'strict-reference':
        providers.instrument(source)
    else:
        variants.configure(source)

    def add(file, anchor, text, before=False):
        path = source / file
        data = path.read_text()
        pairs.check(data.count(anchor) == 1, f'ambiguous site {file}: {anchor}')
        path.write_text(data.replace(anchor, text + '\n' + anchor if before else anchor + '\n' + text))

    add(variants.FILES[1], '        Ok(())\n    }\n    fn master_links', '''
        eprintln!("B index {} {} {} {}", count.cells, count.name_bytes, self.cells.len(), self.indexed_name_bytes);''', True)
    engine = 'crates/engine/src/lib.rs'
    add(engine, 'published = true;', 'eprintln!("B publish");')
    add(engine, 'Ok(result) => result,\n            Err(payload) => Err(EngineError::Internal(id.into(), guard::panic_message(payload.as_ref()))),\n        }',
        '''.inspect(|value| eprintln!("B reply {}", serde_json::json!({
            "id":id,"value":value,"selection":format!("{:?}", self.selection),
            "journal":self.journal().len(),"undo":self.undo.len(),"redo":self.redo.len(),
            "revision":self.revision,"unsaved":self.has_unsaved_changes()
        })))''')


def events(path, package):
    stream = []
    counts = dict(builds=0, charged_cells=0, charged_bytes=0, indexed=0, indexed_bytes=0, publications=0, replies=0, saves=0)
    for line in path.read_text().splitlines():
        if line.startswith('B index '):
            counts['builds'] += 1
            for key, n in zip(('charged_cells', 'charged_bytes', 'indexed', 'indexed_bytes'), line.split()[2:], strict=True):
                counts[key] += int(n)
            stream.append(line)
        elif line == 'B publish':
            counts['publications'] += 1
            stream.append(line)
        elif line.startswith('B reply '):
            reply = json.loads(line[8:])
            counts['replies'] += 1
            if reply['id'] == 'file.save':
                reply['value'] = pairs.validate_save(reply['value'], package)
                counts['saves'] += 1
            stream.append(reply)
    pairs.check(counts['builds'] and counts['saves'] == 1, f'incomplete trace {path}')
    return stream, counts


def verify():
    trial = pairs.OUT / 'strict'
    rows = []
    for case in pairs.SMALL + pairs.LARGE:
        records = pairs.collect(trial, case)
        for inv in records[::len(pairs.LABELS)]:
            i = inv['invocation']
            filename = f'{case}-chunk-{i}.vsdx' if case == 'shapes-377' else f'{case}.vsdx'
            reference = None
            for label in pairs.LABELS:
                folder = trial / label
                stream, counts = events(folder / f'{case}-{i-1}.stderr', folder / filename)
                pairs.check(counts['replies'] >= inv['commands'] + 1, f'missing replies {case} {i}')
                if reference is not None:
                    pairs.check(stream == reference, f'changed command, publication or charge {case} {i} {label}')
                reference = stream
                measured = next(r for r in records if r['invocation'] == i and r['variant'] == label)
                rows.append(dict(case=case, invocation=i, variant=label, diagnostic_s=measured['wall_s'], **counts))
    pairs.write_csv(pairs.OUT / 'strict.csv', rows)
    print(f'{len(rows)} complete command streams checked')


if __name__ == '__main__':
    if sys.argv[1:] == ['build']:
        for label in pairs.LABELS:
            pairs.build('strict-' + label, () if label == 'reference' else variants.FILES, instrument)
    elif sys.argv[1:] == ['run']:
        pairs.run('strict', pairs.LABELS, pairs.SMALL + pairs.LARGE, prefix='strict-')
    elif sys.argv[1:] == ['verify']:
        verify()
    else:
        raise SystemExit('usage: strict.py build|run|verify')
