//! Ordered effective cells for one immutable evaluator. Reuse the resolver's source
//! metadata and allocate the public enumeration slice only on first request.
use super::{Effective, Entry, Evaluator, Key, NamedCell, Scope};
use std::{
    cell::OnceCell,
    cmp::Ordering,
    collections::{BTreeMap, btree_map},
    rc::Rc,
};

#[cfg(test)]
mod tests;

type Entries<'a> = Vec<(Rc<str>, Entry<'a>)>;
pub(super) type Base<'a> = Option<Rc<Entries<'a>>>;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Group {
    Styles([Option<u32>; 3]),
    Master(Scope),
}

/// Only page shapes can use a base. Neither a style nor a master can depend on a
/// page shape, so every recursively inherited sheet is still a complete map.
impl Evaluator<'_> {
    pub(super) fn provider_group(&self, scope: Scope) -> Option<Group> {
        if !matches!(scope, Scope::PageShape { .. }) || self.inheritance.errors.contains_key(&scope) {
            return None;
        }
        if let Some(master) = self.master_source(scope) {
            return Some(Group::Master(master));
        }
        let shape = self.shape(scope)?;
        // These section prefixes cannot match a formatting category in defaults_walk.
        // A local formatting cell can still replace an individual style provider.
        if shape.master.is_some()
            || shape.master_shape.is_some()
            || self.inheritance.instances.contains_key(&scope)
            || !shape.sheet.sections.iter().all(|s| {
                matches!(s.name.as_str(), "Geometry" | "Property" | "Connection" | "User") && !s.deleted && s.rows.iter().all(|r| !r.deleted)
            })
        {
            return None;
        }
        Some(Group::Styles([shape.line_style, shape.fill_style, shape.text_style]))
    }
}

#[derive(Default)]
pub(super) struct Resolution<'a> {
    pub(super) sheets: BTreeMap<Scope, Rc<Effective<'a>>>,
    bases: BTreeMap<Group, Rc<Entries<'a>>>,
}

impl<'a> Resolution<'a> {
    pub(super) fn styles(&self, group: Group) -> Base<'a> {
        match group {
            Group::Styles(_) => self.bases.get(&group).cloned(),
            Group::Master(_) => None,
        }
    }

    pub(super) fn share(&mut self, group: Group, sheet: &mut Effective<'a>) {
        if sheet.base.is_some() || sheet.cells.is_empty() {
            return;
        }
        // For master instances, resolve the whole chain and all masks first.
        // The group is only a hint. Check every provider, including its original
        // row, section, spelling and source cell (one immutable NamedCell).
        match self.bases.entry(group) {
            btree_map::Entry::Vacant(slot) => {
                let entries = std::mem::take(&mut sheet.cells).into_iter().collect();
                sheet.base = Some(slot.insert(Rc::new(entries)).clone());
            }
            btree_map::Entry::Occupied(slot) => {
                let base = slot.get();
                if sheet.cells.len() == base.len()
                    && sheet
                        .cells
                        .iter()
                        .zip(base.iter())
                        .all(|((k, e), (key, source))| k == key && e.origin == source.origin && Rc::ptr_eq(&e.named, &source.named))
                {
                    sheet.cells.clear();
                    sheet.base = Some(base.clone());
                }
            }
        }
    }
}

fn find<'s, 'a>(entries: &'s [(Rc<str>, Entry<'a>)], name: &str) -> Option<&'s Entry<'a>> {
    let at = entries.binary_search_by(|(k, _)| k.as_ref().cmp(name)).ok()?;
    entries.get(at).map(|(_, e)| e)
}

/// A collision emits exactly one entry, with its local spelling and metadata.
/// Budgets, index admission and public enumeration see the same ordered stream.
fn merged<'s, 'a: 's>(
    base: &'s Base<'a>,
    local: impl Iterator<Item = (&'s Rc<str>, &'s Entry<'a>)> + 's,
) -> impl Iterator<Item = &'s Entry<'a>> + 's {
    let mut inherited = base.iter().flat_map(|v| v.iter()).peekable();
    let mut local = local.peekable();
    std::iter::from_fn(move || {
        if let Some((key, _)) = inherited.peek() {
            match local.peek().map(|(k, _)| (*k).cmp(key)) {
                None | Some(Ordering::Greater) => return inherited.next().map(|(_, entry)| entry),
                Some(Ordering::Equal) => {
                    inherited.next();
                }
                Some(Ordering::Less) => {}
            }
        }
        local.next().map(|(_, entry)| entry)
    })
}

impl<'a> Effective<'a> {
    pub(super) fn ordered(&self) -> impl Iterator<Item = &Entry<'a>> {
        merged(&self.base, self.cells.iter())
    }
    pub(super) fn has_base_key(&self, name: &str) -> bool {
        self.base.as_ref().is_some_and(|entries| find(entries, name).is_some())
    }
}

#[derive(Default)]
pub(in crate::evaluate) struct Index<'a> {
    sheets: BTreeMap<Scope, Table<'a>>,
    pub(super) len: usize,
}

struct Table<'a> {
    base: Base<'a>,
    entries: Entries<'a>,
    names: OnceCell<Vec<NamedCell<'a>>>,
}

impl<'a> Index<'a> {
    pub(super) fn insert(&mut self, scope: Scope, base: Base<'a>, entries: BTreeMap<Rc<str>, Entry<'a>>) {
        self.sheets.insert(scope, Table { base, entries: entries.into_iter().collect(), names: OnceCell::new() });
    }

    pub(in crate::evaluate) fn len(&self) -> usize {
        self.len
    }

    fn entry(&self, key: &Key) -> Option<&Entry<'a>> {
        let table = self.sheets.get(&key.scope)?;
        find(&table.entries, &key.name).or_else(|| find(table.base.as_ref()?, &key.name))
    }

    pub(in crate::evaluate) fn cell(&self, key: &Key) -> Option<&'a super::Cell> {
        self.entry(key).map(|entry| entry.named.cell)
    }

    pub(super) fn origin(&self, key: &Key) -> Option<Scope> {
        self.entry(key).map(|entry| entry.origin)
    }

    pub(in crate::evaluate) fn names(&self, scope: Scope) -> &[NamedCell<'a>] {
        let Some(table) = self.sheets.get(&scope) else { return &[] };
        table.names.get_or_init(|| merged(&table.base, table.entries.iter().map(|(k, e)| (k, e))).map(|e| (*e.named).clone()).collect())
    }
}
