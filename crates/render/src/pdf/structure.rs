//! ISO 32000, clauses 14.7 and 14.9, defines logical structure and text replacement.
//! https://pdf-issues.pdfa.org/32000-2-2020/clause14.html
//! Logical PDF structure is independent of vector paint order.
use super::*;
use crate::scene::{MetaText, SceneNavigation, TextAnchor};
use krilla::{
    action::LinkAction,
    annotation::{Annotation, LinkAnnotation, Target},
    page::Page,
};
use std::collections::BTreeMap;

pub(super) fn draw_artifact_path(surface: &mut Surface, path: &krilla::geom::Path) {
    surface.start_tagged(ContentTag::Artifact(Default::default()));
    surface.draw_path(path);
    surface.end_tagged();
}

#[derive(Default)]
pub(super) struct PageLabels {
    labels: BTreeMap<usize, (kurbo::Point, TagGroup)>,
    outlines: BTreeMap<Option<(u32, u32)>, usize>,
}

impl PageLabels {
    pub(super) fn push(&mut self, index: usize, origin: kurbo::Point, group: TagGroup) {
        self.labels.insert(index, (origin, group));
    }

    pub(super) fn finish(
        mut self,
        tree: &mut TagTree,
        page: &mut Page,
        navigation: &SceneNavigation,
        view: Affine,
        destinations: &HashMap<&str, usize>,
        warnings: &mut Vec<String>,
    ) {
        let mut groups = Vec::new();
        let page_name: String = navigation.page_name.chars().take(256).map(|c| if c.is_control() { ' ' } else { c }).collect();
        for (owner, count) in self.outlines {
            if warnings.len() >= 1000 {
                break;
            }
            let owner = owner.map_or_else(String::new, |(source, shape)| format!(" shape {shape} (source page ID {source})"));
            warnings.push(format!("PDF: page {page_name}{owner}: {count} metafile text records kept as outlines (symbol font or glyph indexes)"));
        }
        for region in &navigation.links {
            let warn = |warnings: &mut Vec<String>, reason: &str| {
                if warnings.len() < 1000 {
                    let source = region.page.map_or_else(String::new, |id| format!(" (source page ID {id})"));
                    warnings.push(format!("PDF: page {page_name} shape {}{source} hyperlink omitted: {reason}", region.shape));
                }
            };
            let (target, fallback) = if let Some(url) = region.link.external_url() {
                (Target::Action(LinkAction::new(url.clone()).into()), url)
            } else if let Some(name) = region.link.internal_page()
                && let Some(&index) = destinations.get(name)
            {
                (Target::Destination(XyzDestination::new(index, Point::from_xy(0., 0.)).into()), name.to_owned())
            } else {
                let reason = if region.link.internal_page().is_some() {
                    "destination page is outside the exported pages or is unresolved"
                } else {
                    "unsupported or empty destination"
                };
                warn(warnings, reason);
                continue;
            };
            let bounds = view.transform_rect_bbox(region.bounds);
            // Give a horizontal or vertical connector enough hit area for an annotation.
            let bounds = bounds.inflate(if bounds.width() == 0. { 1. } else { 0. }, if bounds.height() == 0. { 1. } else { 0. });
            let Some(rect) = krilla::geom::Rect::from_ltrb(bounds.x0 as f32, bounds.y0 as f32, bounds.x1 as f32, bounds.y1 as f32) else {
                warn(warnings, "invalid link bounds");
                continue;
            };
            let description = if region.link.description.is_empty() { fallback } else { region.link.description.clone() };
            let mut link = TagGroup::new(StructureTag::Link);
            if region.ops.start <= region.ops.end {
                let owned: Vec<_> = self.labels.range(region.ops.clone()).map(|(&index, _)| index).collect();
                for index in owned {
                    if let Some((_, label)) = self.labels.remove(&index) {
                        link.children.extend(label.children);
                    }
                }
            }
            if link.children.is_empty() || !region.link.description.is_empty() {
                link.tag = StructureTag::Link.with_alt_text(Some(description.clone())).into();
            }
            let annotation = Annotation::new_link(LinkAnnotation::new(rect, target), Some(description));
            link.push(page.add_tagged_annotation(annotation));
            let mut paragraph = TagGroup::new(StructureTag::P);
            paragraph.push(link);
            groups.push((bounds.origin(), paragraph));
        }
        groups.extend(self.labels.into_values());
        // Page coordinates are y-down here. Stable ties retain the source order.
        groups.sort_by(|(a, _), (b, _)| a.y.total_cmp(&b.y).then_with(|| a.x.total_cmp(&b.x)));
        let mut section = TagGroup::new(StructureTag::Section);
        for (_, label) in groups {
            section.push(label);
        }
        tree.push(section);
    }

    pub(super) fn metafile(
        &mut self,
        index: usize,
        surface: &mut Surface,
        record: &MetaText,
        view: Affine,
        fonts: &mut HashMap<u32, Font>,
    ) -> Result<(), String> {
        if record.outline_ops == 0 || (record.size as f32) <= 0. || record.text.trim().is_empty() || record.transform.determinant() == 0. {
            return Ok(());
        }
        if record.outlines_only {
            if let Some(count) = self.outlines.get_mut(&record.shape) {
                *count += 1;
            } else if self.outlines.len() < 1000 {
                self.outlines.insert(record.shape, 1);
            }
            return Ok(());
        }
        // Keep the original outline paint and add a fully transparent, selectable text run.
        // ActualText preserves the logical string. Per-cluster ToUnicode entries also serve
        // extractors that read text-showing operators without following marked content.
        let text = record.text.replace('\0', "");
        let face = MetaText::face(&record.family, record.weight, record.italic);
        let font = embedded_font(fonts, &face)?;
        let shaped = misterdiagram_fonts::shape(&face, &text, &[], |c| c);
        if shaped.is_empty() {
            return Ok(());
        }
        let unit = face.upem.max(1.);
        let width = shaped.iter().map(|g| f64::from(g.x_advance)).sum::<f64>() * record.size / unit;
        let offset = match record.anchor {
            TextAnchor::Start => 0.,
            TextAnchor::Middle => -width * 0.5,
            TextAnchor::End => -width,
        };
        let transform = view * record.transform * Affine::translate((offset, 0.));
        let mut heads: Vec<_> = shaped.iter().map(|g| g.cluster).collect();
        heads.sort_unstable();
        heads.dedup();
        let glyphs: Vec<_> = shaped
            .into_iter()
            .map(|g| {
                let end = heads.get(heads.partition_point(|&i| i <= g.cluster)).copied().unwrap_or(text.len());
                KrillaGlyph::new(
                    GlyphId::new(g.gid),
                    (f64::from(g.x_advance) / unit) as f32,
                    (f64::from(g.x_offset) / unit) as f32,
                    (f64::from(g.y_offset) / unit) as f32,
                    0.,
                    g.cluster..end,
                    None,
                )
            })
            .collect();
        surface.push_transform(&tf(transform));
        surface.set_fill(Some(Fill { opacity: NormalizedF32::ZERO, ..Default::default() }));
        let id = surface.start_tagged(ContentTag::Span(SpanTag::empty()));
        surface.draw_glyphs(Point::from_xy(0., 0.), &glyphs, font, &text, record.size as f32, false);
        surface.end_tagged();
        surface.pop();
        // Store replacement text on the structure element. A marked-content ActualText
        // enclosing a transformed text object loses selection coordinates in Poppler.
        let mut span = TagGroup::new(StructureTag::Span.with_actual_text(Some(text)));
        span.push(id);
        let mut label = TagGroup::new(StructureTag::P);
        label.push(span);
        self.push(index, transform * kurbo::Point::ORIGIN, label);
        Ok(())
    }
}
