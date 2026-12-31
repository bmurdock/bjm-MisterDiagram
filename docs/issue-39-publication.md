# What does a strict edit cost?

Experiment 1 for [MisterDiagram #39](https://github.com/MisterDiagram/MisterDiagram/issues/39) ·
[Reproduction and counter definitions](../tools/bench/publication/README.md) ·
[Machine-readable results](../tools/bench/publication/results)

## Decision in brief

**Pursue targeted changes in the current engine.** Start by reusing lookup work
within one Shape Data assignment. Investigate a provider index that can handle
local overrides. None of the ten shapes-377 checkpoints passed the screen for
Diagram Mac's disjoint sharing path. Keep cross-revision evaluation in a diagnostic
trial until its invalidation rules can predict the exact results, failures and
history the next command will see.

- **Work grows far faster than the edit.** In the connector-free shapes-377 run,
  3,252 of 3,253 publications changed just one shape. The writer examined 32.56
  million local cells for 19,465 net local changes. The final 250 commands took
  12.81 times as long as the first 250. The unmodified total was **823.96 s**.
- **The largest cost varies by workload.** Evaluator construction took 67.6% of
  shapes-377 probe time and 30.6% of san-large. Evaluation and graph work took
  another 5.2% and 37.0% respectively. Dirty recalculation ran zero times.
  Two extra index builds before a property edit alone accounted for 90.56 s on
  shapes-377. Removing their cost completely would yield at most **1.12×**
  on this trace with all other work fixed.
- **A small edit does not prove a cheap update.** One test changed seven other
  shapes. Equal numbers hid changed inputs, and a moved-back connector retained
  a local override. The measurements bound opportunities within the current
  design. They do not identify a mandatory fraction of elapsed time or establish
  a speedup for any replacement.

[Baseline](#baseline-and-observer-cost) · [Publication path](#how-an-edit-becomes-the-next-commands-input) ·
[Time and work](#measuring-work-and-change) · [Changes](#how-little-actually-changed) ·
[Command families](#which-commands-account-for-the-work) · [Diagram Mac](#what-transfers-from-diagram-mac) ·
[Checks](#what-survived-the-comparison) · [Ceilings](#what-might-be-avoidable) ·
[Ranking](#order-of-attack) · [Next experiment](#recommendation-for-experiment-2)

## What was measured

The reference is upstream [`master` at 9c9a8af84a6347c0d9b0f0d041c1b61e77e2b3c0](https://github.com/MisterDiagram/MisterDiagram/commit/9c9a8af84a6347c0d9b0f0d041c1b61e77e2b3c0),
fetched on 30 December 2026. The research branch starts directly there. The local fork's
42 additional commits on `master` are outside this comparison. No engine changes, patches
from Diagram Mac, thresholds, masks or dependency changes are enabled in the reference.

The machine was an Apple M1 Max with 10 physical/logical cores and 32 GiB RAM, native
arm64 macOS 26.6.2 (25G83). Rust 1.95.0 (`59807616e`, LLVM 22.1.2), Cargo 1.95.0 and
Python 3.14.5. Both timed archives use the pinned Cargo.lock and workspace release profile
(opt-level 3, thin LTO, 16 codegen units, no debug info). Empty `CRAFT_FONTS_DIR` selects
the bundled fonts. No memory-limit override, private corpus, profiler or competing build
or test during timed runs. The machine was not dedicated, locked to a clock frequency
or controlled for temperature. The release Cargo steps took 108.877 s (reference)
and 78.941 s (probe), excluded from all execution times. They ran at different times
with different system cache histories. A separate, untimed development build for
the provider census ran after the benchmarks. The [environment record](../tools/bench/publication/results/environment.json)
captures the toolchain, defaults and run order.

The reference and probe copies register the same unmodified
[authoring harness](../tools/bench/authoring.rs) as an example. [generate.py](../tools/bench/generate.py)
and [large.py](../tools/bench/large.py) supply only contributor-generated commands and
an invented stencil. [measure.py](../tools/bench/measure.py) runs processes serially.
The numbers in [the historical acceptance table](gaps.md#brief-28-acceptance-measurements-2026-10-20)
come from different revisions and conditions. All speedup calculations here use
this experiment's own measurements.

| Workload | Driver and workload definition |
| --- | --- |
| rectangles-25/50/100 | One session and a new file per run, then independent rectangles without styling. |
| data-40 | One session. Forty rectangles with a Role property definition and assignment each. |
| shapes-377 | Ten CLI processes of 250 commands each, the last nine reopening the preceding file. 377 filled and outlined rectangles, text, two populated properties each and additional line edits. No page connectors. |
| ports-1900 | One session. 105 rectangles, 58 connector instances, 297 connection-point additions, 116 static glue operations, property and cell edits. The generator keeps its historical permeability settings. |
| large-edit | One CLI process opens the matching shapes-377 output. Four moves and fills, then two connector creation, styling, glue and deletion sequences. |
| san-large | One session. Two fabrics, 312 page roots plus 68 children, 196 connectors, two grouped director placements and 64 bitmap host groups. Includes both glue modes. |

Here a **command** is an entry in the generated list. It excludes implicit open and final
save, includes `file.new` where present, and can trigger multiple **publications**. A
publication in these measurements is one dirty edit that reaches the end of the strict
write and reimport path. Its time includes the surrounding leaf command. For a failed
batch, a successful inner publication need never reach the caller.

## Baseline and observer cost

Process seconds include launch, open if needed, the generated commands, save and exit.
RSS is the maximum resident set of a single child process in MiB, from `/usr/bin/time -l`.
The harness clock starts after loading commands and constructing the session, and includes
save. The CLI omits an internal total. For each small case and timed configuration,
the table uses the middle run by wall time from three trials, with its own RSS and
counters. The four large cases ran once per configuration. See [all invocations](../tools/bench/publication/results/invocations.csv).
The reference ran first. Small trace and equivalence smoke tests warmed the probe
harness before its primary run. Four additional pairs alternating the first binary
check warm-run overhead on the small cases independently.

| Workload | Commands | Publications | Reference s | Harness s | Peak MiB, R / P / D | Probe s | Δ wall | Diagnostic s |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| rectangles-25 | 26 | 25 | 0.732 | 0.718 | 34.6 / 35.1 / 35.3 | 0.741 | +1.34% | 0.755 |
| rectangles-50 | 51 | 50 | 2.134 | 2.114 | 52.9 / 53.4 / 54.2 | 2.115 | -0.91% | 2.309 |
| rectangles-100 | 101 | 100 | 7.161 | 7.136 | 88.4 / 88.0 / 89.8 | 7.086 | -1.04% | 7.356 |
| data-40 | 121 | 120 | 4.641 | 4.620 | 60.4 / 60.3 / 61.8 | 4.688 | +1.02% | 4.843 |
| shapes-377 | 2,500 | 3,253 | 823.962 | — | 365.7 / 386.2 / 375.8 | 830.158 | +0.75% | 856.921 |
| ports-1900 | 1,900 | 1,899 | 520.973 | 520.882 | 291.0 / 280.7 / 306.9 | 520.546 | -0.08% | 502.798 |
| large-edit | 20 | 20 | 18.970 | — | 321.5 / 321.6 / 327.4 | 19.151 | +0.95% | 18.466 |
| san-large | 2,500 | 2,498 | 1723.393 | 1723.315 | 326.8 / 349.2 / 369.9 | 1732.637 | +0.54% | 1622.176 |

R, P and D are the reference, timed probe and diagnostic replay. The largest
probe peak was 386.2 MiB on shapes-377. On SAN the diagnostic replay used
43.1 MiB more at peak than the reference. Peak process memory can vary with
allocation timing and reuse. It is distinct from the session retention budget.

All three absolute budgets were exceeded. Shapes-377 took 13.7 times its 60 s
budget, SAN 9.6 times its 180 s budget and large-edit 1.9 times its 10 s budget.
The 5× ports target corresponds to 117.98 s against the historical 589.90 s
starting point. A same-machine speedup against that earlier revision was not
measured.

[Warm controls](../tools/bench/publication/results/controls.csv) show the median
process times and the range of the **paired** probe differences. The median of
the ratios can differ from the ratio of the two medians.

| Case | Reference s | Probe s | Min Δ | Median Δ | Max Δ |
| --- | ---: | ---: | ---: | ---: | ---: |
| rectangles-25 | 0.646 | 0.658 | −3.54% | +0.99% | +3.56% |
| rectangles-50 | 1.885 | 1.888 | −0.50% | +0.47% | +0.64% |
| rectangles-100 | 6.275 | 6.279 | −0.36% | +0.14% | +0.87% |
| data-40 | 4.095 | 4.146 | +0.18% | +1.51% | +2.46% |

The reference medians for rectangles-100 and data-40 shifted by about 12%
between the primary and warm runs. That drift exceeds most paired differences. A small
or negative measured difference does not prove the observer is free. The warm
controls are a check on short-run perturbation, with no paired replication of
the four large cases.

The first reference launch of rectangles-25 cost 1.514 s including 0.805 s on the
internal clock. The next two took 0.732 and 0.728 s end to end. All are retained.
Small-run variation, cold launches, clocks in hot loops, binary layout and system load
all contribute to differences. The ratio between the probe and the reference measures
their **observed wall-time difference**, without isolating a causal overhead per stage.
Diagnostic time is disclosed only to price observation. No estimate below uses it.

### Growth within the unmodified workload

Doubling independent rectangles from 25 to 50 and then 100 took 2.92× and 3.36×
as long. Within the selected 100-rectangle run the first five rectangle commands
averaged 16.1 ms each and the last five 121.7 ms. Even without connectors or growth
in the number of fields per shape, a late edit costs substantially more.

The ten equal command chunks of shapes-377 show the effect over a much longer trace.
The axis below is process seconds including open and save. Each block is about 5 s.
Numbers on the right are peak MiB for each invocation.

```text
 commands       s                                    MiB
   1–250     12.4  ██                                 70
 251–500     26.7  █████                             111
 501–750     41.0  ████████                          150
 751–1000    56.6  ███████████                       195
1001–1250    71.2  ██████████████                    235
1251–1500    86.6  █████████████████                 271
1501–1750   102.8  █████████████████████             314
1751–2000   125.9  █████████████████████████         345
2001–2250   142.2  ████████████████████████████      354
2251–2500   158.5  ████████████████████████████████  366
```

The last process took **12.81×** the first. This ratio mixes growth with command
mix and reopening. [Per-slice work](../tools/bench/publication/results/slices.csv)
separates command clocks from end-to-end costs. For ports-1900 the first 250 commands
took 9.21 s, commands 1,501–1,750 took 190.27 s, then 150 mostly property edits took
66.04 s. A slice position on its own is a poor proxy for the cost of an edit.

The last 653 commands of san-large assign a property across 90 shapes with no
further shape additions. They took **501.78 s** in the unmodified harness. The final
two full 250-command slices cost 193.76 and 189.79 s. This is a useful fixed-size
counterpart to the growing drawings. A large document stays expensive after growth ends.

There is a structural reason for the slope. Across the 25, 50 and 100 independent
rectangles the writer visits 350, 1,325 and 5,150 shapes, exactly `N(N+1)/2 + N`
on these inputs. The last term is one built-in master shape per pass. Each append
adds 25 local cells. This establishes quadratic cumulative **visits** for that
construction pattern, without fitting an asymptotic runtime from three points.

The probe explains the longer trace. Here the end command identifies one 250-command
chunk, and all work columns cover only the publishing leaves in that chunk.

| End command | Publications | Local visits | Net cell changes | Effective entries | Index s | Sibling tests |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 250 | 321 | 563,759 | 1,860 | 6,145,443 | 7.50 | 74,210 |
| 1,000 | 322 | 2,289,111 | 1,870 | 30,547,320 | 37.34 | 2,569,048 |
| 1,750 | 324 | 4,047,856 | 1,934 | 56,373,761 | 70.23 | 8,862,258 |
| 2,500 | 332 | 6,160,785 | 2,115 | 89,339,046 | 109.81 | 21,209,899 |

Between the first and last chunk, net local cell changes grew by 13.7% while effective
index entries grew 14.54×. The [first-match sibling scan](../crates/vsdx/src/write/model.rs#L278)
also has a growing cost. In a flat list with distinct matching IDs, restarting
at the first element for every shape can require a triangular number of tests
**per publication**. Even the last chunk spent only 0.50 s there. A scaling hazard
need not be the bottleneck at 377 rectangles.

## How an edit becomes the next command's input

A property assignment is a useful trace. [Session::execute and dispatch](../crates/engine/src/lib.rs#L203)
check input size, command identity and schema. Dispatch enters
[edit_finalized](../crates/engine/src/lib.rs#L292) with a rollback clone and reservations
for retained documents and stencils. The command checks availability and snapshots undo
state. [set_data](../crates/engine/src/content.rs#L90) first calls
[shape_scope](../crates/engine/src/edit.rs#L107), which builds an evaluator to check
shape existence. [address](../crates/engine/src/sheet.rs#L64) builds a second one.
The type lookup builds a third, all on the same immutable document.
Only then does [edit_document](../crates/engine/src/lib.rs#L380) detach shared state
and make a local edit. The result budget, history, journal and retention checks can all affect
acceptance. Dirty publication then follows this path.

```text
previous session ──► handler ──► candidate ──► glue and route ──► prepared model
       │                                                            │
       │        source proof, inheritance, recalculation ◄───────────┘
       │                         │
       │                  XML and part admission
       │                         │
       │                   import and repairs
       │                         │
       ├── rollback on failure   ▼
       └── success ──► reservations, palette, revision, warnings and reply
```

### What can change even if a drawing looks the same?

| Boundary | Observable state, proof obligations and existing tests |
| --- | --- |
| Direct and compound edits | Commands can change local cells, text, order, IDs, selection, membership, relationships and resources. [sheet.set](../crates/engine/src/sheet.rs#L186) enforces guards, clears E, handles redundant overrides and may explicitly request routing. [Shape IDs](../crates/engine/src/edit.rs#L60) are scoped and can be reused. The same numeric ID is insufficient for persistent node identity. |
| Glue and routing | A weak reference proves whether the predecessor was validated. [Exclusion](../crates/route/src/scope.rs#L11) still compares related state, constructs differences and examines formulas. Without a proof, [glue preparation](../crates/route/src/glue_host.rs#L267) examines old and new layouts, placement changes, topology, endpoints and triggers. [Rerouting](../crates/route/src/straight.rs#L64) can use an untouched connector as lane or crossing context, update endpoints without rebuilding a fixed path, or rewrite geometry and report degradation. See [route scope tests](../crates/engine/tests/route_scope.rs#L101) and [fixed ends](../crates/route/src/fixed.rs#L25). |
| Before the writer | Page/master identity changes refresh the summary part. [prepare](../crates/engine/src/publication.rs#L17) supplies theme, text and glue hosts. The writer [validates the model and builds an evaluator](../crates/vsdx/src/write.rs#L88). Limits on cells, bytes, depth, path names, destinations, cycles and references remain observable errors. |
| Source comparison | [SourceState::new](../crates/vsdx/src/write/source.rs#L12) walks original XML, observes parent/order, reparses sheets, queues duplicate local entries in order and compares V, F, U and E at canonical names. Text, styles, master links, row metadata, deleted and new cells, font and color changes affect the changed keys or scope contexts. This comparison establishes evidence. It does not itself compute the effective change set. |
| Local serialization | [Writer::cell](../crates/vsdx/src/write/model.rs#L67) can preserve original spellings, calculate a dependent V, canonicalize typed values using internal units, turn a constant RGB expression into literal color and remove F, change E, or keep a stored error and emit warnings. Passive SETF actions and snapshot assignments have distinct behavior. [Writer tests](../crates/vsdx/tests/writer.rs#L318) cover cache preservation, typed values and affected caches. [Metadata tests](../crates/vsdx/tests/authoring_metadata.rs#L75) cover palette hits. |
| Inheritance | [instance_sheet](../crates/vsdx/src/write/instances.rs#L6) may add a local Inh cache, remove a redundant override or keep an exact string. It distinguishes master, style and local providers, masks and named/indexed rows. It charges expanded cell and byte bounds. A numerically equal instance can have different formula ownership, spelling or later behavior. See [inherited strings and fonts](../crates/vsdx/tests/writer.rs#L664). |
| Document and package | [Model writing](../crates/vsdx/src/write.rs#L108) rebuilds styles, sheet and content trees, page/master links, table identities and metadata, maintaining opaque extensions and removing only owned relationships as appropriate. [Packaging](../crates/vsdx/src/write.rs#L434) reconciles content types, targets, relationship bytes, paths, sizes and entry limits. Macro removal is conditional. Old XML, source order and byte spelling are inputs to future writes. |
| Reimport | [import_written_parts](../crates/vsdx/src/lib.rs#L129) constructs an OPC package from shared uncompressed parts. Import validates the root, content types and relationships, maps IDs and names, admits XML nodes, materializes typed data, tables, parts and memos. [Repairs](../crates/vsdx/src/repair.rs#L58) validate occurrences before pruning duplicates and dangling Connects. A repair can change the next edit and its warnings. [Reuse tests](../crates/vsdx/tests/incremental.rs) reject forged sources and preserve admission errors. |
| Publication and reply | Reserve the imported document while older owners are still live. [update_palette](../crates/engine/src/files.rs#L57) scans local document, page and page-shape cells, appending previously absent RGB entries. This happens **after** import, so the live palette can differ from the retained source XML. Establish the weak routing identity, revision, history, selection and route warnings. Recheck the response budget before returning. [sheet.get](../crates/engine/src/sheet.rs#L164) exposes cached and evaluated values, formula and units. |

Formatting XML and compressing bytes are representational operations. **Their outputs
and their possible errors are observable.** For example, the ordered child replacement
in [write/model.rs](../crates/vsdx/src/write/model.rs#L24) preserves extensions.
[Shape byte preservation](../crates/vsdx/src/write/shape_bytes.rs#L142) may serialize the
old page too, to prove it was canonical, or splice original spans only in compatible
namespace contexts. Tree equality cannot replace the repository's package comparator.

Ordinary strict edits use [ZIP admission](../crates/vsdx/src/write/zip_parts.rs#L26).
A conservative envelope can prove the compressed-file limit. Inconclusive bounds require
actual compression to a counter. The separately observable [file.save](../crates/engine/src/files.rs#L152)
writes a ZIP, runs a [saved warning scan](../crates/engine/src/recovery.rs#L8), reports bytes
and warnings, and updates path and saved revision as appropriate. Simply moving ZIP creation
to save would miss the per-edit work.

### Failure, retention and history

On prepare failure the engine [classifies predecessor errors](../crates/vsdx/src/evaluate/stored.rs#L68)
and can try again from the unprepared candidate with only those stored errors.
A failed retry preserves the first error. A returned error or caught edit panic restores the
session, including undo/redo, selection, stencils and journal. A file already written
outside the session cannot be rolled back. The engine conservatively tracks external
saves on returned errors. See [panic tests](../crates/engine/src/panic_tests.rs#L82)
and [stored error tests](../crates/engine/src/stored_error_tests.rs#L83).

[Retention](../crates/engine/src/retention.rs#L79) accounts for unique document, media,
history and admitted shared-content allocations including rollback reservations.
[Trimming](../crates/engine/src/lib.rs#L397) considers 32 history entries, byte limits
and future XML admission headroom. The 2 GiB default session setting and fixed
4,000,000-node ceiling remain in effect. Faster accounting would still have to give
the same admission, error, eviction and next-edit behavior. Sharing more allocations
can itself alter accounting. [Undo and redo](../crates/engine/src/lib.rs#L416) swap
snapshots without replaying normal dirty publication.

[Composition](../crates/engine/src/composition.rs#L33) and [engine.batch](../crates/engine/src/batch.rs#L156)
operate on a candidate, retain individual strict boundaries, then publish one undo step.
A styled creation issues base creation and separate edits for supplied text, fill, line
or font. A connector convenience command can drop a master, create connection points,
set style, glue both ends and apply formatting. Batch aliases and replies must see the
intermediate states. A later failure discards the candidate. See [package and undo
equivalence](../crates/engine/tests/create_style.rs#L23) and [batch rollback](../crates/engine/src/batch.rs#L293).

### What the dependency engine remembers

[Evaluator construction](../crates/vsdx/src/evaluate.rs#L158) borrows a document,
indexes sheets, shapes, names and cells, then [builds effective inheritance](../crates/vsdx/src/evaluate/inherit.rs#L156).
Value caches, graph, overlays and dirty set start empty. Glue, rerouting and writing
can each construct evaluators, with separate old/new documents and different hosts.
The session retains the document, source memos and validation identity across commands.
It does not retain these evaluators.

For example, appending a rectangle changes the length checked by
[the exclusion test](../crates/route/src/scope.rs#L44). On this path
[glue preparation](../crates/route/src/glue_host.rs#L274) builds both evaluators
before testing for empty routes. It checks page signatures and placements even on
the connector-free workload. Rerouting can then return immediately. Skipping the
whole phase would also skip errors from those checks.

[Evaluation](../crates/vsdx/src/evaluate.rs#L1033) tracks active keys, provider scope,
contexts, arguments, limits and cycles. [Dependency recording](../crates/vsdx/src/evaluate.rs#L1418)
deduplicates caller-target edges in forward and reverse sets. At two million edges or
256 MiB of recorded names, the graph can become incomplete, forcing conservative
answers. [Snapshot evaluation](../crates/vsdx/src/evaluate.rs#L966) rolls back assignment
overlays and affected graph state and clears values on writes. [depends_on_changed](../crates/vsdx/src/evaluate.rs#L1004)
walks forward **after** evaluation, stopping on changed keys or contexts, incompleteness
or more than 100,000 seen keys. A negative answer can preserve the original cache
even though computation and discovery have already happened.

The [overlay invalidation and dirty recalculation API](../crates/vsdx/src/evaluate.rs#L1134)
can traverse reverse edges, then evaluate dirty dependencies in postorder. All calls of
`recalculate_dirty()` found by `git grep` at this revision are in
[evaluator tests](../crates/vsdx/src/evaluate.rs#L2637) and the
[recalc microbenchmark](../crates/vsdx/tests/recalc_perf.rs#L65).
An evaluator's in-memory assignment overlay is a different operation from the
engine's `sheet.set`, which mutates a document and can even remove an override.

## Measuring work and change

Timing and observation use separate runs of the same probe executable. The
[observation sites](../tools/bench/publication/instrument.py) are added to a disposable
archive. No flags, source edits or dependencies enter the normal build. Every
`Session::execute` starts a fresh frame. Nested calls suspend the parent. Each
interval is charged to one active clock, including on returns. Inclusive spans are
reported separately for attribution. Only `*Ns` fields in [work.csv](../tools/bench/publication/results/work.csv)
sum to the frame total. The `published` rows cover successful dirty leaves, including
handler and transaction work. The `all` rows include orchestration, open and save.

In diagnostic mode the observer reads the actual previous, directly mutated, prepared
and reimported models, then the final model after palette work. It compares typed fields
and XML elements, inspects written parts, and samples **already computed** numeric answers
and their evidence. It never calls the evaluator to obtain a missing answer. Only the
separate small [witness](../tools/bench/publication/witness.rs) asks extra questions.
See [counter definitions](../tools/bench/publication/README.md#counter-definitions-and-boundaries)
for match keys and observation limits.

### Where the time went

Each number below is a **percent of full probe wall time**. In this first view a
handler owns everything inside it, including forced routing. Glue, reroute, write
(including theme setup) and import are the subsequent non-overlapping publication
spans. The remainder of a publishing leaf includes admission, history, palette and
transaction work. Other calls and time outside frames include open, save, startup,
instrument output, wrappers and shutdown. Rows sum to 100% before rounding.

| Workload | Handler | Glue | Reroute | Write | Import | Rest of strict | Other calls + outside |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| rectangles-25 | 0.36 | 45.41 | <0.01 | 42.65 | 3.06 | 0.93 | 7.59 |
| rectangles-50 | 0.31 | 49.55 | <0.01 | 42.24 | 3.36 | 0.87 | 3.68 |
| rectangles-100 | 0.27 | 52.23 | <0.01 | 41.27 | 3.61 | 0.76 | 1.86 |
| data-40 | 31.35 | 17.20 | <0.01 | 44.46 | 3.95 | 1.25 | 1.78 |
| shapes-377 | 36.03 | 14.22 | <0.01 | 42.89 | 5.73 | 0.55 | 0.58 |
| ports-1900 | 29.67 | 21.14 | 12.39 | 32.54 | 3.54 | 0.61 | 0.11 |
| large-edit | 33.22 | 23.24 | 14.54 | 23.16 | 3.15 | 0.17 | 2.53 |
| san-large | 19.55 | 13.79 | 19.31 | 44.82 | 1.77 | 0.70 | 0.06 |

The second view **redistributes the same time** by operation, using disjoint
exclusive clocks inside publishing leaves. Its rows sum to the strict portion
above. For example, building an evaluator for glue now belongs to Index.

| Workload | Index | Evaluate | Routing | Source | Assemble | Encode | Import | Other strict |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| shapes-377 | 67.64 | 5.18 | 2.79 | 3.43 | 6.30 | 4.04 | 5.73 | 4.31 |
| ports-1900 | 57.95 | 13.04 | 12.15 | 2.38 | 4.80 | 2.42 | 3.54 | 3.62 |
| large-edit | 76.99 | 3.72 | 3.71 | 1.84 | 3.39 | 2.13 | 3.15 | 2.53 |
| san-large | 30.59 | 37.03 | 20.39 | 1.18 | 4.60 | 1.25 | 1.77 | 3.14 |

- Index includes inheritance. Evaluate includes formula parsing, interpretation,
  edge recording and closure walks. Routing includes exclusion, placement and
  obstacle work plus glue and route residuals. It includes explicit requests.
- Source covers the original sheet scan and comparison. Assemble includes the XML
  builder, sibling search and instance work left after evaluation. Encode includes
  packaging, comparisons, preservation, tree serialization, preflight and compression.
  Import includes charging, XML parsing, typed reconstruction and repair.
- Other strict covers the remaining clocks. The table below breaks out that column
  in **seconds**, with nested work already charged to its own clock. Handler here
  means the residual after indexing, evaluation, routing and other nested costs.
  The last column includes dispatch, publication, theme setup and validation.

| Workload | Handler | Snapshots | Copy-on-write | Accounting | History + retire | Writer teardown | Palette | Rest |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| shapes-377 | 15.556 | 0.027 | 2.928 | 0.891 | 1.733 | 11.510 | 0.196 | 2.934 |
| ports-1900 | 8.483 | 0.072 | 1.641 | 0.533 | 1.674 | 4.829 | 0.058 | 1.540 |
| large-edit | 0.259 | <0.001 | 0.045 | 0.004 | 0.006 | 0.134 | 0.004 | 0.033 |
| san-large | 18.366 | 0.101 | 3.154 | 8.750 | 2.906 | 17.397 | 0.183 | 3.472 |

This explains an important part of the [historical Other category](gaps.md#m50--39-strict-authoring-cost-and-capacity-2026-10-17).
Timing just the preparation and publication functions misses **the work done to
enter them**. For shapes-377 the handler spent 280.63 s constructing indexes before
the publication phases, versus 90.76 s in glue and 190.15 s in writing. Handler index
construction alone took 33.80% of process time, 25.40% on ports and 13.27% on SAN.
These observations locate costs on the current revision. They cannot retrospectively
partition the older elapsed times.

Explicit reroutes in handlers took 28.08 s on ports, 1.32 s on large-edit and 129.05 s
on SAN. The second table includes the work by operation. Adding these intervals to
either table would count work twice.

### How little actually changed?

Each row counts local cell addresses across document, styles, pages, masters and
shapes. Visits are the writer's current-sheet inventory. Changes compare the old
published model with the next one, counting adds, removals and edits once each.
The two populations differ slightly because writing can introduce or remove cells.
A shape can change without a cell edit. Group equality includes its children.
The last column compares complete XML elements where the writer found an old element.

| Workload | One shape / publications | Cell visits | Net cell changes | Per edit, median / p95 / max | Equal / matched shape trees |
| --- | ---: | ---: | ---: | ---: | ---: |
| rectangles-25 | 24 / 25 | 29,450 | 626 | 25 / 25 / 26 | 324 / 324 |
| rectangles-50 | 49 / 50 | 74,525 | 1,251 | 25 / 25 / 26 | 1,274 / 1,274 |
| rectangles-100 | 99 / 100 | 211,550 | 2,501 | 25 / 25 / 26 | 5,049 / 5,049 |
| data-40 | 119 / 120 | 190,480 | 1,481 | 11 / 25 / 26 | 2,459 / 2,539 |
| shapes-377 | 3,252 / 3,253 | 32,562,702 | 19,465 | 1 / 25 / 26 | 598,226 / 601,102 |
| ports-1900 | 1,794 / 1,899 | 12,580,443 | 13,075 | 6 / 25 / 27 | 159,675 / 161,515 |
| large-edit | 18 / 20 | 391,633 | 197 | 4 / 25 / 27 | 7,550 / 7,568 |
| san-large | 2,342 / 2,498 | 21,364,421 | 18,531 | 2 / 19 / 529 | 997,449 / 999,724 |

Across **7,219 commands** and **7,965 publications**, 7,697 publications changed
one shape. Local inventories visited 67,405,204 cells. The 57,127 net local changes
comprised 46,774 additions, 562 removals and 9,791 edits. Dividing those counts
measures the disparity in volume. It cannot tell us what fraction of CPU time
could be saved.

On shapes-377, the 19,465 changes were **18,710 additions and 755 edits**. Of
32,543,139 matched cell outputs, **32,542,385 were exactly equal XML elements**.
The 377 text publications had zero net local cell changes. They still needed to
produce the correct text, formatting and page bytes. A matched output omits new
elements and need not be reusable until dependencies, context and order are known.

The following [stage deltas](../tools/bench/publication/results/deltas.csv) show
why counting only the direct edit would miss real work. Direct compares the
predecessor with the handler output. Prepare covers subsequent glue and routing.
Import includes the effects of writing and reading back the prepared model.
**Do not sum these rows.** A later phase can undo an earlier change. F and V
compare only common addresses and may both change on one cell.

| Workload | Stage | Shapes + / − / edited | Cells + / − / edited | F / V changed | Connector geometries |
| --- | ---: | ---: | ---: | ---: | ---: |
| shapes-377 | direct | 377 / 0 / 2,876 | 18,710 / 0 / 754 | 0 / 754 | 0 |
| shapes-377 | prepare | 0 / 0 / 0 | 0 / 0 / 0 | 0 / 0 | 0 |
| shapes-377 | import | 0 / 0 / 1,886 | 0 / 0 / 755 | 754 / 1 | 0 |
| ports-1900 | direct | 163 / 0 / 1,840 | 9,991 / 116 / 751 | 232 / 519 | 58 |
| ports-1900 | prepare | 0 / 0 / 174 | 882 / 0 / 2,030 | 117 / 1,914 | 174 |
| ports-1900 | import | 0 / 0 / 1,084 | 174 / 348 / 403 | 0 / 403 | 232 |
| large-edit | direct | 2 / 2 / 18 | 36 / 54 / 20 | 12 / 12 | 2 |
| large-edit | prepare | 0 / 0 / 6 | 43 / 0 / 74 | 6 / 70 | 6 |
| large-edit | import | 0 / 0 / 14 | 0 / 12 / 12 | 6 / 6 | 8 |
| san-large | direct | 514 / 0 / 2,275 | 8,728 / 392 / 1,529 | 784 / 745 | 196 |
| san-large | prepare | 0 / 0 / 588 | 2,951 / 0 / 6,992 | 392 / 6,600 | 588 |
| san-large | import | 0 / 0 / 1,657 | 980 / 1,176 / 1,896 | 376 / 1,520 | 784 |

- **Normalization is observable.** On shapes-377, 754 formulas changed on the
  write/import step. No net formula change appeared on a *common* address.
  A formula on a newly added cell can disappear within the same command. The
  color example below reproduces this. Shape equality also includes attributes,
  text and ordering beyond the cell comparisons.
- **A route can change several kinds of state.** On SAN, 588 connector geometries changed
  end to end. There were 4,042 local additions and 392 removals on surviving
  master-backed shapes, 392 changed connection lists and 198 changed relationship
  lists. These count occurrences, including ordered-list differences. They need
  not represent that many unique connections or effective provider switches.
  Ports had 1,277 such additions and 116 removals. No common-address unit or
  error attribute changed on any of the eight successful traces.
- **Multiple targets can be direct.** Seven publications across the eight traces
  changed a shape outside the handler's changed-shape set, one in each new file.
  The exceptions were rectangle creation or SAN page sizing. Large-edit reopened
  a file and had none. This comparison includes master shapes. It misses indirect
  changes on the same shape and all effects already made within a handler.
  The chain experiment below supplies a much less local case.
- **Written parts are a separate projection.** Compared with the preceding
  publication, shapes-377 changed 3,263 existing parts and added five. Ports
  changed 1,908 and added six. Large-edit changed 22 and added one. SAN changed
  2,839 and added 200. None removed a part. The writer's own comparison starts
  from the candidate part table, which can already contain new resources.
  Final palette additions were two, zero, one and two respectively.

### Which commands account for the work?

The [family records](../tools/bench/publication/results/families.csv) can charge
work either to the outer command or to the command that actually ran. This table
uses the latter across the eight selected probe runs. Seconds are self times,
including dispatch and any wrapper work in that family, excluding child calls.
The denominator is the observed workload mix, heavily weighted towards SAN.
XML MB counts the bytes emitted by tree serializers, including checks of old
trees. Equal outputs count individual exact source-cell element matches.

| Family | Publications | Self s | Formula attempts | XML MB | Equal outputs | Net cell changes | Connector geometries |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `shape.data.set` | 2,056 | 886.55 | 6,627,858 | 1431.6 | 19,740,651 | 2,056 | 0 |
| `connect.static` | 410 | 421.38 | 3,673,818 | 265.3 | 3,848,180 | 7,101 | 410 |
| `shape.text` | 852 | 373.07 | 3,078,278 | 455.7 | 7,042,735 | 1,184 | 0 |
| `sheet.set.literal` | 198 | 289.81 | 3,007,905 | 125.8 | 1,808,630 | 1,188 | 198 |
| `master.drop` | 322 | 251.74 | 2,392,704 | 172.0 | 2,600,324 | 6,595 | 0 |
| `shape.data.define` | 1,257 | 196.88 | 2,238,039 | 653.2 | 10,259,792 | 13,827 | 0 |
| `format.line` | 926 | 188.86 | 1,986,253 | 506.8 | 7,856,468 | 1,212 | 0 |
| `shape.draw.rect` | 747 | 128.02 | 1,432,965 | 302.3 | 4,829,035 | 18,681 | 0 |
| `connect.dynamic` | 102 | 114.39 | 1,061,066 | 67.3 | 963,595 | 1,906 | 102 |
| `sheet.set.formula` | 268 | 94.34 | 619,330 | 91.9 | 1,522,715 | 558 | 58 |
| `format.fill` | 497 | 85.47 | 976,858 | 283.3 | 4,517,468 | 497 | 0 |
| `shape.connection.add` | 323 | 74.69 | 508,131 | 132.7 | 2,237,640 | 2,261 | 0 |
| `shape.move` | 4 | 4.15 | 24,420 | 5.4 | 78,244 | 8 | 0 |
| `shape.delete` | 2 | 1.55 | 12,210 | 2.7 | 39,152 | 50 | 0 |
| `page.size` | 1 | 0.02 | 73 | <0.1 | 0 | 3 | 0 |

- **Property assignment** led time, formula attempts, XML volume and equivalent
  cell processing. Across 2,056 assignments it changed 2,056 local cells.
  None of 5,988,804 local dependency checks found an affected cache. Inherited
  checks did sometimes return positive. The last two 250-command slices on SAN
  each changed just 250 cells, built **1,000 evaluators**, installed 68,144,000
  effective entries and created 10,465,000 edges, with no route writes.
- **Shapes-377.** Its 377 styled rectangles were 1,131 strict leaf edits
  (rectangle, fill, line). Charging children to the parent puts them first at
  249.83 s, followed by assignments at 245.38 s, text at 150.84 s and definitions
  at 149.89 s. The outer rectangle call adds no publication of its own.
  Each of definition and assignment processed 7,744,101 writer cells. Assignments
  made 2,262 handler evaluator builds versus 754 on definitions.
- **Ports and SAN.** [Unmodified harness clocks](../tools/bench/publication/results/baseline-families.csv)
  put assignment, static glue and formula edits at 121.32, 95.51 and 95.16 s on
  ports. On SAN the leaders were assignment, static glue and literal edits at
  514.21, 325.06 and 287.02 s. Static glue modified 220 shapes in 116 ports
  commands, including edits to multiple targets within the handler. Glue and
  routing-related cell edits account for all measured connector geometry changes.
- **Construction and deletion.** `master.drop` includes 58, two and 196 connector
  creations on ports, large-edit and SAN respectively. SAN also placed two
  directors and 64 hosts. Ports added 297 connection points and SAN 26.
  The two connector deletions were both in large-edit. Its largest probe costs
  were four dynamic glue operations (5.17 s), four moves (4.15 s) and two
  literal edits (3.41 s). Deletion entails relationship and membership changes
  even with zero geometry differences on surviving shapes.

### Evaluator lifetime and evidence

These are **table entries across builds**, counting a scope again on every rebuild.
A local entry exists before inheritance. An effective entry is a keyed result after
resolving providers and masks. These are logical counts. They do not count distinct
live allocations. For comparison, the 20 large-edit publications visited 7,570 shapes
in the writer, counted 46,950 shape visits when constructing evaluators, and installed
11.74 million effective entries.

| Workload | Evaluator builds | Handler | Glue | Route | Write | Local entries | Effective entries |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| rectangles-25 | 75 | 0 | 50 | 0 | 25 | 87,725 | 373,025 |
| rectangles-50 | 150 | 0 | 100 | 0 | 50 | 222,325 | 1,164,175 |
| rectangles-100 | 300 | 0 | 200 | 0 | 100 | 632,150 | 4,000,850 |
| data-40 | 360 | 160 | 80 | 0 | 120 | 570,000 | 2,489,880 |
| shapes-377 | 9,534 | 4,761 | 1,520 | 0 | 3,253 | 96,173,268 | 453,578,191 |
| ports-1900 | 8,977 | 4,023 | 2,130 | 925 | 1,899 | 66,132,425 | 248,171,329 |
| large-edit | 124 | 50 | 32 | 22 | 20 | 2,428,390 | 11,740,088 |
| san-large | 15,051 | 6,034 | 2,870 | 3,649 | 2,498 | 130,159,441 | 644,595,082 |

| Workload | Formula attempts | Value hits | New edges | Closure pops | Local kept / probes | Inherited kept / probes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| shapes-377 | 7,991,588 | 36.4% | 9,028,727 | 17,793,458 | 7,732,964 / 7,752,006 | — |
| ports-1900 | 3,691,112 | 50.2% | 9,587,134 | 26,723,807 | 2,674,337 / 2,689,709 | 721,680 / 735,886 |
| large-edit | 116,666 | 31.2% | 142,410 | 210,205 | 94,024 / 94,124 | 16 / 358 |
| san-large | 15,680,237 | 61.1% | 89,026,772 | 347,790,133 | 7,063,078 / 7,077,562 | 13,993,146 / 14,055,349 |

The hit denominator is hits plus misses **within** evaluators. Inner calls that exit
before lookup are excluded. Edge counts accumulate insertions over time.
The graphs themselves expire with their evaluators. On SAN, 68.94 million public evaluation calls generated 119.26 million
inner visits. There were 15.36 million expression-interpreter executions and 326.71
million enqueued closure targets. A formula attempt need not execute an expression,
for example when host references defer evaluation.

Across 7,965 successful dirty boundaries there were **34,571 evaluator builds,
zero dirty recalculations, zero overlay invalidations, zero dirty visits and zero
assignment snapshot resets**. No recorded graph overflow, conservative closure-cap
exit, cached fallback, recovery scan, import repair, writer warning or compressed-size
fallback occurred on these boundaries. These are specific negative results on generated drawings. They give
no exemption from any bound or fallback. Even a complete graph under the edge cap
need not represent the absence of a deleted input.

A kept result is a negative dependency decision **after** the snapshot. The cost
including those snapshots was 39.31 s on shapes-377, 55.39 s on ports and **547.66 s**
on SAN (491.64 s inherited). Some calls warm values needed later, so an ideal oracle
for skipping them would still need to account for downstream misses. A positive
decision likewise need not alter a stored field.

#### Can the same answer have different inputs?

The observer matched **finite, shareable cached numbers** at the same effective
address in consecutive writers of the same process. It compared f64 bits, raw
formula, provider and the direct input set recorded by each writer. The last
column counts equal numbers with any of the other three observations different.

| Workload | Matched numbers | Same bits | F changed | Inputs changed | Same bits, changed evidence |
| --- | ---: | ---: | ---: | ---: | ---: |
| shapes-377 | 8,969,680 | 8,969,680 | 0 | 0 | 0 |
| ports-1900 | 4,307,090 | 4,305,292 | 233 | 407 | 58 |
| large-edit | 104,508 | 104,448 | 10 | 10 | 0 |
| san-large | 24,785,387 | 24,778,864 | 784 | 1,372 | 0 |

All 180,402 matched pairs on the four smaller workloads were equal on all four
criteria. No observer limit broke the chain. No matched pair showed a provider
switch. The **58** equal answers with changed evidence on ports all involved a
different discovered input set on a `shape.text` publication. The separate
conditional witness shows why replacing that evidence matters.

This is a selected subset of available answers. It excludes unevaluated cells,
non-numbers, missing entries, new and deleted keys, and comparisons across CLI
restarts. A discovered set can depend on what ran, and does not establish the
full set of semantic inputs. The geometry witness below exposes a provider
switch outside the matched-number result. No extra evaluation was made to
fill the gaps.

### Existing reuse and its price

| Measured work | shapes-377 | ports-1900 | large-edit | san-large |
| --- | ---: | ---: | ---: | ---: |
| Package part outputs | 45,542 | 27,138 | 292 | 497,266 |
| XML serializations avoided by tree equality | 19,510 | 11,388 | 119 | 171,415 |
| Equal as same / independent buffers | 35,770 / 6,504 | 21,429 / 3,795 | 230 / 39 | 489,430 / 4,927 |
| Reused / output bytes | 141,204,672 / 1,218,692,256 | 82,674,405 / 473,510,135 | 842,405 / 14,389,495 | 487,075,528 / 1,218,127,752 |
| Memoized / fresh XML reads | 42,274 / 3,268 | 25,224 / 1,914 | 269 / 23 | 342,643 / 2,975 |
| Reused / parsed typed contents | 3,252 / 3,254 | 1,898 / 1,900 | 20 / 20 | 158,932 / 2,565 |
| Shapes parsed on contents misses | 598,228 | 159,781 | 7,550 | 679,887 |

- **Serialization avoided.** [Whole-part tree equality](../crates/vsdx/src/write.rs#L450)
  can preserve a buffer before serialization. The writer has still assembled a candidate
  tree and compared it. For each of 3,252 old-page preservation checks on shapes-377,
  serializing the old tree confirmed canonical bytes. The serializers produced
  **2.16 GB** in aggregate, including checks on old trees, for **1.22 GB** of logical
  uncompressed part output over the run. These volumes count repeated bytes across publications.
- **Allocation reused after work.** The final [byte comparison](../crates/vsdx/src/write.rs#L578)
  can recognize an independently produced equal buffer, replace it by the old one
  and carry its memo. That saves retention or later work. It does not undo the
  construction cost. Counts above overlap at different phases.
- **Parsing avoided.** On SAN the reader used 342,643 cached node charges out of
  345,618 charged parts. It also reparsed 679,887 shapes across typed misses. A
  single changed page can dominate while many small master parts hit. XML hits
  count lookup requests, including any repeats within an import.

| Measured work | shapes-377 | ports-1900 | large-edit | san-large |
| --- | ---: | ---: | ---: | ---: |
| Glue exclusions / publications | 2,493 / 3,253 | 892 / 1,899 | 6 / 20 | 1,259 / 2,498 |
| Unchanged / all placements | 143,189 / 143,566 | 94,408 / 94,791 | 6,034 / 6,042 | 357,996 / 358,760 |
| Rerouter connector visits / route writes | 0 / 0 | 10,266 / 232 | 10 / 8 | 115,836 / 784 |
| Forced reroutes / obstacle candidates | 0 / 0 | 58 / 7,801 | 2 / 756 | 196 / 55,370 |
| Shape-vector detachments | 3,253 | 2,131 | 28 | 3,347 |
| Retention part visits | 11,484,929 | 7,291,873 | 26,721 | 136,525,040 |
| Palette cells / additions | 29,875,724 / 2 | 11,011,695 / 0 | 375,101 / 1 | 13,710,386 / 2 |

The exclusion proof itself visited 525,699 shape pairs on shapes-377. Full glue
preparation there still visited 143,566 shapes, despite zero connectors. Ports
and SAN respectively visited 10,266 and 115,836 connectors **again** in glue.
Reroute writes count selected paths. A connector can occur repeatedly, and
some endpoint adjustments bypass path writing. The obstacle counters cover two collection and bounds paths, excluding
segment tests. No bounds-cache hits were recorded at the observed lookup site
in these publishing commands. The placement equality counts include only unchanged
results after the old and new calculations.

Copy-on-write preserves untouched part allocations but the page shape vector can
still detach on every edit. A subsequent page reparse can replace it again. The
retention census repeatedly scans parts while deduplicating allocation charges.
Neither volume alone is a timing argument. For example, SAN's 136.5 million part
visits came with only 0.51% of probe time in measured accounting.

## What transfers from Diagram Mac?

I inspected [Diagram Mac at 18f1bb7](https://github.com/bmurdock/diagram-mac/tree/18f1bb72b8d057f3b64bde6cca1054c9f058a6d0).
Its [preparation script](https://github.com/bmurdock/diagram-mac/blob/18f1bb72b8d057f3b64bde6cca1054c9f058a6d0/Scripts/prepare-engine.sh#L6)
archives fork [c759c91](https://github.com/bmurdock/bjm-MisterDiagram/commit/c759c91cb11432265331fcfe102ae0f5e6bd8789)
and applies the [patches below](https://github.com/bmurdock/diagram-mac/tree/18f1bb72b8d057f3b64bde6cca1054c9f058a6d0/EnginePatches)
in filename order. This is a different engine even before the overlays. For example,
the pin includes [source sibling indexes](https://github.com/bmurdock/bjm-MisterDiagram/commit/b10c27a4222b5580484c6adc93db6a87cdea100b)
and [palette changes](https://github.com/bmurdock/bjm-MisterDiagram/commit/31c69989f38997851b94e561a3838aa34af3a257).
Neither checkout was switched. I did not run the preparation script, build the app,
apply an overlay, or infer speedups from the patch descriptions.

| Patch | Upstream already does | Incremental contribution, workload fit and compatibility constraints |
| --- | --- | --- |
| [20 verified import][patch-20] | Admits shared written parts and can reuse an owner-bound XML, node charge and typed contents memo. | Reuses evidence on opening a separately supplied ZIP after checking owner and bytes. Also shortens attribute handling in the reader. Reopening matters to the nine CLI reopens. Changed page XML still needs safe duplicate, namespace, normalization and node checks. |
| [21 shared inheritance][patch-21] | Shares references, caches resolution and resolves effective maps within one evaluator. | Keeps a recent sorted style table separate from disjoint local keys. Overlap forces materialization. Also moves local names and changes indexing. Preserve masks, cycles, errors, row order and expanded logical charges. See the checkpoint tests below. |
| [22 cell evaluation][patch-22] | Has a value cache keyed by scope and name, an active stack and per-evaluation graph. | Changes lookups and reuses up to 128 short parsed expressions per evaluator. Repeated local geometry is a target. Only syntax can be independent of origin, hosts and arguments. Keep work charges, tombstones, cycles, actions, dynamic references and assignment behavior. |
| [23 preview fragments][patch-23] | Strict publication has no comparable scene-fragment step. | Reuses bounded static preview leaves across packages, with external input checks, 4,096 shapes and 64 MiB scene caps. No such scene is rendered in these workloads. Geometry or text equality alone is insufficient. |
| [24 VSDX serialization][patch-24] | Preserves source elements, extensions and equal parts. Creates fresh trees and instance sheets. | Borrows eligible sheets, reduces child and attribute copies, restricts source comparisons and accelerates escaping and namespace handling. Broadly relevant even when formulas are fresh. Preserve exact UTF-8, attribute errors, scope of bindings, opaque children and byte caps. |
| [25 connector preparation][patch-25] | Excludes proven unrelated edits, indexes old and current Connects in glue preparation and limits route writes. | Skips unchanged bounded top-level placements with proven effective transform inputs, extends endpoint indexing into rerouting and narrows repeated checks. Groups, indirect formulas, unsafe bounds, changed ObjType or context can force fallback. Unchanged placement is only a screen. |
| [26 inherited previews][patch-26] | Ordinary evaluation handles master inheritance. | Extends 23 to verified simple masters with a bounded read-only expression analysis. Recompute dependent connection sites. No direct strict-path saving. |
| [32 repeated shape sheets][patch-32] | Registers local names and rebuilds effective maps per evaluator. | Reuses a small ordered layout and binds each shape's own values. Targets regular geometry with 4–256 names, up to 32 Geometry sections and 128 rows each. Check unique canonical keys, deleted rows, exact structure and style collisions. Extra Shape Data sections narrow coverage. |
| [37 original source sheets][patch-37] | Retains imported contents but `SourceState::new` reparses old sheets for comparison. | Uses original typed shapes when the reader proves identical owner, bytes and DOM and no repairs, following the original sibling order. Leaves other sheets and uncertain matches on the parser. Also trims XML copies. Keep source and candidate separate even on a moved or deleted shape. |
| [39 compact dependency edges][patch-39] | Stores ordered sets in both directions and rolls back snapshot edges. | Inline empty and singleton lists reduce allocations. Preserve deduplication, ordering, removals, byte accounting and incomplete-graph behavior. Still rebuilds the graph. |
| [61 skip unaffected local caches][patch-61] | Evaluates before deciding to keep a cache. | Builds on 37. Requires matching typed source, context, style, text, colors and fonts plus a proven read-only sheet. Only bounded local numeric transforms and prescribed Geometry formulas qualify. Reject units, errors, triggers, indirect providers, assignments and ambiguous graphs. Keep logical charges and the saved-error scan fallback. |
| [62 unchanged master placements][patch-62] | Resolves instance caches and compares placement inputs. | Extends 25 and 61 to a verified numeric master with only two explicit numeric position overrides on a top-level instance. Verify the same unmodified provider and scope. Scaled, grouped, shadowed or indirectly dependent placements need ordinary handling. |
| [64 positioned inherited cells][patch-64] | Per-scope effective entries can have common providers. | Extends seed sharing from 21/32. Keep the two explicit positions local and share non-position providers for the same master and styles. Do not mask Inh, ambiguous or units-only overrides. This is an index optimization even when the shape moved. |

[patch-20]: https://github.com/bmurdock/diagram-mac/blob/18f1bb72b8d057f3b64bde6cca1054c9f058a6d0/EnginePatches/20-verified-import.patch
[patch-21]: https://github.com/bmurdock/diagram-mac/blob/18f1bb72b8d057f3b64bde6cca1054c9f058a6d0/EnginePatches/21-shared-inheritance.patch
[patch-22]: https://github.com/bmurdock/diagram-mac/blob/18f1bb72b8d057f3b64bde6cca1054c9f058a6d0/EnginePatches/22-cell-evaluation.patch
[patch-23]: https://github.com/bmurdock/diagram-mac/blob/18f1bb72b8d057f3b64bde6cca1054c9f058a6d0/EnginePatches/23-preview-fragments.patch
[patch-24]: https://github.com/bmurdock/diagram-mac/blob/18f1bb72b8d057f3b64bde6cca1054c9f058a6d0/EnginePatches/24-vsdx-serialization.patch
[patch-25]: https://github.com/bmurdock/diagram-mac/blob/18f1bb72b8d057f3b64bde6cca1054c9f058a6d0/EnginePatches/25-connector-preparation.patch
[patch-26]: https://github.com/bmurdock/diagram-mac/blob/18f1bb72b8d057f3b64bde6cca1054c9f058a6d0/EnginePatches/26-inherited-previews.patch
[patch-32]: https://github.com/bmurdock/diagram-mac/blob/18f1bb72b8d057f3b64bde6cca1054c9f058a6d0/EnginePatches/32-repeated-shape-sheets.patch
[patch-37]: https://github.com/bmurdock/diagram-mac/blob/18f1bb72b8d057f3b64bde6cca1054c9f058a6d0/EnginePatches/37-original-source-sheets.patch
[patch-39]: https://github.com/bmurdock/diagram-mac/blob/18f1bb72b8d057f3b64bde6cca1054c9f058a6d0/EnginePatches/39-compact-dependency-edges.patch
[patch-61]: https://github.com/bmurdock/diagram-mac/blob/18f1bb72b8d057f3b64bde6cca1054c9f058a6d0/EnginePatches/61-skip-unaffected-local-caches.patch
[patch-62]: https://github.com/bmurdock/diagram-mac/blob/18f1bb72b8d057f3b64bde6cca1054c9f058a6d0/EnginePatches/62-reuse-unchanged-master-placements.patch
[patch-64]: https://github.com/bmurdock/diagram-mac/blob/18f1bb72b8d057f3b64bde6cca1054c9f058a6d0/EnginePatches/64-share-inherited-cells-between-positioned-shapes.patch

### How often did the relevant patterns occur?

The screens count patterns in publishing commands. **Actual patch hit rates
remain unmeasured.** Style origin counts effective entries across all builds. Selector
matches, layouts and adjacency lists refer to the writer. Source matches compare
the reader's old typed sheet with the old sheet parsed again, even when the edit
changed the current candidate.

| Workload | Style origin | Same selectors | Short parse repeats | Singleton lists | Layout repeats / candidates | Source matches / parsed | Plain unchanged |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| rectangles-25 | 80.3% | 92.3% | 86.4% | 97.2% | 300 / 325 | 324 / 324 | 300 |
| rectangles-50 | 83.3% | 96.1% | 92.1% | 98.1% | 1,225 / 1,275 | 1,274 / 1,274 | 1,225 |
| rectangles-100 | 85.6% | 98.0% | 95.7% | 98.8% | 4,950 / 5,050 | 5,049 / 5,049 | 4,950 |
| data-40 | 79.8% | 95.1% | 89.8% | 97.8% | 0 / 40 | 2,539 / 2,539 | 0 |
| shapes-377 | 79.2% | 99.5% | 98.6% | 99.6% | 0 / 1,508 | 601,102 / 601,102 | 0 |
| ports-1900 | 72.8% | 98.5% | 92.7% | 86.9% | 0 / 210 | 161,515 / 161,515 | 0 |
| large-edit | 79.5% | 99.6% | 99.1% | 99.6% | 0 / 0 | 7,570 / 7,570 | 0 |
| san-large | 70.0% | 51.6% | 91.1% | 78.9% | 57,897 / 68,123 | 999,590 / 999,724 | 7,764 |

- **21 and 32.** On shapes-377, 359.2 million of 453.6 million effective entries
  came from styles. Almost every adjacent page shape had the same master and style
  selectors. Yet no eligible simple ordered layout repeated there. The independent
  rectangles have much better coverage for 32. On SAN, 85.0 million entries
  came from other master scopes in addition to the style entries. Selector equality
  alone says nothing about local collisions or masking.
- **22 and 39.** The short parse screen remembers the first 128 distinct successful
  strings of at most 128 bytes per evaluator. The singleton denominator is nonempty
  forward adjacency lists at the end of the writer. Both patterns are common.
  Parsing alone was under 0.7% everywhere on the four large traces. Compact sets
  could help allocation and locality, with no measurement of that effect here.
- **37 and 61.** Of 601,102 eligible old shapes on shapes-377, 598,603 also had
  unchanged local sheets. Zero passed the more restrictive plain-transform and
  Geometry screen. Even on SAN only 7,764 passed. Source reuse has broad coverage,
  limited parse cost and a different proof from skipping a cache request.
- **25, 62 and 64.** Many placements compared equal after doing the work. Across
  all eight workloads, zero unchanged shapes passed the two-pin instance screen
  for 62, and zero repeated-master selector matches had the two local positions
  required by the separate 64 screen. The synthetic placement case is a positive
  control for the former. Do not extrapolate either zero to stencil-heavy editors.

[Counter definitions and exclusions](../tools/bench/publication/README.md#diagnostic-only-fields)
describe these approximations. The patch stack itself was never timed.

### Why the provider count overstates patch coverage

The earlier [style provider cache](https://github.com/bmurdock/diagram-mac/blob/18f1bb72b8d057f3b64bde6cca1054c9f058a6d0/EnginePatches/09-reuse-style-providers.patch)
and [group handling](https://github.com/bmurdock/diagram-mac/blob/18f1bb72b8d057f3b64bde6cca1054c9f058a6d0/EnginePatches/15-grouped-lookups.patch)
restrict the fast path used by 21. A plain candidate has no master involvement
and only Geometry sections, with no deletions for separate sharing. Patch 32
also considers matching master scopes with no local sections. A local key
that overlaps the inherited table normally forces a merge. Patch 64 handles
a particular pair of position overrides.

A separate [checkpoint observer](../tools/bench/publication/styles.py) reopened
the generated saves and inspected [the upstream map before local overrides](../crates/vsdx/src/evaluate/inherit.rs#L347).
It never asked for cell values. The screen allowed **any** earlier qualifying
shape with the same resolved master and three selectors, more permissive about
order than a one-entry cache. The two repeat columns count qualifying occurrences
after the first, then the subset with disjoint local keys. Overlap counts cover
all page shapes, including children. These are final-file snapshots.

| Saved drawing | Page shapes | Local keys overlapping inherited / inherited keys | Plain repeats / disjoint | Master repeats / disjoint | Repeated pin pairs |
| --- | ---: | ---: | ---: | ---: | ---: |
| rectangles-100 | 100 | 0 / 19,800 | 99 / 99 | 0 / 0 | 0 |
| data-40 | 40 | 0 / 7,920 | 0 / 0 | 0 / 0 | 0 |
| shapes-377 | 377 | 991 / 74,646 | 0 / 0 | 0 / 0 | 0 |
| ports-1900 | 163 | 1,277 / 35,116 | 0 / 0 | 0 / 0 | 0 |
| large-edit | 377 | 991 / 74,646 | 0 / 0 | 0 / 0 | 0 |
| san-large | 380 | 5,350 / 60,646 | 25 / 0 | 0 / 0 | 0 |
| Placement witness after two resizes | 9 | 18 / 1,982 | 0 / 0 | 7 / 0 | 6 |

Across [all ten shapes-377 checkpoints](../tools/bench/publication/results/checkpoints.csv)
at most one shape at a time passed the plain structural screen. The generator
[adds properties to each rectangle before starting another](../tools/bench/large.py#L95).
On the final page all 377 had overlapping local keys, even though there were only
991 overlaps against 74,646 inherited keys. Data-40 had no overlaps and was still
excluded by its Property sections. SAN had 25 repeated plain candidates and all
had collisions. Its 68 screened master instances had no repeated qualifying
provider tuple.

These observations materially lower the priority of a direct transfer.
They concern **keeping the two tables separate**. Copying an already resolved
provider set, moving names or improving lookup could still help. They also do
not exclude a transient opportunity before a save. All 35 matching replay
checkpoints gave the same per-shape observations. The controls above establish
that the screen can detect disjoint shapes and explicit pin pairs.

### Implications for a persistent evaluator

[Incremental Computation with Names](https://arxiv.org/abs/1503.07792) motivates stable
identities and comparison to fresh evaluation. A page and shape ID alone can refer to
a replacement. A retained key would need document lineage and occurrence identity,
including undo branches, owner remapping and deletion. [Rust's incremental model](https://rustc-dev-guide.rust-lang.org/queries/incremental-compilation.html)
and its [dependency-order discussion](https://rustc-dev-guide.rust-lang.org/queries/incremental-compilation-in-detail.html)
suggest checking the previous inputs in evaluation order and replacing the trace when a
branch changes. The observed edges here are **sets**. They omit branch order and may
lose a now-missing target. Diagram Mac's
[patch 65](https://github.com/bmurdock/diagram-mac/blob/18f1bb72b8d057f3b64bde6cca1054c9f058a6d0/EnginePatches/65-refresh-deleted-shape-dependencies.patch)
adds writer knowledge of removed providers and aliases.

[Excel's recalculation description](https://learn.microsoft.com/en-us/office/client-developer/excel/excel-recalculation)
illustrates dirty propagation. [Build Systems à la Carte](https://www.microsoft.com/en-us/research/publication/build-systems-la-carte/)
separates scheduling from deciding when to rebuild. Here a previous trace might schedule
rechecks, yet still lack evidence for provider changes, absent names, changed host
behavior, resource exhaustion, context-dependent cycles or serialization side effects.
The pure derived queries used by [Salsa](https://github.com/salsa-rs/salsa) need explicit
inputs and a definition of output equivalence for each consumer. Neither replacing
the executor nor retaining a reverse map defines that contract.

## What survived the comparison?

[Verification records](../tools/bench/publication/results/verification.json) cover
40 workload comparisons. All **60 package comparisons** passed, including every
CLI checkpoint. That counts 58 distinct save pairs plus the two final shapes-377
files also retained as chunk ten. The [unchanged comparator](../tools/bench/compare.py)
checks part names and uncompressed bytes. It masks only fresh master UniqueID
and BaseID, core creation/modification times and the custom TimeEdited save
property. Eight comparisons between unmodified small repeats also passed.

- All **5,040 non-save CLI command replies** matched exactly across the timed and
  diagnostic comparisons. The save warnings and other save fields matched.
  Each of the 22 CLI saves reported one fewer byte in the observed build.
  The difference was entirely in the compressed size of `docProps/custom.xml`.
  Both lengths matched their own files. Compressed lengths also varied between
  unmodified runs. Package equivalence does not mean identical ZIPs or identical
  reported lengths.
- Single-session runs matched command identities and indexes, slice boundaries,
  command counts and final root counts. The standard harness discards command
  return values. The separate witness exercises individual replies and failures.
  Only its explicit saves and each benchmark's actual save points were compared.
- The probe and diagnostic replay agreed on nested commands and every ordinary
  non-clock counter per call, including all seven timed repeats of each small case.
  Every successful publication had one attempt, one writer build and one ZIP
  admission. The reducer checked all four typed comparisons and reconciled
  accounting by caller and by executing command.

### Small experiments where the distinction matters

The [witness log](../tools/bench/publication/results/witness.json) covers 116 top-level
calls including 29 cell reads, three failures and eight saves, plus four direct
observations. Both builds returned the same non-save replies and failures. All eight
saved packages passed the part comparator. The log gives the reference observations
with diagnostic fields from the matching probe. The extra reads are intentional and
confined to this example.

| Experiment | Observed in the reference and matched by the probe | Consequence |
| --- | --- | --- |
| Conditional chain with five consumers | `User.Choice` picks shape 2 or 3 according to shape 1. Switching the condition left the choice, next cell and a consumer at 2, 4 and 5, cached and evaluated. The probe's direct target IDs changed from {1, 2} to {1, 3}. | A cutoff at the unchanged result still has to replace dependencies. |
| Inactive and active inputs | Editing the old input modified only that shape. Editing the active one changed **eight shapes and eleven stored cells**. Seven changed shapes were outside the direct edit. The read sequence became 4, 8 and 9. | Local command syntax gives no bound of one on the update. A chain can fan out. |
| Equal formula rewrite | Replacing the conditional by `Sheet.3!Width+0` left 4, 8 and 9 intact. One formula changed, with only shape 3 remaining as a dependency. | Formula text and input identity are observable independently of the number. |
| Color conversion | Setting `RGB(12,34,56)` produced a cached `#0c2238`, no formula, evaluated palette index 26 and an increase from two to three palette records. | A model that simply retains the requested formula disagrees on the next read. |
| Deletion and ID reuse | `IFERROR(Sheet.10!Width,99)` started with cached/evaluated 2/2. Deleting shape 10 gave **2/99**. Its replacement got ID 10 and gave 1/1. | The cached and computed answers can diverge on this baseline. Automatically refreshing the old 2 would change observable behavior. Whether to correct that separately is a compatibility decision. |
| Fixed connector | With `ConFixedCode=2` and `LocPinX=Width*0.5+Sheet.1!PinX-1.75`, the target pin went 1.75 → 2.75 → 1.75. Effective `Geometry1.X1` went 0 → 1 → 0. Its local cell went **absent → literal 1 → literal 0**. | The provider went from master to local and stayed local. The [documented history effect](gaps.md?plain=1#L1044) rules out assuming a final route is interchangeable with the two intermediate ones. |
| Eight placements | On the last drop, seven old placements passed the unchanged position-pair screen. Resizing instance 3 added eight local cells. Resizing back removed six and edited two. Width remained local on the return. | Equal dimensions do not restore the original inheritance representation. |
| Batch and history | The failing batch completed one internal publication before the second command failed. The successful two-publication batch gave 6, 12 and 13, undo restored 4, 8 and 9, redo recovered 6, 12 and 13. | Candidate state and any new reuse evidence must commit or roll back together. |
| Failures and warnings | A nonexistent move, the failed batch and a glued endpoint changed to `Height/0` all preserved document, selection, journal commands/parameters and unsaved status. The endpoint triggered a predecessor scan, returned `#DIV/0!` and kept cached/evaluated 0.5. A separate stored 42 with `1/0` yielded one fallback warning on save. | Refusal, error order and warning recovery belong to the contract. Both before/after rollback save pairs passed the comparator. |

### Repository checks

- **CI stopped at Clippy.** On Rust 1.95 the initial upstream checkout and the
  research branch both passed formatting, then failed `cargo xtask ci` at the
  same three warnings promoted to errors. Two `collapsible_match` diagnostics
  affect [dump.rs at 507](../crates/vsdx/src/dump.rs#L507) and
  [537](../crates/vsdx/src/dump.rs#L537). One `nonminimal_bool` affects
  [evaluate.rs at 1923](../crates/vsdx/src/evaluate.rs#L1923). Both files and the
  gate are unchanged. The remaining checks ran separately.
- **Workspace.** With `CRAFT_FONTS_DIR` empty and `MISTERDIAGRAM_REQUIRE_PYTHON=1`,
  `cargo test --workspace --locked` reported **1,225 passed, zero failed and
  three ignored**. This counts each top-level suite once, excluding one nested
  child test summary. Ignored tests cover the explicit rendering measurement,
  private inheritance audit and recalculation microbenchmark. Some corpus tests
  return success after skipping when the fixtures are absent.
- **Focused probe tests.** [419 passed, one ignored](../tools/bench/publication/README.md#separate-checks)
  across engine, VSDX, route, model and the authoring harness. These included
  stored errors, import reuse, history, routing capacity warnings, composition,
  batch references and rejected edits. The macOS stencil check initially could
  not read `kern.clockrate` in the sandbox. With timing access, six dense stencil
  sources peaked at 36,405,248 bytes on the reference source and 36,077,568 on
  the probe, both under the unchanged 130 MiB limit.
- **Other checks.** All eight Python generator, comparator and harness tests
  passed. The probe's 29 generated files matched a fresh instrumentation pass.
  The manifests, lock and existing harness stayed unchanged. The asset gate
  covered 24 files, layer checks covered 17 crates and all 14 WebAssembly checks
  passed. Regenerating the 482-entry source inventory in the disposable
  reference gave the exact tracked file. The separate render test reported a
  private-corpus skip.

### Limits of the evidence

The unmodified source is the behavioral reference for this question. The deletion
case shows why agreement with it does not establish compatibility with another
application. The private corpus was unavailable. There is **no measured Visio
parity result** and no change to the project's acceptance status.

These are generated, mostly successful command sequences on one machine.
The expensive cases have one run each per configuration. The detailed replay
adds model walks, temporary maps and XML comparisons. Its elapsed time and memory
are excluded from cost estimates. Instrumented clocks measure wall time in one
synchronous thread. They include the timer's own overhead, allocation and
descheduling. The observer counts logical visits and selected detachments.
It does not measure allocator traffic, CPU cycles, every spatial predicate,
every parser substep or the bytes a short-circuit comparison actually read.

The observations cover typed shape, sheet, relationship and palette changes,
matched XML elements and net part bytes. Unmatched numeric answers, unknown
extensions outside the observed subtrees, duplicate-address cases and ordering
within a discovered dependency set limit what can be concluded about reuse.
A complete trace at this workload size says little about a document near a
resource cap. The witness compares representative intermediate behavior. It
does not certify every possible interaction, including a rejected external
write, a partially filled history under memory pressure or a graph overflow.

## What might be avoidable?

Strictness requires a decision at each boundary. For instance, a property type
must resolve correctly before accepting its value. The current handler builds
three global indexes to make that decision on one immutable input. Sharing one
index has a specific invariant to check. In contrast, keeping an inherited cache
across edits needs evidence about *other* scopes and about missing inputs.
The 547.66 s spent confirming unchanged caches on SAN prices the current checks.
It does not tell us what a sufficient replacement proof would cost.

An edit also has to accept or reject a package under the same limits and leave
the same state available to the next command. A reusable proof of unmodified
bytes, node counts and ownership could satisfy some of those obligations.
History-dependent overrides and normalization still have to be established at
the edit boundary, even if materializing their XML can wait.

The arithmetic below is conditional on the measured decomposition. For one region
taking `s` seconds in a probe process of `T` seconds, its share is `f = s / T`.
Removing the entire measured interval for free with every other cost fixed yields
**`1 / (1 − f)`**. Halving it yields `1 / (1 − f/2)`. Affected-call counts alone
cannot supply `f`. The [individual ceilings](../tools/bench/publication/results/ceilings.csv)
record numerators, denominators and exact clock names. Only work inside successful
dirty publications is removed. Saves, launch, orchestration and output stay in the
denominator.

These calculations model the sensitivity of the probe timings. Actual speedups
and limits on a redesign remain unknown. A real change can shift work into lookups, fallbacks,
validation, retained memory or a later cache miss. It may also avoid work elsewhere.
For example, the same evaluator can be charged to glue, indexing and inheritance,
and the same formula to a negative cache decision and graph discovery. Never add
these rows together.

Each entry gives **measured share / zero-cost ceiling**. A dash means no measured
work in that region. The first row uses the `shape.data.set` self totals. The two
last rows exclude explicit reroutes from the publication span, while the exclusive
placement and obstacle measurements cover those operations wherever they ran.

| Region | shapes-377 | ports-1900 | large-edit | san-large |
| --- | ---: | ---: | ---: | ---: |
| Two extra assignment indexes | 10.9% / 1.12× | 6.4% / 1.07× | — | 4.0% / 1.04× |
| All index construction | 67.6% / 3.09× | 58.0% / 2.38× | 77.0% / 4.35× | 30.6% / 1.44× |
| Inheritance inside index | 64.0% / 2.78× | 53.3% / 2.14× | 72.9% / 3.69× | 28.2% / 1.39× |
| Formula parse | 0.25% / 1.0025× | 0.31% / 1.0031× | 0.15% / 1.0015× | 0.67% / 1.0068× |
| Edge recording and closure | 1.0% / 1.01× | 2.2% / 1.02× | 0.64% / 1.0064× | 7.9% / 1.09× |
| All evaluation and graph | 5.2% / 1.05× | 13.0% / 1.15× | 3.7% / 1.04× | 37.0% / 1.59× |
| Negative writer checks incl. evaluation | 4.7% / 1.05× | 10.6% / 1.12× | 2.5% / 1.03× | 31.6% / 1.46× |
| Shape source reparse | 0.55% / 1.0056× | 0.36% / 1.0036× | 0.31% / 1.0031× | 0.21% / 1.0021× |
| Full source comparison | 3.4% / 1.04× | 2.4% / 1.02× | 1.8% / 1.02× | 1.2% / 1.01× |
| Shape vector detach | 0.29% / 1.0029× | 0.25% / 1.0025× | 0.22% / 1.0022× | 0.13% / 1.0013× |
| Palette | 0.02% / 1.0002× | 0.01% / 1.0001× | 0.02% / 1.0002× | 0.01% / 1.0001× |
| XML assembly residual | 5.8% / 1.06× | 4.0% / 1.04× | 3.0% / 1.03× | 2.4% / 1.02× |
| Tree serialization incl. preflight | 3.8% / 1.04× | 2.3% / 1.02× | 2.1% / 1.02× | 1.1% / 1.01× |
| Validation subset | 1.0% / 1.01× | 0.67% / 1.0068× | 0.57% / 1.0057× | 0.39% / 1.0039× |
| Entire reimport | 5.7% / 1.06× | 3.5% / 1.04× | 3.2% / 1.03× | 1.8% / 1.02× |
| Byte production, comparison and XML reread subset | 9.0% / 1.10× | 5.4% / 1.06× | 4.9% / 1.05× | 2.7% / 1.03× |
| Write and reimport | 48.6% / 1.95× | 36.1% / 1.56× | 26.3% / 1.36× | 46.6% / 1.87× |
| Publication glue and routing | 14.2% / 1.17× | 33.5% / 1.50× | 37.8% / 1.61× | 33.1% / 1.49× |
| Placement and obstacle residuals | 0.58% / 1.0059× | 0.64% / 1.0064× | 1.1% / 1.01× | 0.74% / 1.0075× |

The validation subset is model validation, ZIP admission, XML preflight and import
node charging. Many additional checks are embedded in other operations. The entire
writer includes source comparison, validation, index construction and evaluation.
The narrower byte and reread subset groups packaging, comparison, serialization,
preflight, preservation, reader XML parsing and node charging. It excludes XML
assembly and typed reconstruction. Proofs of package admission and capacity can
still be required even if some bytes are deferred. Dropping the whole writer and
reimport is an intentionally unattainable upper envelope for deferral alone.

**A useful stress test of the hypothesis.** Set all exclusive index, inheritance,
evaluation and graph clocks to zero together. The remaining time is **225.61 s**
for shapes-377 and **560.93 s** for SAN, well above the historical 60 s and 180 s
targets. Conversely, making the entire write and reimport free leaves 426.56 s and
925.43 s respectively. Neither alone covers the gap under this model. Nothing here
establishes a nonzero lower bound on the time inherent in the semantics.

**Illustrative engineering scenarios.** The two later same-document builds in
`shape.data.set` cost 90.56 s on shapes, 33.30 s on ports and 69.65 s on SAN.
Recovering half of just those clocks after bookkeeping would give 1.058×, 1.033×
and 1.021×. A separate strategy that trimmed inheritance construction by a quarter
would give 1.19×, 1.15× and 1.08×. These illustrative recovery fractions are
assumptions. The first targets repeated construction directly. The second still
has to demonstrate that provider sharing removes enough work. Both touch the same
clock intervals.

### Order of attack

This ranking weighs likely benefit against effort and correctness risk. Evidence
rates confidence in the **opportunity**. No speedup has been tested. “Scaling”
means a chance to avoid a growing pass in that subsystem. A whole-document pass
elsewhere can preserve quadratic total authoring cost.

| Rank and intervention | Benefit | Effort | Risk | Evidence | Scaling and remaining proof |
| --- | --- | --- | --- | --- | --- |
| 1. Share immutable lookup work within a Shape Data assignment | Medium, narrow | Low | Low–medium | High | Constant factor. One revision, three builds. Preserve ordered failures and prove the first lookups leave later evaluation unaffected. |
| 2. Reduce inheritance construction with an override-aware index | High potential | Medium–high | Medium–high | High cost, uncertain reuse | Primarily constant factor if all scopes are still indexed. Measure construction and destruction separately. Preserve logical admission, order, masking, conflicts and origin. |
| 3. Skip provably unaffected local and inherited writer requests | High potential on SAN | Medium–high | High | High cost, uncertain eligibility | A per-scope proof can save evaluations, yet a whole-sheet scan still scales with size. Start with the safety rules of 61/62 and measure misses. Complex connectors need stronger evidence. |
| 4. Localize routing, placement and spatial queries | Medium, workload specific | Medium–high | High | Medium | Candidate filtering can change scaling. Keep validation, endpoint triggers, obstacle caps, crossings, lane neighbors and forced routes equivalent. The broad glue number includes indexes. |
| 5. Retain dependency evidence across revisions | Enabler, small direct saving | High | High | High reconstruction, low transfer confidence | Reusing an edge map alone saves little. Stable identities, missing inputs, execution order and rollback are prerequisites for work proportional to change. |
| 6. Recalculate a dependency closure incrementally | Medium–high on SAN | High | High | Medium | Potential scaling change if the closure is small. Distinct hosts, overlays, argument frames, positive and negative name resolution, limits and errors need conservative fallback. |
| 7. Cut off propagation when the relevant result is equivalent | Conditional | Medium after 5–6 | High | Strong counterexamples | Can shrink downstream work. Preserve the new dependencies and compare the right projection for each reader, writer and router. A number alone is insufficient. |
| 8. Reuse normalized cell records | Medium potential | Medium–high | High | Medium | Constant factor without selective invalidation. Include spelling, F/V/U/E, providers, metadata, palette, warnings and source context. |
| 9. Reuse serialized fragments or persistent XML | Medium potential | High | High | Medium | Could avoid rebuilding clean subtrees. Whole-part comparison, preflight or encoding can keep a linear floor. Maintain byte order, namespace bindings, opaque spans and validation summaries. |
| 10. Reuse reader-proven source sheets, from 37 | Small alone | Low–medium | Medium | High | Saves a parse, keeps indexing and comparison. Preserve occurrence order, ownership and repair fallback. A useful companion to a broader source change. |
| 11. Transfer the narrow disjoint sharing paths of 21, 32 and 64 | Low for the four large cases | Medium–high | Medium–high | Strong negative checkpoint evidence | Constant factor. Positive controls justify a separate test on plain and repeated instances. Other indexing changes in these patches remain unpriced. |
| 12. Share individual shapes across document revisions | Small direct CPU, possible memory benefit | High | Medium–high | High detach cost confidence, low downstream confidence | Can reduce copying on a concentrated edit. Requires persistent identity through reimport to help indexing. Sharing affects retention, undo eviction and admissibility. |
| 13. Incremental validation | Small isolated, enabling | High | Very high | Partial | Composable size, node and identity proofs could avoid scans. Preserve aggregate limits, changed relationships, cross-part invariants and first errors. |
| 14. Defer package materialization | Uncertain, broad | Very high | Very high | Low feasibility | Could remove repeated encoding and import. Needs the exact post-import model, source, next-command errors, cache, history and resource behavior eagerly available. Ordinary edits already avoid full ZIP emission. |
| 15. Maintain palette counts incrementally | Very small here | Low–medium | Medium | High | Could remove one full scan. Still enforce logical counts, canonical colors, index order and error limits. It would barely move elapsed time. |

## Recommendation for Experiment 2

**Start in the existing engine, inside one immutable revision.** Use one lookup
evaluator for the three reads before an ordinary `shape.data.set` mutation.
It is a narrow intervention with a measurable cost and no need for cross-revision
identity. Share the construction work only where compatible. Keep scope selection,
parameter and address errors in order, including list format updates.
[Resolved cell lookup](../crates/vsdx/src/evaluate.rs#L813) consults baseline
and default caches, so check the subsequent type result, work charges and error
behavior even in this small change. Drop all borrows before mutation. Preserve
every strict leaf, route, write, reimport, reply, warning and undo boundary.

1. Compare against this exact reference with warm alternation on data-40 and
   rectangles as a negative control. The two builds account for 0.673 s of the
   4.688 s data-40 probe (14.3%). Even half that saving would exceed the largest
   observed paired difference there (2.46%). Use uninstrumented builds for speed.
   Use the probe separately to verify three handler builds become one on the
   ordinary assignment path and confirm no new indexing work has moved elsewhere.
2. Exercise typed, list, inherited and invalid property cases, missing shapes,
   budget boundaries, rollback and the witnesses above. Compare intermediate
   cached/evaluated reads, selection, history, warnings, errors, saved lengths
   against actual files and package parts under the original masks. Treat any
   new discrepancy as a reason to investigate, including an apparent bug fix.
3. Run the large cases serially with the same final saves and reopens. Look for
   less time specifically in assignment-heavy slices, record peak memory, and
   compare growth and wall time to the noise in the paired controls. No change
   in the number of strict publications is expected.

**Then investigate why the provider table is expensive.** Count the cost of
installing common keys, copying names, checking overrides, charging budgets
and dropping maps separately. A candidate design would retain immutable ordered
style entries with explicit per-shape overrides, including the Property sections
and overlapping local formatting seen here. Test it against the unmodified
resolver with equivalent logical charges, masks, ordered failures and provider
identity. Compare plain rectangles and styled shapes separately. Use 21, 32 and
64 as references for narrow cases. Their existing sharing rules alone have
little demonstrated coverage on the large drawings.

**Keep cross-revision evaluation exploratory.** For SAN, first run a shadow
invalidation experiment. Predict which inherited writer requests would be reusable
from the previous trace while still computing every answer the normal way. Compare
the prediction against provider, dependency, error, exact serialized cache and
package changes, price the proof and count fallbacks. Include the deletion,
conditional and history examples. A prediction sampled only on final numeric
answers is too weak.

The largest open question is whether a bounded proof can cheaply preserve **both**
what later commands read and what the next strict publication would accept or
reject, without redoing the global work. Until that is demonstrated, defer a
generalized query framework and any change to when packages become observable.
Persistent document or XML structures merit a separate trial only if the cost
of maintaining those proofs or materializing changed parts becomes the limiting
factor. No production optimization was implemented in this experiment.
