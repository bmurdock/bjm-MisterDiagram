//! Export intent, consumed by both DrawingML serialization and raster QA.
use kurbo::{BezPath, PathEl, Point, Shape as _};
use misterdiagram_render::{
    scene::{EvaluatedPage, EvaluatedShape, Op, Paint, Scene, SceneBudget},
    style,
};
use std::collections::BTreeSet;
pub mod connectors;
pub mod labels;

// Foreign projections are rendered temporarily before their retained crop is
// charged to SceneBudget. Bound that transient work across a presentation too.
pub(crate) const FOREIGN_RASTER_WORK_LIMIT: usize = 256 * 1024 * 1024;
const CONTOUR_WINDING_ELEMENT_LIMIT: usize = 256 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Substitution {
    Pattern,
    Shadow,
    Compound,
    Alternate,
    Jumps,
    Route,
}
impl Substitution {
    pub fn name(self) -> &'static str {
        match self {
            Self::Pattern => "pattern foreground solid",
            Self::Shadow => "shadow omitted",
            Self::Compound => "compound outer line",
            Self::Alternate => "alternate fill separate paths",
            Self::Jumps => "line jumps dropped",
            Self::Route => "route fitted to a preset",
        }
    }
}
pub struct Page {
    pub canvas: Scene,
    pub(crate) presentation_canvas: Option<(f64, f64, kurbo::Affine)>,
    pub shapes: Vec<EvaluatedShape>,
    pub substitutions: BTreeSet<Substitution>,
    pub connections: connectors::Connections,
    pub labels: labels::Plan,
}
impl Page {
    pub fn from_evaluated(page: EvaluatedPage) -> Result<Self, String> {
        Self::with_options(page, Default::default(), &mut SceneBudget::default())
    }
    pub fn with_options(page: EvaluatedPage, options: misterdiagram_render::scene::Options, budget: &mut SceneBudget) -> Result<Self, String> {
        foreign_raster_work_limited(std::iter::once((&page, options)), FOREIGN_RASTER_WORK_LIMIT)?;
        Self::with_options_preflighted(page, options, budget)
    }
    /// Build after `foreign_raster_work_limited` has checked the whole package.
    pub(crate) fn with_options_preflighted(
        mut page: EvaluatedPage,
        options: misterdiagram_render::scene::Options,
        budget: &mut SceneBudget,
    ) -> Result<Self, String> {
        flatten_foreign(&mut page, options, budget)?;
        let mut substitutions = BTreeSet::new();
        for shape in &mut page.shapes {
            convert(shape, &mut substitutions, &mut page.scene.warnings, 0)?;
        }
        let connections = connectors::Connections::prepare(&mut page.shapes, &page.connects, &mut substitutions, &mut page.scene.warnings, budget)?;
        let labels = labels::Plan::prepare(&page.shapes, &connections, page.scene.page_size.1, budget)?;
        // This is only the canvas, never the source scene replayed for QA.
        page.scene.ops = Vec::new();
        page.scene.pdf_strokes.clear();
        Ok(Self { presentation_canvas: None, canvas: page.scene, shapes: page.shapes, substitutions, connections, labels })
    }
    /// Rebuild paints from export sections and styles, independently of the
    /// renderer's discarded geometry operations. A model-path defect therefore
    /// changes both DrawingML and this raster, rather than escaping the gate.
    pub fn raster_scene(&self) -> Result<Scene, String> {
        let mut scene = self.canvas.clone();
        let mut budget = SceneBudget::default();
        for shape in &self.shapes {
            draw(shape, &self.connections, &mut scene, &mut budget, 0)?;
        }
        Ok(scene)
    }
}
fn convert(node: &mut EvaluatedShape, substitutions: &mut BTreeSet<Substitution>, warnings: &mut Vec<String>, depth: usize) -> Result<(), String> {
    if depth > 128 {
        return Err("PPTX group depth limit".into());
    }
    if let Some(Paint::Pattern { fill, gradient: None, .. }) = &node.paint {
        if fill.pattern > 1 {
            substitutions.insert(Substitution::Pattern);
            if warnings.len() < 1000 {
                warnings.push(format!("PPTX shape {}: Visio fill pattern {} replaced by foreground solid", node.id, fill.pattern));
            }
        }
        node.paint = Some(Paint::Solid(fill.foreground));
    }
    if node.has_shadow {
        substitutions.insert(Substitution::Shadow);
    }
    if let Some(line) = &mut node.line
        && line.compound == 1
        && node.sections.iter().any(|s| s.stroked())
        && line.pattern != 0
    {
        substitutions.insert(Substitution::Compound);
        line.compound = 0;
    }
    // Keep the foreign-object projection (including vector metafiles) and text.
    // Geometry is rebuilt below from export sections; no source geometry replay.
    if node.content_start > node.drawing.ops.len() {
        return Err("PPTX content range".into());
    }
    node.drawing.ops.drain(..node.content_start);
    node.content_start = 0;
    node.drawing.pdf_strokes.clear();
    if node.paint.is_some() && split_alternate_contours(&mut node.sections)? {
        substitutions.insert(Substitution::Alternate);
    }
    for child in &mut node.children {
        convert(child, substitutions, warnings, depth + 1)?;
    }
    Ok(())
}

// DrawingML has no alternate fill rule. Split only overlapping painted
// contours, retaining the original section order and stroke flags.
fn split_alternate_contours(sections: &mut Vec<misterdiagram_geom::GeometryPath>) -> Result<bool, String> {
    let mut paths = Vec::new();
    for (index, section) in sections.iter().enumerate().filter(|(_, section)| section.filled()) {
        for elements in section.path.elements().chunk_by(|_, el| !matches!(el, PathEl::MoveTo(_))) {
            if paths.len() >= 2048 {
                return Err("PPTX contour limit".into());
            }
            let mut path = BezPath::new();
            for el in elements {
                path.push(*el);
            }
            let bounds = path.bounding_box();
            paths.push((index, path, bounds));
        }
    }
    let overlap = paths.iter().enumerate().any(|(i, (_, _, p))| {
        paths.iter().skip(i + 1).any(|(_, _, q)| {
            let r = p.intersect(*q);
            r.width() > 1e-9 && r.height() > 1e-9
        })
    });
    if !overlap {
        return Ok(false);
    }
    let mut remaining = CONTOUR_WINDING_ELEMENT_LIMIT;
    let mut holes = Vec::with_capacity(paths.len());
    for (_, _, bounds) in &paths {
        let mut hole = false;
        for (_, other, b) in &paths {
            if b != bounds && b.x0 <= bounds.x0 && b.y0 <= bounds.y0 && b.x1 >= bounds.x1 && b.y1 >= bounds.y1 {
                remaining = remaining.checked_sub(other.elements().len()).ok_or("PPTX contour winding limit")?;
                hole ^= other.winding(bounds.center()) != 0;
            }
        }
        holes.push(hole);
    }
    let mut contours = paths.into_iter().zip(holes).peekable();
    for (index, original) in std::mem::take(sections).into_iter().enumerate() {
        if !original.filled() {
            sections.push(original);
            continue;
        }
        while let Some(((_, path, _), hole)) = contours.next_if(|((source, _, _), _)| *source == index) {
            let mut flags = original.flags;
            flags.no_fill |= hole;
            sections.push(misterdiagram_geom::GeometryPath { path, flags });
        }
    }
    Ok(true)
}

fn draw(
    node: &EvaluatedShape,
    connections: &connectors::Connections,
    scene: &mut Scene,
    budget: &mut SceneBudget,
    depth: usize,
) -> Result<(), String> {
    if depth > 128 {
        return Err("PPTX group depth limit".into());
    }
    if node.children_first {
        for child in &node.children {
            draw(child, connections, scene, budget, depth + 1)?;
        }
    }
    let route_sections;
    let sections = if let Some(route) = connections.routes.get(&node.scope) {
        if route.points.len() > 65536 || route.points.iter().any(|p| !p.x.is_finite() || !p.y.is_finite() || p.x.abs() > 1e6 || p.y.abs() > 1e6) {
            return Err("PPTX route coordinate or count limit".into());
        }
        let mut path = BezPath::new();
        if let Some(p) = route.points.first() {
            path.move_to(*p);
        }
        for p in route.points.iter().skip(1) {
            path.line_to(*p);
        }
        let flags = node.sections.first().map(|s| s.flags).unwrap_or_default();
        route_sections = vec![misterdiagram_geom::GeometryPath { path, flags }];
        &route_sections
    } else {
        &node.sections
    };
    let start = scene.ops.len();
    if !node.hidden_own {
        if let Some(paint) = &node.paint {
            let mut path = BezPath::new();
            for section in sections.iter().filter(|s| s.filled()) {
                path.extend(section.path.elements().iter().copied());
            }
            if !path.elements().is_empty() {
                scene.ops.push(Op::Path { even_odd: true, path, paint: paint.clone() });
            }
        }
        if let (Some(line), Some(stroke)) = (&node.line, &node.stroke) {
            for section in sections.iter().filter(|s| s.stroked()) {
                if line.pattern == 0 || stroke.width <= 0. {
                    continue;
                }
                let closed = section.path.elements().iter().any(|el| matches!(el, PathEl::ClosePath));
                let (begin, end) = if closed { (0, 0) } else { (line.begin_arrow, line.end_arrow) };
                let mut stroke = stroke.clone();
                if filled(begin) {
                    stroke.start_cap = kurbo::Cap::Butt;
                }
                if filled(end) {
                    stroke.end_cap = kurbo::Cap::Butt;
                }
                let shaft = style::marker_shaft(
                    &section.path,
                    style::marker_begin_setback(begin, line.begin_size, node.nominal_weight, node.drawing_scale),
                    style::marker_setback(end, line.end_size, node.nominal_weight),
                );
                scene.ops.push(Op::Stroke { path: shaft, stroke, color: line.color });
                let points: Vec<Point> = section
                    .path
                    .elements()
                    .iter()
                    .filter_map(|el| match el {
                        PathEl::MoveTo(p) | PathEl::LineTo(p) | PathEl::QuadTo(_, p) | PathEl::CurveTo(_, _, p) => Some(*p),
                        _ => None,
                    })
                    .collect();
                for (kind, size, pair, reverse) in
                    [(begin, line.begin_size, points.get(..2), true), (end, line.end_size, points.get(points.len().saturating_sub(2)..), false)]
                {
                    if let Some([a, b]) = pair {
                        let (tip, dir) = if reverse { (*a, (*a - *b).atan2()) } else { (*b, (*b - *a).atan2()) };
                        for arrow in style::arrow(kind, size, node.nominal_weight, tip, dir) {
                            if arrow.filled || arrow.stroke {
                                let path = if arrow.stroke {
                                    kurbo::stroke(
                                        arrow.path.elements().iter().copied(),
                                        &kurbo::Stroke::new(style::marker_weight(node.nominal_weight))
                                            .with_caps(kurbo::Cap::Round)
                                            .with_join(kurbo::Join::Round),
                                        &kurbo::StrokeOpts::default(),
                                        1e-5,
                                    )
                                } else {
                                    arrow.path
                                };
                                scene.ops.push(Op::Path { even_odd: false, path, paint: Paint::Solid(line.color) });
                            }
                        }
                    }
                }
            }
        }
        scene.ops.extend(node.drawing.ops.iter().cloned());
    }
    budget.charge_ops(scene.ops.get(start..).ok_or("PPTX operation range")?)?;
    if !node.children_first {
        for child in &node.children {
            draw(child, connections, scene, budget, depth + 1)?;
        }
    }
    Ok(())
}
fn filled(kind: u32) -> bool {
    matches!(kind, 2 | 4 | 5 | 6 | 8 | 10 | 11 | 13 | 35..=39 | 42)
}

enum Projection<'a> {
    None,
    Metadata,
    Raster { frame: Option<&'a Op>, content: &'a [Op] },
}

fn foreign_projection(shape: &EvaluatedShape) -> Result<Projection<'_>, String> {
    if shape.foreign_end <= shape.content_start {
        return Ok(Projection::None);
    }
    let ops = shape.drawing.ops.get(shape.content_start..shape.foreign_end).ok_or("PPTX foreign range")?;
    Ok(if ops.iter().all(|op| matches!(op, Op::MetaText(_))) {
        Projection::Metadata
    } else if natural_image_clip(ops) {
        Projection::None
    } else if let [clip @ Op::Clip { .. }, content @ .., Op::Pop] = ops {
        Projection::Raster { frame: Some(clip), content }
    } else {
        Projection::Raster { frame: None, content: ops }
    })
}

fn flatten_foreign(page: &mut EvaluatedPage, options: misterdiagram_render::scene::Options, budget: &mut SceneBudget) -> Result<(), String> {
    let (w, h, view) = page.scene.canvas(options)?;
    fn node(
        n: &mut EvaluatedShape,
        options: misterdiagram_render::scene::Options,
        canvas: (u16, u16, kurbo::Affine),
        budget: &mut SceneBudget,
        depth: usize,
    ) -> Result<(), String> {
        if depth > 128 {
            return Err("PPTX foreign depth limit".into());
        }
        match foreign_projection(n)? {
            Projection::None => {}
            Projection::Metadata => {
                // Zero-extent images retain SVG metadata but need no raster allocation.
                n.drawing.ops.drain(n.content_start..n.foreign_end);
                n.foreign_end = n.content_start;
            }
            Projection::Raster { frame, content } => {
                let raster_canvas = foreign_canvas(frame, canvas);
                let source = Scene {
                    ops: content.to_vec(),
                    pdf_strokes: Default::default(),
                    warnings: Vec::new(),
                    navigation: Default::default(),
                    bounds: n.drawing.bounds,
                    page_size: n.drawing.page_size,
                    fit_empty: n.drawing.fit_empty,
                };
                let pixels = misterdiagram_render::raster::render_transparent(&source, options, raster_canvas)?;
                let mut b = (pixels.width(), pixels.height(), 0, 0);
                for (x, y, p) in pixels.enumerate_pixels() {
                    if p.0[3] != 0 {
                        b = (b.0.min(x), b.1.min(y), b.2.max(x + 1), b.3.max(y + 1));
                    }
                }
                let mut replacement = if b.2 > b.0 && b.3 > b.1 {
                    // Retain transparent edge samples so a picture texture cannot
                    // extend an opaque edge into a larger clipping frame.
                    b = (
                        b.0.saturating_sub(2),
                        b.1.saturating_sub(2),
                        b.2.saturating_add(2).min(pixels.width()),
                        b.3.saturating_add(2).min(pixels.height()),
                    );
                    let bytes = usize::try_from(u64::from(b.2 - b.0) * u64::from(b.3 - b.1) * 4).map_err(|_| "PPTX foreign pixel limit")?;
                    budget.charge_bytes(bytes)?;
                    let pixels = image::imageops::crop_imm(&pixels, b.0, b.1, b.2 - b.0, b.3 - b.1).to_image();
                    vec![Op::RasterImage {
                        pixels: std::sync::Arc::new(pixels),
                        transform: raster_canvas.2.inverse() * kurbo::Affine::translate((f64::from(b.0), f64::from(b.1))),
                    }]
                } else {
                    vec![]
                };
                if let Some(frame) = frame {
                    replacement.insert(0, frame.clone());
                    replacement.push(Op::Pop);
                }
                let end = n.content_start + replacement.len();
                n.drawing.ops.splice(n.content_start..n.foreign_end, replacement);
                n.foreign_end = end;
            }
        }
        for child in &mut n.children {
            node(child, options, canvas, budget, depth + 1)?;
        }
        Ok(())
    }
    for shape in &mut page.shapes {
        node(shape, options, (w, h, view), budget, 0)?;
    }
    Ok(())
}

/// Check every temporary foreign raster before any page starts rendering.
pub(crate) fn foreign_raster_work_limited<'a>(
    pages: impl IntoIterator<Item = (&'a EvaluatedPage, misterdiagram_render::scene::Options)>,
    limit: usize,
) -> Result<(), String> {
    let mut total = 0usize;
    for (page, options) in pages {
        let canvas = page.scene.canvas(options)?;
        fn node(n: &EvaluatedShape, canvas: (u16, u16, kurbo::Affine), total: &mut usize, limit: usize, depth: usize) -> Result<(), String> {
            if depth > 128 {
                return Err("PPTX foreign depth limit".into());
            }
            if let Projection::Raster { frame, .. } = foreign_projection(n)? {
                let (w, h, _) = foreign_canvas(frame, canvas);
                let work =
                    usize::from(w).checked_mul(usize::from(h)).and_then(|pixels| pixels.checked_mul(4)).ok_or("PPTX foreign raster work limit")?;
                *total = total.checked_add(work).ok_or("PPTX foreign raster work limit")?;
                if *total > limit {
                    return Err("PPTX foreign raster work limit".into());
                }
            }
            for child in &n.children {
                node(child, canvas, total, limit, depth + 1)?;
            }
            Ok(())
        }
        for shape in &page.shapes {
            node(shape, canvas, &mut total, limit, 0)?;
        }
    }
    Ok(())
}

// A foreign projection with its normal outer clip cannot paint outside that
// clip. Rasterize its transformed clip bounds (with the retained two-pixel
// sampling apron) instead of the whole page, while keeping device coordinates
// identical to the full-page path.
fn foreign_canvas(frame: Option<&Op>, canvas: (u16, u16, kurbo::Affine)) -> (u16, u16, kurbo::Affine) {
    let Some(Op::Clip { path, .. }) = frame else { return canvas };
    let (_, _, view) = canvas;
    let bounds = (view * path).bounding_box();
    if [bounds.x0, bounds.y0, bounds.x1, bounds.y1].iter().any(|n| !n.is_finite()) {
        return canvas;
    }
    let x0 = (bounds.x0.floor() - 2.).max(0.).min(f64::from(canvas.0));
    let y0 = (bounds.y0.floor() - 2.).max(0.).min(f64::from(canvas.1));
    let x1 = (bounds.x1.ceil() + 2.).max(0.).min(f64::from(canvas.0));
    let y1 = (bounds.y1.ceil() + 2.).max(0.).min(f64::from(canvas.1));
    if x1 <= x0 || y1 <= y0 {
        return canvas;
    }
    let w = (x1 - x0) as u16;
    let h = (y1 - y0) as u16;
    if w == 0 || h == 0 {
        return canvas;
    }
    (w, h, kurbo::Affine::translate((-x0, -y0)) * view)
}

// A picture's natural rectangular frame already provides this clip in DrawingML.
// Retain its original samples and filter, avoiding a second alpha quantization.
fn natural_image_clip(ops: &[Op]) -> bool {
    let [Op::Clip { path, .. }, Op::Image { pixels, transform }, Op::Pop] = ops else {
        return false;
    };
    let [a, b, c, d, _, _] = transform.as_coeffs();
    if (a * c + b * d).abs() > 1e-8 * a.hypot(b) * c.hypot(d) {
        return false;
    }
    let inverse = transform.inverse();
    if inverse.as_coeffs().iter().any(|v| !v.is_finite()) {
        return false;
    }
    let local = inverse * path;
    let points: Vec<_> = local
        .elements()
        .iter()
        .filter_map(|e| match e {
            PathEl::MoveTo(p) | PathEl::LineTo(p) => Some(*p),
            _ => None,
        })
        .collect();
    if points.len() != 4 || local.elements().len() != 5 || !matches!(local.elements().last(), Some(PathEl::ClosePath)) {
        return false;
    }
    let corners =
        [(0., 0.), (f64::from(pixels.width()), 0.), (f64::from(pixels.width()), f64::from(pixels.height())), (0., f64::from(pixels.height()))];
    corners.into_iter().all(|(x, y)| points.iter().any(|p| (p.x - x).abs() < 1e-8 && (p.y - y).abs() < 1e-8))
}
