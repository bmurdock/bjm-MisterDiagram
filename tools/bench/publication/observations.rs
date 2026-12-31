//! Aggregate exact model deltas only in separate diagnostic replays (MIT OR Apache-2.0).
//! No model clones, evaluator calls, cache writes, input strings or IDs in the output.
use misterdiagram_model::{Cell, Connect, Document, Shape, Sheet, meter};
use misterdiagram_vsdx::evaluate::Scope;
use std::collections::{BTreeMap, BTreeSet};
use std::io::Write as _;

type Changed = BTreeSet<Scope>;

#[derive(Default, serde::Serialize)]
struct Delta {
    shapes: usize,
    created: usize,
    deleted: usize,
    modified: usize,
    outside_direct: usize,
    sheets: usize,
    changed_sheets: usize,
    text: usize,
    geometry: usize,
    connector_geometry: usize,
    cell_add: usize,
    cell_drop: usize,
    cell_edit: usize,
    formula: usize,
    stored: usize,
    units: usize,
    error: usize,
    other_attrs: usize,
    override_add: usize,
    override_drop: usize,
    connection_lists: usize,
    relationships: usize,
    colors_added: usize,
    colors_changed: usize,
    colors_removed: usize,
    same_page_vectors: usize,
    incomplete: bool,
}

// The generated examples have unique sheet IDs and unambiguous row/cell keys.
// Reject ambiguous input as a measurement failure, never coalesce a duplicate.
#[derive(Default)]
struct Inventory<'a> {
    sheets: BTreeMap<Scope, &'a Sheet>,
    shapes: BTreeMap<Scope, &'a Shape>,
    links: BTreeMap<Scope, &'a [Connect]>,
}

fn inventory(doc: &Document) -> Option<Inventory<'_>> {
    let mut out = Inventory::default();
    out.sheets.insert(Scope::Document, &doc.document_sheet);
    for s in &doc.styles {
        if out.sheets.insert(Scope::Style(s.id), &s.sheet).is_some() {
            return None;
        }
    }
    let pages = doc.pages.iter().map(|p| (Scope::Page(p.id), &p.sheet, &p.shapes, &p.connects));
    let masters = doc.masters.iter().map(|m| (Scope::Master(m.id), &m.sheet, &m.shapes, &m.connects));
    for (owner, sheet, shapes, links) in pages.chain(masters) {
        if out.sheets.insert(owner, sheet).is_some() || shapes.len() > 10_000 {
            return None;
        }
        out.links.insert(owner, links);
        let mut pending = shapes.iter().collect::<Vec<_>>();
        while let Some(s) = pending.pop() {
            let scope = match owner {
                Scope::Page(page) => Scope::PageShape { page, shape: s.id },
                Scope::Master(master) => Scope::MasterShape { master, shape: s.id },
                _ => return None,
            };
            if out.shapes.len() + pending.len() + s.shapes.len() >= 10_000 || out.sheets.insert(scope, &s.sheet).is_some() {
                return None;
            }
            out.shapes.insert(scope, s);
            pending.extend(&s.shapes);
        }
    }
    Some(out)
}

type Address<'a> = (Option<(&'a str, Option<u32>)>, Option<(Option<&'a str>, Option<u32>)>, &'a str);
fn cells<'a>(sheet: Option<&'a Sheet>) -> Option<BTreeMap<Address<'a>, &'a Cell>> {
    let mut out = BTreeMap::new();
    let mut insert = |section, row, values: &'a [Cell]| {
        for c in values {
            if out.len() >= 100_000 || out.insert((section, row, c.name.as_str()), c).is_some() {
                return None;
            }
        }
        Some(())
    };
    if let Some(sheet) = sheet {
        insert(None, None, &sheet.cells)?;
        for s in &sheet.sections {
            let key = Some((s.name.as_str(), s.index));
            insert(key, None, &s.cells)?;
            for row in &s.rows {
                insert(key, Some((row.name.as_deref(), row.index)), &row.cells)?;
            }
        }
    }
    Some(out)
}

fn measure(d: &mut Delta, before: &Document, after: &Document, direct: Option<&Changed>) -> Option<Changed> {
    let a = inventory(before)?;
    let b = inventory(after)?;
    d.shapes = b.shapes.len();
    d.sheets = b.sheets.len();
    let mut changed = Changed::new();
    for key in a.shapes.keys().chain(b.shapes.keys().filter(|k| !a.shapes.contains_key(k))) {
        match (a.shapes.get(key), b.shapes.get(key)) {
            (None, Some(_)) => d.created += 1,
            (Some(_), None) => d.deleted += 1,
            (Some(old), Some(new)) if old != new => {
                d.modified += 1;
                d.text += usize::from(old.text != new.text);
                fn geometry(s: &Shape) -> impl Iterator<Item = &misterdiagram_model::Section> {
                    s.sheet.sections.iter().filter(|v| v.name == "Geometry")
                }
                if !geometry(old).eq(geometry(new)) {
                    d.geometry += 1;
                    d.connector_geometry += usize::from(old.sheet.cell("BeginX").is_some() || new.sheet.cell("BeginX").is_some());
                }
            }
            _ => continue,
        }
        changed.insert(*key);
    }
    if let Some(direct) = direct {
        d.outside_direct = changed.difference(direct).count();
    }
    for key in a.sheets.keys().chain(b.sheets.keys().filter(|k| !a.sheets.contains_key(k))) {
        let (old, new) = (a.sheets.get(key).copied(), b.sheets.get(key).copied());
        if old == new {
            continue;
        }
        d.changed_sheets += 1;
        let left = cells(old)?;
        let right = cells(new)?;
        let added = right.keys().filter(|k| !left.contains_key(k)).count();
        let removed = left.keys().filter(|k| !right.contains_key(k)).count();
        d.cell_add += added;
        d.cell_drop += removed;
        if old.is_some() && new.is_some() && b.shapes.get(key).is_some_and(|s| s.master.is_some() || s.master_shape.is_some()) {
            d.override_add += added;
            d.override_drop += removed;
        }
        for (addr, x) in left {
            if let Some(&y) = right.get(&addr)
                && x != y
            {
                d.cell_edit += 1;
                d.formula += usize::from(x.formula != y.formula);
                d.stored += usize::from(x.value != y.value);
                d.units += usize::from(x.units != y.units);
                d.error += usize::from(x.error != y.error);
                d.other_attrs += usize::from(x.attributes != y.attributes || x.ref_by != y.ref_by);
            }
        }
    }
    d.connection_lists = a
        .links
        .keys()
        .chain(b.links.keys().filter(|k| !a.links.contains_key(k)))
        .filter(|k| a.links.get(k).copied().unwrap_or_default() != b.links.get(k).copied().unwrap_or_default())
        .count();
    d.relationships = before
        .parts
        .keys()
        .chain(after.parts.keys().filter(|k| !before.parts.contains_key(*k)))
        .filter(|k| {
            before.parts.get(*k).map(|p| p.relationships.as_slice()).unwrap_or_default()
                != after.parts.get(*k).map(|p| p.relationships.as_slice()).unwrap_or_default()
        })
        .count()
        + usize::from(before.root_relationships != after.root_relationships);
    d.colors_added = after.colors.keys().filter(|k| !before.colors.contains_key(k)).count();
    d.colors_removed = before.colors.keys().filter(|k| !after.colors.contains_key(k)).count();
    d.colors_changed = after.colors.iter().filter(|(k, v)| before.colors.get(k).is_some_and(|old| old != *v)).count();
    d.same_page_vectors = before.pages.iter().zip(&after.pages).filter(|(a, b)| a.id == b.id && a.shapes.ptr_eq(&b.shapes)).count();
    Some(changed)
}

pub(crate) fn compare(kind: &str, before: &Document, after: &Document, direct: Option<&Changed>) -> Option<Changed> {
    if !meter::detail() {
        return None;
    }
    let mut delta = Delta::default();
    let changed = measure(&mut delta, before, after, direct);
    delta.incomplete = changed.is_none();
    let _ = writeln!(std::io::stderr().lock(), "{}", serde_json::json!({"kind":kind, "delta":delta}));
    changed
}
