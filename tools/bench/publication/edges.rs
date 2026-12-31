// Read only the writer's already-discovered edges, providers and cell table.
// Do not issue another evaluation or keep a graph alive between commands.
impl Evaluator<'_> {
    pub(crate) fn observe_edges(&self) {
        use std::io::Write as _;
        self.observe_numbers();
        let mut syntax = BTreeSet::new();
        for c in self.cells.values() {
            if let Some(f) = c.formula.as_deref() {
                m39::add(m39::FormulaFields, 1);
                syntax.insert(f);
            }
        }
        m39::add(m39::DistinctSyntax, syntax.len());
        for targets in self.dependencies.values() {
            if !targets.is_empty() {
                m39::add(if targets.len() == 1 { m39::SingleEdges } else { m39::MultiEdges }, 1);
            }
        }
        let mut previous = None;
        let mut layout = None;
        for (&scope, &s) in &self.shapes {
            let Scope::PageShape { .. } = scope else { continue };
            let providers = (self.master_source(scope), s.line_style, s.fill_style, s.text_style);
            m39::add(m39::PageShapeVisits, 1);
            m39::add(m39::SameSelectors, usize::from(previous == Some(providers)));
            if previous == Some(providers)
                && providers.0.is_some()
                && s.sheet.sections.is_empty()
                && s.sheet.cells.len() == 2
                && ["PinX", "PinY"].iter().all(|n| s.sheet.cell(n).is_some_and(|c| c.value.is_some() && c.formula.is_none() && c.error.is_none()))
            {
                m39::add(m39::PositionedSeeds, 1);
            }
            previous = Some(providers);
            if let Some(next) = layout_keys(&s.sheet) {
                m39::add(m39::LayoutCandidates, 1);
                m39::add(m39::RepeatedLayouts, usize::from(layout.as_ref() == Some(&next)));
                layout = Some(next);
            }
        }
        if self.shapes.len() <= 32 && std::env::var_os("MD39_WITNESS").is_some() {
            for (key, targets) in &self.dependencies {
                if key.name == "user.choice" || key.name == "user.choice.value" {
                    let ids: Vec<_> = targets
                        .iter()
                        .filter_map(|k| match k.scope {
                            Scope::PageShape { shape, .. } => Some(shape),
                            _ => None,
                        })
                        .take(32)
                        .collect();
                    let _ = writeln!(std::io::stderr().lock(), r#"{{"kind":"choice","targets":{ids:?}}}"#);
                }
            }
            for &scope in self.shapes.keys() {
                if let Scope::PageShape { shape: 3, .. } = scope {
                    for name in ["Width", "PinX", "Geometry1.X1"] {
                        let origin = self.formula_origin(scope, name);
                        let _ = writeln!(std::io::stderr().lock(), r#"{{"kind":"provider","cell":"{name}","origin":"{origin:?}"}}"#);
                    }
                }
            }
        }
    }
}

// A layout observation retains ordered addresses, never cell contents.
type LayoutKey<'a> = (Option<Option<u32>>, Option<Option<u32>>, &'a str);
fn layout_keys<'a>(sheet: &'a Sheet) -> Option<Vec<LayoutKey<'a>>> {
    if sheet.sections.len() > 32 {
        return None;
    }
    let mut keys = Vec::new();
    let mut add = |section, row, cells: &'a [Cell]| {
        for cell in cells {
            if keys.len() >= 256 || cell.name.len() > 256 {
                return None;
            }
            keys.push((section, row, cell.name.as_str()));
        }
        Some(())
    };
    add(None, None, &sheet.cells)?;
    for s in &sheet.sections {
        if s.deleted || s.name != "Geometry" || s.rows.len() > 128 {
            return None;
        }
        add(Some(s.index), None, &s.cells)?;
        for r in &s.rows {
            if r.deleted {
                return None;
            }
            add(Some(s.index), Some(r.index), &r.cells)?;
        }
    }
    (keys.len() >= 4).then_some(keys)
}

// A bounded *observer* of adjacent writer runs, outside all timing data.
// Keep owned evidence only. Never feed anything back to an evaluator.
struct Observation {
    bits: u64,
    formula: Option<String>,
    provider: Option<Scope>,
    dependencies: BTreeSet<Key>,
}

thread_local! {
    static PREVIOUS: std::cell::RefCell<BTreeMap<Key, Observation>> = const { std::cell::RefCell::new(BTreeMap::new()) };
}

impl Evaluator<'_> {
    fn observe_numbers(&self) {
        PREVIOUS.with_borrow_mut(|previous| {
            let mut next = BTreeMap::new();
            let mut bytes = 0usize;
            if self.graph_incomplete || self.dependency_count > 100_000 || self.revision != 0 {
                previous.clear();
                m39::add(m39::ClippedGraphs, 1);
                return;
            }
            for (key, cache) in &self.values {
                let Value::Number(n) = &cache.value else { continue };
                let Some(cell) = self.cells.get(key) else { continue };
                if !cache.shared || !n.is_finite() {
                    continue;
                }
                let edges = self.dependencies.get(key);
                bytes = bytes.saturating_add(key.name.len()).saturating_add(cell.formula.as_ref().map_or(0, String::len));
                for child in edges.into_iter().flatten() {
                    bytes = bytes.saturating_add(child.name.len());
                }
                if next.len() >= 50_000 || bytes > 8 * 1024 * 1024 {
                    previous.clear();
                    m39::add(m39::ClippedGraphs, 1);
                    return;
                }
                next.insert(
                    key.clone(),
                    Observation {
                        bits: n.to_bits(),
                        formula: cell.formula.clone(),
                        provider: self.formula_origin(key.scope, &key.name),
                        dependencies: edges.cloned().unwrap_or_default(),
                    },
                );
            }
            m39::add(m39::NumericEntries, next.len());
            for (key, new) in &next {
                let Some(old) = previous.get(key) else { continue };
                m39::add(m39::NumericPairs, 1);
                let formula = old.formula != new.formula;
                let provider = old.provider != new.provider;
                let inputs = old.dependencies != new.dependencies;
                m39::add(m39::FormulaChanges, usize::from(formula));
                m39::add(m39::ProviderChanges, usize::from(provider));
                m39::add(m39::InputChanges, usize::from(inputs));
                if new.bits == old.bits {
                    m39::add(m39::SameNumber, 1);
                    m39::add(m39::SameNumberChangedFormula, usize::from(formula));
                    m39::add(m39::SameNumberChangedProvider, usize::from(provider));
                    m39::add(m39::SameNumberChangedInputs, usize::from(inputs));
                    m39::add(m39::SameNumberChangedEvidence, usize::from(formula || provider || inputs));
                }
            }
            *previous = next;
        });
    }
}
