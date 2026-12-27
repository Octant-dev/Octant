# Contributing to Octant

Octant is a personal learning project, maintained in spare time, so responses may take a while.
Corrections and explanations of a better approach are as welcome as code.

- **Bug reports:** open an issue with the steps, the expected and the actual result, the
  operating system, and a small file that reproduces it if possible. Issues are public:
  remove private data from the file first.
- **Proposals:** open an issue before writing a large change. Octant displays data from any
  vehicle, machine or test stand; simulating them is out of scope.
- **Pull requests:** small fixes can be submitted directly. Run `tools/gate.sh` first; on
  Linux, run the format, lint and test commands of the [README](README.md#development) instead,
  because the screenshot baselines are made on Windows.
- **Third-party work:** state the source and the license of any code, picture or model.
- **License:** contributions are licensed as Octant is, MIT OR Apache-2.0 (see the
  [README](README.md#license)).

Please keep discussions respectful and about the work.

## Git

1. **Branch from `develop`.** Name branches `<type>/<topic>` with a type from the table below (`add/…`, `fix/…`).
2. **Keep changes small.** One concern per pull request. A rework and a behavior change go in separate pull requests.
3. **Commit as `type(scope): imperative summary`**, for example `fix(origin): reject a backwards time column`. The
   scope is optional. Reference requirement IDs in the body when relevant. Types:

   | Type       | Use for                                                      |
   | ---------- | ------------------------------------------------------------ |
   | `add`      | A new capability that works end to end, with tests and docs  |
   | `mod`      | A behavior change to something that already exists           |
   | `fix`      | A defect corrected, with a test that shows it                |
   | `rework`   | Internal restructure, behavior unchanged                     |
   | `test`     | Tests only                                                   |
   | `docs`     | Documentation only                                           |
   | `spec`     | Requirements (`requirements/`) only                          |
   | `tool`     | Toolchain, dependencies, CI                                  |
   | `perf`     | Performance measurement and improvement                      |
   | `release`  | The commit a version tag points to                           |

4. **Pull requests are squash-merged** into `develop`, so its history reads as one commit per change.
5. **`main` receives versions only**, merged from `develop` and tagged `vMAJOR.MINOR.PATCH`, following semantic
   versioning.
