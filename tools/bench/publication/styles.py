#!/usr/bin/env python3
"""Observe pre-local inheritance on generated reference saves. MIT OR Apache-2.0."""
from collections import Counter
import os
import subprocess

from build import OUT, extract
from run import SMALL, LARGE

# A separate archive, no command sessions or value queries. Report what the
# ordinary upstream resolver built before applying local cells and row masks.
SITE = '        if let Some(sheet) = self.sheets.get(&scope).copied() {'
OBSERVE = r'''
        if matches!(scope, Scope::PageShape { .. }) && let Some(shape) = self.shape(scope) {
            let master = self.master_source(scope);
            let group = (master, shape.line_style, shape.fill_style, shape.text_style);
            let secs = &shape.sheet.sections;
            let local = locals.get(&scope).map_or(&[][..], Vec::as_slice);
            let plain = !self.inheritance.instances.contains_key(&scope)
                && master.is_none() && shape.master.is_none() && shape.master_shape.is_none();
            let usable = !self.inheritance.errors.contains_key(&scope) && effective.cells.len() <= 512;
            let geometry = secs.iter().all(|s| !s.deleted && s.name == "Geometry" && s.rows.iter().all(|r| !r.deleted));
            let conflicts = local.iter().filter(|n| effective.cells.contains_key(n.name.to_ascii_lowercase().as_str())).count();
            let only_pins = local.len() == 2 && ["PinX","PinY"].iter().all(|name| local.iter().any(|n|
                n.name == *name && n.section.is_none() && n.cell.formula.is_none() && n.cell.value.is_some() && n.cell.error.is_none()));
            println!("{group:?}|{} {} {} {} {} {} {} {}",
                plain as u8, master.is_some() as u8, usable as u8, geometry as u8, secs.is_empty() as u8,
                conflicts, effective.cells.len(), only_pins as u8);
        }
'''
DRIVER = '''
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let path = std::env::args_os().nth(1).ok_or("expected generated checkpoint")?;
    let doc = misterdiagram_vsdx::read(path)?;
    let index = misterdiagram_vsdx::evaluate::Evaluator::new(&doc).map_err(|e| e.to_string())?;
    let n = index.scopes().filter(|s| matches!(s, misterdiagram_vsdx::evaluate::Scope::PageShape { .. })).count();
    println!("total {n}");
    Ok(())
}
'''


def build():
    source = OUT / 'styles'
    extract(source)
    crate = source / 'crates/vsdx'
    path = crate / 'src/evaluate/inherit.rs'
    text = path.read_text()
    if text.count(SITE) != 1:
        raise ValueError('expected one pre-local observation site')
    path.write_text(text.replace(SITE, OBSERVE + SITE))
    examples = crate / 'examples'
    examples.mkdir(exist_ok=True)
    (examples / 'style-census.rs').write_text(DRIVER)
    env = dict(os.environ, CRAFT_FONTS_DIR='', CARGO_TARGET_DIR=str(source / 'target'))
    subprocess.run(['cargo', 'build', '--locked', '-p', 'misterdiagram-vsdx', '--example', 'style-census'],
                   cwd=source, env=env, check=True)
    return source / 'target/debug/examples/style-census'


def checkpoints():
    for case in SMALL + LARGE:
        for i in range(1, 11 if case == 'shapes-377' else 2):
            stem = f'{case}-chunk-{i}' if case == 'shapes-377' else case
            yield case, i, OUT / 'reference-3' / (stem + '.vsdx')
    yield 'placement-witness', 1, OUT / 'reference-witness/instances.vsdx'


def replays(case):
    return ('probe-witness',) if case == 'placement-witness' else ('probe-3', 'detail-3')


def tally(case, invocation, path):
    counts = Counter()
    seen = set()
    with path.open() as stream:
        for line in stream:
            if line.startswith('total '):
                if int(line.split()[1]) != counts['shapes'] or stream.read(1):
                    raise ValueError('checkpoint census mismatch')
                break
            if counts['shapes'] >= 4096 or len(line) > 512:
                raise ValueError('checkpoint census limit')
            group, fields = line.split('|')
            plain, master, usable, geometry, empty, collisions, providers, pins = map(int, fields.split())
            counts['shapes'] += 1
            counts['plain'] += plain
            counts['resolved_master'] += master
            counts['prelocal_keys'] += providers
            counts['overlap_keys'] += collisions
            counts['overlap_shapes'] += int(collisions > 0)
            if not usable or not ((plain and geometry) or (master and empty)):
                continue
            kind = 'plain' if plain else 'master'
            counts[kind + '_screen'] += 1
            if group in seen:
                counts[kind + '_repeat'] += 1
                counts[kind + '_disjoint_repeat'] += int(collisions == 0)
                counts['repeated_pins'] += int(master and pins)
            seen.add(group)
        else:
            raise ValueError('missing census total')
    fields = ('shapes plain resolved_master prelocal_keys overlap_keys overlap_shapes plain_screen plain_repeat '
              'plain_disjoint_repeat master_screen master_repeat master_disjoint_repeat repeated_pins')
    return dict(case=case, invocation=invocation, **{k: counts[k] for k in fields.split()})


def rows():
    for case, invocation, _ in checkpoints():
        path = OUT / 'styles' / f'{case}-{invocation}.txt'
        counts = tally(case, invocation, path)
        expected = path.read_bytes()
        for label in replays(case):
            other = path.with_suffix(f'.{label}.txt')
            if other.stat().st_size != len(expected) or expected != other.read_bytes():
                raise ValueError(f'provider observations differ on {case} {invocation} {label}')
        yield dict(counts, matching_replays=len(replays(case)))


if __name__ == '__main__':
    binary = build()
    for case, invocation, saved in checkpoints():
        path = OUT / 'styles' / f'{case}-{invocation}.txt'
        with path.open('x') as output:
            subprocess.run([binary, saved], stdout=output, check=True)
        for label in replays(case):
            with path.with_suffix(f'.{label}.txt').open('x') as output:
                subprocess.run([binary, OUT / label / saved.name], stdout=output, check=True)
    print('Checked', len(list(rows())), 'generated checkpoints')
