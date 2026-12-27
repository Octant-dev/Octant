# Documentation Standard

Every Rust source file opens with a header that states its purpose, the items
it exposes, and what it depends on. A reader can tell where they are in the
code without reading it first.

## Rustdoc

Octant uses rustdoc, which ships with the toolchain.

```bash
cargo docs --open    # all crates, private items included, diagrams rendered
```

The header follows the fixed file headers common in embedded C codebases,
where every file opens with the same block. The purpose is that any file can be
understood on its own, without searching the codebase. Here it is written as a module comment (`//!`),
so the same text is both the top of the file and the top of the module's HTML
page.

| Embedded C header | Octant header |
|---|---|
| Component, file, author | Metadata table under the title |
| Description (`@brief`) | Paragraph under the title |
| Function prototypes (`@ingroup`) | `## Interface` |
| CALLS / CALLED BY | `## Dependencies` (Uses / Used by) |
| Release history | Git history (`git log --follow <file>`) |
| Copyright block | `## Copyright` |
| `@param`, `@return`, `@note` | Rustdoc on each item: prose, `# Errors`, `# Panics`, `# Examples` |

## Navigation

Rustdoc's sidebar shows only the current page, so every page also gets a
**Files** tree at the top of the sidebar: every module of both crates, nested as
the source is, with a filter box. Each row links to the module's page, and
`src` links to its source. The page you are on is highlighted and its folders
are open.

[`rustdoc/navigation.html`](rustdoc/navigation.html) holds the script and the
list of modules. The list is generated from the source files by
`app/tests/docs_navigation.rs`, and the test fails when it is out of date.
After adding, moving or retitling a file, rewrite it with:

```bash
UPDATE_DOCS_NAVIGATION=true cargo test -p octant --test docs_navigation
```

Both files are passed to rustdoc with `--html-in-header` (see
`.cargo/config.toml`). A command that sets `RUSTDOCFLAGS` replaces that setting,
so it must repeat both flags, as the documentation step in
[`ci.yml`](../.github/workflows/ci.yml) does.

Cargo does not watch those two files. After editing the script or styles,
run `cargo clean --doc` before `cargo docs`, or the pages keep the old copy.
Changing a source file rebuilds the pages without this step.

## File header

Sections appear in this order. `app/tests/source_headers.rs` fails the build
when a section is missing or when the **File** cell does not match the file's
path. It reads every `.rs` file under `app/src`, `app/tests`, `origin/src`,
`origin/benches` and `fuzz/fuzz_targets`.

```rust
//! # <Title>
//!
//! <One or two sentences on what the file is for.>
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `<path from the repository root>` | <component> | <author> | <YYYY-MM-DD> |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`Item`] | struct | <one line> |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`crate::other`] (<why>) |
//! | Used by | [`crate::caller`] (<why>) |
//!
//! ## <Design notes and diagrams: optional, any number>
//!
//! ## Copyright
//!
//! Copyright (c) <year> <holder>.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.
```

## Rules

- **Interface** lists what other files may use: `pub`, `pub(crate)` and
  `pub(super)` items. Private helpers are documented on the item.
- **Dependencies** list project modules and third-party crates, not `std`.
  Use links (`` [`crate::…`] ``) wherever possible. The
  `broken_intra_doc_links` lint is denied, so a reference to a renamed or
  removed item fails `cargo docs`.
- **Used by** goes stale most easily. Update it in the same change that adds or
  removes a caller.
- **No revision history in the header.** Git records who changed what and
  when; a hand-kept copy drifts from it. The header test rejects the section.
- **The crate root maps its modules.** The header of `lib.rs` links every
  module of the crate, nested as the modules are, with one line each, so a
  reader can see the structure from one page. `app/tests/source_headers.rs`
  fails when a module is missing. A module that is private to its parent
  cannot be linked from the root, so declare modules `pub(crate)`.
- **Every item is documented**, private ones included. Clippy's
  `missing_docs_in_private_items` lint enforces this.
- **Diagrams** use Mermaid in a ` ```mermaid ` block and follow the
  [diagram rules](#diagram-rules). GitHub renders them, and
  [`rustdoc/mermaid.html`](rustdoc/mermaid.html) renders them in rustdoc.
- **Keep it short.** Say what the code does and why. Do not restate the code.

## Writing style

Applies to Markdown files and rustdoc.

- Write plain, specific sentences for a reader new to the project.
- State facts and decisions. Leave out praise, hedging and filler such as
  "powerful", "seamless", "robust" or "simply".
- Use sentence case for headings.
- Use a table for facts that share attributes and a list for steps or
  alternatives. Use prose for reasoning.
- Name things as the code does (`AppState`, `ChannelId`).
- Do not name other products.

## Diagram rules

Tangled arrows come from putting too much in one picture. A diagram answers
one question. If it needs more than about ten nodes, split it.

1. **One direction.** Use `TB` for layers and dependencies (callers on top) and
   `LR` for pipelines and flows. Do not mix them in one diagram.
2. **Direct edges only.** If A uses B and B uses C, do not also draw A to C.
   For a stack where each layer may use any layer below, draw the chain and say
   so in the text.
3. **No many-to-many edges.** `a & b --> c & d` draws four crossing edges. Give
   the group one node or route through a hub, so edges fan in or fan out but
   not both.
4. **Subgraphs.** Link to the subgraph (`app --> core`) when the whole group is
   the target. Set `direction TB` or `LR` inside every subgraph, or Mermaid may
   lay it out sideways. If any member of a subgraph is linked from outside, the
   subgraph's own `direction` is ignored, so keep inner and outer directions
   the same. To force layers to stack, draw upper layers as plain nodes (styled
   with `classDef`) and only the lowest group as a subgraph, because two linked
   subgraphs are often placed side by side.
5. **Declaration order.** Declare nodes before edges and write edges in reading
   order. Mermaid places nodes as it meets them, so a chain written left to
   right is drawn left to right.
6. **Edge labels.** Name what flows in one to three words (`VBAT`, `intents`,
   `range queries`) and put lists in the node text. A long label pushes
   neighbors apart. Use a dashed edge (`-.->`) for "reads" or "optional" and a
   solid edge for "calls". A node is a short title plus one detail line,
   separated by `<br/>` (not `\n`).
7. **Straight lines.** Rustdoc sets `curve: "linear"` globally
   ([`rustdoc/mermaid.html`](rustdoc/mermaid.html), Mermaid 11.12; 11.4 ignored
   the setting). Markdown files start with
   `%%{init: {"flowchart": {"curve": "linear"}}}%%` because GitHub does not
   apply that setting.
8. **Diagram type.** Use a flowchart for dependencies, `sequenceDiagram` for
   calls over time, `classDiagram` for types and ownership, and
   `stateDiagram-v2` for state machines.

## Components

| Component | Files |
|---|---|
| Core | `origin/src/**` |
| Entry | `app/src/main.rs`, `app/src/lib.rs`, `app/src/cli.rs`, `app/src/app.rs`, `app/src/app/**`, `app/src/app_icon.rs`, `app/src/files.rs`, `app/src/files/**`, `app/src/differences.rs`, `app/src/worker.rs`, `app/src/disk.rs`, `app/src/requests.rs`, `app/src/live.rs`, `app/src/live/**`, `app/src/devices.rs`, `app/src/devices/**`, `app/src/export.rs`, `app/src/recordings.rs`, `app/src/logging.rs`, `app/src/crash.rs`, `app/src/frame_time.rs` |
| Persistence | `app/src/workspace_file.rs`, `app/src/workspace_file/**`, `app/src/settings.rs`, `app/src/settings/**` |
| Shared | `app/src/numbers.rs`, `app/src/paths.rs` |
| State | `app/src/state/**` |
| Theme | `app/src/theme/**` |
| UI | `app/src/ui/mod.rs`, `app/src/ui/format.rs`, `app/src/ui/theme_transition.rs` |
| UI dock | `app/src/ui/dock/**` |
| UI regions | `app/src/ui/regions/**` |
| UI views | `app/src/ui/views/**` |
| UI widgets | `app/src/ui/widgets/**` |
| Tests | `app/src/tests/**`, `app/tests/**` |
| Benchmarks | `origin/benches/**` |
| Fuzz | `fuzz/fuzz_targets/**` |
