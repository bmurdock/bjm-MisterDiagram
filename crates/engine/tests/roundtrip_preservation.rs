//! Contributor-authored packages for the editing and round-trip defects in #56.
use misterdiagram_engine::Session;
use misterdiagram_model::{Document, XmlElement, skeleton::VISIO_NS};
use misterdiagram_opc::{PackageOut, RelsOut};
use misterdiagram_vsdx::{SaveKind, import, parse_xml, write, write_as};
use serde_json::json;

const REL: &str = "http://schemas.microsoft.com/visio/2010/relationships/";
const ATTR: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const COMMENTS: &str = "visio/notes/review.xml";
const DATA: &str = "<Data1>asset-14</Data1><Data2>bay-7</Data2><Data3>level-2</Data3>\
    <x:Extra xmlns:x='urn:inspection' x:key='42'><x:Child>review</x:Child></x:Extra>";

fn shape(id: u32, data: &str) -> String {
    format!(
        "<Shape ID='{id}' Type='Shape'><Cell N='PinX' V='{id}'/><Cell N='PinY' V='2'/>\
         <Cell N='Width' V='1'/><Cell N='Height' V='1'/><Cell N='LocPinX' V='0.5'/><Cell N='LocPinY' V='0.5'/>\
         <Text>Box {id}</Text>{data}</Shape>"
    )
}

fn group() -> String {
    format!(
        "<Shape ID='3' Type='Group'><Cell N='PinX' V='1'/><Cell N='PinY' V='2'/>\
         <Cell N='Width' V='3'/><Cell N='Height' V='3'/><Shapes>{}{}</Shapes></Shape>",
        shape(1, DATA),
        shape(2, "")
    )
}

fn document_package(document: &str, rels: &RelsOut) -> PackageOut {
    let mut out = PackageOut::default();
    let mut root = RelsOut::default();
    root.add(&format!("{REL}document"), "visio/document.xml", false);
    out.rels("", &root);
    out.rels("visio/document.xml", rels);
    out.xml_part(
        "visio/document.xml",
        "application/vnd.ms-visio.drawing.main+xml",
        format!("<VisioDocument xmlns='{VISIO_NS}'>{document}</VisioDocument>").into_bytes(),
    );
    out
}

fn package(shapes: &str, document: &str, comments: Option<&str>) -> Vec<u8> {
    let mut rels = RelsOut::default();
    rels.add(&format!("{REL}pages"), "pages/pages.xml", false);
    rels.add(&format!("{REL}masters"), "masters/masters.xml", false);
    if comments.is_some() {
        rels.add(&format!("{REL}comments"), "notes/review.xml", false);
    }
    let mut out = document_package(document, &rels);
    if let Some(xml) = comments {
        out.xml_part(COMMENTS, "application/vnd.ms-visio.comments+xml", xml.as_bytes().to_vec());
    }
    let mut pages = format!("<Pages xmlns='{VISIO_NS}' xmlns:r='{ATTR}'>");
    let mut rels = RelsOut::default();
    for (id, contents) in [(0, shapes.to_owned()), (1, shape(1, "<Data1>other page</Data1>"))] {
        let file = format!("page{id}.xml");
        let rid = rels.add(&format!("{REL}page"), &file, false);
        pages.push_str(&format!("<Page ID='{id}' Name='Page {id}'><PageSheet/><Rel r:id='{rid}'/></Page>"));
        out.xml_part(
            &format!("visio/pages/{file}"),
            "application/vnd.ms-visio.page+xml",
            format!("<PageContents xmlns='{VISIO_NS}'><Shapes>{contents}</Shapes></PageContents>").into_bytes(),
        );
    }
    pages.push_str("</Pages>");
    out.rels("visio/pages/pages.xml", &rels);
    out.xml_part("visio/pages/pages.xml", "application/vnd.ms-visio.pages+xml", pages.into_bytes());
    let mut rels = RelsOut::default();
    let rid = rels.add(&format!("{REL}master"), "master1.xml", false);
    out.rels("visio/masters/masters.xml", &rels);
    out.xml_part(
        "visio/masters/masters.xml",
        "application/vnd.ms-visio.masters+xml",
        format!("<Masters xmlns='{VISIO_NS}' xmlns:r='{ATTR}'><Master ID='1'><PageSheet/><Rel r:id='{rid}'/></Master></Masters>").into_bytes(),
    );
    out.xml_part("visio/masters/master1.xml", "application/vnd.ms-visio.master+xml", format!("<MasterContents xmlns='{VISIO_NS}'/>").into_bytes());
    out.finish().unwrap()
}

fn session(bytes: &[u8]) -> Session {
    let mut s = Session::new();
    let drawing = import(bytes).unwrap();
    s.edit_document(|doc, _| {
        *doc = drawing;
        Ok(())
    })
    .unwrap();
    s
}

fn saved(d: &Document) -> Document {
    import(&write(d).unwrap().bytes).unwrap()
}

fn shapes(doc: &Document, page: usize) -> &XmlElement {
    doc.parts[&doc.pages[page].part].xml.as_ref().unwrap().child("Shapes").unwrap()
}

fn check_data(doc: &Document, grouped: bool) {
    check_data_for(doc, grouped, "1");
}

fn check_data_for(doc: &Document, grouped: bool, id: &str) {
    let container = shapes(doc, 0);
    let owner = if grouped { container.child("Shape").unwrap().child("Shapes").unwrap() } else { container };
    let first = owner.elements().find(|e| e.attr("ID") == Some(id)).unwrap();
    assert_eq!(first.child("Text").unwrap().text(), "Box 1");
    for (key, value) in [("Data1", "asset-14"), ("Data2", "bay-7"), ("Data3", "level-2")] {
        assert_eq!(first.child(key).map(XmlElement::text).as_deref(), Some(value), "{key}");
    }
    let extension = first.elements().find(|e| e.namespace == "urn:inspection" && e.name == "Extra").unwrap();
    assert_eq!(extension.attr("x:key"), Some("42"));
    assert_eq!(extension.text(), "review");
    assert!(owner.elements().find(|e| e.attr("ID") == Some("2")).unwrap().child("Data1").is_none());
    assert_eq!(shapes(doc, 1).child("Shape").unwrap().child("Data1").unwrap().text(), "other page");
}

#[test]
fn group_preserves_auxiliary_data_and_extensions_on_the_original_shape() {
    let mut s = session(&package(&(shape(1, DATA) + &shape(2, "")), "", None));
    s.execute("shape.move", &json!({"id":1,"x":2,"y":3})).unwrap();
    check_data(s.document(), false);
    s.execute("shape.group", &json!({"ids":[1,2]})).unwrap();
    check_data(&saved(s.document()), true);
}

#[test]
fn ungroup_preserves_data_from_an_imported_group() {
    let mut s = session(&package(&group(), "", None));
    check_data(s.document(), true);
    s.execute("shape.ungroup", &json!({"id":3})).unwrap();
    check_data(&saved(s.document()), false);
}

#[test]
fn grouping_preserves_a_live_shape_with_the_maximum_id() {
    let input = shape(1, DATA).replacen("ID='1'", "ID='4294967295'", 1) + &shape(2, "");
    let mut s = session(&package(&input, "", None));
    s.execute("shape.group", &json!({"ids":[u32::MAX,2]})).unwrap();
    check_data_for(&saved(s.document()), true, "4294967295");
}

#[test]
fn ungrouping_preserves_a_live_maximum_id_after_a_deleted_master_child() {
    let input =
        format!("<Shape ID='4294967295' MasterShape='8' Del='1'><Data1>marker</Data1></Shape>{}", group().replacen("ID='1'", "ID='4294967295'", 1));
    let mut s = session(&package(&input, "", None));
    s.execute("shape.ungroup", &json!({"id":3})).unwrap();
    let d = saved(s.document());
    let entries: Vec<_> = shapes(&d, 0).elements().filter(|e| e.attr("ID") == Some("4294967295")).collect();
    assert_eq!(entries.len(), 2);
    assert_eq!(entries[0].attr("Del"), Some("1"));
    assert_eq!(entries[0].child("Data1").unwrap().text(), "marker");
    assert_eq!(entries[1].child("Data1").map(XmlElement::text).as_deref(), Some("asset-14"));
    assert!(entries[1].elements().any(|e| e.namespace == "urn:inspection"));

    // Selecting the live member again must leave its deleted sibling alone.
    s.execute("shape.group", &json!({"ids":[u32::MAX,2]})).unwrap();
    let d = saved(s.document());
    let roots: Vec<_> = shapes(&d, 0).elements().collect();
    assert_eq!(roots.len(), 2);
    assert_eq!(roots[0].attr("Del"), Some("1"));
    assert_eq!(roots[0].child("Data1").unwrap().text(), "marker");
    let members = roots[1].child("Shapes").unwrap();
    assert_eq!(members.elements().count(), 2);
    assert_eq!(members.child("Shape").unwrap().child("Data1").unwrap().text(), "asset-14");
}

#[test]
fn a_deleted_master_child_in_another_group_cannot_shadow_the_live_shape() {
    let marker = group()
        .replace(&shape(1, DATA), "<Shape ID='4294967295' MasterShape='8' Del='true'><Data1>marker</Data1></Shape>")
        .replace(&shape(2, ""), &shape(9, ""));
    let live = shape(1, DATA).replacen("ID='1'", "ID='4294967295'", 1);
    let mut s = session(&package(&format!("{marker}{live}{}", shape(2, "")), "", None));
    s.execute("shape.group", &json!({"ids":[u32::MAX,2]})).unwrap();
    let d = saved(s.document());
    let data: Vec<_> =
        shapes(&d, 0).elements().map(|group| group.child("Shapes").unwrap().child("Shape").unwrap().child("Data1").unwrap().text()).collect();
    assert_eq!(data, ["marker", "asset-14"]);
}

#[test]
fn grouping_members_of_a_live_maximum_id_group_skips_an_earlier_marker() {
    let input =
        format!("<Shape ID='4294967295' MasterShape='8' Del='1'><Data1>marker</Data1></Shape>{}", group().replacen("ID='3'", "ID='4294967295'", 1));
    let mut s = session(&package(&input, "", None));
    s.execute("shape.group", &json!({"ids":[1,2]})).unwrap();
    let d = saved(s.document());
    let roots: Vec<_> = shapes(&d, 0).elements().collect();
    assert_eq!(roots[0].child("Data1").unwrap().text(), "marker");
    let nested = roots[1].child("Shapes").unwrap().child("Shape").unwrap();
    assert_eq!(nested.child("Shapes").unwrap().child("Shape").unwrap().child("Data1").unwrap().text(), "asset-14");
}

#[test]
fn ungroup_selects_only_live_members_when_a_marker_shares_the_maximum_id() {
    let input = group().replacen("ID='1'", "ID='4294967295'", 1).replacen("<Shapes>", "<Shapes><Shape ID='4294967295' MasterShape='8' Del='1'/>", 1);
    let mut s = session(&package(&input, "", None));
    let original = saved(s.document());
    let result = s.execute("shape.ungroup", &json!({"id":3})).unwrap();
    assert_eq!(result["ids"], json!([u32::MAX, 2]));
    let d = saved(s.document());
    assert_eq!(shapes(&d, 0).elements().count(), 2);
    check_data_for(&d, false, "4294967295");
    s.execute("edit.undo", &json!({})).unwrap();
    assert_eq!(shapes(&saved(s.document()), 0), shapes(&original, 0));
}

fn with_hidden_child() -> Session {
    let hidden = "<Shape ID='4294967295' MasterShape='8' Del='true' Type='Group'><Shapes>\
        <Shape ID='1'><Data1>hidden</Data1></Shape><Shape ID='4'/></Shapes></Shape>";
    session(&package(&format!("{hidden}{}", group()), "", None))
}

#[test]
fn delete_skips_matching_children_of_deleted_groups() {
    let mut s = with_hidden_child();
    let before = saved(s.document());
    s.execute("shape.delete", &json!({"id":1})).unwrap();
    let after = saved(s.document());
    assert_eq!(after.pages[0].shapes[1].shapes.iter().map(|c| c.id).collect::<Vec<_>>(), [2]);
    assert_eq!(shapes(&after, 0).child("Shape"), shapes(&before, 0).child("Shape"));
    s.execute("edit.undo", &json!({})).unwrap();
    assert_eq!(shapes(&saved(s.document()), 0), shapes(&before, 0));
}

#[test]
fn order_skips_matching_children_of_deleted_groups() {
    let mut s = with_hidden_child();
    let before = saved(s.document());
    s.execute("shape.order", &json!({"id":1,"order":"front"})).unwrap();
    let after = saved(s.document());
    assert_eq!(after.pages[0].shapes[1].shapes.iter().map(|c| c.id).collect::<Vec<_>>(), [2, 1]);
    assert_eq!(shapes(&after, 0).child("Shape"), shapes(&before, 0).child("Shape"));
    s.execute("edit.undo", &json!({})).unwrap();
    assert_eq!(shapes(&saved(s.document()), 0), shapes(&before, 0));
}

// Session::execute caps scalar IDs at u32::MAX - 1. Rust callers can also
// invoke the public registry callbacks directly with a full-width shape ID.
fn run_on_maximum_id(command: &str, params: serde_json::Value) -> Document {
    let marker = "<Shape ID='4294967295' MasterShape='8' Del='1'><Data1>marker</Data1></Shape>";
    let live = shape(1, DATA).replacen("ID='1'", "ID='4294967295'", 1);
    let mut s = session(&package(&format!("{marker}{live}{}", shape(2, "")), "", None));
    (misterdiagram_engine::find_command(command).unwrap().run)(&mut s, &params).unwrap();
    saved(s.document())
}

#[test]
fn delete_handler_preserves_the_marker_sharing_the_maximum_id() {
    let after = run_on_maximum_id("shape.delete", json!({"id":u32::MAX}));
    let roots = shapes(&after, 0).elements().collect::<Vec<_>>();
    assert_eq!(roots.len(), 2);
    assert_eq!(roots[0].attr("Del"), Some("1"));
    assert_eq!(roots[0].child("Data1").unwrap().text(), "marker");
    assert_eq!(roots[1].attr("ID"), Some("2"));
}

#[test]
fn order_handler_moves_the_live_maximum_id_instead_of_the_marker() {
    let after = run_on_maximum_id("shape.order", json!({"id":u32::MAX,"order":"front"}));
    let roots = shapes(&after, 0).elements().collect::<Vec<_>>();
    assert_eq!(roots[0].child("Data1").unwrap().text(), "marker");
    assert_eq!(roots[1].attr("ID"), Some("2"));
    assert_eq!(roots[2].child("Data1").unwrap().text(), "asset-14");
}

#[test]
fn delete_group_keeps_connections_and_selection_for_hidden_ids_live_elsewhere() {
    use misterdiagram_model::{Connect, ShapeId};
    let input = group().replace(&shape(1, DATA), "<Shape ID='9' Del='1'><Shapes><Shape ID='1'/></Shapes></Shape>");
    let mut s = session(&package(&(input + &shape(1, DATA) + &shape(4, "")), "", None));
    s.edit_document(|doc, selection| {
        doc.pages[0].connects.push(Connect { from_sheet: 4, to_sheet: 1, ..Default::default() });
        selection.shapes = vec![ShapeId(1), ShapeId(2), ShapeId(3)];
        Ok(())
    })
    .unwrap();
    assert_eq!(s.document().pages[0].connects.len(), 1);
    s.execute("shape.delete", &json!({"id":3})).unwrap();
    let after = saved(s.document());
    assert_eq!(after.pages[0].connects.len(), 1);
    assert_eq!(after.pages[0].connects[0].to_sheet, 1);
    assert_eq!(s.selection().shapes, [ShapeId(1)]);
}

#[test]
fn order_steps_over_deleted_siblings() {
    let marker = "<Shape ID='4294967295' MasterShape='8' Del='1'><Data1>marker</Data1></Shape>";
    let mut s = session(&package(&(shape(1, DATA) + marker + &shape(2, "")), "", None));
    for (direction, expected) in [("forward", [2, 1]), ("backward", [1, 2])] {
        s.execute("shape.order", &json!({"id":1,"order":direction})).unwrap();
        let after = saved(s.document());
        let live = after.pages[0].shapes.iter().filter(|s| !misterdiagram_vsdx::shape_deleted(s));
        assert_eq!(live.map(|s| s.id).collect::<Vec<_>>(), expected);
        assert_eq!(shapes(&after, 0).elements().find(|e| e.attr("Del") == Some("1")).unwrap().child("Data1").unwrap().text(), "marker");
    }
}

#[test]
fn ungroup_preserves_extension_attributes_declared_on_the_old_parent() {
    let input = group().replace(" xmlns:x='urn:inspection'", "").replace("Type='Group'", "Type='Group' xmlns:x='urn:inspection'");
    let mut s = session(&package(&input, "", None));
    s.execute("shape.ungroup", &json!({"id":3})).unwrap();
    check_data(&saved(s.document()), false);
}

#[test]
fn ungroup_preserves_namespace_bindings_used_only_in_attribute_values() {
    let input = group()
        .replace("Type='Group'", "Type='Group' xmlns:q='urn:outer' xmlns:xsi='http://www.w3.org/2001/XMLSchema-instance'")
        .replace("<Shapes>", "<Shapes xmlns:q='urn:types'>")
        .replace("<Shape ID='2'", "<Shape ID='2' xmlns:q='urn:second' xsi:type='q:Shape'")
        .replace("x:key='42'", "x:key='42' xsi:type='q:Inspection'")
        .replace("<x:Child>", "<x:Child xmlns:q='urn:local' xsi:type='q:Detail'>");
    let mut s = session(&package(&input, "", None));
    s.execute("shape.ungroup", &json!({"id":3})).unwrap();
    let d = saved(s.document());
    let owner = shapes(&d, 0).child("Shape").unwrap();
    let extra = owner.elements().find(|e| e.namespace == "urn:inspection").unwrap();
    assert_eq!(extra.attr("xsi:type"), Some("q:Inspection"));
    assert_eq!(extra.attr("xmlns:q").or_else(|| owner.attr("xmlns:q")), Some("urn:types"));
    let detail = extra.elements().next().unwrap();
    assert_eq!(detail.attr("xsi:type"), Some("q:Detail"));
    assert_eq!(detail.attr("xmlns:q"), Some("urn:local"));
    let second = shapes(&d, 0).elements().find(|e| e.attr("ID") == Some("2")).unwrap();
    assert_eq!(second.attr("xmlns:q"), Some("urn:second"));
    assert_eq!(second.attr("xsi:type"), Some("q:Shape"));
}

#[test]
fn absent_optional_page_and_master_names_stay_absent() {
    let original = import(&package("", "", None)).unwrap();
    let mut round = saved(&original);
    let master = round.parts["visio/masters/masters.xml"].xml.as_ref().unwrap().child("Master").unwrap();
    assert_eq!((master.attr("Name"), master.attr("NameU")), (None, None));
    assert!(!round.pages[0].attributes.contains_key("NameU"));
    round.pages[0].name_u = "New page".into();
    round.masters[0].name = "New master".into();
    let edited = saved(&round);
    assert_eq!(edited.pages[0].name_u, "New page");
    assert_eq!(edited.masters[0].name, "New master");
}

#[test]
fn first_section_precedes_text_and_data() {
    let mut s = session(&package(&shape(1, DATA), "", None));
    s.execute("sheet.section.add", &json!({"id":1,"section":"User"})).unwrap();
    let d = saved(s.document());
    let names: Vec<_> = shapes(&d, 0).child("Shape").unwrap().elements().filter(|e| !e.is_visio("Cell")).map(|e| e.name.as_str()).collect();
    assert_eq!(names, ["Section", "Text", "Data1", "Data2", "Data3", "Extra"]);
}

#[test]
fn sparse_numeric_fonts_keep_the_same_face_after_save_and_edit() {
    let faces = "<FaceNames><FaceName ID='7' NameU='Courier New'/><FaceName ID='9' NameU='Calibri'/></FaceNames>";
    let text = shape(1, "").replace("<Text>", "<Section N='Character'><Row IX='0'><Cell N='Font' V='7'/></Row></Section><Text>");
    let input = package(&(text + &shape(2, "")), faces, None);
    let original = import(&input).unwrap();
    assert_eq!(saved(&original).face_names, original.face_names);
    let mut s = session(&input);
    s.execute("format.text", &json!({"id":2,"font":"Arial"})).unwrap();
    let after = saved(s.document());
    assert_eq!(after.face_names[&7], "Courier New");
    assert_eq!(after.face_names[&9], "Calibri");
    let style = s.execute("shape.inspect", &json!({"id":1,"sections":["style"]})).unwrap();
    assert_eq!(style["style"]["text"]["font"], "Courier New");
}

#[test]
fn adding_calibri_to_another_shape_does_not_steal_saved_face_four() {
    let faces = "<FaceNames><FaceName ID='4' NameU='Courier New'/></FaceNames>";
    let font = |s: &mut Session, id| s.execute("shape.inspect", &json!({"id":id,"sections":["style"]})).unwrap()["style"]["text"]["font"].clone();
    for (saved, formula) in
        [("4", None), ("4.0", None), ("4E+00", None), ("4", Some("4")), ("4", Some("+4")), ("4", Some("GUARD(4)")), ("4", Some("GUARD(GUARD(+4))"))]
    {
        let attr = formula.map(|f| format!(" F='{f}'")).unwrap_or_default();
        let text =
            shape(1, "").replace("<Text>", &format!("<Section N='Character'><Row IX='0'><Cell N='Font' V='{saved}'{attr}/></Row></Section><Text>"));
        let mut s = session(&package(&(text + &shape(2, "")), faces, None));
        assert_eq!(font(&mut s, 1), "Courier New");
        s.execute("format.text", &json!({"id":2,"font":"Calibri"})).unwrap();
        let mut reopened = session(&write(s.document()).unwrap().bytes);
        assert_eq!(font(&mut reopened, 1), "Courier New", "saved ID {saved}{attr}");
        assert_eq!(font(&mut reopened, 2), "Calibri");
        let d = reopened.document();
        assert_eq!(d.face_names[&4], "Courier New");
        let cell = &d.pages[0].shapes[0].sheet.sections[0].rows[0].cells[0];
        assert_eq!((cell.value.as_deref(), cell.formula.as_deref()), (Some(saved), formula));
    }
}

#[test]
fn calculated_font_ids_still_come_from_the_host_during_a_collision() {
    let faces = "<FaceNames><FaceName ID='4' NameU='Courier New'/><FaceName ID='9' NameU='Calibri'/></FaceNames>";
    let text = shape(1, "")
        .replace("<Text>", "<Section N='Character'><Row IX='0'><Cell N='Font' V='4' F='GUARD(FONT(&quot;Calibri&quot;))'/></Row></Section><Text>");
    let mut doc = import(&package(&text, faces, None)).unwrap();
    doc.face_names.insert(10, "Arial".into());
    let after = saved(&doc);
    let font = &after.pages[0].shapes[0].sheet.sections[0].rows[0].cells[0];
    assert_eq!(font.value.as_deref(), Some("9"));
    assert_eq!(font.formula.as_deref(), Some("GUARD(FONT(\"Calibri\"))"));
}

#[test]
fn mixed_face_ids_keep_source_order_metadata_and_implicit_positions() {
    let faces = "<FaceNames><FaceName ID='7' NameU='First'/><FaceName NameU='Implicit'/>\
        <FaceName IX='5' NameU='Indexed'/><FaceName ID='7' IX='8' NameU='Last' Flags='12'/></FaceNames>";
    let mut original = import(&package("", faces, None)).unwrap();
    let table = |d: &Document| d.parts[&d.main_part].xml.as_ref().unwrap().child("FaceNames").unwrap().clone();
    let before = table(&original);
    assert_eq!(original.face_names[&1], "Implicit");
    assert_eq!(original.face_names[&7], "Last");
    assert_eq!(table(&saved(&original)), before);
    original.face_names.insert(9, "Added".into());
    let after = saved(&original);
    assert_eq!(after.face_names, original.face_names);
    assert!(table(&after).children.starts_with(&before.children));
    original.face_names.remove(&7);
    assert_eq!(saved(&original).face_names, original.face_names, "removing an earlier row must not renumber implicit faces");
}

#[test]
fn recalculated_font_formula_uses_the_saved_face_id() {
    let faces = "<FaceNames><FaceName ID='7' NameU='Courier New'/><FaceName ID='9' NameU='Calibri'/></FaceNames>";
    let text = shape(1, "")
        .replace("<Text>", "<Section N='Character'><Row IX='0'><Cell N='Font' V='7' F='FONT(&quot;Courier New&quot;)'/></Row></Section><Text>");
    let mut original = import(&package(&text, faces, None)).unwrap();
    original.face_names.insert(10, "Arial".into());
    let after = saved(&original);
    let font = &after.pages[0].shapes[0].sheet.sections[0].rows[0].cells[0];
    assert_eq!(font.value.as_deref(), Some("7"));
    assert_eq!(after.face_names[&7], "Courier New");
}

fn commented(shapes: &str, targets: &[(u32, Option<u32>)]) -> Session {
    let mut xml =
        format!("<Comments xmlns='{VISIO_NS}' xmlns:x='urn:review'><AuthorList><AuthorEntry ID='1' Name='Reviewer'/></AuthorList><CommentList>");
    for (id, (page, shape)) in targets.iter().enumerate() {
        let shape = shape.map(|id| format!(" ShapeID='{id}'")).unwrap_or_default();
        xml.push_str(&format!(
            "<CommentEntry PageID='{page}'{shape} CommentID='{id}' AuthorID='1' Date='2026-01-01T00:00:00Z'>Review {id}</CommentEntry>"
        ));
    }
    xml.push_str("<x:CommentEntry PageID='1' ShapeID='1'>extension</x:CommentEntry></CommentList></Comments>");
    session(&package(shapes, "", Some(&xml)))
}

fn targets(s: &Session) -> Vec<(String, Option<String>, String)> {
    let doc = saved(s.document());
    let root = parse_xml(&doc.parts[COMMENTS].bytes).unwrap();
    assert_eq!(root.child("AuthorList").unwrap().child("AuthorEntry").unwrap().attr("Name"), Some("Reviewer"));
    let list = root.child("CommentList").unwrap();
    assert!(list.elements().any(|e| e.namespace == "urn:review" && e.attr("ShapeID") == Some("1") && e.text() == "extension"));
    list.elements()
        .filter(|e| e.is_visio("CommentEntry"))
        .map(|e| (e.attr("PageID").unwrap().to_owned(), e.attr("ShapeID").map(str::to_owned), e.text()))
        .collect()
}

#[test]
fn deleting_a_shape_detaches_only_its_comments_before_id_reuse() {
    let mut s = commented(&(shape(1, "") + &shape(2, "")), &[(0, Some(2)), (0, Some(1)), (1, Some(1)), (0, None)]);
    let original = targets(&s);
    s.execute("shape.delete", &json!({"id":2})).unwrap();
    let mut detached = original.clone();
    detached[0].1 = None;
    assert_eq!(targets(&s), detached);
    s.execute("edit.undo", &json!({})).unwrap();
    assert_eq!(targets(&s), original);
    s.execute("edit.redo", &json!({})).unwrap();
    let new = s.execute("shape.draw.rect", &json!({"x":3,"y":3,"width":1,"height":1})).unwrap();
    assert_eq!(new["id"], 2);
    assert_eq!(targets(&s), detached);
}

#[test]
fn deleting_a_group_detaches_descendants_but_ungroup_keeps_member_comments() {
    let mut s = commented(&group(), &[(0, Some(3)), (0, Some(1)), (1, Some(1))]);
    let mut expected = targets(&s);
    s.execute("shape.ungroup", &json!({"id":3})).unwrap();
    expected[0].1 = None;
    assert_eq!(targets(&s), expected);
    s.execute("edit.undo", &json!({})).unwrap();
    s.execute("shape.delete", &json!({"id":3})).unwrap();
    expected[1].1 = None;
    assert_eq!(targets(&s), expected);
}

#[test]
fn deleted_page_comments_cannot_follow_a_reused_page_id() {
    let mut s = commented(&shape(1, ""), &[(0, Some(1)), (1, Some(1)), (1, None)]);
    let original = targets(&s);
    s.execute("page.delete", &json!({"page":2})).unwrap();
    assert_eq!(targets(&s), original[..1]);
    s.execute("edit.undo", &json!({})).unwrap();
    assert_eq!(targets(&s), original);
    s.execute("edit.redo", &json!({})).unwrap();
    let new = s.execute("page.add", &json!({"name":"Replacement"})).unwrap();
    assert_eq!(new["id"], 1);
    assert_eq!(targets(&s), original[..1]);
}

#[test]
fn stencil_projection_does_not_carry_drawing_comments_into_reused_ids() {
    let original = commented(&shape(1, ""), &[(0, Some(1)), (0, None), (1, Some(1)), (1, None)]);
    let before = targets(&original);
    let template = session(&write_as(original.document(), SaveKind::Template).unwrap().bytes);
    assert_eq!(targets(&template), before);
    let mut stencil = session(&write_as(original.document(), SaveKind::Stencil).unwrap().bytes);
    assert_eq!(targets(&original), before);
    assert_eq!(stencil.execute("page.add", &json!({"name":"Replacement"})).unwrap()["id"], 1);
    assert_eq!(stencil.execute("shape.draw.rect", &json!({"x":1,"y":1,"width":1,"height":1})).unwrap()["id"], 1);
    let drawing = session(&write_as(stencil.document(), SaveKind::Drawing).unwrap().bytes);
    assert!(targets(&drawing).is_empty(), "the stencil retains only a PageSheet, not the drawing pages");
}

#[test]
fn stencil_projection_reconciles_pages_already_removed_from_the_model() {
    let original = commented(&shape(1, ""), &[(0, None), (1, Some(1))]);
    let mut document = original.document().clone();
    document.pages.pop();
    let stencil = session(&write_as(&document, SaveKind::Stencil).unwrap().bytes);
    assert!(targets(&stencil).is_empty());
}

#[test]
fn unrelated_comments_keep_their_original_bytes_across_shape_edits() {
    let mut s = commented(&(shape(1, "") + &shape(2, "")), &[(0, None), (1, Some(1))]);
    let bytes = s.document().parts[COMMENTS].bytes.clone();
    s.execute("shape.group", &json!({"ids":[1,2]})).unwrap();
    s.execute("shape.ungroup", &json!({"id":3})).unwrap();
    s.execute("shape.delete", &json!({"id":1})).unwrap();
    assert_eq!(saved(s.document()).parts[COMMENTS].bytes, bytes);
}

#[test]
fn missing_comment_part_does_not_break_an_existing_relationship() {
    let mut rels = RelsOut::default();
    rels.add(&format!("{REL}comments"), "notes/review.xml", false);
    let original = import(&document_package("", &rels).finish().unwrap()).unwrap();
    let after = saved(&original);
    assert_eq!(after.parts[&after.main_part].relationships, original.parts[&original.main_part].relationships);
    assert!(!after.parts.contains_key(COMMENTS));
}

#[test]
fn related_comment_xml_cannot_exceed_the_reader_depth_limit() {
    let deep = format!("<Comments xmlns='{VISIO_NS}'>{}{}</Comments>", "<x>".repeat(260), "</x>".repeat(260));
    let err = import(&package("", "", Some(&deep))).unwrap_err();
    assert!(err.to_string().contains("depth"), "{err}");
}
