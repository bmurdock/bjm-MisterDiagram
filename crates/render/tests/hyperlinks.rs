//! Contributor-authored vector hyperlink projection tests.
use kurbo::Rect;
use misterdiagram_model::{Cell, Row, Section, skeleton};
use misterdiagram_render::{
    links::Target,
    scene::{self, Options, Scene},
    svg,
};

fn row(name: &str, address: &str, sub: &str) -> Row {
    let cell = |name: &str, value: &str| Cell { name: name.into(), value: Some(value.into()), ..Default::default() };
    Row {
        name: Some(name.into()),
        cells: vec![cell("Address", address), cell("SubAddress", sub), cell("Description", "Read the documentation"), cell("NewWindow", "1")],
        ..Default::default()
    }
}

fn drawing(rows: Vec<Row>) -> misterdiagram_model::Document {
    let mut doc = skeleton::document(false);
    doc.pages[0].name = "Overview".into();
    let mut shape = skeleton::rectangle(7, 1., 1., 2., 1., "Documentation").unwrap();
    shape.sheet.sections.push(Section { name: "Hyperlink".into(), rows, ..Default::default() });
    doc.pages[0].shapes.push(shape);
    doc
}

fn scene(rows: Vec<Row>) -> Scene {
    scene::page(&drawing(rows), 0, Options::default().for_export("svg")).unwrap()
}

#[test]
fn evaluated_shape_retains_resolved_hyperlink_metadata() {
    let doc = drawing(vec![row("Docs", "https://example.test/docs", "overview")]);
    let opts = Options::default().for_export("svg");
    let page = scene::evaluated::page(&doc, 0, opts, &mut scene::SceneBudget::default()).unwrap();
    assert_eq!(page.scene.links.items.len(), 1);
    let link = &page.scene.links.items[0];
    assert_eq!(page.scene.links.page, Some(doc.pages[0].id));
    assert_eq!(link.shape, 7);
    assert_eq!(link.hyperlink.target, Target::Address("https://example.test/docs#overview".into()));
    assert_eq!(link.hyperlink.description, "Read the documentation");
    assert_eq!(page.shapes[0].link.as_deref(), Some(&link.hyperlink));
}

#[test]
fn svg_link_warnings_bound_and_sanitize_the_page_name() {
    let mut doc = drawing(vec![row("Bad", "javascript:alert(1)", ""), row("Extra", "https://example.test/", "")]);
    doc.pages[0].name = format!("A\nB\t{}END", "頁".repeat(4096));
    let options = Options::default().for_export("svg");
    let scene = scene::page(&doc, 0, options).unwrap();
    let warnings = svg::warnings(&scene, options);
    assert_eq!(warnings.len(), 2);
    for message in warnings {
        assert!(message.contains(&format!("A B {}", "頁".repeat(252))), "{message}");
        assert!(!message.contains(&"頁".repeat(253)) && !message.contains("END"));
        assert!(!message.chars().any(char::is_control));
    }
}

#[test]
fn svg_link_hitboxes_expand_only_flat_dimensions_in_output_coordinates() {
    let mut scene = scene(vec![row("Line", "https://example.test", "")]);
    scene.page_size = (4., 3.);
    let options = Options { page_canvas: true, ..Default::default() };
    for (bounds, expected) in
        [(Rect::new(1., 1., 1., 2.), "M71,72 L73,72 L73,144 L71,144 Z"), (Rect::new(1., 1., 2., 1.), "M72,143 L144,143 L144,145 L72,145 Z")]
    {
        let link = &mut scene.links.items[0];
        link.area = bounds;
        link.one_d = true;
        let xml = svg::render(&scene, options).unwrap();
        assert!(xml.contains(&format!(r#"pointer-events="all" d="{expected}""#)), "{xml}");
    }
    scene.links.items[0].area = Rect::new(1., 1., 2., 2.);
    assert!(!svg::render(&scene, options).unwrap().contains("pointer-events="));
}

#[test]
fn svg_preserves_inherited_row_order_and_a_sparse_local_override() {
    let mut doc = drawing(vec![row("Z", "https://example.test/first", ""), row("A", "https://example.test/second", "")]);
    let options = Options::default().for_export("svg");
    let page = scene::page(&doc, 0, options).unwrap();
    let xml = svg::render(&page, options).unwrap();
    assert!(xml.contains(r#"href="https://example.test/first""#), "{xml}");
    assert!(!xml.contains("example.test/second"));
    assert_eq!(svg::warnings(&page, options).len(), 1);

    let master = doc.pages[0].shapes[0].clone();
    doc.masters.push(misterdiagram_model::Master { id: 11, shapes: vec![master].into(), ..Default::default() });
    let instance = &mut doc.pages[0].shapes[0];
    instance.master = Some(11);
    instance.master_shape = Some(7);
    instance.sheet.sections.iter_mut().find(|s| s.name == "Hyperlink").unwrap().rows = vec![Row {
        name: Some("z".into()),
        cells: vec![Cell { name: "Description".into(), value: Some("Local title".into()), ..Default::default() }],
        ..Default::default()
    }];
    let page = scene::page(&doc, 0, options).unwrap();
    let links = &page.links.items;
    assert_eq!(links.len(), 1);
    assert_eq!(links[0].hyperlink.target, Target::Address("https://example.test/first".into()));
    assert_eq!(links[0].hyperlink.description, "Local title");
    assert!(links[0].hyperlink.additional);
}

#[test]
fn svg_link_stays_with_its_shape_in_paint_order() {
    let mut doc = drawing(vec![row("Back", "https://example.test/back", "")]);
    doc.pages[0].shapes.push(skeleton::rectangle(8, 1., 1., 2., 1., "Front").unwrap());
    let options = Options::default().for_export("svg");
    let xml = svg::render(&scene::page(&doc, 0, options).unwrap(), options).unwrap();
    let (inside, after) = xml.split_once("</a>").unwrap();
    assert!(inside.contains("<a xlink:href=") && inside.contains("Documentation"));
    assert!(after.contains("Front") && !after.contains("<a "));
}

#[test]
fn svg_preserves_safe_web_link_with_subaddress_and_description() {
    let scene = scene(vec![row("Docs", "https://example.test/docs", "details")]);
    let xml = svg::render(&scene, Options::default()).unwrap();
    assert!(xml.contains("href=\"https://example.test/docs#details\""), "{xml}");
    assert!(xml.contains("target=\"_blank\""), "{xml}");
    assert!(xml.contains("xlink:title=\"Read the documentation\""), "{xml}");
    assert!(svg::warnings(&scene, Options::default()).is_empty());
}

#[test]
fn svg_warns_when_only_the_first_web_link_is_retained_in_either_text_mode() {
    let scene = scene(vec![row("First", "https://example.test/first", ""), row("Second", "https://example.test/second", "")]);
    for text_outlines in [false, true] {
        let options = Options { text_outlines, ..Default::default() };
        let xml = svg::render(&scene, options).unwrap();
        assert_eq!(xml.matches("<a xlink:href=").count(), 1);
        assert!(xml.contains("href=\"https://example.test/first\""));
        assert!(!xml.contains("https://example.test/second"));
        let warnings = svg::warnings(&scene, options);
        assert_eq!(warnings.len(), 1, "text_outlines={text_outlines}");
        assert!(warnings[0].contains("page Overview shape 7") && warnings[0].contains("additional hyperlink"), "{warnings:?}");
    }
}

#[test]
fn unsafe_or_internal_svg_link_warns_without_emitting_anchor() {
    let unsafe_link = scene(vec![row("Unsafe", "javascript:alert(1)", "")]);
    let internal = scene(vec![row("Internal", "", "Overview")]);
    for text_outlines in [false, true] {
        let options = Options { text_outlines, ..Default::default() };
        for scene in [&unsafe_link, &internal] {
            assert!(!svg::render(scene, options).unwrap().contains("<a "));
            assert_eq!(svg::warnings(scene, options).len(), 1);
        }
    }
}

#[test]
fn ipv6_web_links_preserve_the_authority_and_fragment() {
    for address in ["https://[::1]/docs", "http://[::ffff:192.0.2.1]:8080/", "https://[2001:db8::1]:443/path"] {
        let scene = scene(vec![row("Link", address, "details")]);
        let expected = format!("{address}#details");
        assert_eq!(scene.links.items[0].hyperlink.target, Target::Address(expected.clone()), "{address}");
        let xml = svg::render(&scene, Options::default()).unwrap();
        assert!(xml.contains(&format!(r#"href="{expected}""#)), "{xml}");
    }
}

#[test]
fn malformed_ipv6_hosts_ports_missing_authorities_and_controls_are_refused() {
    for address in [
        "https://[]/",
        "https://[not-an-ip]/",
        "https://[2001:db8::1/",
        "https://[2001:db8::1]extra/",
        "https://[2001:db8::1]:bad/",
        "https://[2001:db8::1]:65536/",
        "https://[::1]:/",
        "https:",
        "https:///missing",
        "https://:443",
        "https://bad\n.example",
    ] {
        let scene = scene(vec![row("Invalid", address, "")]);
        assert!(matches!(scene.links.items[0].hyperlink.target, Target::Refused(_)), "{address}");
        assert!(!svg::render(&scene, Options::default()).unwrap().contains("<a "));
    }
    let scene = scene(vec![row("Invalid", "https://example.test", "bad\nfragment")]);
    assert!(matches!(scene.links.items[0].hyperlink.target, Target::Refused(_)));
}

#[test]
fn an_unnamed_default_row_has_its_own_implicit_index() {
    let mut first = row("First", "https://example.test/first", "");
    first.name = None;
    let mut second = row("Second", "https://example.test/second", "");
    second.name = None;
    second.cells.push(Cell { name: "Default".into(), value: Some("1".into()), ..Default::default() });
    let scene = scene(vec![first, second]);
    let link = &scene.links.items[0].hyperlink;
    assert_eq!(link.target, Target::Address("https://example.test/second".into()));
    assert!(link.additional);
}

#[test]
fn refuse_excessive_hyperlink_rows_before_picking_a_target() {
    let rows = (0..4097).map(|i| row(&format!("Link{i}"), "https://example.test/", "")).collect();
    let error = scene::page(&drawing(rows), 0, Options::default().for_export("svg")).unwrap_err();
    assert_eq!(error, "shape hyperlink limit");
}

#[test]
fn refused_default_does_not_redirect_to_another_row() {
    let mut default = row("Unsafe", "javascript:alert(1)", "");
    default.cells.push(Cell { name: "Default".into(), value: Some("1".into()), ..Default::default() });
    let scene = scene(vec![row("Docs", "https://example.test/other", ""), default]);
    assert!(matches!(scene.links.items[0].hyperlink.target, Target::Refused(_)));
    let options = Options::default().for_export("svg");
    assert!(!svg::render(&scene, options).unwrap().contains("<a "));
    assert_eq!(svg::warnings(&scene, options).len(), 2);
}

#[test]
fn svg_summarizes_large_sets_of_extra_hyperlinks() {
    let mut scene = scene(vec![row("First", "https://example.test/a", ""), row("Extra", "https://example.test/b", "")]);
    let first = scene.links.items[0].clone();
    scene.links.items.resize(1500, first);
    for (id, item) in scene.links.items.iter_mut().enumerate() {
        item.shape = id as u32;
    }
    let warnings = svg::warnings(&scene, Options::default());
    assert_eq!(warnings.len(), 101);
    assert!(warnings.last().unwrap().contains("1400 more shapes"));
}
