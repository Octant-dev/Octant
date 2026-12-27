# Octant's requirements

This folder specifies Octant **as built**, in the text format of [StrictDoc](https://github.com/strictdoc-project/strictdoc).
The `.sdoc` files read well in any editor. With StrictDoc installed, `strictdoc export requirements` checks every
field and link, and makes web pages to read and trace them.

It describes what the code does, from the whole application down to the source file. A requirement may be written as
`Draft` before its code; when that is built it becomes `Active`; when it is removed from the code it becomes
`Obsolete`.

Octant is a learning project, and these files are practice in writing requirements and tracing them to tests. They claim
conformance to no standard.

## Levels

| Type | Prefix | File | Says | Derives from |
|---|---|---|---|---|
| System requirements | `SYS-` | `sys.sdoc` | What Octant does for its user, as a whole | — |
| High-level requirements | `HLR-` | `hlr-<area>.sdoc` | What each part does: `core` (the `octant-origin` crate), `state` (the app's state and reducer), `files` (loading, saving, the workspace file), `ui` (regions, dock, plots, widgets, theme), `quality` (rules the whole code base keeps) | `SYS-` |
| Low-level requirements | `LLR-` | `llr-<part>.sdoc` | What one source file does, precisely enough to test; `COMPONENT` names the file | `HLR-` |

Every relation is a `Parent`, from the lower level to the higher: the item derives from it, or, with
the role `Refines`, says it more closely. Every `SYS-` and `HLR-` item has at least one item deriving from it. Each `LLR-` names its tests in `VERIFIED_BY`, or says `VERIFICATION: Inspection`
when it is checked by reading the code.

## Writing rules

Every statement follows these rules; a statement that breaks one is rewritten or split before it is merged. They follow
the common practice for software requirements (one requirement, one obligation, one way to show
it holds).

1. **Atomic.** Exactly one `shall` and one obligation. Two behaviours joined by "and" or "or" are two requirements. A
   list of values or fields of one property (the error messages of one refusal, the columns of one table) stays one
   requirement.
2. **Unambiguous.** A named subject (Octant, the core, the app state, the dock, the overlay plot, or a function or file
   at LLR level), concrete values (`28 pt`, `5 times the median sample interval`, `64 MiB`), and no undefined words such
   as "safe", "valid" (unless it names a standard: valid UTF-8, valid JSON), "appropriate", "everything", "sensible" or
   "fast".
3. **EARS patterns.** Ubiquitous: `The <subject> shall …`. Event: `When <trigger>, the <subject> shall …`. State:
   `While <state>, the <subject> shall …`. Unwanted behaviour: `If <condition>, then the <subject> shall …`.
4. **Verifiable.** Each statement reads as one test case, inspection, analysis or demonstration, named by
   `VERIFICATION`.
5. **No reasons in the statement.** Why it exists goes into `RATIONALE`; a known gap into `COMMENT`.
6. **At most 400 characters,** where one rule can be said in so few.
7. **No project history in items.** Dates, task numbers and review rounds belong in Git. A `COMMENT`
   states only a known gap of Octant as it is now; a rule hidden in a note is a requirement of its own.
8. **Capabilities at system level.** A `SYS-` item states one capability of Octant in terms of what it gives the user;
   the `HLR-` and `LLR-` items below it say how.

## Fields

| Field | Values | Meaning |
|---|---|---|
| `STATUS` | `Draft`, `Active`, `Obsolete` | `Active`: implemented and tested. `Draft`: agreed, not built. `Obsolete`: removed from the code; keep the item, never reuse the ID |
| `VERIFICATION` | `Test`, `Analysis`, `Inspection`, `Demonstration` | How the requirement is shown to hold |
| `PRIORITY` (`SYS-`) | `Must`, `Should`, `Could` | |
| `AREA` (`HLR-`) | `core`, `state`, `files`, `ui`, `quality` | The part of the code |
| `COMPONENT` (`LLR-`) | a repository path | The file that implements it |
| `SPEC` | for example `D2` | The architectural decisions (`docs/ARCHITECTURE.md`, section 4) it realises |

`octant.sgra` lists the fields in the order they are written in. `COMMENT` records a known gap; `RATIONALE` says why. Neither
is a requirement.

## Terms

| Term | Meaning |
|---|---|
| recording | one file of time-stamped samples, opened as one source |
| live source | a connection to a simulator or a UDP port whose samples are appended to its channels as they arrive; a source with no file |
| channel | one column of a recording: a time column and one value column, of one value type |
| numeric channel | a channel of float or integer values |
| on/off channel | a channel of boolean values |
| state channel | a channel whose values are named states |
| plot | a view of channels drawn over time in a panel |
| overlay plot | a plot drawing every channel in one area on one value axis |
| lanes plot | a plot drawing its channels as lanes: one per unit of numbers, one for on/off channels, one for state channels |
| linked plot | a plot that shows the shared visible time range |
| active view | the view the Selection panel edits; one at a time |
| pt | egui's logical point: one pixel at 100 % scale |

## Keeping it current

A change that adds or changes behaviour updates these files in the same commit: a new `LLR-` for each new rule of a
file, a new or changed `HLR-` when a part gains a capability, and a `SYS-` only when Octant does something new for its
user. A changed rule edits its item; a removed rule marks its item `Obsolete`. New IDs take the next free number; an ID
is never reused.
