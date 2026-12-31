//! Synthetic provider identity, ordering, masking and admission checks.
use super::*;
use misterdiagram_model::{Cell, Document, Master, Page, Row, Section, Shape, Sheet, Style};

fn cell(name: &str, value: &str) -> Cell {
    Cell { name: name.into(), value: Some(value.into()), ..Default::default() }
}

fn scope(shape: u32) -> Scope {
    Scope::PageShape { page: 0, shape }
}

fn property(deleted: bool) -> Section {
    let row = Row { name: Some("Code".into()), cells: vec![cell("Value", "42")], ..Default::default() };
    Section { name: "Property".into(), rows: vec![row], deleted, ..Default::default() }
}

fn style(id: u32) -> Style {
    let cells = vec![cell("LineColor", "2"), cell("LineWeight", "3"), cell("LinePattern", "1")];
    Style { id, sheet: Sheet { cells, ..Default::default() }, ..Default::default() }
}

#[test]
fn ordered_overlay_preserves_sources_aliases_spelling_and_enumeration() {
    let mut one = Shape { id: 1, line_style: Some(7), ..Default::default() };
    one.sheet.sections.push(property(false));
    one.sheet.cells = vec![
        cell("Width", "9"),
        cell("LineColor", "4"),
        cell("lineCOLOR", "5"),
        Cell { formula: Some("Inh".into()), ..cell("LineWeight", "12") },
        Cell { name: "LinePattern".into(), units: Some("PT".into()), ..Default::default() },
    ];
    let two = Shape { id: 2, line_style: Some(7), ..Default::default() };
    let doc =
        Document { pages: vec![Page { id: 0, shapes: vec![one, two].into(), ..Default::default() }], styles: vec![style(7)], ..Default::default() };
    let e = Evaluator::new(&doc).unwrap();
    let first = &e.cells.sheets[&scope(1)];
    let second = &e.cells.sheets[&scope(2)];
    assert!(Rc::ptr_eq(first.base.as_ref().unwrap(), second.base.as_ref().unwrap()));
    assert!(first.names.get().is_none());
    assert_eq!(e.cell(scope(1), "LineColor").unwrap().value.as_deref(), Some("5"));
    assert_eq!(e.formula_origin(scope(1), "LineColor"), Some(scope(1)));
    assert_eq!(e.formula_origin(scope(2), "LineColor"), Some(Scope::Style(7)));
    for (i, key) in [(1, "LineWeight"), (2, "LinePattern")] {
        assert!(std::ptr::eq(e.cell(scope(1), key).unwrap(), &doc.styles[0].sheet.cells[i]));
        assert_eq!(e.formula_origin(scope(1), key), Some(Scope::Style(7)));
    }
    assert_eq!(e.local_source_cell(scope(1), "LineWeight").unwrap().value.as_deref(), Some("12"));
    assert!(std::ptr::eq(e.cell(scope(1), "Prop.Code.Value").unwrap(), e.cell(scope(1), "prop.code").unwrap()));
    assert!(first.names.get().is_none());
    let names = e.named_cells(scope(1));
    assert_eq!(names.iter().map(|n| n.name.as_str()).collect::<Vec<_>>(), ["lineCOLOR", "LinePattern", "LineWeight", "Prop.Code", "Width"]);
    assert!(std::ptr::eq(names, e.named_cells(scope(1))));
    assert!(second.names.get().is_none());
}

#[test]
fn master_id_does_not_prove_matching_providers_or_masks() {
    let mut source = Shape { id: 1, ..Default::default() };
    source.sheet.sections.push(property(false));
    let mut instances: Vec<_> = (1..=4).map(|id| Shape { id, master: Some(3), line_style: Some(7), ..Default::default() }).collect();
    instances[0].sheet.cells.push(cell("LineWeight", "9"));
    instances[2].sheet.sections.push(property(true));
    instances[3].line_style = Some(8);
    let doc = Document {
        styles: vec![style(7), style(8)],
        masters: vec![Master { id: 3, shapes: vec![source].into(), ..Default::default() }],
        pages: vec![Page { id: 0, shapes: instances.into(), ..Default::default() }],
        ..Default::default()
    };
    let e = Evaluator::new(&doc).unwrap();
    let base = |id| e.cells.sheets[&scope(id)].base.as_ref();
    assert!(Rc::ptr_eq(base(1).unwrap(), base(2).unwrap()));
    assert_eq!(e.formula_origin(scope(1), "LineWeight"), Some(scope(1)));
    assert_eq!(e.formula_origin(scope(2), "LineWeight"), Some(Scope::Style(7)));
    assert_eq!(e.formula_origin(scope(2), "Prop.Code"), Some(Scope::MasterShape { master: 3, shape: 1 }));
    assert!(base(3).is_none());
    assert!(e.cell(scope(3), "Prop.Code").is_none());
    assert!(base(4).is_none());
    assert_eq!(e.formula_origin(scope(4), "LineWeight"), Some(Scope::Style(8)));
    assert!(std::ptr::eq(e.cell(scope(4), "LineWeight").unwrap(), &doc.styles[1].sheet.cells[1]));
}

#[test]
fn a_masked_formatting_row_cannot_use_an_unmasked_style_table() {
    let row = Row { index: Some(0), cells: vec![cell("Size", "3")], ..Default::default() };
    let section = Section { name: "Character".into(), rows: vec![row], ..Default::default() };
    let mut style = style(7);
    style.sheet.sections.push(section.clone());
    let mut shapes: Vec<_> = (1..=3).map(|id| Shape { id, text_style: Some(7), ..Default::default() }).collect();
    let mut mask = section;
    mask.rows[0].deleted = true;
    shapes[1].sheet.sections.push(mask);
    let doc = Document { styles: vec![style], pages: vec![Page { id: 0, shapes: shapes.into(), ..Default::default() }], ..Default::default() };
    let e = Evaluator::new(&doc).unwrap();
    for id in [1, 3] {
        assert_eq!(e.formula_origin(scope(id), "Char.Size[1]"), Some(Scope::Style(7)));
    }
    assert!(e.cells.sheets[&scope(2)].base.is_none());
    assert!(e.cell(scope(2), "Char.Size").is_none());
}

#[test]
fn repeated_child_providers_bind_and_invalidate_per_instance() {
    let mut root = Shape { id: 8, ..Default::default() };
    root.sheet.cells.push(cell("Width", "10"));
    let mut child = Shape { id: 5, ..Default::default() };
    child.sheet.cells.push(Cell { formula: Some("Sheet.8!Width*0.5".into()), ..cell("PinX", "5") });
    root.shapes.push(child);
    let mut shapes = Vec::new();
    for (id, width) in [(1, "4"), (3, "12")] {
        let mut instance = Shape { id, master: Some(43), ..Default::default() };
        instance.sheet.cells.push(cell("Width", width));
        instance.shapes.push(Shape { id: id + 1, master_shape: Some(5), ..Default::default() });
        shapes.push(instance);
    }
    let doc = Document {
        masters: vec![Master { id: 43, shapes: vec![root].into(), ..Default::default() }],
        pages: vec![Page { id: 0, shapes: shapes.into(), ..Default::default() }],
        ..Default::default()
    };
    let mut e = Evaluator::new(&doc).unwrap();
    let shared = |id| e.cells.sheets[&scope(id)].base.as_ref().unwrap();
    assert!(Rc::ptr_eq(shared(2), shared(4)));
    let source = Scope::MasterShape { master: 43, shape: 5 };
    for id in [2, 4] {
        assert_eq!(e.formula_origin(scope(id), "PinX"), Some(source));
    }
    let positions = |e: &mut Evaluator<'_>| [2, 4].map(|id| e.evaluate(scope(id), "PinX").numeric().unwrap());
    assert_eq!(positions(&mut e), [2., 6.]);
    e.set_formula(scope(1), "Width", "8").unwrap();
    assert_eq!(positions(&mut e), [4., 6.]);
    e.set_formula(source, "PinX", "Sheet.8!Width*0.25").unwrap();
    assert_eq!(positions(&mut e), [2., 3.]);
    e.reset_evaluation();
    assert_eq!(positions(&mut e), [2., 6.]);
}

#[test]
fn a_shadowed_key_is_charged_once_and_an_inherited_key_once_per_instance() {
    let master = Shape { id: 1, sheet: Sheet { cells: vec![cell("Width", "1"), cell("Height", "2")], ..Default::default() }, ..Default::default() };
    let mut shapes: Vec<_> = (1..=3).map(|id| Shape { id, master: Some(1), ..Default::default() }).collect();
    shapes[0].sheet.cells.push(cell("Width", "8"));
    shapes[1].sheet.cells.push(Cell { formula: Some("Inh".into()), ..cell("Height", "1") });
    let doc = Document {
        masters: vec![Master { id: 1, shapes: vec![master].into(), ..Default::default() }],
        pages: vec![Page { id: 0, shapes: shapes.into(), ..Default::default() }],
        ..Default::default()
    };
    let e = Evaluator::with_cell_caps(&doc, 8, 8).unwrap();
    assert_eq!(e.cells.len(), 8);
    assert_eq!(e.indexed_name_bytes, 4 * ("Width".len() + "Height".len()));
    for (effective, indexed, reason) in [
        (7, 8, "effective cell budget of 7 exceeded while building shape inheritance"),
        (8, 7, "indexed cell cap of 7 exceeded while indexing effective cells"),
        (8, 3, "indexed cell cap of 3 exceeded while indexing source cells"),
    ] {
        let err = Evaluator::with_cell_caps(&doc, effective, indexed).err().unwrap().to_string();
        let count = if indexed == 3 { 4 } else { 8 };
        assert_eq!(err, format!("evaluator: {reason} (7 scopes, {count} cells)"));
    }
}
