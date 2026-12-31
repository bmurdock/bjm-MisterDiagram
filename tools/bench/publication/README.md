# Strict publication, experiment 1

Read the [report](../../../docs/issue-39-publication.md) for the results and interpretation.
The scripts below use the contributor-original [authoring workloads](../README.md).
They never patch the checkout or use a private corpus. Nothing here is part of a Cargo target
in the research branch. The copies built under `target/exp1` are research binaries, unsuitable
for distribution or use on customer drawings.

## Repeat the experiment

Run on macOS with Git, tar, Python 3.11+, Rust 1.92+ and the pinned commit in the local
object database. Start in a fresh checkout of this branch. Allow several hours on a laptop.
Use an idle machine, run each line to completion and keep other builds and tests stopped.
The runner uses the existing macOS `/usr/bin/time -l` harness, which needs access to the
kernel timing counters. All paths with commands, local stencil paths, logs, executables
and packages remain under the ignored `target/exp1`. Use a fresh checkout for another run.

```sh
git cat-file -e '9c9a8af84a6347c0d9b0f0d041c1b61e77e2b3c0^{commit}'
python3 tools/bench/publication/instrument.py --check
python3 tools/bench/generate.py target/exp1/workloads
python3 tools/bench/large.py target/exp1/workloads
python3 tools/bench/publication/build.py reference
python3 tools/bench/publication/run.py reference
python3 tools/bench/publication/build.py probe
python3 tools/bench/publication/witness.py
PYTHONPATH=tools/bench/publication python3 - <<'PY'
from run import run
for label in ('probe', 'detail'):
    run(label, 0, ('rectangles-25', 'data-40'))
PY
python3 tools/bench/publication/run.py probe
python3 tools/bench/publication/run.py detail
python3 tools/bench/publication/run.py controls
python3 tools/bench/publication/styles.py
python3 tools/bench/publication/collect.py
```

[build.py](build.py) extracts two independent Git archives of the same SHA. Both use
the unedited [authoring.rs](../authoring.rs) as a Cargo example next to the CLI, with
the workspace release profile, `--locked` and empty `CRAFT_FONTS_DIR`. This registers
the harness without editing any manifests. Only the probe copy receives the observation
sites in [instrument.py](instrument.py). Each source substitution checks its expected
multiplicity. The guards in the older [instrument-current.py](../instrument-current.py)
refer to an earlier layout of the publication code.

[run.py](run.py) delegates workload admission, execution and checkpointing to
[measure.py](../measure.py). The first two passes contain the four small cases.
The third contains those four plus the four expensive cases in the order requested.
The diagnostic replay runs just the full pass. It enables `MD39_DETAIL` in the same
probe executables. [witness.py](witness.py) builds [a separate example](witness.rs)
in each copy and enables `MD39_WITNESS` to log selected graph and provider observations.
Only this small example requests extra cell reads. None are injected in the measured paths.
Run 0 is a small smoke test, excluded from the timing summaries. It warms the probe
harness. Both CLI binaries first run on the first chunk of their respective full pass.

The last four pairs (runs 4–7) measure the small workloads again with warm binaries,
alternating which configuration runs first. [controls.csv](results/controls.csv) records
the paired differences. These extra controls are independent of the primary medians.

[styles.py](styles.py) uses a third, untimed archive to read the reference
checkpoints, the placement witness and their observed counterparts. It builds one
ordinary evaluator per file, observes the provider table before local overrides
and issues no cell queries or edits. The reducer checks the full per-shape
records across builds. It needs no Diagram Mac files. This additional
check runs after all measurements and never changes either measured executable.

[collect.py](collect.py) checks trace alignment, scope totals, the two timing groupings,
agreement of ordinary work counters across timing and diagnostic runs, CLI results, and
every saved package with [compare.py](../compare.py). It writes new summaries to
`target/exp1/results`. The committed [results](results) are one machine's observations.
The [environment record](results/environment.json) was written separately from
the machine and toolchain inventory and the two Cargo build times. Record those
again when reproducing the experiment. Exclude paths, hostnames and device IDs.
Treat times and memory as measurements, never acceptance fixtures. Expect variation
in timestamps, new master IDs, compressed lengths, scheduling and cold launch costs.

### Separate checks

The usual `cargo xtask ci` runs on the research checkout. To exercise the observed
engine as well, run the focused tests in the disposable probe after timing.

```sh
cd target/exp1/probe
export CRAFT_FONTS_DIR='' MISTERDIAGRAM_REQUIRE_PYTHON=1
cargo test --locked -p misterdiagram-engine --lib --test session --test create_style \
  --test route_scope --test route_ownership --test authoring --test composition \
  --test glue --example authoring-bench
cargo test --locked -p misterdiagram-vsdx --lib --test incremental --test writer \
  --test authoring_metadata --test evalcell_cache
cargo test --locked -p misterdiagram-model -p misterdiagram-route --lib --tests
cargo test --locked -p misterdiagram-engine --test batch_references \
  --test unsaved_rollback --test route_capacity -- --test-threads=1
cargo test --locked -p misterdiagram-engine --test stencil_limits -- --nocapture
```

The probe writes its records to standard error, including during tests. Direct
that output to a local log if desired. The macOS stencil test uses the same
kernel timing facility as the benchmark. Return to the research root for further work.

## Reading the data

- [summary.csv](results/summary.csv) gives process wall seconds, peak RSS and the selected
  runs. Choose the actual middle wall-time run from 1–3 for each short case independently in each
  mode. For the multi-invocation case add the ten wall times and take the maximum RSS.
  `strict_s` sums the complete self times of commands which publish, including their
  direct work. `other_calls_s` includes orchestration, open, save and clean commands.
  `outside_s` is the remaining process wall time. These three columns partition `probe_s`.
- [invocations.csv](results/invocations.csv) retains all repeats, per-process peak resident
  bytes, user/system seconds, saved lengths and the single-session harness's separate internal clock.
  [slices.csv](results/slices.csv) retains each original harness slice (excluding save)
  or CLI process (including save). `probe_command_s` sums command frames in the chunk
  excluding the extra file open and save. Other clocks in that table cover the
  publishing leaves only, expressed in seconds by the `_s` suffix. `ShapeLookup_s`
  converts the exclusive lookup clock to seconds. End shape counts include master shapes and
  nested children. The harness's own `root_shapes` counts first-page roots.
- [baseline-families.csv](results/baseline-families.csv) uses unmodified harness clocks.
  `trailing_calls` and `trailing_s` count only the uninterrupted final run of one
  command family in the workload, with zeros for all other families.
  [families.csv](results/families.csv) gives the probe's two alternative groupings.
  `top` charges internal calls to the outer command. `self` splits calls by the command
  actually running, excluding child time. Each sums to the same execution time. A
  styled rectangle has an outer frame and a real inner rectangle call, so count
  `pubs` to count strict boundaries. `sheet.set` splits by the presence
  of the formula parameter. All `*_s` columns are seconds.
- [work.csv](results/work.csv) contains raw sums. `all` includes open, clean, wrapper and
  save frames. `published` is the subset with successful strict publication. In this
  table all clocks are integer nanoseconds. Only `*Ns` columns are exclusive and additive.
  `*Wall` columns include nested work. Never add them to their children.
  [ceilings.csv](results/ceilings.csv) names the exact metrics used in each separate
  upper-bound calculation. Its denominator includes process overhead and save.
- [deltas.csv](results/deltas.csv) sums typed changes over publications. The four rows for
  each workload overlap. Cell and shape deltas count additions, removals and edits per
  publication. Distributions give the ordinary median, nearest-rank p95 and maximum.
  [verification.json](results/verification.json) gives successful
  package part counts, CLI result comparisons and both compressed lengths for each
  CLI and witness save. `compressed_deltas` gives the signed compressed member
  length differences (observed minus reference) for those saves. The comparator
  runs before this ZIP inventory. It has no additional masks.
  For shapes-377 the final file is listed first, followed by all ten retained copies.
  [witness.json](results/witness.json) preserves small synthetic replies, failures and
  selected observations. Save byte counts live in the verification file. A failed batch
  can have internal publications but no committed change.
- [checkpoints.csv](results/checkpoints.csv) counts page shapes in the 17 saved
  reference files from pass 3 plus the placement witness, one row per snapshot.
  These counts describe saved documents. They cannot be added to the per-command
  counts. See the [provider screen](#provider-screen-at-save-points) below.

### Recompute the timing tables

For each case use its `published` row in [work.csv](results/work.csv) and
`T = probe_s × 10⁹` from [summary.csv](results/summary.csv). Divide each sum by
`T` and multiply by 100. The phase table uses `HandlerWall`, `GlueWall`,
`RouteWall`, `WriteWall` and `ImportWall`. Subtract their sum from `exclusive_ns`
for the remaining strict time. The last column is `T − exclusive_ns`.

The operation table uses only exclusive clocks. Each name in this table takes
the suffix `Ns`. The unlisted exclusive clocks make up Other strict.

| Operation | Clocks to sum |
| --- | --- |
| Index | Index, Inheritance |
| Evaluate | Evaluate, Formula, Parse, Edge, Closure |
| Routing | Glue, Route, Exclusion, Placement, Obstacles |
| Source | Source, SourceParse, ShapeParse |
| Assemble | Instance, BuildXml, ShapeLookup |
| Encode | Package, Compare, Serialize, Preflight, Preserve, Zip |
| Import | Import, ImportCharge, ImportXml, ImportModel, Repair |

For the assignment estimate, select `level=self` and `command=shape.data.set`
in [families.csv](results/families.csv), add `AddressIndexWall_s` and
`DataTypeIndexWall_s`, then divide by `probe_s`. Other families can use the same
address helper. Including them would overstate the scope of this proposal.

## Counter definitions and boundaries

[The meter](meter.rs) switches exclusive wall clocks on function or block entry and
restores the outgoing clock on drop. Nested `execute` calls save and clear a fixed-size
thread-local counter array, then restore it after logging. The observer emits one bounded
work record per call. Printing and process startup/shutdown are outside the measured
frames. These sites presume the benchmark's synchronous, single-threaded execution.
A timed interval includes the overhead of its own observations and any OS descheduling.

| Columns | Interpretation |
| --- | --- |
| `CommandNs`, `DirectNs`, `PublishNs` | Residual dispatch, command handler and dirty publication respectively, after nested scopes. Handler time can include validation and lookup. |
| `SnapshotNs`, `CowNs`, `ShapeVectorNs`, `SharedCopies` | Session and history snapshots, instrumented document and shared detaches, and the subset of shared detaches for shape vectors timed separately. Shared copy counts require more than one strong owner. |
| `AccountNs`, `AccountDocuments`, `AccountParts`, `HistoryNs`, `RetireNs` | Retention census and additions, document and part visits including incoming reservations, trimming and selected drops (replaced document and rollback snapshot). Other destruction stays with its owner. |
| `GlueWall`, `RouteWall`, `ForcedRouteWall` | Publication glue and reroute, plus explicit route-style requests from the handler. `ExclusionNs` measures the conservative skip test. `PlacementPairs` includes new shapes with no prior box. Connector visits are separate per phase. `RouteWrites` counts the route vector, excluding literal fixed-end updates. Obstacle visits count candidates in collection and bounds lookups. Segment tests are excluded. |
| `IndexWall`, `Indexed*`, `InheritanceNs` | Each evaluator build, indexed shapes, sheets and table sizes before and after inheritance. Counts repeat across evaluators. `Current*` enumerates local source cells and scopes once per writer pass, including masked rows. |
| `Handler*`, `Glue*`, `Route*`, `Write*` phase totals | The `Evaluators`, `IndexWall`, `CalcWall` and `Formulas` suffixes partition these costs by owner during the handler and preparation. `CalcWall` sums the five exclusive evaluation, formula, parse, edge and closure clocks. Explicit reroutes are inside the handler. |
| `AddressIndexWall`, `DataTypeIndexWall` | Evaluator construction inside the generic address helper and the subsequent build for the Shape Data type. Both are included in `IndexWall`. For `shape.data.set`, these follow a first build in shape lookup. Use only that family's self row to estimate the cost of those two extra builds together. |
| `EvalCalls`, `InnerCalls`, `Hits`, `Misses` | Public evaluate requests and inner entries. Hits and misses are after limit, inheritance and canonical-key checks. An early refusal can bypass the lookup. `Formulas` counts compute attempts, `Executions` calls of the expression interpreter there. Deferred hooks and parse failures can separate them. |
| `Fallbacks`, `RecoveryScans`, `ClosureFallbacks` | Entries to the cached-value fallback helper (including values that need no recovery), predecessor stored-error scans on failure, and dependency queries forced positive by graph or traversal limits. The saved warning reply in the witness records actual recovery. |
| `EdgeNs`, `ClosureNs`, `Edges`, `ClosureEdges`, `ClosureVisits` | Edge checks/inserts with a caller, writer dependency decisions, distinct insertions per graph over time, enqueued targets and popped keys. Search can short-circuit. Resolution also runs inside expression work. `DirtyVisits` counts visited keys anew for each invalidation. |
| `SourceWall`, `ShapeParseNs`, `SourceParseNs`, `ChangedKeys`, `Contexts` | Source lookup, reparse, indexing and comparison. The two parse clocks split shape and other sheets. Changed keys include resource-sensitive changes and removals. A context can invalidate a whole scope. |
| `LocalProbes`, `LocalAffected`, `InheritedProbes`, `InheritedKept` | Local writer snapshot requests and positive dependency decisions. Instance probes count the inherited loop and Inh cleanup. Kept counts the negative dependency exits from those paths. Other authored-instance probes remain in `Snapshots`. |
| `LocalKeptWall`, `InheritedKeptWall` | Only negative dependency decisions, from before the snapshot through the check, including any subordinate evaluation. A request can populate a later hit. Eliminating every negative call for free is deliberately optimistic. |
| `ShapeTests`, `ShapeLookupNs` | Source XML sibling elements visited by the writer's first-match search for each shape, and time in that search. Cell, row and section searches remain in XML assembly. |
| `XmlBases`, `NewNodes`, `Tree*`, `PriorTreeWall` | Base element operations and fresh node helper calls overlap. Tree counters measure full serializer calls, elements and output bytes including canonical checks on old pages. They do not measure heap allocations. |
| `Comparisons`, `CompareInputBytes`, `SameBuffers`, `EqualAfterWrite`, `ReusedBytes` | Final part equality attempts, candidate lengths, existing identical buffers, independent buffers found equal, and accepted equal byte volume. A pointer, length or first mismatch can end a comparison early. `ChangedParts` is relative to the writer's part table. Use the diagnostic net counts for comparison with the prior published document. |
| `Memos`, `ChargedParts`, `ChargeHits`, `XmlHits`, `XmlParses`, `ContentHits`, `ContentParses` | Admitted memos carried forward, parts charged once, cached node charges and XML/typed contents requests satisfied by reuse or parsing. XML hits also include repeated lookups within this import. `Repairs` counts actual discarded records. |
| `PaletteCells`, `PaletteAdds` | Local document, page and page-shape fields scanned and new RGB allocations after import. |

## Diagnostic-only fields

[observations.rs](observations.rs) builds temporary, bounded inventories keyed by scope
and ID. `direct` compares the predecessor with handler output, `prepare` compares the
candidate after any summary update with the routed model, `import` compares that model
with the actual reimport before palette update, and `net` compares predecessor with
the new document after palette allocation. The written representation is measured
separately by the XML and part counters. No synthetic reimport is inserted.
The benchmark reducer requires a single successful attempt and all four deltas.
A failed or retried witness is reported separately.

Shape equality includes child order and nested content, so a modified descendant can
also mark its group. `outside_direct` counts net shape changes absent from the direct
shape change set. The geometry subset compares Geometry sections on surviving shapes.
Its connector proxy requires a local BeginX on either side. Connection/relationship
counts report how many ordered lists differ. Sheet equality includes
metadata. Local cells are keyed by exact section name/index, row name/index and cell
name. Any duplicate address or oversize inventory invalidates the observation. Field
counts compare common addresses including absent versus empty strings. Additions and
removals are separate. Override counts are local additions/removals on existing
master-backed shapes. They do not assert a different effective provider.

[eligibility.rs](eligibility.rs) checks reader-owned bytes, XML identity, typed contents
and absence of repairs, then compares the freshly parsed source sheet with that prior
typed sheet at the same scope. `SameSheet` additionally requires equality with the
current local sheet. `PlainCandidates` and `PositionPairs` apply restricted structural
screens on this unchanged population. They do not prove formula purity or compatibility.
`ExactCellOutputs` and `EqualShapeTrees` compare complete candidate XML elements with
the corresponding source elements found by the writer. XML tree equality alone cannot
prove byte equality.

[edges.rs](edges.rs) reads each writer's final tables. `FormulaFields` and `DistinctSyntax`
count effective F fields and distinct strings per writer. `SingleEdges` and `MultiEdges`
count nonempty forward adjacency lists by size. `SameSelectors` compares adjacent
page-shape master and style selectors in scope order. `PositionedSeeds` requires a
repeated nonempty master and selector tuple with only two literal pin fields locally.
Across **all** evaluator builds, `StyleProviders` and `MasterProviders` count effective
entries installed from a different style or master shape scope, respectively.
`LayoutCandidates` screens for 4–256 cells, at most 32 Geometry-only sections, no
deleted sections or rows, at most 128 rows per section and simple names up to 256
bytes. `RepeatedLayouts` compares the ordered section index, row index and cell
name sequence with the last candidate in page-shape scope order. This screen does
not test canonical name lengths, duplicate keys, empty rows or provider conflicts.

`ShortParsed` counts successful formula parses of at most 128 bytes at the compute
site. `RepeatedShort` counts matches to the first 128 distinct such strings in that
evaluator. This diagnostic stores only the input strings, never syntax trees or
values. Every parse and execution still takes place.

Numeric comparisons use consecutive writers within a single generated session, with
no predecessor after process restart. Only finite, shareable cached numbers present
in the effective cell map on both sides participate. The observer compares f64 bits,
the effective cell's raw formula, provider scope and direct discovered dependency set
at the same scope/name. It never evaluates a new cell. This comparison covers a subset of
queries. Full semantic equivalence remains untested. A graph with assignments, incompleteness, more
than 100,000 edges, more than 50,000 observed numbers or over 8 MiB of copied names
and formulas breaks the comparison chain and increments `ClippedGraphs`. Synthetic
witnesses use fresh sessions and report their explicit reads and inspected edges
separately. No retained observation is accessible to production code.

### Provider screen at save points

`prelocal_keys` counts the inherited entries just before merging local sheet
sections and cells. `overlap_keys` counts local names present in that map after
ASCII case folding. `overlap_shapes` counts shapes with any such name. The
screen requires at most 512 pre-local cells and no recorded inheritance error.

- `plain` excludes a resolved master, any enclosing instance and explicit master
  links. `plain_screen` further requires only non-deleted Geometry sections
  without deleted rows. An empty section list qualifies.
- `resolved_master` identifies a master shape provider. `master_screen` further
  requires no local sections.
- `*_repeat` counts a prior qualifying shape anywhere in that snapshot with the
  same resolved master scope and three style selectors. `*_disjoint_repeat`
  additionally requires no overlap of local keys on the repeated shape.
  `repeated_pins` counts repeated master shapes with only two explicit local
  position values and neither formulas nor errors on those cells.

This screen deliberately allows any earlier match. The actual implementation
can retain only a recent provider set, and has other conditions on ordering,
row validity, errors and charging. No provider table is reused in this experiment.
