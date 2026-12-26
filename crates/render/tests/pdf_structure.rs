//! Inspect the PDF tree, outline destinations and clickable regions on exported pages.
use hayro_syntax::{
    Pdf,
    object::{Array, Dict, Name, Object, String as PdfString},
};
use misterdiagram_model::skeleton;
use misterdiagram_render::{
    pdf,
    scene::{self, Options},
};

fn catalog(pdf: &Pdf) -> Dict<'_> {
    pdf.xref().get(pdf.xref().root_id()).unwrap()
}
fn children<'a>(node: &Dict<'a>) -> Vec<Dict<'a>> {
    node.get::<Array>(b"K").unwrap().iter::<Dict>().collect()
}
fn role(node: &Dict<'_>) -> Vec<u8> {
    node.get::<Name>(b"S").unwrap().as_ref().to_vec()
}
fn name(dict: &Dict<'_>, key: &[u8]) -> String {
    let text = dict.get::<PdfString>(key).unwrap();
    if let Some(bytes) = text.as_bytes().strip_prefix(&[0xfe, 0xff]) {
        String::from_utf16(&bytes.as_chunks::<2>().0.iter().map(|pair| u16::from_be_bytes(*pair)).collect::<Vec<_>>()).unwrap()
    } else {
        String::from_utf8(text.as_bytes().to_vec()).unwrap()
    }
}

#[test]
fn bookmarks_target_named_pages_and_labels_follow_their_spatial_order() {
    let mut doc = skeleton::document(false);
    doc.pages[0].name = "Plan Ω".into();
    doc.pages.push(skeleton::page(7, "Details", false));
    // Paint the bottom label first and the top row from right to left.
    for (id, x, y, text) in [(4, 1., 1., "Last"), (2, 4., 4., "Second"), (9, 1., 4., "First")] {
        doc.pages[0].shapes.push(skeleton::rectangle(id, x, y, 2., 1., text).unwrap());
    }
    doc.pages[1].shapes.push(skeleton::rectangle(13, 1., 1., 2., 1., "Detail").unwrap());
    let options = Options { page_canvas: true, ..Default::default() };
    let pages = scene::foreground_pages_budgeted(&doc, options, &mut scene::SceneBudget::default()).unwrap();
    let pdf = Pdf::new(pdf::render(&pages, options).unwrap()).unwrap();
    let catalog = catalog(&pdf);
    let outline = catalog.get::<Dict>(b"Outlines").unwrap();
    assert_eq!(outline.get::<i32>(b"Count"), Some(2));
    let first = outline.get::<Dict>(b"First").unwrap();
    let last = first.get::<Dict>(b"Next").unwrap();
    for (index, (bookmark, title)) in [(first, "Plan Ω"), (last, "Details")].iter().enumerate() {
        assert_eq!(name(bookmark, b"Title"), *title);
        let dest = bookmark.get::<Array>(b"Dest").unwrap();
        assert_eq!(dest.flex_iter().next::<Dict>().unwrap(), *pdf.pages()[index].raw());
    }
    let mark_info = catalog.get::<Dict>(b"MarkInfo").unwrap();
    assert_eq!(mark_info.get::<bool>(b"Marked"), Some(true));
    let root = catalog.get::<Dict>(b"StructTreeRoot").unwrap();
    let document = children(&root).remove(0);
    assert_eq!(role(&document), b"Document");
    let sections = children(&document);
    assert_eq!(sections.len(), 2);
    let labels = children(&sections[0]);
    assert_eq!(role(&sections[0]), b"Sect");
    assert_eq!(labels.len(), 3);
    let mut ids = Vec::new();
    for label in &labels {
        assert_eq!(role(label), b"P");
        assert_eq!(label.get::<Dict>(b"Pg").unwrap(), *pdf.pages()[0].raw());
        ids.push(label.get::<Array>(b"K").unwrap().iter::<i32>().next().unwrap());
    }
    assert!(ids[0] > ids[1] && ids[1] > ids[2], "shape labels must read First, Second, Last independently of paint order");
    assert_eq!(children(&sections[1]).len(), 1);
}

#[test]
fn annotations_include_clickable_bounds_and_only_resolvable_supported_targets() {
    let mut doc = skeleton::document(false);
    use misterdiagram_model::{Cell, Row, Section};
    doc.pages.push(skeleton::page(7, "Detail", false));
    for (id, address, sub, description) in [
        (1, "https://example.com/docs", "part", "Read documentation"),
        (2, "", "Detail", "Details"),
        (3, "", "Absent", ""),
        (4, "javascript:alert(1)", "", ""),
    ] {
        let mut shape = skeleton::rectangle(id, f64::from(id), 1., 2., 1., "Website").unwrap();
        let cell = |name: &str, value: &str| Cell { name: name.into(), value: Some(value.into()), ..Default::default() };
        let row = Row {
            name: Some("Link".into()),
            cells: vec![cell("Address", address), cell("SubAddress", sub), cell("Description", description)],
            ..Default::default()
        };
        shape.sheet.sections.push(Section { name: "Hyperlink".into(), rows: vec![row], ..Default::default() });
        doc.pages[0].shapes.push(shape);
    }
    let options = Options { page_canvas: true, ..Default::default() };
    let pages = scene::foreground_pages_budgeted(&doc, options, &mut scene::SceneBudget::default()).unwrap();
    let (bytes, warnings) = pdf::render_with_warnings(&pages, options).unwrap();
    assert_eq!(warnings.len(), 2);
    assert!(warnings.iter().all(|w| w.contains(&pages[0].links.page_name)));
    assert!(warnings[0].contains("shape 3") && warnings[0].contains("not in this drawing"));
    assert!(warnings[1].contains("shape 4") && warnings[1].contains("not exported"));
    let pdf = Pdf::new(bytes).unwrap();
    let annotations: Vec<_> = pdf.pages()[0].raw().get::<Array>(b"Annots").unwrap().iter::<Dict>().collect();
    assert_eq!(annotations.len(), 2);
    let url = &annotations[0];
    assert_eq!(url.get::<Name>(b"Subtype").unwrap().as_ref(), b"Link");
    assert_eq!(url.get::<Array>(b"Rect").unwrap().iter::<f32>().collect::<Vec<_>>(), [72., 72., 216., 144.]);
    assert_eq!(name(url, b"Contents"), "Read documentation");
    assert_eq!(name(&url.get::<Dict>(b"A").unwrap(), b"URI"), "https://example.com/docs#part");
    let target = annotations[1].get::<Array>(b"Dest").unwrap();
    assert_eq!(target.flex_iter().next::<Dict>().unwrap(), *pdf.pages()[1].raw());
    assert!(url.get::<i32>(b"StructParent").is_some());
    let root = catalog(&pdf).get::<Dict>(b"StructTreeRoot").unwrap();
    let sections = children(&children(&root).remove(0));
    let paragraphs = children(&sections[0]);
    let link = &children(&paragraphs[0])[0];
    assert_eq!(role(link), b"Link");
    // The same link node owns both the text label's marked content and the annotation reference.
    let kids = link.get::<Array>(b"K").unwrap();
    let content: Vec<_> = kids.iter::<Object>().collect();
    assert!(matches!(content.first(), Some(Object::Number(_))));
    let Some(Object::Dict(reference)) = content.last() else { panic!("missing tagged link annotation") };
    assert_eq!(reference.get::<Dict>(b"Obj").as_ref(), Some(url));
}

#[test]
fn a_linked_child_keeps_its_own_pdf_label_and_annotation() {
    use misterdiagram_model::{Cell, Row, Section};
    let linked = |id, label: &str| {
        let mut shape = skeleton::rectangle(id, 1., 1., 2., 1., label).unwrap();
        let address = Cell { name: "Address".into(), value: Some(format!("https://example.test/{label}")), ..Default::default() };
        let row = Row { name: Some("Docs".into()), cells: vec![address], ..Default::default() };
        shape.sheet.sections.push(Section { name: "Hyperlink".into(), rows: vec![row], ..Default::default() });
        shape
    };
    let mut doc = skeleton::document(false);
    let mut group = linked(1, "Parent");
    group.shape_type = Some("Group".into());
    group.shapes.push(linked(2, "Child"));
    doc.pages[0].shapes.push(group);
    let options = Options::default().for_export("pdf");
    let scene = scene::page(&doc, 0, options).unwrap();
    assert_eq!(scene.links.items[1].within, Some(0));
    let pdf = Pdf::new(pdf::render(&[scene], options).unwrap()).unwrap();
    let annotations: Vec<_> = pdf.pages()[0].raw().get::<Array>(b"Annots").unwrap().iter::<Dict>().collect();
    assert_eq!(annotations.len(), 2);
    let root = catalog(&pdf).get::<Dict>(b"StructTreeRoot").unwrap();
    let section = &children(&children(&root)[0])[0];
    let paragraphs = children(section);
    assert_eq!(paragraphs.len(), 2);
    let mut ids = Vec::new();
    for (annotation, label) in annotations.iter().zip(["Parent", "Child"]) {
        assert_eq!(name(&annotation.get::<Dict>(b"A").unwrap(), b"URI"), format!("https://example.test/{label}"));
        let link = paragraphs
            .iter()
            .flat_map(children)
            .find(|node| {
                node.get::<Array>(b"K")
                    .unwrap()
                    .iter::<Object>()
                    .any(|kid| matches!(kid, Object::Dict(reference) if reference.get::<Dict>(b"Obj").as_ref() == Some(annotation)))
            })
            .unwrap();
        assert_eq!(role(&link), b"Link");
        let kids = link.get::<Array>(b"K").unwrap();
        let content: Vec<_> = kids.iter::<Object>().collect();
        assert!(matches!(content.as_slice(), [Object::Number(_), Object::Dict(_)]), "each click action owns only its own text");
        ids.push(kids.flex_iter().next::<i32>().unwrap());
    }
    assert_ne!(ids[0], ids[1]);
}
