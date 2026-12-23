# License scope

This repository contains both MIT-licensed and proprietary material. There is no repository-wide MIT grant.

## MIT-licensed files

The [MIT License](LICENSES/MIT.txt) applies only to the versions of these four files that carry the MIT SPDX identifier.

| Component | File |
| --- | --- |
| Binary format and package composition | [spec/FORMAT.md](spec/FORMAT.md) |
| Core expression language and execution contract | [spec/LANGUAGE.md](spec/LANGUAGE.md) |
| ECMAScript reference runtime | [reference/runtime.mjs](reference/runtime.mjs) |
| Reference command-line interface | [reference/cli.mjs](reference/cli.mjs) |

When redistributing copies or substantial portions of these files, include the copyright and permission notices in [LICENSES/MIT.txt](LICENSES/MIT.txt). For example, to embed the runtime, copy `reference/runtime.mjs` and include that license text in your distribution.

## Reserved rights

**Asterion Executables E01–E09 remain proprietary.** This grant does not cover their source code, binaries, assets or associated Knowledge packages. It also excludes the production runtimes, architecture roadmap, tests, examples, fixtures and all other unlisted material. Reading, writing or running a package with the reference runtime grants no rights to the package itself.

For all other material owned by Azrazieliz, all rights are reserved unless separately licensed. Third-party material remains subject to its own terms. An import, link, file extension, directory name or shared repository does not extend the MIT grant.
