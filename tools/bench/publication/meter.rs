//! Fixed, thread-local counters for the single-threaded #39 harness (MIT OR Apache-2.0).
//! A stage charges the interval since the previous switch to the *outgoing* stage.
//! A nested command suspends its parent's counters and never charges a child twice.
use std::cell::Cell;
use std::fmt::Write as _;
use std::io::Write as _;
use std::time::Instant;

macro_rules! metrics {
    ($($key:ident),+ $(,)?) => {
        #[derive(Clone, Copy, PartialEq)]
        pub enum Metric { $($key,)+ End }
        const KEYS: &[&str] = &[$(stringify!($key)),+];
    };
}

metrics!(
    CommandNs,
    SnapshotNs,
    DirectNs,
    CowNs,
    ShapeVectorNs,
    AccountNs,
    HistoryNs,
    RetireNs,
    PublishNs,
    GlueNs,
    RouteNs,
    ExclusionNs,
    PlacementNs,
    ObstaclesNs,
    ThemeNs,
    ValidateNs,
    IndexNs,
    InheritanceNs,
    EvaluateNs,
    FormulaNs,
    ParseNs,
    EdgeNs,
    ClosureNs,
    SourceNs,
    SourceParseNs,
    ShapeParseNs,
    InstanceNs,
    BuildXmlNs,
    ShapeLookupNs,
    WriteDropNs,
    PackageNs,
    CompareNs,
    SerializeNs,
    PreflightNs,
    PreserveNs,
    ImportNs,
    ImportChargeNs,
    ImportXmlNs,
    ImportModelNs,
    RepairNs,
    PaletteNs,
    HandlerWall,
    HandlerEvaluators,
    HandlerIndexWall,
    HandlerCalcWall,
    HandlerFormulas,
    AddressIndexWall,
    DataTypeIndexWall,
    DataTypeBuilds,
    GlueWall,
    RouteWall,
    ForcedRouteWall,
    ForcedRoutes,
    WriteWall,
    GlueEvaluators,
    GlueIndexWall,
    GlueCalcWall,
    GlueFormulas,
    RouteEvaluators,
    RouteIndexWall,
    RouteCalcWall,
    RouteFormulas,
    WriteEvaluators,
    WriteIndexWall,
    WriteCalcWall,
    WriteFormulas,
    ImportWall,
    IndexWall,
    SourceWall,
    InstanceWall,
    SerializeWall,
    Publications,
    Attempts,
    RecoveryScans,
    ValidPredecessors,
    SessionClones,
    SharedCopies,
    ShapeVectorCopies,
    Censuses,
    AccountDocuments,
    AccountParts,
    HistoryEvictions,
    PaletteCells,
    PaletteAdds,
    GlueSkips,
    RouteSkips,
    ExclusionShapes,
    PlacementPairs,
    PlacementChanges,
    GlueShapes,
    GlueConnectors,
    RouteShapes,
    RouteConnectors,
    RouteRequests,
    RouteWrites,
    ObstacleVisits,
    ObstacleHits,
    Evaluators,
    IndexedShapes,
    IndexedSheets,
    IndexedLocal,
    IndexedEffective,
    StyleProviders,
    MasterProviders,
    EvalCalls,
    InnerCalls,
    Hits,
    Misses,
    Formulas,
    Executions,
    Snapshots,
    SnapshotResets,
    Fallbacks,
    EdgeAttempts,
    Edges,
    EdgeNameBytes,
    GraphOverflows,
    Closures,
    ClosureVisits,
    ClosureEdges,
    ClosureFallbacks,
    ClosureHits,
    Invalidations,
    DirtyVisits,
    Recalculations,
    ClippedGraphs,
    NumericEntries,
    NumericPairs,
    FormulaChanges,
    ProviderChanges,
    InputChanges,
    SameNumber,
    SameNumberChangedFormula,
    SameNumberChangedProvider,
    SameNumberChangedInputs,
    SameNumberChangedEvidence,
    NewParts,
    ExistingParts,
    RemovedParts,
    NetPartChanges,
    SourceSheets,
    SourceShapeSheets,
    SourceCells,
    CurrentSheets,
    CurrentCells,
    ChangedKeys,
    Contexts,
    WriterShapes,
    WriterSheets,
    WriterCells,
    LocalProbes,
    LocalAffected,
    LocalKeptWall,
    ShapeTests,
    Instances,
    InheritedConsidered,
    InheritedProbes,
    InheritedKept,
    InheritedKeptWall,
    XmlBases,
    NewNodes,
    ZipAdmissions,
    ZipFallbacks,
    ZipNs,
    TreeCalls,
    TreeNodes,
    TreeBytes,
    Preserves,
    PriorTreeWall,
    CanonicalSources,
    CanonicalBytes,
    EarlyXmlReuse,
    Parts,
    PartBytes,
    Comparisons,
    CompareInputBytes,
    SameBuffers,
    EqualAfterWrite,
    ReusedBytes,
    ChangedParts,
    Memos,
    ChargedParts,
    ChargeHits,
    ChargeNodes,
    XmlHits,
    XmlParses,
    ImportBytes,
    ContentHits,
    ContentParses,
    ParsedShapes,
    Repairs,
    Warnings,
    AdmittedSources,
    EligibleSources,
    EligibleSheets,
    SameSheet,
    PlainCandidates,
    PositionPairs,
    SourceShapeTrees,
    EqualShapeTrees,
    ExactCellOutputs,
    SourceCellOutputs,
    SingleEdges,
    MultiEdges,
    FormulaFields,
    DistinctSyntax,
    ShortParsed,
    RepeatedShort,
    PageShapeVisits,
    SameSelectors,
    PositionedSeeds,
    LayoutCandidates,
    RepeatedLayouts,
);
pub use Metric::*;
const N: usize = Metric::End as usize;
thread_local! {
    static TOTALS: [Cell<u64>; N] = const { [const {Cell::new(0)}; N] };
    static ACTIVE: Cell<Metric> = const { Cell::new(CommandNs) };
    static LAST: Cell<Option<Instant>> = const { Cell::new(None) };
    static DEPTH: Cell<usize> = const { Cell::new(0) };
    static DETAIL: bool = std::env::var_os("MD39_DETAIL").is_some();
}

#[inline]
pub fn add(key: Metric, n: usize) {
    TOTALS.with(|values| {
        if let Some(v) = values.get(key as usize) {
            v.set(v.get().saturating_add(n as u64));
        }
    });
}

#[inline]
pub fn detail() -> bool {
    DETAIL.with(|b| *b)
}

#[inline]
fn switch(key: Metric) -> Metric {
    let previous = ACTIVE.replace(key);
    let now = Instant::now();
    if let Some(start) = LAST.replace(Some(now)) {
        add(previous, now.saturating_duration_since(start).as_nanos() as usize);
    }
    previous
}

#[must_use]
pub struct Timer(Metric);

#[inline]
pub fn stage(key: Metric) -> Timer {
    Timer(switch(key))
}

impl Drop for Timer {
    #[inline]
    fn drop(&mut self) {
        switch(self.0);
    }
}

// Overlapping inclusive regions are deliberately labelled Wall, never Ns.
#[must_use]
pub struct Span(Metric, Instant);

pub fn span(key: Metric) -> Span {
    Span(key, Instant::now())
}

impl Drop for Span {
    fn drop(&mut self) {
        add(self.0, self.1.elapsed().as_nanos() as usize);
    }
}

// These phases have no nested command dispatch. Split construction and
// calculation by owner without adding a clock or a branch per evaluation.
fn evaluation() -> [usize; 4] {
    TOTALS.with(|totals| {
        let read = |key: Metric| totals.get(key as usize).map_or(0, Cell::get) as usize;
        let calc = [EvaluateNs, FormulaNs, ParseNs, EdgeNs, ClosureNs].into_iter().map(read).sum();
        [read(Evaluators), read(IndexWall), calc, read(Formulas)]
    })
}

#[must_use]
pub struct Phase {
    _span: Span,
    start: [usize; 4],
    keys: [Metric; 4],
}

pub fn phase(key: Metric, keys: [Metric; 4]) -> Phase {
    Phase { _span: span(key), start: evaluation(), keys }
}

impl Drop for Phase {
    fn drop(&mut self) {
        for ((start, end), key) in self.start.into_iter().zip(evaluation()).zip(self.keys) {
            add(key, end.saturating_sub(start));
        }
    }
}

#[must_use]
pub struct Command<'a> {
    id: &'a str,
    previous: Metric,
    saved: [u64; N],
    depth: usize,
}

pub fn command(id: &str, formula: bool) -> Command<'_> {
    let depth = DEPTH.get();
    DEPTH.set(depth.saturating_add(1));
    let previous = switch(CommandNs);
    let saved = TOTALS.with(|v| v.each_ref().map(|c| c.replace(0)));
    let id = match id {
        "sheet.set" if formula => "sheet.set.formula",
        "sheet.set" => "sheet.set.literal",
        s if s.len() <= 80 && s.bytes().all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b)) => s,
        _ => "unknown",
    };
    Command { id, previous, saved, depth }
}

impl Drop for Command<'_> {
    fn drop(&mut self) {
        switch(self.previous);
        DEPTH.set(self.depth);
        let mut line = format!(r#"{{"kind":"work","id":"{}","depth":{}"#, self.id, self.depth);
        TOTALS.with(|values| {
            for ((key, cell), saved) in KEYS.iter().zip(values).zip(self.saved) {
                let value = cell.replace(saved);
                if value != 0 {
                    let _ = write!(line, r#","{key}":{value}"#);
                }
            }
        });
        let _ = writeln!(std::io::stderr().lock(), "{line}}}");
        LAST.set((self.depth > 0).then(Instant::now));
    }
}
