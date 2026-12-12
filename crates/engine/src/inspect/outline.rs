//! A continuation identifies the next shape (or empty page) in the same filtered outline.
use super::*;
use misterdiagram_model::Page;
use std::collections::{BTreeMap, BTreeSet, hash_map::DefaultHasher};
use std::hash::{Hash, Hasher};

const RESPONSE_BYTES: usize = 64 * 1024;

struct Cursor {
    query: u64,
    page: usize,
    offset: usize,
}
impl Cursor {
    fn read(s: &Session, params: &Value) -> Result<Self> {
        let mut hash = DefaultHasher::new();
        "outline-by-id".hash(&mut hash);
        s.revision.hash(&mut hash);
        for key in ["page", "ids", "find", "cells"] {
            params.get(key).hash(&mut hash);
        }
        let query = hash.finish();
        let Some(cursor) = params.get("cursor") else { return Ok(Self { query, page: 0, offset: 0 }) };
        let invalid = || operation("invalid or stale outline cursor; restart the outline with the same filters");
        let mut parts = cursor.as_str().ok_or_else(invalid)?.split('.');
        if parts.next() != Some(&format!("{query:x}")) {
            return Err(invalid());
        }
        let page = parts.next().and_then(|s| s.parse().ok()).ok_or_else(invalid)?;
        let offset = parts.next().and_then(|s| s.parse().ok()).ok_or_else(invalid)?;
        if parts.next().is_some() || page >= s.document.pages.len() {
            return Err(invalid());
        }
        Ok(Self { query, page, offset })
    }
    fn at(&self, page: usize, offset: usize) -> String {
        format!("{:x}.{page}.{offset}", self.query)
    }
}

fn row(e: &mut Evaluator<'_>, scope: Scope, filter: &Filter) -> Result<Value> {
    let shape = e.shape(scope).ok_or_else(|| operation("shape not found"))?;
    let r = bounds(e, scope)?;
    let mut row = json!({"id":shape.id,"bounds":[round4(r.x0),round4(r.y0),round4(r.width()),round4(r.height())]});
    if !shape.name_u.is_empty() {
        row["name"] = json!(shape.name_u);
    }
    if let Some(master) = shape.master {
        row["master"] = json!(master);
    }
    if shape.shape_type.as_deref().is_some_and(|kind| kind != "Shape") {
        row["type"] = json!(shape.shape_type);
    }
    match e.text_body(scope) {
        Ok(body) => {
            let text = body.text();
            if !text.is_empty() {
                row["text"] = Value::String(text);
            }
        }
        Err(misterdiagram_sheet::Error::Limit) => row["text_omitted"] = json!("evaluation limit"),
        Err(error) => return Err(operation(error)),
    }
    if filter.cells_present {
        row["cells"] = requested_cells(e, scope, filter, &mut Budget(RESPONSE_BYTES))?;
    }
    Ok(row)
}

fn endpoints(page: &Page) -> BTreeMap<u32, [Option<u32>; 2]> {
    let mut links = BTreeMap::new();
    for c in page.connects.iter() {
        let end = match c.from_cell.as_deref() {
            Some("BeginX" | "BeginY") => 0,
            Some("EndX" | "EndY") => 1,
            _ => continue,
        };
        links.entry(c.from_sheet).or_insert([None; 2])[end] = Some(c.to_sheet);
    }
    links
}
fn link(id: u32, [begin, end]: &[Option<u32>; 2]) -> Value {
    let mut value = json!({"id":id});
    if let Some(begin) = begin {
        value["begin"] = json!(begin);
    }
    if let Some(end) = end {
        value["end"] = json!(end);
    }
    value
}

// A very long label or page name may itself exceed a whole response. Shorten
// only on an otherwise empty chunk so ordinary labels survive byte boundaries.
fn preview(value: &mut Value, fields: &[&str]) {
    let mut truncated = Vec::new();
    for &field in fields {
        if let Some(text) = value[field].as_str().filter(|s| s.len() > 256) {
            value[field] = json!(&text[..text.floor_char_boundary(256)]);
            truncated.push(field);
        }
    }
    if !truncated.is_empty() {
        value["truncated_fields"] = json!(truncated);
    }
}

struct PageChunk {
    header: Value,
    shapes: Vec<Value>,
    links: Vec<Value>,
}
struct Output<'a> {
    session: &'a Session,
    budget: Budget,
    metadata: Value,
    selected: BTreeSet<u32>,
    pages: Vec<PageChunk>,
    remaining: usize,
}
impl<'a> Output<'a> {
    fn new(s: &'a Session, limit: usize) -> Result<Self> {
        let (ids, complete) = bounded_ids(s, RESPONSE_BYTES / 2);
        let mut selection = json!({"page":s.document.page_ordinal(s.selection.page),"ids":ids});
        let mut selected = BTreeSet::new();
        if !complete {
            selection["total_ids"] = json!(s.selection.shapes.len());
            selected.extend(s.selection.shapes.iter().map(|id| id.0));
        }
        let mut metadata = json!({"selection":selection});
        if !s.route_warnings.is_empty() {
            let mut warning_budget = Budget(RESPONSE_BYTES / 8);
            let warnings: Vec<Value> = s.route_warning_records().take_while(|warning| reserve(&mut warning_budget, warning)).collect();
            if warnings.len() < s.route_warnings.len() {
                metadata["route_warning_count"] = json!(s.route_warnings.len());
            }
            metadata["route_warnings"] = Value::Array(warnings);
        }
        // Reserve the maximum cursor, outer keys and punctuation before retaining any rows.
        let mut budget = Budget(RESPONSE_BYTES - 128);
        budget.charge(&metadata)?;
        Ok(Self { session: s, metadata, selected, budget, pages: Vec::new(), remaining: limit })
    }
    fn push(&mut self, header: &Value, mut row: Option<Value>, link: Option<&Value>) -> Result<bool> {
        if self.remaining == 0 {
            return Ok(false);
        }
        let new_page = self.pages.last().is_none_or(|p| p.header["page"] != header["page"]);
        let mut preview_header;
        let mut header = header;
        let fits = |header: &Value, row: Option<&Value>| {
            let mut budget = self.budget;
            ((!new_page || reserve(&mut budget, header))
                && row.is_none_or(|v| reserve(&mut budget, v))
                && link.is_none_or(|v| reserve(&mut budget, v)))
            .then_some(budget)
        };
        let budget = if let Some(budget) = fits(header, row.as_ref()) {
            budget
        } else if !self.pages.is_empty() {
            return Ok(false);
        } else {
            preview_header = header.clone();
            preview(&mut preview_header, &["name"]);
            header = &preview_header;
            if let Some(row) = &mut row {
                preview(row, &["text", "name", "type"]);
            }
            fits(header, row.as_ref())
                .ok_or_else(|| operation("outline item exceeds 65536 byte budget; retry without cells or request fewer cells"))?
        };
        self.budget = budget;
        if new_page {
            self.pages.push(PageChunk { header: header.clone(), shapes: Vec::new(), links: Vec::new() });
        }
        let current = self.pages.last_mut().ok_or_else(|| operation("outline page missing"))?;
        current.shapes.extend(row);
        current.links.extend(link.cloned());
        self.remaining -= 1;
        Ok(true)
    }
    fn finish(self, next: Option<String>) -> Result<Value> {
        let mut result = self.metadata;
        if let Some(next) = next {
            result["next_cursor"] = json!(next);
        }
        result["pages"] = Value::Array(
            self.pages
                .into_iter()
                .map(|mut chunk| {
                    chunk.header["shapes"] = Value::Array(chunk.shapes);
                    chunk.header["links"] = Value::Array(chunk.links);
                    chunk.header
                })
                .collect(),
        );
        // Restore the complete selection on narrow queries whenever it fits. In larger
        // responses the per-shape flag lets unfiltered walks recover all selected IDs.
        if !self.selected.is_empty() {
            let (ids, complete) = bounded_ids(self.session, RESPONSE_BYTES);
            if complete {
                let mut full = result.clone();
                full["selection"] = json!({"page":result["selection"]["page"], "ids":ids});
                if let Some(pages) = full["pages"].as_array_mut() {
                    for shape in pages.iter_mut().filter_map(|p| p["shapes"].as_array_mut()).flatten().filter_map(Value::as_object_mut) {
                        shape.remove("selected");
                    }
                }
                if Budget(RESPONSE_BYTES).charge(&full).is_ok() {
                    result = full;
                }
            }
        }
        if result.get("route_warning_count").is_some() {
            let mut budget = Budget(RESPONSE_BYTES);
            let warnings = self.session.route_warning_records().take_while(|warning| reserve(&mut budget, warning)).collect::<Vec<_>>();
            if warnings.len() == self.session.route_warnings.len() {
                let mut full = result.clone();
                if let Some(object) = full.as_object_mut() {
                    object.remove("route_warning_count");
                    object.insert("route_warnings".into(), Value::Array(warnings));
                }
                if Budget(RESPONSE_BYTES).charge(&full).is_ok() {
                    return Ok(full);
                }
            }
        }
        bounded(result)
    }
}
fn bounded_ids(session: &Session, bytes: usize) -> (Vec<Value>, bool) {
    let mut budget = Budget(bytes);
    let ids: Vec<_> = session.selection.shapes.iter().map(|id| json!(id.0)).take_while(|value| reserve(&mut budget, value)).collect();
    let complete = ids.len() == session.selection.shapes.len();
    (ids, complete)
}
fn reserve(budget: &mut Budget, item: &Value) -> bool {
    // Charge a separator too, even for the first element.
    let Some(left) = budget.0.checked_sub(1) else { return false };
    budget.0 = left;
    budget.charge(item).is_ok()
}

pub(super) fn document(
    s: &Session,
    p: &Value,
    e: &mut Evaluator<'_>,
    filter: &Filter,
    page_filter: Option<usize>,
    ids: Option<&[u32]>,
    find: Option<&str>,
) -> Result<Value> {
    let cursor = Cursor::read(s, p)?;
    let limit = p
        .get("limit")
        .map(|v| {
            v.as_u64()
                .and_then(|n| usize::try_from(n).ok())
                .filter(|n| (1..=1000).contains(n))
                .ok_or_else(|| operation("outline limit must be 1 through 1000"))
        })
        .transpose()?
        .unwrap_or(usize::MAX);
    let mut output = Output::new(s, limit)?;
    for (ordinal, (index, page)) in s.document.page_order().enumerate().skip(cursor.page) {
        if page_filter.is_some_and(|f| f != index) {
            continue;
        }
        let header = json!({"page":ordinal+1,"id":page.id,"name":page.name,"links":[],"shapes":[]});
        // A requested list can repeat IDs, so it resumes by position. For a
        // page walk the cursor holds the next shape ID in the evaluator index.
        let offset = if ordinal == cursor.page { cursor.offset } else { 0 };
        let start = u32::try_from(offset).map_err(|_| operation("invalid outline cursor offset"))?;
        let mut linked = BTreeSet::new();
        if let Some(ids) = ids {
            if offset >= ids.len() {
                return Err(operation("invalid outline cursor offset"));
            }
            linked.extend(&ids[..offset]);
        } else if start != 0 && e.shape(Scope::PageShape { page: page.id, shape: start }).is_none() {
            return Err(operation("invalid outline cursor offset"));
        }
        let links = endpoints(page);
        let mut matched = false;
        let mut next = Some(start);
        while let Some(position) = next {
            let (i, shape) = if let Some(ids) = ids {
                let Some(&id) = ids.get(position as usize) else { break };
                (position, id)
            } else {
                let Some(id) = e.page_shape_ids(page.id, position).next() else { break };
                (id, id)
            };
            next = i.checked_add(1);
            let scope = Scope::PageShape { page: page.id, shape };
            if !matches_find(e, scope, find)? {
                continue;
            }
            matched = true;
            if output.remaining == 0 {
                return output.finish(Some(cursor.at(ordinal, i as usize)));
            }
            let link = links.get(&shape).filter(|_| linked.insert(shape)).map(|ends| link(shape, ends));
            let mut row = row(e, scope, filter)?;
            if index == s.selection.page && output.selected.contains(&shape) {
                row["selected"] = json!(true);
            }
            if !output.push(&header, Some(row), link.as_ref())? {
                return output.finish(Some(cursor.at(ordinal, i as usize)));
            }
        }
        if !matched && !output.push(&header, None, None)? {
            return output.finish(Some(cursor.at(ordinal, 0)));
        }
    }
    output.finish(None)
}

#[cfg(test)]
mod tests {
    use super::*;
    use misterdiagram_model::ShapeId;

    fn drawing() -> Session {
        let mut session = Session::new();
        session.execute("shape.draw.rect", &json!({"x":1,"y":1,"width":1,"height":1,"text":"Synthetic label"})).unwrap();
        session
    }
    #[test]
    fn imported_oversized_text_does_not_hide_the_shape() {
        let mut s = crate::stored_error_tests::patch(&drawing(), |xml| {
            assert!(xml.contains("Synthetic label"));
            xml.replace("Synthetic label", &"a".repeat(70000))
        });
        let result = s.execute("document.inspect", &json!({"sections":["outline"]})).unwrap();
        let shape = &result["pages"][0]["shapes"][0];
        assert_eq!(shape["id"], 1);
        assert_eq!(shape["text_omitted"], "evaluation limit");
        assert!(shape.get("text").is_none());
    }
    #[test]
    fn dispatch_includes_route_metadata_inside_the_outline_budget() {
        let mut s = drawing();
        s.execute("shape.text", &json!({"id":1,"text":"x".repeat(55_000)})).unwrap();
        for id in 1..=1000 {
            s.route_warnings.insert((0, id), "route obstacle count limit".into());
        }
        let result = s.execute("document.inspect", &json!({"sections":["outline"]})).unwrap();
        assert_eq!(result["pages"][0]["shapes"][0]["text"].as_str().unwrap().len(), 55_000);
        assert_eq!(result["route_warning_count"], 1000);
        let length = result["route_warnings"].as_array().unwrap().len();
        assert!((1..1000).contains(&length));
        assert!((60_000..=65536).contains(&result.to_string().len()));
    }
    #[test]
    fn narrow_query_retains_full_selection_and_truncated_membership_is_discoverable() {
        let mut s = drawing();
        s.selection.shapes = (1..=9000).map(ShapeId).collect();
        let narrow = s.execute("document.inspect", &json!({"sections":["outline"], "page":1,"ids":[1]})).unwrap();
        assert_eq!(narrow["selection"]["ids"].as_array().unwrap().len(), 9000);
        assert!(narrow["selection"].get("total_ids").is_none());
        s.selection.shapes = (1..=16000).rev().map(ShapeId).collect();
        let truncated = s.execute("document.inspect", &json!({"sections":["outline"]})).unwrap();
        assert_eq!(truncated["selection"]["total_ids"], 16000);
        assert!(!truncated["selection"]["ids"].as_array().unwrap().contains(&json!(1)));
        assert_eq!(truncated["pages"][0]["shapes"][0]["selected"], true);
        assert!(truncated.to_string().len() <= 65536);
    }
}
