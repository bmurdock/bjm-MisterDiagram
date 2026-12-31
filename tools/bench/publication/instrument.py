#!/usr/bin/env python3
"""Observation sites for the pinned disposable copy only. MIT OR Apache-2.0."""
from pathlib import Path
import sys

from build import HERE, OUT, ROOT

check = sys.argv[1:] == ['--check'] and Path.cwd() == ROOT
if not check and (Path.cwd() != OUT / 'probe' or sys.argv[1:]):
    raise SystemExit('use build.py probe, or --check at the research root')
edits = {}


def file(relative):
    global path
    path = Path('crates') / (relative.replace('/', '/src/', 1) + '.rs')
    text = path.read_text()
    alias = 'crate' if relative.startswith('model/') else 'misterdiagram_model'
    edits[path] = text + f'\nuse {alias}::meter as m39;\n'


def replace(old, new, count=1):
    found = edits[path].count(old)
    if found != count:
        raise SystemExit(f'{path}: expected {count} sites for {old!r}, found {found}')
    edits[path] = edits[path].replace(old, new)


def after(site, code):
    replace(site, site + '\n' + code)


def before(site, code):
    replace(site, code + '\n' + site)


def timer(stage):
    return f'let _{stage.lower()} = m39::stage(m39::{stage}Ns);'


def span(stage):
    if stage in ('Handler', 'Glue', 'Route', 'Write'):
        keys = ', '.join(f'm39::{stage}{key}' for key in ('Evaluators', 'IndexWall', 'CalcWall', 'Formulas'))
        return f'let _{stage.lower()}_all = m39::phase(m39::{stage}Wall, [{keys}]);'
    return f'let _{stage.lower()}_all = m39::span(m39::{stage}Wall);'


def add(key, amount='1'):
    return f'm39::add(m39::{key}, {amount});'


def timed(site, stage):
    replace(site, '{ ' + timer(stage) + ' ' + site + ' }')


# Scope guards also run on the original early returns. No evaluator, document
# or Arc is retained by a timer. Publish counts are for successful workloads.
file('model/lib')
edits[path] = path.read_text() + '\npub mod meter;\n'
file('model/shared')
replace('Arc::make_mut(&mut self.0)', '''let _copy = (Arc::strong_count(&self.0) > 1).then(|| {
    m39::add(m39::SharedCopies, 1);
    if std::any::type_name_of_val(self.0.as_ref()) == std::any::type_name::<Vec<crate::Shape>>() {
        m39::add(m39::ShapeVectorCopies, 1);
        m39::stage(m39::ShapeVectorNs)
    } else {
        m39::stage(m39::CowNs)
    }
});
Arc::make_mut(&mut self.0)''', 2)

file('engine/lib')
after('mod publication;', 'mod observations;')
after('pub fn execute(&mut self, id: &str, params: &Value) -> Result<Value> {',
      'let _command = m39::command(id, params.get("formula").is_some());')
after('fn snapshot(&self) -> Snapshot {', timer('Snapshot'))
replace('(spec.run)(s, params)?', '{ ' + span('Handler') + timer('Direct') + '(spec.run)(s, params)? }')
before('let mut before = self.clone();', timer('Retire') + add('SessionClones'))
after('let mut before = self.clone();', timer('Command'))
timed('self.clone()', 'Snapshot')
after('if self.dirty {', timer('Publish') + '''
let direct = observations::compare("direct", &before.document, &self.document, None);''')
after('let candidate = self.document.clone();', add('ValidPredecessors', 'usize::from(validated)'))
replace('Arc::make_mut(&mut self.document), validated,', '{ ' + timer('Cow') + ' Arc::make_mut(&mut self.document) }, validated,', 2)
replace('Ok(output) => output,', '''Ok(output) => {
    let _ = observations::compare("prepare", &candidate, &self.document, None);
    output
},''')
before('self.apply_route_outcomes(&glue);', '''
if m39::detail() { written.observe_parts(&before.document); }
m39::add(m39::Warnings, written.warning_count);''')
before('self.reserve(Some((&document, false)))?;', 'let _ = observations::compare("import", &self.document, &document, None);')
timed('self.document = Arc::new(document);', 'Retire')
after('files::update_palette(Arc::make_mut(&mut self.document))?;', '''
let _ = observations::compare("net", &before.document, &self.document, direct.as_ref());''')
after('published = true;', add('Publications'))
replace('f(Arc::make_mut(&mut self.document), &mut self.selection)',
        'f({ ' + timer('Cow') + ' Arc::make_mut(&mut self.document) }, &mut self.selection)')
after('fn trim_history(&mut self) {', timer('History'))
after('let removed = self.undo.pop_front().or_else(|| self.redo.pop_front());',
      add('HistoryEvictions', 'usize::from(removed.is_some())'))
for name, clone in [('composition', 's.clone()'), ('batch', 'self.clone()')]:
    file('engine/' + name)
    replace('let mut candidate = ' + clone + ';',
            'let mut candidate = { ' + timer('Snapshot') + add('SessionClones') + clone + ' };')

file('engine/publication')
after('pub(crate) fn stored_errors(before: &Document) -> Result<StoredErrors> {', add('RecoveryScans'))
before('let mut glue = match &stored {', add('Attempts') + span('Glue') + timer('Glue'))
before('misterdiagram_route::reroute(before, document, &mut glue, None).map_err(operation)?;',
       'drop(_glue); drop(_glue_all);' + span('Route') + timer('Route'))
before('let themes = misterdiagram_theme::Themes::from_document(document).map_err(operation)?;',
       'drop(_route); drop(_route_all);' + span('Write') + timer('Theme'))
before('let written = match stored {', 'drop(_theme);')

file('engine/retention')
after('fn retention_census(&self) -> (Usage, Pictures, Contents) {', timer('Account') + add('Censuses'))
before('let mut duplicate = 0usize;', timer('Account') + add('AccountDocuments') + add('AccountParts', 'doc.parts.len()'))
file('engine/glue')
site = 'misterdiagram_route::reroute(&before, doc, &mut host, Some((index, id))).map_err(operation)?'
replace(site, '{ ' + span('ForcedRoute') + timer('Route') + add('ForcedRoutes') + site + ' }')
file('engine/files')
after('pub(crate) fn update_palette(doc: &mut misterdiagram_model::Document) -> Result<()> {', timer('Palette'))
before('for color in colors {', add('PaletteCells', 'cells'))
before('doc.colors.insert(index, color);', add('PaletteAdds'))

# In set_data the type read follows shape and address resolution on the
# same immutable document. Measure the last two constructions separately.
file('engine/sheet')
site = 'pub(crate) fn address(doc: &Document, scope: Scope, name: &str) -> Result<Address> {'
expr = 'Evaluator::new(doc).map_err(operation)?'
replace(site + '\n    let e = ' + expr + ';', site + 'let e = { ' + span('AddressIndex') + expr + ' };')
file('engine/content')
expr = 'misterdiagram_vsdx::evaluate::Evaluator::new(&s.document).map_err(operation)?'
replace('let mut e = ' + expr, 'let mut e = { ' + add('DataTypeBuilds') + span('DataTypeIndex') + expr + ' }')

file('route/scope')
after('pub(crate) fn unaffected(before: &Document, after: &Document) -> bool {', timer('Exclusion'))
after('for (a, b) in old.iter().zip(new) {', add('ExclusionShapes'))
file('route/changes')
after('pub(crate) fn collect(e: &mut Evaluator<\'_>, old: &mut Evaluator<\'_>, page: u32) -> Result<Self, String> {', timer('Placement'))
before('let after = placement(e, scope)?;', add('PlacementPairs'))
before('out.moved.insert(shape, (before, after));', add('PlacementChanges'))
file('route/glue_host')
after('if force.is_none() && validated && crate::scope::unaffected(before, doc) {', add('GlueSkips'))
before('if e.evaluate(scope, "ObjType").numeric() != Ok(2.) {', add('GlueShapes'))
before('let current = e.shape(scope).ok_or("route shape missing")?;', add('GlueConnectors'))
file('route/straight')
after('if host.unaffected && force.is_none() {', add('RouteSkips'))
before('if e.evaluate(scope, "ObjType").numeric() != Ok(2.) || e.cell(scope, "BeginX").is_none() {', add('RouteShapes'))
before('let requested = forced || changed || dirty_pages.contains(&page) || requested_routes.contains(&(page, id));', add('RouteConnectors'))
before('let is_fixed = number(&mut e, scope, "ConFixedCode")? == 2.;', add('RouteRequests', 'usize::from(requested)'))
after('let count = routes.len();', add('RouteWrites', 'count'))
file('route/orthogonal')
after("pub(crate) fn obstacles(e: &mut Evaluator<'_>, page: u32, excluded: &[u32]) -> Result<Vec<Rect>, String> {", timer('Obstacles'))
before('if !crate::changes::placeable(e, scope)? {', add('ObstacleVisits'))
after("fn get(&mut self, e: &mut Evaluator<'_>, scope: Scope) -> Result<Option<Rect>, String> {", timer('Obstacles') + add('ObstacleVisits'))
after('if let Some(value) = self.values.get(&(page, shape)) {', add('ObstacleHits'))

# All construction paths in this revision converge on with_cell_caps.
file('vsdx/evaluate')
after('defer_text_metrics: bool,', 'observed_syntax: BTreeSet<String>,')
after('defer_text_metrics: false,', 'observed_syntax: BTreeSet::new(),')
after("fn with_cell_caps(document: &'a Document, effective_cell_cap: usize, indexed_cell_cap: usize) -> Result<Self, BuildError> {",
      span('Index') + timer('Index') + add('Evaluators'))
before('result.install_inheritance()?;', add('IndexedShapes', 'result.shapes.len()') +
       add('IndexedSheets', 'result.sheets.len()') + add('IndexedLocal', 'result.cells.len()'))
timed('result.install_inheritance()?;', 'Inheritance')
after('result.lookup_ready = true;', add('IndexedEffective', 'result.cells.len()'))
after('pub fn evaluate(&mut self, scope: Scope, name: &str) -> Value {', timer('Evaluate') + add('EvalCalls'))
after('pub fn evaluate_snapshot(&mut self, scope: Scope, name: &str) -> Value {', timer('Evaluate') + add('Snapshots'))
before('for (key, old) in snapshot.formulas {', add('SnapshotResets'))
after('fn fallback_to_cached(&mut self, scope: Scope, key_name: &str, name: &str, value: Value) -> Value {', add('Fallbacks'))
after('fn evaluate_inner_impl(&mut self, scope: Scope, name: &str) -> Value {', add('InnerCalls'))
before('return cached.value.clone();', add('Hits'))
before('// Action formulas run on user invocation, not passive cell recalculation.', add('Misses'))
after('fn compute_formula(&mut self, scope: Scope, origin: Scope, cell_name: &str, cached: Value, formula: &str) -> Value {',
      timer('Formula') + add('Formulas'))
site = 'let expr = match misterdiagram_sheet::parse(formula) {'
replace(site, 'let parsed = { ' + timer('Parse') + 'misterdiagram_sheet::parse(formula) }; let expr = match parsed {')
before('match hook_references_with_host(&expr, self.defer_text_metrics, self.glue_host.as_deref(), false) {', '''
if m39::detail() && formula.len() <= 128 {
    m39::add(m39::ShortParsed, 1);
    let seen = &mut self.observed_syntax;
    if seen.contains(formula) {
        m39::add(m39::RepeatedShort, 1);
    } else if seen.len() < 128 {
        seen.insert(formula.to_owned());
    }
}''')
before('let value = misterdiagram_sheet::evaluate(&expr, &mut context);', add('Executions'))
after('if let Some(caller) = self.stack.last().cloned() {', timer('Edge') + add('EdgeAttempts'))
before('self.graph_incomplete = true;', add('GraphOverflows'))
after('self.dependency_count += 1;', add('Edges') + add('EdgeNameBytes', 'bytes'))
after('fn invalidate(&mut self, key: &Key) {', add('Invalidations'))
before('self.dirty.insert(key.clone());', add('DirtyVisits'))
after('pub fn recalculate_dirty(&mut self) -> Vec<(Scope, String, Value)> {', add('Recalculations'))
before('if self.graph_incomplete {\n            return true;', timer('Closure') + add('Closures'))
replace('if self.graph_incomplete {\n            return true;', 'if self.graph_incomplete { ' + add('ClosureFallbacks') + 'return true;')
after('if seen.len() > 100_000 {', add('ClosureFallbacks'))
site = 'if contexts.contains(&key.scope) || changed.contains(&(key.scope, key.name.clone())) {'
before(site, add('ClosureVisits'))
after(site, add('ClosureHits'))
before('pending.extend(edges.iter().cloned());', add('ClosureEdges', 'edges.len()'))
edits[path] += (HERE / 'edges.rs').read_text()

file('vsdx/evaluate/inherit')
before('self.inheritance.origins.insert(Key { scope, name: n.name.to_ascii_lowercase() }, entry.origin);', '''
if m39::detail() && entry.origin != scope {
    match entry.origin {
        Scope::Style(_) => m39::add(m39::StyleProviders, 1),
        Scope::MasterShape { .. } => m39::add(m39::MasterProviders, 1),
        _ => {}
    }
}''')

file('vsdx/write/source')
after("pub fn new(doc: &Document, evaluator: &Evaluator<'_>) -> Result<Self, WriteError> {", span('Source') + timer('Source') +
      'let mut originals = BTreeMap::new();')
after('if let Some(root) = source(doc, path).filter(|_| doc.parts.get(path).is_some_and(|p| !p.bytes.is_empty())) {',
      'if m39::detail() { observe_source(doc, path, parent, &mut originals); }')
after('for (scope, e) in &sheets {', add('SourceSheets') + '''
let is_shape = matches!(scope, Scope::PageShape { .. } | Scope::MasterShape { .. });
m39::add(m39::SourceShapeSheets, usize::from(is_shape));''')
replace('let sheet = crate::parse_sheet(e).map_err(|e| error(e.to_string()))?;', '''
let sheet = {
    let _parse = m39::stage(if is_shape { m39::ShapeParseNs } else { m39::SourceParseNs });
    crate::parse_sheet(e).map_err(|e| error(e.to_string()))?
};
if m39::detail() && originals.get(scope).copied() == Some(&sheet) {
    m39::add(m39::EligibleSheets, 1);
    if evaluator.sheet(*scope) == Some(&sheet) {
        m39::add(m39::SameSheet, 1);
        if !colors_changed && !fonts_changed && !contexts.contains(scope) {
            observe_local(evaluator, *scope, e, &sheet);
        }
    }
}''')
after('for scope in evaluator.scopes() {', add('CurrentSheets'))
after('for n in evaluator.source_named_cells(scope).map_err(|e| error(e.to_string()))? {', add('CurrentCells'))
before('Ok(Self { changed, contexts })', add('SourceCells', 'original_count') + add('ChangedKeys', 'changed.len()') + add('Contexts', 'contexts.len()'))
edits[path] += (HERE / 'eligibility.rs').read_text()

file('vsdx/write')
timed('validate::document(doc)?;', 'Validate')
before('let mut w = model::Writer { evaluator, source_state, warnings, warning_count };', timer('WriteDrop'))
after('let mut w = model::Writer { evaluator, source_state, warnings, warning_count };', timer('BuildXml'))
before('let mut written = package(parts, root_rels)?;', 'if m39::detail() { w.evaluator.observe_edges(); }')
after('fn package(parts: BTreeMap<String, Part>, root_rels: Vec<Relationship>) -> Result<WrittenParts, WriteError> {', timer('Package'))
timed('source_xml(p, name)? == *e', 'Compare')
after('if !p.bytes.is_empty() && { ' + timer('Compare') + ' source_xml(p, name)? == *e } {', add('EarlyXmlReuse'))
before('for (name, bytes) in &mut files {', timer('Compare') + add('Parts', 'files.len()') + add('PartBytes', 'total'))
replace('if let Some(part) = parts.get(name)\n            && *bytes == part.bytes\n        {\n            *bytes = part.bytes.clone();\n        }', '''
if let Some(part) = parts.get(name) {
    m39::add(m39::Comparisons, 1);
    m39::add(m39::CompareInputBytes, bytes.len());
    if *bytes == part.bytes {
        m39::add(if bytes.ptr_eq(&part.bytes) { m39::SameBuffers } else { m39::EqualAfterWrite }, 1);
        m39::add(m39::ReusedBytes, bytes.len());
        *bytes = part.bytes.clone();
    } else { m39::add(m39::ChangedParts, 1); }
} else { m39::add(m39::ChangedParts, 1); }''')
replace('let memos = files', 'drop(_compare); let memos: BTreeMap<_, _> = files')
before('Ok(WrittenParts { files, memos, warnings: vec![], warning_count: 0 })', add('Memos', 'memos.len()'))
edits[path] += '''
impl WrittenParts {
    pub fn observe_parts(&self, before: &Document) {
        for (name, bytes) in &self.files {
            if let Some(old) = before.parts.get(name) {
                m39::add(m39::ExistingParts, 1);
                m39::add(m39::NetPartChanges, usize::from(old.bytes != *bytes));
            } else {
                m39::add(m39::NewParts, 1);
            }
        }
        m39::add(m39::RemovedParts, before.parts.keys().filter(|n| !self.files.contains_key(*n)).count());
    }
}
'''
file('vsdx/write/model')
after('pub(super) fn node(name: &str) -> XmlElement {', add('NewNodes'))
after('fn base(old: Option<&XmlElement>, name: &str) -> XmlElement {', add('XmlBases'))
after('fn cell(&mut self, c: &Cell, name: &str, scope: Scope, old: Option<&XmlElement>) -> XmlElement {', add('WriterCells'))
before('let evaluated = self.evaluator.evaluate_snapshot(scope, name);', add('LocalProbes') + 'let probe_start = std::time::Instant::now();')
replace('if self.evaluator.depends_on_changed(scope, name, &self.source_state.changed, &self.source_state.contexts) {', '''
let affected = self.evaluator.depends_on_changed(scope, name, &self.source_state.changed, &self.source_state.contexts);
if !affected { m39::add(m39::LocalKeptWall, probe_start.elapsed().as_nanos() as usize); }
if affected { m39::add(m39::LocalAffected, 1);''')
after('replace(&mut e, "RefBy", c.ref_by.clone());', '''
if m39::detail() && let Some(old) = old {
    m39::add(m39::SourceCellOutputs, 1);
    m39::add(m39::ExactCellOutputs, usize::from(old == &e));
}''')
after('pub(super) fn sheet(&mut self, s: &Sheet, scope: Scope, name: &str, old: Option<&XmlElement>) -> Result<XmlElement, WriteError> {',
      add('WriterSheets'))
replace('''let old = old.and_then(|o| {
                o.elements().find(|e| {
                    e.is_visio("Shape")''', '''
let _lookup = m39::stage(m39::ShapeLookupNs);
let mut shape_tests = 0usize;
let old = old.and_then(|o| {
                o.elements().inspect(|_| shape_tests = shape_tests.saturating_add(1)).find(|e| {
                    e.is_visio("Shape")''')
before('let instance_sheet = self.instance_sheet(&s.sheet, scope, old.is_none())?;',
       'drop(_lookup);' + add('ShapeTests', 'shape_tests') + add('WriterShapes'))
before('out.push(e);', '''
if m39::detail() && let Some(old) = old {
    m39::add(m39::SourceShapeTrees, 1);
    m39::add(m39::EqualShapeTrees, usize::from(old == &e));
}''')
file('vsdx/write/instances')
after('pub(super) fn instance_sheet(&mut self, sheet: &Sheet, scope: Scope, authored: bool) -> Result<Sheet, WriteError> {',
      span('Instance') + timer('Instance'))
after('let Some(master) = self.evaluator.master_source(scope) else { return Ok(result) };', add('Instances'))
after('for n in inherited {', add('InheritedConsidered'))
site = 'let value = self.evaluator.evaluate_snapshot(scope, &n.name);'
replace(site, add('InheritedProbes') + 'let probe_start = std::time::Instant::now();' + site, 2)
for condition in ('', '!edited && '):
    after('if ' + condition + '!self.evaluator.depends_on_changed(scope, &n.name, &self.source_state.changed, &self.source_state.contexts) {',
          add('InheritedKeptWall', 'probe_start.elapsed().as_nanos() as usize') + add('InheritedKept'))
file('vsdx/write/xml')
after('fn tree_format(root: &XmlElement, app: bool) -> Result<Vec<u8>, WriteError> {', span('Serialize') + timer('Serialize') + add('TreeCalls'))
before('crate::limits::preflight(out.as_bytes()).map_err(|e| error(e.to_string()))?;', add('TreeNodes', 'count') + add('TreeBytes', 'out.len()') + timer('Preflight'))
file('vsdx/write/shape_bytes')
after('pub(super) fn preserve(old: &XmlElement, new: &XmlElement, source: &[u8], rendered: Vec<u8>) -> Result<Vec<u8>, WriteError> {',
      timer('Preserve') + add('Preserves'))
replace('if super::xml::tree(old)? == source {', '''
let canonical = {
    let _check = m39::span(m39::PriorTreeWall);
    super::xml::tree(old)? == source
};
if canonical {
    m39::add(m39::CanonicalSources, 1);
    m39::add(m39::CanonicalBytes, source.len());''')
file('vsdx/write/zip_parts')
after('pub(super) fn admit(files: &Files) -> Result<(), WriteError> {', add('ZipAdmissions') + timer('Validate'))
before('let count = compress(files, Count::default())?;', add('ZipFallbacks'))
after('fn compress<W: Write + Seek>(files: &Files, out: W) -> Result<W, WriteError> {', timer('Zip'))

file('vsdx/lib')
after('pub fn import_written_parts(written: write::WrittenParts, already_open: usize) -> Result<Document, ReadError> {',
      span('Import') + timer('Import'))
after('fn charge(&self, name: &str) -> Result<(), ReadError> {', timer('ImportCharge'))
before('used = next;', add('ChargeHits'))
before('self.used.set(used);', add('ChargedParts') + add('ChargeNodes', 'used.saturating_sub(prior)'))
before('return Ok(cached.xml.clone());', add('XmlHits'))
before('let xml: Shared<XmlElement> = parse_xml(&bytes)?.into();', add('XmlParses') + add('ImportBytes', 'bytes.len()'))
timed('parse_xml(&bytes)?.into()', 'ImportXml')
before('return Ok(contents.clone());', add('ContentHits'))
before('let mut shapes = shapes(root, 0)?;', add('ContentParses') + timer('ImportModel'))
before('result.push(Shape {', add('ParsedShapes'))
file('vsdx/repair')
after('impl Repairs {', 'pub(crate) fn observed_empty(&self) -> bool { self.count == 0 }')
after('pub(crate) fn normalize(shapes: &mut Vec<Shape>, connects: &mut Vec<Connect>) -> Result<Repairs, crate::ReadError> {', timer('Repair'))
before('Ok(repairs)', add('Repairs', 'repairs.count'))

for module, crate in [('observations', 'engine'), ('meter', 'model')]:
    edits[Path(f'crates/{crate}/src/{module}.rs')] = (HERE / f'{module}.rs').read_text()
if not check:
    for path, data in edits.items():
        path.write_text(data)
print(f'{"checked" if check else "instrumented"} {len(edits)} files')
