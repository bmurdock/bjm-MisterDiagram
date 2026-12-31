//! Exact identities, local to one call to install_inheritance on an immutable document.
//! Pointer values stay in memory. They are compared, never dereferenced or printed.
use super::*;
use std::ptr::from_ref;

type Member = (Rc<str>, String, Scope, *const Cell, Option<*const Section>, Option<*const Row>);
type Table = Vec<Member>;

#[derive(Default)]
struct Groups {
    tables: BTreeMap<Table, usize>,
    overlaps: usize,
    overlap_shapes: usize,
}

thread_local! {
    static ENABLED: bool = std::env::var_os("MD39_TABLES").is_some();
    static GROUPS: RefCell<BTreeMap<(&'static str, &'static str), Groups>> = RefCell::default();
}

pub(super) fn observe(
    phase: &'static str,
    scope: Scope,
    table: &Effective<'_>,
    locals: Option<&Vec<NamedCell<'_>>>,
) {
    if !ENABLED.with(|v| *v) {
        return;
    }
    let kind = match scope {
        Scope::PageShape { .. } => "page",
        Scope::MasterShape { .. } => "master",
        _ => return,
    };
    let local: BTreeSet<_> = locals.into_iter().flatten().map(|n| n.name.to_ascii_lowercase()).collect();
    let members: Table = table.cells.iter().filter(|(_, e)| e.origin != scope).map(|(key, e)| {
        let n = &e.named;
        (key.clone(), n.name.clone(), e.origin, from_ref(n.cell), n.section.map(from_ref), n.row.map(from_ref))
    }).collect();
    let overlaps = members.iter().filter(|m| local.contains(m.0.as_ref())).count();
    GROUPS.with_borrow_mut(|all| {
        for domain in [kind, "all"] {
            let g = all.entry((domain, phase)).or_default();
            g.overlaps += overlaps;
            g.overlap_shapes += usize::from(overlaps > 0);
            *g.tables.entry(members.clone()).or_default() += 1;
        }
    });
}

pub(super) fn report() {
    if !ENABLED.with(|v| *v) {
        return;
    }
    GROUPS.with_borrow_mut(|all| {
        for ((domain, phase), g) in std::mem::take(all) {
            let mut shapes = 0;
            let mut empty = 0;
            let mut total = 0;
            let mut stored = 0;
            let mut shared = 0;
            let mut largest = 0;
            let mut repeats = 0;
            for (members, count) in &g.tables {
                shapes += count;
                if members.is_empty() {
                    empty += count;
                    continue;
                }
                total += count * members.len();
                stored += members.len();
                if *count > 1 {
                    shared += count;
                    repeats += count - 1;
                }
                largest = largest.max(*count);
            }
            eprintln!("B tables {domain} {phase} {shapes} {empty} {} {shared} {repeats} {largest} {total} {stored} {} {}",
                g.tables.len() - usize::from(empty > 0), g.overlaps, g.overlap_shapes);
        }
    });
}
