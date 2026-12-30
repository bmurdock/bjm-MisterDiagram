//! Source caches and dependency dirtiness for a model-driven save.
//! https://learn.microsoft.com/en-us/office/client-developer/visio/cell-elementvisio-xml
use super::*;

pub(super) type CellKey = (Scope, String);
pub(super) struct MovedShape<'a> {
    pub element: &'a XmlElement,
    pub namespaces: Vec<(&'a str, &'a str)>,
}

/// Opaque values can reference prefixes without using them in element or
/// attribute names. Carry the old group bindings, outermost first, so nearer
/// declarations (including the shape's own) take precedence on the new parent.
/// https://www.w3.org/TR/xmlschema-2/#QName
fn inherited_namespaces<'a>(
    bindings: &[(&'a str, &'a str)],
    entries_left: &mut usize,
    bytes_left: &mut usize,
) -> Result<Vec<(&'a str, &'a str)>, WriteError> {
    // One wide group may have many children. Bound the fan-out before copying.
    *entries_left = entries_left.checked_sub(bindings.len()).ok_or_else(|| error("shape namespace count limit"))?;
    for (name, value) in bindings {
        let size = name.len().saturating_add(value.len()).saturating_add(4);
        *bytes_left = bytes_left.checked_sub(size).ok_or_else(|| error("shape namespace byte limit"))?;
    }
    Ok(bindings.to_vec())
}

#[derive(Default)]
pub(super) struct SourceState<'a> {
    pub changed: BTreeSet<CellKey>,
    pub contexts: BTreeSet<Scope>,
    pub reparented: BTreeMap<Scope, MovedShape<'a>>,
    pub removed: BTreeSet<Scope>,
}

fn listing_index<'a>(doc: &'a Document, listing: &str, item: &str) -> BTreeMap<u32, &'a XmlElement> {
    doc.parts
        .values()
        .filter(|p| !p.bytes.is_empty())
        .filter_map(|p| p.xml.as_ref())
        .find(|e| e.is_visio(listing))
        .map(|root| super::first_children_by_id(root, item))
        .unwrap_or_default()
}

impl<'a> SourceState<'a> {
    pub fn new(doc: &'a Document, evaluator: &Evaluator<'_>) -> Result<Self, WriteError> {
        let mut original: BTreeMap<CellKey, std::collections::VecDeque<_>> = BTreeMap::new();
        let mut original_count = 0usize;
        let mut contexts = BTreeSet::new();
        let mut reparented = BTreeMap::new();
        let mut entries_left = crate::MAX_RETAINED_XML_NODES;
        let mut sheets = BTreeMap::new();
        let mut colors_changed = false;
        let mut fonts_changed = false;
        if let Some(root) = source(doc, &doc.main_part).filter(|_| doc.parts.get(&doc.main_part).is_some_and(|p| !p.bytes.is_empty())) {
            let old_colors: BTreeMap<_, _> = root
                .child("Colors")
                .into_iter()
                .flat_map(|e| e.elements())
                .filter(|e| e.is_visio("ColorEntry"))
                .filter_map(|e| Some((e.attr("IX")?.parse::<u32>().ok()?, e.attr("RGB")?.to_string())))
                .collect();
            colors_changed = old_colors != doc.colors;
            fonts_changed = crate::face_names(root).map_err(|e| error(e.to_string()))? != doc.face_names;
            if let Some(sheet) = root.child("DocumentSheet") {
                sheets.insert(Scope::Document, sheet);
            }
            if let Some(styles) = root.child("StyleSheets") {
                for style in styles.elements().filter(|e| e.is_visio("StyleSheet")) {
                    if let Some(id) = style.attr("ID").and_then(|n| n.parse().ok()) {
                        sheets.insert(Scope::Style(id), style);
                    }
                }
            }
        }
        let page_listing = listing_index(doc, "Pages", "Page");
        let master_listing = listing_index(doc, "Masters", "Master");
        let mut removed: BTreeSet<_> = page_listing.keys().copied().map(Scope::Page).filter(|scope| evaluator.sheet(*scope).is_none()).collect();
        for (kind, path, id) in doc.pages.iter().map(|p| (false, &p.part, p.id)).chain(doc.masters.iter().map(|m| (true, &m.part, m.id))) {
            let parent = if kind { Scope::Master(id) } else { Scope::Page(id) };
            let old = if kind { master_listing.get(&id).copied() } else { page_listing.get(&id).copied() };
            if let Some(sheet) = old.and_then(|e| e.child("PageSheet")) {
                sheets.insert(parent, sheet);
            }
            if let Some(root) = source(doc, path).filter(|_| doc.parts.get(path).is_some_and(|p| !p.bytes.is_empty())) {
                let mut pending = Vec::new();
                let mut seen = BTreeSet::new();
                let mut bindings = Vec::new();
                let mut bytes_left = misterdiagram_opc::MAX_XML_PART;
                if let Some(shapes) = root.child("Shapes") {
                    pending.extend(shapes.children.iter().rev().filter_map(|n| match n {
                        XmlNode::Element(e) if e.is_visio("Shape") => Some((e, parent, 0)),
                        _ => None,
                    }));
                }
                while let Some((s, owner, inherited)) = pending.pop() {
                    bindings.truncate(inherited);
                    let Some(shape) = s.attr("ID").and_then(|n| n.parse().ok()) else { continue };
                    if crate::repair::source_tombstone(shape, s).is_some() || !seen.insert(shape) {
                        continue;
                    }
                    let scope = if kind { Scope::MasterShape { master: id, shape } } else { Scope::PageShape { page: id, shape } };
                    sheets.insert(scope, s);
                    let current = evaluator.source_parent(scope);
                    let deleted = crate::repair::marked_deleted(&s.attributes);
                    if current != Some(owner) {
                        contexts.insert(scope);
                        // Grouping changes the parent, but an ordinary ID still identifies
                        // the same shape within this page or master. Sentinels are local.
                        if current.is_some() && !deleted {
                            let namespaces = inherited_namespaces(&bindings, &mut entries_left, &mut bytes_left)?;
                            reparented.insert(scope, MovedShape { element: s, namespaces });
                        } else if !kind && current.is_none() && !deleted {
                            removed.insert(scope);
                        }
                    }
                    // Hidden descendants cannot shadow later live source sheets.
                    if deleted {
                        continue;
                    }
                    if let Some(shapes) = s.child("Shapes") {
                        // Only these two containers can leave the child's
                        // ancestor chain when moving within a page or master.
                        bindings.extend(
                            s.attributes
                                .iter()
                                .chain(&shapes.attributes)
                                .filter(|(k, _)| k.as_str() == "xmlns" || k.starts_with("xmlns:"))
                                .map(|(k, v)| (k.as_str(), v.as_str())),
                        );
                        pending.extend(shapes.children.iter().rev().filter_map(|n| match n {
                            XmlNode::Element(e) if e.is_visio("Shape") => Some((e, scope, bindings.len())),
                            _ => None,
                        }));
                    }
                }
            }
        }
        let mut name_bytes = 0usize;
        for (scope, e) in &sheets {
            let sheet = crate::parse_sheet(e).map_err(|e| error(e.to_string()))?;
            if let Some(current) = evaluator.sheet(*scope) {
                let metadata = |s: &Sheet| {
                    s.sections
                        .iter()
                        .map(|section| {
                            (
                                section.name.clone(),
                                section.index,
                                section.deleted,
                                section
                                    .rows
                                    .iter()
                                    .map(|r| {
                                        (
                                            r.name.clone(),
                                            r.index,
                                            r.row_type.clone().or_else(|| (section.name == "Connection").then(|| "Connection".into())),
                                            r.deleted,
                                        )
                                    })
                                    .collect::<Vec<_>>(),
                            )
                        })
                        .collect::<Vec<_>>()
                };
                if metadata(&sheet) != metadata(current) || sheet.attributes != current.attributes {
                    contexts.insert(*scope);
                }
            }
            let mut add = |name: String, c: &Cell| -> Result<(), WriteError> {
                name_bytes = name_bytes.saturating_add(name.len());
                if original_count >= 1_000_000 || name_bytes > 64 * 1024 * 1024 {
                    return Err(error("source cache index limit"));
                }
                original_count += 1;
                original.entry((*scope, name.to_ascii_lowercase())).or_default().push_back((
                    c.value.clone(),
                    c.formula.clone(),
                    c.units.clone(),
                    c.error.clone(),
                ));
                Ok(())
            };
            for c in &sheet.cells {
                add(c.name.clone(), c)?;
            }
            for s in &sheet.sections {
                let prefix = if s.name == "Geometry" { format!("Geometry{}", s.index.unwrap_or(0).saturating_add(1)) } else { s.name.clone() };
                for c in &s.cells {
                    add(format!("{prefix}.{}", c.name), c)?;
                }
                for (i, r) in s.rows.iter().enumerate() {
                    for c in &r.cells {
                        add(crate::evaluate::cell_name(s, r, i, c).map_err(|e| error(e.to_string()))?, c)?;
                    }
                }
            }
            if let Some(s) = evaluator.shape(*scope) {
                let attrs = [
                    ("Master", s.master),
                    ("MasterShape", s.master_shape),
                    ("LineStyle", s.line_style),
                    ("FillStyle", s.fill_style),
                    ("TextStyle", s.text_style),
                ];
                if s.text.as_ref() != e.child("Text") || attrs.iter().any(|(k, v)| e.attr(k).and_then(|v| v.parse::<u32>().ok()) != *v) {
                    contexts.insert(*scope);
                }
            }
        }
        for style in &doc.styles {
            let scope = Scope::Style(style.id);
            if let Some(e) = sheets.get(&scope)
                && [("LineStyle", style.line_style), ("FillStyle", style.fill_style), ("TextStyle", style.text_style)]
                    .iter()
                    .any(|(k, v)| e.attr(k).and_then(|n| n.parse::<u32>().ok()) != *v)
            {
                contexts.insert(scope);
            }
        }
        let mut changed = BTreeSet::new();
        for scope in evaluator.scopes() {
            if !sheets.contains_key(&scope) {
                contexts.insert(scope);
            }
            for n in evaluator.source_named_cells(scope).map_err(|e| error(e.to_string()))? {
                let c = n.cell;
                let key = (scope, n.name.to_ascii_lowercase());
                let same = original
                    .get_mut(&key)
                    .and_then(|values| values.pop_front())
                    .is_some_and(|(v, f, u, err)| v == c.value && f == c.formula && u == c.units && err == c.error);
                let resource_changed = colors_changed && Evaluator::baseline_metadata(scope, &n.name).is_some_and(|m| m.3 == 251)
                    || fonts_changed && c.name == "Font"
                    || c.formula.as_deref().is_some_and(|f| resource_formula(f, colors_changed, fonts_changed));
                if !same || resource_changed {
                    changed.insert(key);
                }
            }
        }
        changed.extend(original.into_iter().filter(|(_, values)| !values.is_empty()).map(|(key, _)| key));
        Ok(Self { changed, contexts, reparented, removed })
    }
}

// Inspect parsed calls, never quoted text or coincidentally named references.
fn resource_formula(formula: &str, colors: bool, fonts: bool) -> bool {
    use misterdiagram_sheet::Expr;
    if !colors && !fonts {
        return false;
    }
    let Ok(expr) = misterdiagram_sheet::parse(formula) else { return true };
    let mut pending = vec![&expr];
    let mut count = 0usize;
    while let Some(e) = pending.pop() {
        count += 1;
        if count > 8192 {
            return true;
        }
        match e {
            Expr::Call { name, args } => {
                let name = name.to_ascii_uppercase();
                if (colors || fonts) && (name.starts_with("THEME") || name == "EVALTEXT")
                    || fonts && matches!(name.as_str(), "FONT" | "FONTTOID")
                    || colors
                        && matches!(
                            name.as_str(),
                            "RGB" | "HSL" | "RED" | "GREEN" | "BLUE" | "HUE" | "SAT" | "LUM" | "TINT" | "SHADE" | "MSOTINT" | "MSOSHADE" | "LUMDIFF"
                        )
                {
                    return true;
                }
                pending.extend(args);
            }
            Expr::Unary(_, e) | Expr::Qualified(e, _) => pending.push(e),
            Expr::Binary(_, a, b) => {
                pending.push(a);
                pending.push(b);
            }
            _ => {}
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::inherited_namespaces;

    #[test]
    fn moved_siblings_share_the_namespace_entry_and_byte_limits() {
        let bindings = [("xmlns:q", "urn:types")];
        let mut entries = 2;
        let mut bytes = 20;
        assert_eq!(inherited_namespaces(&bindings, &mut entries, &mut bytes).unwrap(), bindings);
        assert!(inherited_namespaces(&bindings, &mut entries, &mut bytes).is_err());
        entries = 1;
        bytes = 100;
        assert!(inherited_namespaces(&bindings, &mut entries, &mut bytes).is_ok());
        assert!(inherited_namespaces(&bindings, &mut entries, &mut bytes).is_err());
    }
}
