//! ISO 32000, clauses 14.7 and 14.9, defines logical structure and text replacement.
//! https://pdf-issues.pdfa.org/32000-2-2020/clause14.html
//! Logical PDF structure is independent of vector paint order.
use super::*;
use crate::{
    links::{Links, Target as LinkTarget},
    scene::{MetaText, TextAnchor},
};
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
        navigation: &Links,
        view: Affine,
        destinations: &HashMap<u32, (usize, &str)>,
        warnings: &mut Vec<String>,
    ) {
        let mut groups = Vec::new();
        let page_name = navigation.warning_page_name();
        for (owner, count) in self.outlines {
            if warnings.len() >= 1000 {
                break;
            }
            let owner = owner.map_or_else(String::new, |(source, shape)| format!(" shape {shape} (source page ID {source})"));
            warnings.push(format!("PDF: page {page_name}{owner}: {count} metafile text records kept as outlines (symbol font or glyph indexes)"));
        }
        // Give a linked member its own text before its enclosing group can claim it.
        // Add annotations in the opposite order so the member remains on top.
        let mut annotations = Vec::new();
        for region in navigation.stacked().into_iter().rev() {
            let mut link = TagGroup::new(StructureTag::Link);
            let exported = match &region.hyperlink.target {
                LinkTarget::Address(address) => Some((Target::Action(LinkAction::new(address.clone()).into()), address.as_str())),
                LinkTarget::Page(id) => {
                    destinations.get(id).map(|&(index, name)| (Target::Destination(XyzDestination::new(index, Point::from_xy(0., 0.)).into()), name))
                }
                LinkTarget::Refused(_) => None,
            };
            let bounds = view.transform_rect_bbox(region.area);
            let flat = bounds.width().min(bounds.height()) < 0.01;
            let least = if region.one_d || flat { 3. } else { 0. };
            let bounds = bounds.inflate((least - bounds.width() / 2.).max(0.), (least - bounds.height() / 2.).max(0.));
            let rect = krilla::geom::Rect::from_ltrb(bounds.x0 as f32, bounds.y0 as f32, bounds.x1 as f32, bounds.y1 as f32);
            if exported.is_some() && rect.is_none() && warnings.len() < 1000 {
                warnings.push(format!("PDF: page {page_name} shape {} hyperlink omitted: invalid link bounds", region.shape));
            }
            if region.ops.start <= region.ops.end {
                let owned: Vec<_> = self.labels.range(region.ops.clone()).map(|(&index, _)| index).collect();
                for index in owned {
                    if let Some((origin, label)) = self.labels.remove(&index) {
                        if exported.is_some() && rect.is_some() {
                            link.children.extend(label.children);
                        } else {
                            groups.push((origin, label));
                        }
                    }
                }
            }
            let (Some((target, fallback)), Some(rect)) = (exported, rect) else { continue };
            let description = if region.hyperlink.description.is_empty() { fallback.to_owned() } else { region.hyperlink.description.clone() };
            if link.children.is_empty() || !region.hyperlink.description.is_empty() {
                link.tag = StructureTag::Link.with_alt_text(Some(description.clone())).into();
            }
            let annotation = Annotation::new_link(LinkAnnotation::new(rect, target), Some(description));
            annotations.push((bounds.origin(), link, annotation));
        }
        for (origin, mut link, annotation) in annotations.into_iter().rev() {
            link.push(page.add_tagged_annotation(annotation));
            let mut paragraph = TagGroup::new(StructureTag::P);
            paragraph.push(link);
            groups.push((origin, paragraph));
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
