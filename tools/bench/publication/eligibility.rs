// Diagnostic evidence only. Never substitute these sheets for the parsed ones.
fn observe_source<'a>(doc: &'a Document, path: &str, parent: Scope, out: &mut BTreeMap<Scope, &'a Sheet>) {
    m39::add(m39::AdmittedSources, 1);
    let Some(part) = doc.parts.get(path) else { return };
    let Some(cache) = crate::cache::admitted(part, path) else { return };
    let Some((shapes, _, repairs)) = cache.contents.get() else { return };
    if !repairs.observed_empty() || !part.xml.as_ref().is_some_and(|v| v.ptr_eq(&cache.xml)) {
        return;
    }
    m39::add(m39::EligibleSources, 1);
    let mut pending = shapes.iter().collect::<Vec<_>>();
    while let Some(shape) = pending.pop() {
        let scope = match parent {
            Scope::Page(page) => Scope::PageShape { page, shape: shape.id },
            Scope::Master(master) => Scope::MasterShape { master, shape: shape.id },
            _ => return,
        };
        if out.len() >= 100_000 {
            return;
        }
        out.entry(scope).or_insert(&shape.sheet);
        pending.extend(&shape.shapes);
    }
}

// Necessary conditions, deliberately not the Mac eligibility algorithms.
// Current and freshly reparsed source sheets were already compared exactly.
fn observe_local(evaluator: &Evaluator<'_>, scope: Scope, old: &XmlElement, sheet: &Sheet) {
    let Scope::PageShape { page, .. } = scope else { return };
    let Some(shape) = evaluator.shape(scope) else { return };
    if evaluator.source_parent(scope) != Some(Scope::Page(page))
        || shape.text.as_ref() != old.child("Text")
        || !shape.shapes.is_empty()
        || !sheet.triggers.is_empty()
        || shape.master_shape.is_some()
        || [
            ("Master", shape.master),
            ("MasterShape", shape.master_shape),
            ("LineStyle", shape.line_style),
            ("FillStyle", shape.fill_style),
            ("TextStyle", shape.text_style),
        ]
        .iter()
        .any(|(key, value)| old.attr(key).and_then(|s| s.parse::<u32>().ok()) != *value)
    {
        return;
    }
    if shape.master.is_none()
        && sheet.cells.len() <= 11
        && sheet.sections.len() <= 1
        && sheet.sections.iter().all(|s| s.name == "Geometry" && !s.deleted && s.index == Some(0))
        && sheet.cell("Width").is_some()
        && sheet.cell("Height").is_some()
        && sheet.cells.iter().all(|c| {
            matches!(
                c.name.as_str(),
                "PinX" | "PinY" | "Width" | "Height" | "Angle" | "LocPinX" | "LocPinY" | "FlipX" | "FlipY" | "ResizeMode" | "ObjType"
            ) && c.error.is_none()
                && c.units.is_none()
        })
    {
        m39::add(m39::PlainCandidates, 1);
    }
    if shape.master.is_some()
        && sheet.sections.is_empty()
        && sheet.cells.len() == 2
        && ["PinX", "PinY"].iter().all(|n| sheet.cell(n).is_some_and(|c| c.formula.is_none() && c.value.is_some() && c.error.is_none()))
    {
        m39::add(m39::PositionPairs, 1);
    }
}
