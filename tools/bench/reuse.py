#!/usr/bin/env python3
"""Experiment 2A. Release builds, plus a separate differential observer. MIT OR Apache-2.0."""
import json
import os
import shutil
import subprocess
import sys

import pairs

FILES = ('crates/engine/src/content.rs', 'crates/engine/src/edit.rs', 'crates/engine/src/sheet.rs')
TRACE = ('trace-reference', 'trace-candidate')


def instrument(source):
    """Patch fresh, pinned disposable archives only. No instrumentation in measured binaries."""
    def insert(path, anchor, text, before=False):
        file = source / path
        data = file.read_text()
        pairs.check(data.count(anchor) == 1, f'source drift: {path}: {anchor}')
        file.write_text(data.replace(anchor, text + '\n' + anchor if before else anchor + '\n' + text))

    evaluator = 'crates/vsdx/src/evaluate.rs'
    insert(evaluator, 'result.install_inheritance()?;', 'let local = result.cells.len();', before=True)
    insert(evaluator, 'result.lookup_ready = true;',
           'eprintln!("A build {local} {} {}", result.cells.len(), result.indexed_name_bytes);')
    insert(evaluator, 'let result = self.evaluate_inner(scope, name);', '''
        if name.starts_with("Prop.") && (name.ends_with(".Type") || name.ends_with(".Format")) {
            eprintln!("A read {scope:?} {name:?} {result:?} {} {} {} {} {} {} {} {} {}",
                self.work, self.eval_work, self.dependency_count, self.dependency_bytes, self.graph_incomplete,
                self.assignments, self.values.len(), self.palette.len(), self.revision);
        }''')
    insert(FILES[0], 'pub(crate) fn set_data(s: &mut Session, p: &Value) -> Result<Value> {', '''
        struct Exit;
        impl Drop for Exit { fn drop(&mut self) { eprintln!("A leave"); } }
        eprintln!("A enter");
        let _exit = Exit;''')
    session = 'crates/engine/src/lib.rs'
    insert(session, 'published = true;', 'eprintln!("A publish");')
    insert(session, 'Ok(result) => result,\n            Err(payload) => Err(EngineError::Internal(id.into(), guard::panic_message(payload.as_ref()))),\n        }',
           '''.inspect(|value| eprintln!("A reply {}", serde_json::json!({
               "id":id,"value":value,"selection":format!("{:?}", self.selection),
               "journal":self.journal().len(),"undo":self.undo.len(),"redo":self.redo.len(),
               "revision":self.revision,"unsaved":self.has_unsaved_changes()
           })))''')


def stream(path, package, expected):
    """Collapse only the redundant same-input builds. Preserve global event order."""
    events, handler, active = [], [], False
    summary = dict(builds=0, handler_builds=0, assignments=0, publications=0, replies=0,
                   local=0, effective=0, indexed_bytes=0, type_or_format_reads=0, saves=0)
    for line in path.read_text().splitlines():
        if not line.startswith('A '):
            continue
        event = line[2:]
        if event == 'enter':
            pairs.check(not active, 'unexpected nested assignment')
            active = True
            summary['assignments'] += 1
        elif event == 'leave':
            pairs.check(active and len(handler) in expected and len(set(handler)) <= 1,
                        f'{path} unexpected handler builds {handler}')
            if package is None:
                key = f'calls_with_{len(handler)}_builds'
                summary[key] = summary.get(key, 0) + 1
            active = False
            handler.clear()
        elif event.startswith('build '):
            _, local, effective, size = event.split()
            summary['builds'] += 1
            summary['local'] += int(local)
            summary['effective'] += int(effective)
            summary['indexed_bytes'] += int(size)
            if active:
                summary['handler_builds'] += 1
                handler.append(event)
                if len(handler) > 1:
                    continue
        elif event.startswith('read '):
            if active:
                summary['type_or_format_reads'] += 1
        elif event == 'publish':
            summary['publications'] += 1
        elif event.startswith('reply '):
            event = json.loads(event[6:])
            summary['replies'] += 1
            if event['id'] == 'file.save':
                event['value'] = pairs.validate_save(event['value'], package)
                summary['saves'] += 1
        else:
            raise ValueError(f'unknown observation: {event}')
        events.append(event)
    pairs.check(not active and summary['builds'] and summary['saves'] == int(package is not None), f'incomplete trace {path}')
    return events, summary


def regressions():
    """Run identical authoring tests, including failures and the fourth list-address lookup."""
    before = None
    rows = []
    for label, allowed in zip(TRACE, (range(5), range(2))):
        tree = pairs.OUT / label
        tests = 'crates/engine/tests/authoring.rs'
        shutil.copyfile(pairs.ROOT / tests, tree / tests)
        path = tree / 'regressions.stderr'
        with path.open('w') as err:
            subprocess.run(['cargo', 'test', '--locked', '--release', '-p', 'misterdiagram-engine', '--test', 'authoring',
                            'data_set_', '--', '--nocapture', '--test-threads=1'], cwd=tree, stderr=err, check=True,
                           env=dict(os.environ, CRAFT_FONTS_DIR='', CARGO_TARGET_DIR=str(tree / 'target')))
        events, counts = stream(path, None, allowed)
        pairs.check(counts['assignments'] and counts['type_or_format_reads'], 'no observed assignments')
        pairs.check(before is None or events == before, 'regression event mismatch')
        before = events
        rows.append(dict(variant=label, **counts))
    pairs.write_csv(pairs.OUT / 'regressions.csv', rows)


def verify():
    trial = pairs.OUT / 'diagnostic'
    rows = []
    for case in pairs.SMALL + pairs.LARGE:
        checks = pairs.collect(trial, case)
        for inv in checks[::2]:
            i = inv['invocation']
            filename = f'{case}-chunk-{i}.vsdx' if case == 'shapes-377' else f'{case}.vsdx'
            before = None
            for label, expected in zip(TRACE, (3, 1)):
                folder = trial / label
                events, counts = stream(folder / f'{case}-{i-1}.stderr', folder / filename, (expected,))
                pairs.check(counts['assignments'] == inv['assignments'] == counts['type_or_format_reads'],
                            f'wrong assignment count: {folder}/{case}-{i}')
                if before is not None:
                    pairs.check(events == before, f'changed event stream {case}-{i}')
                before = events
                pairs.packages(pairs.OUT / 'small-01' / 'reference' / filename if case in pairs.SMALL else
                               pairs.OUT / 'large-01' / 'reference' / filename, folder / filename)
                measured = next(r for r in checks if r['invocation'] == i and r['variant'] == label)
                rows.append(dict(case=case, invocation=i, variant=label, diagnostic_s=measured['wall_s'], **counts))
    pairs.write_csv(pairs.OUT / 'counts.csv', rows)


if __name__ == '__main__':
    if sys.argv[1:] == ['build']:
        for label in pairs.LABELS + TRACE:
            pairs.build(label, FILES if label.endswith('candidate') else (), instrument if label in TRACE else None)
    elif sys.argv[1:] == ['diagnostic']:
        pairs.run('diagnostic', TRACE, pairs.SMALL + pairs.LARGE)
    elif sys.argv[1:] == ['regressions']:
        regressions()
    elif sys.argv[1:] == ['verify']:
        verify()
    else:
        raise SystemExit('usage: reuse.py build|diagnostic|regressions|verify')
