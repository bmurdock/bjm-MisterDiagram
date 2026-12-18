//! Contributor-authored vector hyperlink projection tests.
use kurbo::{Rect, Shape as _};
use misterdiagram_render::{
    scene::{self, LinkRegion, Op, Options, Paint, Scene, SceneNavigation, ShapeHyperlink},
    svg,
};

fn scene(link: ShapeHyperlink) -> Scene {
    Scene {
        fit_empty: false,
        warnings: vec![],
        ops: vec![],
        pdf_strokes: Default::default(),
        bounds: Rect::ZERO,
        page_size: (4., 3.),
        navigation: SceneNavigation {
            page_name: "Overview".into(),
            links: vec![LinkRegion { page: Some(0), shape: 7, bounds: Rect::new(1., 1., 2., 2.), ops: 0..0, link }],
        },
    }
}

#[test]
fn evaluated_shape_retains_resolved_hyperlink_metadata() {
    let mut document = misterdiagram_model::skeleton::document(false);
    let mut shape = misterdiagram_model::skeleton::rectangle(7, 1., 1., 2., 1., "Documentation").unwrap();
    shape.sheet.sections.push(misterdiagram_model::Section {
        name: "Hyperlink".into(),
        rows: vec![misterdiagram_model::Row {
            name: Some("Docs".into()),
            cells: vec![
                misterdiagram_model::Cell { name: "Address".into(), value: Some("https://example.test/docs".into()), ..Default::default() },
                misterdiagram_model::Cell { name: "SubAddress".into(), value: Some("overview".into()), ..Default::default() },
                misterdiagram_model::Cell { name: "Description".into(), value: Some("Open docs".into()), ..Default::default() },
            ],
            ..Default::default()
        }],
        ..Default::default()
    });
    document.pages[0].shapes.push(shape);
    let page = scene::evaluated::page(&document, 0, Options::default(), &mut scene::SceneBudget::default()).unwrap();
    assert_eq!(page.scene.navigation.links.len(), 1);
    let link = &page.scene.navigation.links[0];
    assert_eq!(link.page, Some(document.pages[0].id));
    assert_eq!(link.shape, 7);
    assert_eq!(link.link.external_url().as_deref(), Some("https://example.test/docs#overview"));
    assert_eq!(link.link.description, "Open docs");
}

#[test]
fn svg_link_warnings_bound_and_sanitize_the_page_name() {
    let mut scene = scene(ShapeHyperlink { address: "https://example.test".into(), ..Default::default() });
    scene.navigation.page_name = format!("A\nB\t{}END", "頁".repeat(4096));
    let mut unsupported = scene.navigation.links[0].clone();
    unsupported.link.address = "file:///omitted".into();
    scene.navigation.links.push(scene.navigation.links[0].clone());
    scene.navigation.links.push(unsupported);
    let warnings = svg::warnings(&scene, Options::default());
    assert_eq!(warnings.len(), 2);
    for message in warnings {
        let name = message.strip_prefix("SVG: page ").unwrap().split_once(" shape 7").unwrap().0;
        assert!(name.starts_with("A B "));
        assert_eq!(name.chars().count(), 256);
        assert!(!name.chars().any(char::is_control));
    }
}

#[test]
fn svg_link_hitboxes_expand_only_flat_dimensions_in_output_coordinates() {
    let mut scene = scene(ShapeHyperlink { address: "https://example.test".into(), ..Default::default() });
    for (bounds, expected) in [
        (Rect::new(1., 1., 1., 2.), r#"x="71" y="72" width="2" height="72""#),
        (Rect::new(1., 1., 2., 1.), r#"x="72" y="143" width="72" height="2""#),
        (Rect::new(1., 1., 2., 2.), r#"x="72" y="72" width="72" height="72""#),
    ] {
        scene.navigation.links[0].bounds = bounds;
        let xml = svg::render(&scene, Options { page_canvas: true, ..Default::default() }).unwrap();
        assert!(xml.contains(expected), "{xml}");
    }
}

#[test]
fn svg_uses_the_first_supported_row_in_sheet_order() {
    use misterdiagram_model::{Cell, Row, Section, skeleton};
    let mut doc = skeleton::document(false);
    let mut shape = skeleton::rectangle(1, 1., 1., 2., 1., "").unwrap();
    let row = |name: &str, url: &str| Row {
        name: Some(name.into()),
        cells: vec![Cell { name: "Address".into(), value: Some(url.into()), ..Default::default() }],
        ..Default::default()
    };
    shape.sheet.sections.push(Section {
        name: "Hyperlink".into(),
        rows: vec![row("Skip", "file:///omitted"), row("Z", "https://example.test/first"), row("A", "https://example.test/second")],
        ..Default::default()
    });
    doc.pages[0].shapes.push(shape);
    let page = scene::evaluated::page(&doc, 0, Options::default(), &mut scene::SceneBudget::default()).unwrap();
    let xml = svg::render(&page.scene, Options::default()).unwrap();
    assert!(xml.contains(r#"href="https://example.test/first""#), "{xml}");
    assert!(!xml.contains("example.test/second"));
    assert_eq!(svg::warnings(&page.scene, Options::default()).len(), 2);

    // A sparse local override must keep the inherited address and row position.
    let master = doc.pages[0].shapes[0].clone();
    doc.masters.push(misterdiagram_model::Master { id: 11, shapes: vec![master].into(), ..Default::default() });
    let instance = &mut doc.pages[0].shapes[0];
    instance.master = Some(11);
    instance.master_shape = Some(1);
    instance.sheet.sections.iter_mut().find(|s| s.name == "Hyperlink").unwrap().rows = vec![
        Row { name: Some("Skip".into()), deleted: true, ..Default::default() },
        Row {
            name: Some("z".into()),
            cells: vec![Cell { name: "Description".into(), value: Some("Local title".into()), ..Default::default() }],
            ..Default::default()
        },
    ];
    let page = scene::evaluated::page(&doc, 0, Options::default(), &mut scene::SceneBudget::default()).unwrap();
    let links = &page.scene.navigation.links;
    assert_eq!(links.len(), 2);
    assert_eq!(links[0].link.address, "https://example.test/first");
    assert_eq!(links[0].link.description, "Local title");
}

#[test]
fn svg_link_hitbox_follows_its_shape_paint_order() {
    let mut scene = scene(ShapeHyperlink { address: "https://example.test/back".into(), ..Default::default() });
    scene.ops = vec![
        Op::Path { even_odd: false, path: Rect::new(1., 1., 2., 2.).to_path(1e-5), paint: Paint::Solid(misterdiagram_color::Rgba::BLACK) },
        Op::Path { even_odd: false, path: Rect::new(1., 1., 2., 2.).to_path(1e-5), paint: Paint::Solid(misterdiagram_color::Rgba::WHITE) },
    ];
    scene.navigation.links[0].ops = 0..1;
    let xml = svg::render(&scene, Options::default()).unwrap();
    let first_path = xml.find("<path").unwrap();
    let link = xml.find("<a href=").unwrap();
    let second_path = xml[link + 1..].find("<path").map(|offset| link + 1 + offset).unwrap();
    assert!(first_path < link && link < second_path, "{xml}");
}

#[test]
fn svg_preserves_safe_web_link_with_subaddress_and_description() {
    let scene = scene(ShapeHyperlink {
        address: "https://example.test/docs".into(),
        sub_address: "details".into(),
        description: "Read the documentation".into(),
        new_window: true,
    });
    let xml = svg::render(&scene, Options::default()).unwrap();
    assert!(xml.contains("href=\"https://example.test/docs#details\""), "{xml}");
    assert!(xml.contains("target=\"_blank\""), "{xml}");
    assert!(xml.contains("<title>Read the documentation</title>"), "{xml}");
    assert!(svg::warnings(&scene, Options::default()).is_empty());
}

#[test]
fn svg_warns_when_only_the_first_web_link_is_retained_in_either_text_mode() {
    let mut scene = scene(ShapeHyperlink { address: "https://example.test/first".into(), ..Default::default() });
    let mut second = scene.navigation.links[0].clone();
    second.link.address = "https://example.test/second".into();
    scene.navigation.links.push(second);

    for text_outlines in [false, true] {
        let options = Options { text_outlines, ..Default::default() };
        let xml = svg::render(&scene, options).unwrap();
        assert_eq!(xml.matches("<a href=").count(), 1);
        assert!(xml.contains("href=\"https://example.test/first\""));
        assert!(!xml.contains("https://example.test/second"));
        let warnings = svg::warnings(&scene, options);
        assert_eq!(warnings.len(), 1, "text_outlines={text_outlines}");
        assert!(warnings[0].contains("page Overview shape 7") && warnings[0].contains("additional hyperlink"), "{warnings:?}");
    }
}

#[test]
fn unsafe_or_internal_svg_link_warns_without_emitting_anchor() {
    let unsafe_link = scene(ShapeHyperlink { address: "javascript:alert(1)".into(), ..Default::default() });
    let internal = scene(ShapeHyperlink { sub_address: "Detail Page".into(), ..Default::default() });
    for text_outlines in [false, true] {
        let options = Options { text_outlines, ..Default::default() };
        for scene in [&unsafe_link, &internal] {
            assert!(!svg::render(scene, options).unwrap().contains("<a href="));
            assert_eq!(svg::warnings(scene, options).len(), 1);
        }
    }
}

#[test]
fn ipv6_web_links_preserve_the_authority_and_fragment() {
    for address in ["https://[::1]/docs", "http://[::ffff:192.0.2.1]:8080/", "https://[2001:db8::1]:443/path"] {
        let link = ShapeHyperlink { address: address.into(), sub_address: "details".into(), ..Default::default() };
        let expected = format!("{address}#details");
        assert_eq!(link.external_url().as_deref(), Some(expected.as_str()), "{address}");
        let xml = svg::render(&scene(link), Options::default()).unwrap();
        assert!(xml.contains(&format!(r#"href="{expected}""#)), "{xml}");
    }
}

#[test]
fn ipv6_web_links_reject_malformed_brackets_and_ports() {
    for address in [
        "https://[]/",
        "https://[not-an-ip]/",
        "https://[2001:db8::1/",
        "https://[2001:db8::1]extra/",
        "https://[2001:db8::1]:bad/",
        "https://[2001:db8::1]:65536/",
    ] {
        assert!(ShapeHyperlink { address: address.into(), ..Default::default() }.external_url().is_none(), "{address}");
    }
}

#[test]
fn external_url_rejects_missing_authority_and_controls() {
    for address in ["https:", "https:///missing", "https://:443", "https://bad\n.example"] {
        assert!(ShapeHyperlink { address: address.into(), ..Default::default() }.external_url().is_none(), "{address}");
    }
    assert!(
        ShapeHyperlink { address: "https://example.test".into(), sub_address: "bad\nfragment".into(), ..Default::default() }.external_url().is_none()
    );
}
