//! File commands reuse the bounded model reader, writer and renderers.
use crate::{Result, Selection, Session, operation};
use base64::Engine as _;
use image::ImageEncoder as _;
use misterdiagram_vsdx::SaveKind;
use serde_json::{Value, json};
use std::{
    io::Write,
    path::{Path, PathBuf},
    sync::Arc,
};

fn require_discard(s: &Session, p: &Value) -> Result<()> {
    if s.has_unsaved_changes() && p.get("discard").and_then(Value::as_bool) != Some(true) {
        return Err(operation("document has unsaved changes; pass discard: true to replace it"));
    }
    Ok(())
}
pub(crate) fn path<'a>(p: &'a Value, key: &str) -> Result<&'a Path> {
    let value = p
        .get(key)
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty() && s.len() <= 32768 && !s.contains('\0'))
        .ok_or_else(|| operation(format!("missing or invalid {key}")))?;
    Ok(Path::new(value))
}
fn extension(path: &Path) -> Result<String> {
    path.extension().and_then(|s| s.to_str()).map(str::to_ascii_lowercase).ok_or_else(|| operation("output needs a supported extension"))
}
const THUMBNAIL_MAX_EDGE: u16 = 640;
const THUMBNAIL_MAX_BYTES: usize = 256 * 1024;

struct LimitedBytes(Vec<u8>);
impl std::io::Write for LimitedBytes {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        let next = self.0.len().checked_add(bytes.len()).ok_or_else(|| std::io::Error::other("thumbnail byte limit"))?;
        if next > THUMBNAIL_MAX_BYTES {
            return Err(std::io::Error::other("thumbnail byte limit"));
        }
        self.0.extend_from_slice(bytes);
        Ok(bytes.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// Rasterize from the evaluated scene rather than reopening the just-written output.
fn thumbnail_png(scene: &misterdiagram_render::scene::Scene, options: misterdiagram_render::scene::Options) -> Result<String> {
    let (width, height, _) = scene.canvas(options).map_err(operation)?;
    let longest = f64::from(width.max(height)).max(1.);
    for edge in [THUMBNAIL_MAX_EDGE, THUMBNAIL_MAX_EDGE / 2, THUMBNAIL_MAX_EDGE / 4, THUMBNAIL_MAX_EDGE / 8] {
        let scale = options.scale * (f64::from(edge) / longest).min(1.);
        let image = misterdiagram_render::raster::render(scene, misterdiagram_render::scene::Options { scale, ..options }).map_err(operation)?;
        let mut encoded = LimitedBytes(Vec::new());
        match image::codecs::png::PngEncoder::new(&mut encoded).write_image(
            image.as_raw(),
            image.width(),
            image.height(),
            image::ExtendedColorType::Rgba8,
        ) {
            Ok(()) => return Ok(base64::engine::general_purpose::STANDARD.encode(encoded.0)),
            Err(error) if error.to_string().contains("thumbnail byte limit") => {}
            Err(error) => return Err(operation(error)),
        }
    }
    Err(operation("thumbnail byte limit"))
}

fn stencil_projection_counts(document: &misterdiagram_model::Document) -> serde_json::Value {
    fn shapes(shape_list: &[misterdiagram_model::Shape]) -> usize {
        shape_list.iter().fold(0usize, |count, shape| count.saturating_add(1).saturating_add(shapes(&shape.shapes)))
    }
    let dropped_shapes = document.pages.iter().fold(0usize, |count, page| count.saturating_add(shapes(&page.shapes)));
    let dropped_connects = document.pages.iter().fold(0usize, |count, page| count.saturating_add(page.connects.len()));
    json!({
        "drawing_pages_omitted":document.pages.len(),
        "page_metadata_entries_retained":1,
        "masters_retained":document.masters.len(),
        "shapes_omitted":dropped_shapes,
        "connections_omitted":dropped_connects
    })
}
/// Documents.Add's initial custom palette, before first-save RGB entries are appended.
/// Witness: generated/basic/0001-probe.vsdx. The low-level skeleton retains its
/// M3 post-save palette contract for existing programmatic callers.
/// https://learn.microsoft.com/en-us/office/client-developer/visio/colors-element-visiodocument_type-complextypevisio-xml
pub(crate) fn blank_document(metric: bool) -> misterdiagram_model::Document {
    let mut document = misterdiagram_model::skeleton::document(metric);
    document.colors = [(24, "#7F7F7F".into()), (25, "#FFFFFF".into())].into_iter().collect();
    // New engine documents target the observed current format-compatibility build.
    // B25 network/drop witness: Visio 16.0.20430.20182 preserves Created and writes
    // Edited=1074679758. Imported metadata and the original M3 skeleton stay intact.
    // https://learn.microsoft.com/en-us/office/client-developer/visio/introduction-to-the-visio-file-formatvsdx
    if let Some(root) = document.parts.get_mut("docProps/custom.xml").and_then(|p| p.xml.as_mut()) {
        for node in &mut root.children {
            if let misterdiagram_model::XmlNode::Element(property) = node
                && property.attr("name") == Some("BuildNumberEdited")
            {
                for child in &mut property.children {
                    if let misterdiagram_model::XmlNode::Element(value) = child {
                        value.children = vec![misterdiagram_model::XmlNode::Text("1074679758".into())];
                    }
                }
            }
        }
    }
    document
}
/// Literal custom RGB values are assigned in sorted order on first save.
/// https://learn.microsoft.com/en-us/office/client-developer/visio/colors-element-visiodocument_type-complextypevisio-xml
#[derive(Default)]
pub(crate) struct PaletteAdditions {
    colors: std::collections::BTreeSet<u32>,
    cells: usize,
}
impl PaletteAdditions {
    fn rgb(value: &str) -> Option<u32> {
        let digits = value.strip_prefix('#')?;
        if digits.len() != 6 || !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        u32::from_str_radix(digits, 16).ok()
    }

    pub(crate) fn collect(&mut self, sheet: &misterdiagram_model::Sheet) -> Result<()> {
        for cell in sheet.cells.iter().chain(sheet.sections.iter().flat_map(|s| s.cells.iter().chain(s.rows.iter().flat_map(|r| &r.cells)))) {
            self.cells += 1;
            if self.cells > 2_000_000 {
                return Err(operation("palette cell traversal limit"));
            }
            if let Some(color) = cell.value.as_deref().and_then(Self::rgb) {
                self.colors.insert(color);
                if self.colors.len() > 65536 {
                    return Err(operation("palette count limit"));
                }
            }
        }
        Ok(())
    }

    pub(crate) fn apply(mut self, doc: &mut misterdiagram_model::Document) -> Result<()> {
        if self.colors.is_empty() {
            return Ok(());
        }
        // Subtract existing entries once, including mixed-case imported literals.
        for rgb in doc.colors.values().filter_map(|s| Self::rgb(s)) {
            self.colors.remove(&rgb);
        }
        let mut last = doc.colors.last_key_value().map_or(23, |(&index, _)| index);
        for color in self.colors {
            last = last.checked_add(1).filter(|v| *v < 65536).ok_or_else(|| operation("palette count limit"))?;
            doc.colors.insert(last, format!("#{color:06X}"));
        }
        Ok(())
    }
}

/// Update only after an edit, never merely while opening an existing file.
pub(crate) fn update_palette(doc: &mut misterdiagram_model::Document) -> Result<()> {
    let mut additions = PaletteAdditions::default();
    additions.collect(&doc.document_sheet)?;
    for page in &doc.pages {
        additions.collect(&page.sheet)?;
    }
    let mut pending = doc.pages.iter().flat_map(|p| &p.shapes).map(|s| (s, 0)).collect::<Vec<_>>();
    let mut count = 0usize;
    while let Some((shape, depth)) = pending.pop() {
        count += 1;
        if count > 100000 || depth > 128 {
            return Err(operation("palette shape traversal limit"));
        }
        additions.collect(&shape.sheet)?;
        pending.extend(shape.shapes.iter().map(|s| (s, depth + 1)));
    }
    additions.apply(doc)
}
/// Create an empty drawing, corresponding to Documents.Add("").
/// https://learn.microsoft.com/en-us/office/vba/api/visio.documents.add
pub(crate) fn new(s: &mut Session, p: &Value) -> Result<Value> {
    require_discard(s, p)?;
    let metric = match p.get("metric") {
        None => false,
        Some(Value::Bool(b)) => *b,
        _ => return Err(operation("metric must be boolean")),
    };
    s.advance_revision()?;
    s.saved_revision = Some(s.revision);
    s.document = Arc::new(blank_document(metric));
    s.selection = Selection::default();
    s.path = None;
    s.route_warnings.clear();
    s.undo.clear();
    s.redo.clear();
    Ok(json!({"pages":1,"metric":metric}))
}
/// Open an existing package without changing its imported local caches.
/// https://learn.microsoft.com/en-us/office/vba/api/visio.documents.open
pub(crate) fn open(s: &mut Session, p: &Value) -> Result<Value> {
    require_discard(s, p)?;
    let path = path(p, "path")?.canonicalize().map_err(operation)?;
    let document = s.read_document(&path, false)?;
    s.reserve(Some((&document, false)))?;
    let pages = document.pages.len();
    s.advance_revision()?;
    s.saved_revision = Some(s.revision);
    s.document = Arc::new(document);
    s.selection = Selection { page: s.document.page_index(1).unwrap_or(0), shapes: Vec::new() };
    s.path = Some(path.to_owned());
    s.route_warnings.clear();
    s.undo.clear();
    s.redo.clear();
    Ok(json!({"pages":pages,"macros_removed":s.document.macros_removed}))
}
/// Save as a drawing, stencil or template according to the output extension.
/// https://learn.microsoft.com/en-us/office/vba/api/visio.document.saveas
pub(crate) fn save(s: &mut Session, p: &Value) -> Result<Value> {
    let path = path(p, "path")?;
    let absolute = std::path::absolute(path).map_err(operation)?;
    let kind = match extension(path)?.as_str() {
        "vsdx" => SaveKind::Drawing,
        "vssx" => SaveKind::Stencil,
        "vstx" => SaveKind::Template,
        _ => return Err(operation("save extension must be vsdx, vssx or vstx")),
    };
    let stencil_projection = kind.projects_stencil(&s.document);
    let theme = misterdiagram_theme::Themes::from_document(&s.document).map_err(operation)?;
    let mut written = misterdiagram_vsdx::write_as_with_hosts(&s.document, kind, Some(&theme), Some(&misterdiagram_text::Host)).map_err(operation)?;
    let projection = stencil_projection.then(|| stencil_projection_counts(&s.document));
    if !s.route_warnings.is_empty() {
        let pages = s.document.page_locations();
        for ((page_id, id), limit) in &s.route_warnings {
            let label = pages.get(page_id).map_or_else(|| format!("page ID {page_id}"), |(ordinal, page)| page.diagnostic_label(*ordinal));
            written.warnings.push(format!("{label} connector {id}: {limit}; obstacle-free fallback route"));
            written.warning_count = written.warning_count.saturating_add(1);
        }
    }
    let prior_count = written.warnings.len();
    let (saved_warnings, saved_count) = crate::recovery::saved_warnings(&s.document)?;
    written.warning_count = written.warning_count.saturating_add(saved_count.saturating_sub(saved_warnings.len()));
    written.warnings.extend(saved_warnings);
    crate::recovery::unique(&mut written.warnings);
    written.warning_count = written.warning_count.saturating_sub(prior_count).saturating_add(written.warnings.len());
    if let Some(projection) = &projection
        && (projection["drawing_pages_omitted"].as_u64().unwrap_or(0) > 1
            || projection["shapes_omitted"].as_u64().unwrap_or(0) > 0
            || projection["connections_omitted"].as_u64().unwrap_or(0) > 0)
    {
        written.warnings.push(format!(
            "stencil projection omitted drawing contents from {} page(s): {} shape(s) and {} connection(s); retained one PageSheet metadata entry",
            projection["drawing_pages_omitted"], projection["shapes_omitted"], projection["connections_omitted"]
        ));
        written.warning_count = written.warning_count.saturating_add(1);
    }
    if s.document.macros_removed {
        written.warnings.push("macros were removed while opening this document; the saved package contains no macros".into());
        written.warning_count = written.warning_count.saturating_add(1);
    }
    let saved_generation = s.save_generation.checked_add(1).ok_or_else(|| operation("save generation limit"))?;
    let mut result = json!({"path":absolute.to_string_lossy(),"bytes":written.bytes.len(),"macros_removed":s.document.macros_removed,"stencil_projection":projection,"warnings":written.warnings,"warning_count":written.warning_count});
    s.add_route_warnings(&mut result);
    crate::result_budget(&result)?;
    atomic_write(&absolute, &written.bytes)?;
    s.save_generation = saved_generation;
    let saved_path = absolute.canonicalize().unwrap_or_else(|_| absolute.clone());
    if !stencil_projection {
        s.saved_revision = Some(s.revision);
        s.path = Some(saved_path);
    } else if s.path.as_ref() == Some(&saved_path) {
        // An opened drawing may already have a .vssx filename. Its previous
        // revision is no longer backed by that file if we replace it in place.
        s.saved_revision = None;
    }
    Ok(result)
}
/// Export a page through the established renderer. PDF without a page includes
/// every foreground page, matching the existing CLI's PDF export surface.
/// https://learn.microsoft.com/en-us/office/vba/api/visio.page.export
/// https://learn.microsoft.com/en-us/office/vba/api/visio.document.exportasfixedformat
pub(crate) fn export(s: &mut Session, p: &Value) -> Result<Value> {
    use misterdiagram_render::{pdf, raster, scene, svg};
    let path = path(p, "path")?;
    let absolute = std::path::absolute(path).map_err(operation)?;
    let ext = extension(path)?;
    if !matches!(ext.as_str(), "png" | "svg" | "pdf" | "pptx") {
        return Err(operation("export extension must be png, svg, pdf or pptx"));
    }
    let scale = match p.get("scale") {
        None => 1.,
        Some(v) => v.as_f64().filter(|v| v.is_finite() && *v > 0. && *v <= 100.).ok_or_else(|| operation("scale must be in (0,100]"))?,
    };
    let page = p.get("page").map(|_| crate::edit::page_index(s, p)).transpose()?;
    let text_outlines =
        p.get("text_outlines").map(|v| v.as_bool().ok_or_else(|| operation("text_outlines must be boolean"))).transpose()?.unwrap_or(false);
    let font_names = p
        .get("font_names")
        .map(|v| v.as_str().ok_or_else(|| operation("font_names must be fallback or exact"))?.parse::<scene::FontNames>().map_err(operation))
        .transpose()?
        .unwrap_or_default();
    let fit = p.get("fit").map(|v| v.as_bool().ok_or_else(|| operation("fit must be boolean"))).transpose()?.unwrap_or(false);
    let margin = p.get("margin").map(|v| v.as_str().ok_or_else(|| operation("margin must be a measurement string"))).transpose()?;
    let thumbnail = p.get("thumbnail").map(|v| v.as_bool().ok_or_else(|| operation("thumbnail must be boolean"))).transpose()?.unwrap_or(false);
    let options = scene::Options {
        scale,
        text_outlines,
        font_names,
        page_canvas: ext != "png",
        visio_export: true,
        cached_fallback: true,
        ..Default::default()
    }
    .with_fit(fit, margin)
    .map_err(operation)?;
    if ext == "pptx" {
        if thumbnail {
            return Err(operation("thumbnail requires PNG, SVG or PDF export"));
        }
        let mut output = misterdiagram_export::document(&s.document, page, options).map_err(operation)?;
        crate::recovery::unique(&mut output.warnings);
        let mut result = json!({"path":absolute.to_string_lossy(),"bytes":output.bytes.len(),"pages":output.pages,"macros_removed":s.document.macros_removed,"warning_count":output.warnings.len(),"warnings":output.warnings});
        s.add_route_warnings(&mut result);
        crate::result_budget(&result)?;
        atomic_write(&absolute, &output.bytes)?;
        return Ok(result);
    }
    let mut budget = scene::SceneBudget::default();
    let scenes = if ext == "pdf" && page.is_none() {
        scene::foreground_pages_budgeted(&s.document, options, &mut budget).map_err(operation)?
    } else {
        vec![
            scene::page_budgeted(
                &s.document,
                page.map(Ok).unwrap_or_else(|| scene::default_page_index(&s.document)).map_err(operation)?,
                options,
                &mut budget,
            )
            .map_err(operation)?,
        ]
    };
    let first = scenes.first().ok_or_else(|| operation("no foreground page"))?;
    let thumbnail_png_base64 = if thumbnail { Some(thumbnail_png(first, options)?) } else { None };
    let (bytes, pdf_warnings) = match ext.as_str() {
        "png" => {
            let image = raster::render(first, options).map_err(operation)?;
            let mut buffer = std::io::Cursor::new(Vec::new());
            image.write_to(&mut buffer, image::ImageFormat::Png).map_err(operation)?;
            (buffer.into_inner(), Vec::new())
        }
        "svg" => (svg::render(first, options).map_err(operation)?.into_bytes(), Vec::new()),
        "pdf" => pdf::render_with_warnings(&scenes, options).map_err(operation)?,
        _ => return Err(operation("unsupported export extension")),
    };
    let mut warnings: Vec<_> = scenes.iter().flat_map(|s| s.warnings.iter().cloned()).take(1000).collect();
    if ext == "svg" {
        warnings.extend(svg::warnings(first, options).into_iter().take(1000usize.saturating_sub(warnings.len())));
    }
    if ext == "pdf" {
        warnings.extend(pdf_warnings.into_iter().take(1000usize.saturating_sub(warnings.len())));
    }
    crate::recovery::unique(&mut warnings);
    let mut result = json!({"path":absolute.to_string_lossy(),"bytes":bytes.len(),"pages":scenes.len(),"macros_removed":s.document.macros_removed,"warning_count":warnings.len(),"warnings":warnings});
    if let Some(thumbnail) = thumbnail_png_base64 {
        result["thumbnail_png_base64"] = Value::String(thumbnail);
    }
    s.add_route_warnings(&mut result);
    crate::result_budget(&result)?;
    atomic_write(&absolute, &bytes)?;
    Ok(result)
}
struct Temporary(PathBuf);
impl Drop for Temporary {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}
fn create_temporary(path: &Path, replacing: bool) -> std::io::Result<std::fs::File> {
    let mut open = std::fs::OpenOptions::new();
    open.write(true).create_new(true);
    // A replacement can be more private than the process's default creation mode.
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        open.mode(if replacing { 0o600 } else { 0o666 });
    }
    #[cfg(not(unix))]
    let _ = replacing;
    open.open(path)
}
/// Publish fully encoded bytes through a sibling temporary file, sync and rename.
/// On Unix, replacement temporaries start owner-only. The replacement copies the
/// destination's Unix mode bits or Windows read-only attribute. ACLs follow the
/// filesystem's creation rules. New files use the process's normal creation mode.
/// A destination symlink is replaced, leaving its target untouched.
/// A failure before rename leaves the destination intact and removes the temporary file.
pub fn atomic_write(path: &Path, bytes: &[u8]) -> Result<()> {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let parent = path.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or_else(|| Path::new("."));
    if path.file_name().is_none() {
        return Err(operation("missing output file name"));
    }
    let permissions = match std::fs::metadata(path) {
        Ok(metadata) => Some(metadata.permissions()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(operation(e)),
    };
    for _ in 0..16 {
        let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let temp = parent.join(format!(".misterdiagram-{}-{n}.tmp", std::process::id()));
        let mut file = match create_temporary(&temp, permissions.is_some()) {
            Ok(f) => f,
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(operation(e)),
        };
        let temporary = Temporary(temp);
        file.write_all(bytes).map_err(operation)?;
        if let Some(permissions) = &permissions {
            file.set_permissions(permissions.clone()).map_err(operation)?;
        }
        file.sync_all().map_err(operation)?;
        drop(file);
        std::fs::rename(&temporary.0, path).map_err(operation)?;
        return Ok(());
    }
    Err(operation("could not reserve an output temporary file"))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(unix)]
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn palette_preserves_existing_slots_and_assigns_unique_rgb_in_order() {
        let mut doc = blank_document(false);
        doc.colors = [(27, "#aa00B1".into()), (39, "#FFFFFF".into())].into();
        let mut sheet = misterdiagram_model::Sheet::default();
        for value in ["#AA00b1", "#deaDBe", "#00000a", "#DEADBE", "#+00001", "red"] {
            sheet.cells.push(crate::edit::cell("Color", value, None));
        }
        let mut additions = PaletteAdditions::default();
        additions.collect(&sheet).unwrap();
        additions.apply(&mut doc).unwrap();
        assert_eq!(doc.colors.len(), 4);
        assert_eq!(doc.colors[&27], "#aa00B1");
        assert_eq!(doc.colors[&40], "#00000A");
        assert_eq!(doc.colors[&41], "#DEADBE");
        doc.colors.insert(65535, "#112233".into());
        let mut full = PaletteAdditions::default();
        full.collect(&sheet).unwrap();
        full.apply(&mut doc).unwrap();
        let mut excess = PaletteAdditions::default();
        excess.collect(&misterdiagram_model::Sheet { cells: vec![crate::edit::cell("Color", "#010203", None)], ..Default::default() }).unwrap();
        assert!(excess.apply(&mut doc).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn replacement_temporary_is_private_from_creation_and_published_mode_is_preserved() {
        let root = std::env::temp_dir().join(format!("misterdiagram-output-permissions-{}", std::process::id()));
        std::fs::create_dir(&root).unwrap();
        let path = root.join("drawing.vsdx");
        let file = create_temporary(&path, true).unwrap();
        assert_eq!(file.metadata().unwrap().permissions().mode() & 0o077, 0);
        file.set_permissions(std::fs::Permissions::from_mode(0o640)).unwrap();
        drop(file);
        atomic_write(&path, b"replacement").unwrap();
        assert_eq!(std::fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o640);
        assert_eq!(std::fs::read(&path).unwrap(), b"replacement");
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn save_and_preview_report_resolved_paths_and_conversion_details() {
        let root = std::env::temp_dir().join(format!("misterdiagram-file-result-{}", std::process::id()));
        std::fs::create_dir(&root).unwrap();
        let mut session = Session::new();
        session.execute("shape.draw.rect", &json!({"x":1,"y":1,"width":2,"height":1})).unwrap();
        session.execute("page.add", &json!({"name":"Second"})).unwrap();
        let stencil = root.join("projected.vssx");
        let saved = session.execute("file.save", &json!({"path":&stencil})).unwrap();
        assert_eq!(saved["path"], stencil.to_string_lossy().as_ref());
        assert_eq!(saved["macros_removed"], false);
        assert_eq!(saved["stencil_projection"]["drawing_pages_omitted"], 2);
        assert_eq!(saved["stencil_projection"]["masters_retained"], misterdiagram_vsdx::read(&stencil).unwrap().masters.len());
        assert_eq!(saved["stencil_projection"]["shapes_omitted"], 1);
        assert!(
            saved["warnings"]
                .as_array()
                .unwrap()
                .iter()
                .any(|warning| warning.as_str().is_some_and(|text| text.contains("stencil projection omitted")))
        );
        let preview = root.join("preview.png");
        let rendered = session.execute("file.export", &json!({"path":&preview,"thumbnail":true})).unwrap();
        assert_eq!(rendered["path"], preview.to_string_lossy().as_ref());
        assert_eq!(rendered["macros_removed"], false);
        let thumbnail = rendered["thumbnail_png_base64"].as_str().unwrap();
        let bytes = base64::engine::general_purpose::STANDARD.decode(thumbnail).unwrap();
        assert!(bytes.len() <= THUMBNAIL_MAX_BYTES);
        let image = image::load_from_memory(&bytes).unwrap();
        assert!(image.width() <= u32::from(THUMBNAIL_MAX_EDGE) && image.height() <= u32::from(THUMBNAIL_MAX_EDGE));
        assert!(image.width() > 0 && image.height() > 0);
        let aspect = f64::from(image.width()) / f64::from(image.height());
        assert!((1.5..=2.5).contains(&aspect), "unexpected preview aspect ratio: {aspect}");
        std::sync::Arc::make_mut(&mut session.document).macros_removed = true;
        let macro_result = session.execute("file.save", &json!({"path":root.join("macro-removed.vsdx")})).unwrap();
        assert_eq!(macro_result["macros_removed"], true);
        assert!(macro_result["warning_count"].as_u64().is_some_and(|count| count > 0));
        assert!(
            macro_result["warnings"]
                .as_array()
                .unwrap()
                .iter()
                .any(|warning| warning.as_str().is_some_and(|text| text.contains("macros were removed")))
        );
        let mut empty = Session::new();
        empty.execute("page.add", &json!({"name":"Named but empty"})).unwrap();
        let empty_projection = empty.execute("file.save", &json!({"path":root.join("empty-pages.vssx")})).unwrap();
        assert!(
            empty_projection["warnings"]
                .as_array()
                .unwrap()
                .iter()
                .any(|warning| warning.as_str().is_some_and(|text| text.contains("omitted drawing contents from 2 page")))
        );
        std::fs::remove_dir_all(root).unwrap();
    }
}
