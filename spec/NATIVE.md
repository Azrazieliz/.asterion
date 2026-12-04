# Native runtime and host SDK, ABI 1

The v0.2 wire profile is shared by all four extensions. A host passes a selected local file to the native library. SQLite, inflate, hashing, expression evaluation, the Wasm interpreter, VP8 decoder, rasterizer and font ship with the application. Opening loads the main snapshot and selected object. Embedded Wasm requires a host grant and a separate execution action. The default file grant is read-only. Exact immutable pins scope dependencies. Inspecting an unknown object returns its verified typed value.

## Desktop, Nexus and Astra

The standalone desktop program accepts a package path. Native Android hosts embed the AAR built by `native/android/build.sh`, or build that artifact with the NDK and JDK. Supported ABI targets are arm64-v8a and x86_64, Android API 26 and later. The SDK manifest requests no device permissions. Nexus owns its file intents, library entries, URI permissions, selection and enrichment. Astra can embed the same view alongside specialist tools. Control jobs remain host-managed and optional. For a provider that exposes only sequential bytes, the host may stage a user-selected file in private storage. Range reads from an already local file use the indexed store.

```kotlin
val file = NativePackage(selectedLocalFile)
val view = PackageView(context, file)
val manifest = JSONObject(file.request("""{"method":"inspect"}"""))
// Remove the view, close it, then close the file at the end of its lifecycle.
```

The desktop C header is in `native/include/asterion.h`. Check `ast_abi_version()`. Every returned AstBuffer is owned by the caller and must be released once with its original data pointer and length. Status zero indicates success. A failure contains a UTF-8 diagnostic. Successful frames contain opaque row-major RGBA8 pixels. The caller must pass valid memory for each declared input span. Close a handle to release its session. Cancellation is safe from another thread. Requests on the same handle serialize. Code inside a package cannot open handles or grant permissions. Host-selected dependencies, an optional edit grant and the optional compute.wasm grant enter only at open.

## Machine and representation contracts

Calls take a JSON object with a method and named fields. Receipts carry execution configuration and revision pins. The native CLI accepts newline-delimited requests via `asterion-store rpc FILE [--edit] [--wasm] [DEPENDENCY...]`. Its output wraps each result in `ok` or `error`. C and JNI expose the underlying result directly.

| Method | Fields | Result |
|---|---|---|
| inspect, capabilities, viewState | none | Current snapshot, supported profiles and grants, or interaction state |
| object, select, embedded | id | Object, selected object, or verified embedded snapshot |
| root | none | Current host root |
| run | entry, inputs, optional seed | Execution receipt |
| proof | id | Checked derivation, verified integer sign claim, or explicit obligation |
| simulate, pose | address, tick | State history or weighted geometry |
| infer | id, conditioning, optional adapter | Validated dense f32 output |
| pcm | resource, start, frames | Up to 32,768 interleaved PCM16 frames |
| activate, toggle, tick, parameter | none, none, tick, or name and value | Reactive presentation state |
| pointer | x, y | Action from last native frame. Coordinates are frame pixels |
| edit, branch, rollback | id/value/expected, name, or expected/target | Updated branch or immutable revision |
| experiment, evolve, replay | policy, policy/expected/policyGrant, or id | Candidate record or deterministic replay |

A package links a representation to a concrete object, public entrypoint, rig, simulation or media resource by address. Presentation actions use the same session and checked requests as machine access. Computed views stay dormant until activation. Native host views use the framebuffer and hit regions. Software mesh projection supports triangle connectivity, per-face palette indices and weighted hierarchical joint transforms. A frame's visual pixels are separate from the safe-integer semantic receipt.

The indexed VP8 clip profile uses a `media:clip` object with durationMs, video codec, original resource, and timestamp-ordered packets. Each packet has ms, offset, size and key fields. The decoder reads verified byte ranges from the original media, starting at an indexed keyframe. The audio track identifies an independently readable PCM WAV resource. Android's ResourceMediaSource supplies verified ranges to platform codecs when a host elects to use them. The playback clock in the initial clip view uses a 50 ms semantic tick.

## Budgets and compatibility

The default software viewport budget is 4,194,304 pixels. The public SDK reads up to 4 MiB per range request; callers can stream arbitrarily many ranges. Indexed VP8 seek checks packet extents, pixel budgets and decode horizon. The Wasm execution profile caps linear memory at 64 MiB, declared fuel at ten million, the module at 4 MiB and packed JSON output at 1 MiB. Components must explicitly name or allow the versioned interpreter backend. Diagnostics from sandboxed computation leave the inspected package open. Core evaluation, SQL range loading and expensive individual media operations have different cancellation granularity.

### Storage, inspection and authoring

The native reader recognizes the v0.1 header directly. It computes the original whole-file pin in a streamed pass and verifies legacy blocks on use. The v0.2 reader inspects the index and requested chunks directly. `asterion-store migrate NEW_DIRECTORY FILE...` imports an entire historical graph, checks original byte pins, remaps dependencies, carries revision provenance, and emits a knowledge package for legacy standalone assets. Historical state becomes the model profile. Use v0.2 for incremental writes. Native `persistence::Delta` supports streamed resources, object changes, nested package snapshots and manifest updates under one SQLite transaction. Existing branch heads use compare-and-swap.

`query` returns addressed objects with optional type, after and limit. `relations` filters named edges by target and relation. `verify` visits reachable snapshots and verifies their blocks. `heads` lists branches, `compare` takes a revision, and `requirements` reports the directly declared capability gaps of an object. Inherited schema fields, units and typed edges are checked during execution. Unknown declarations remain inspectable.

A `core:representation` with kind `board` projects multiple authoritative objects into a shared viewport. Each panel supplies normalized bounds in thousandths, a qualified source and a projection. Supported projections include relation navigation, text, sampled series, PNG raster, triangle surfaces and an explicitly activated public operation with a declared result projection. A missing panel capability displays a local diagnostic. `samples/native/Transect.asterion` combines a survey series with its operational image and navigable evidence. An editable polyline declares its coordinate extent. Dragging a vertex uses the displayed inverse transform and a revision-checked commit. The `vertex` machine operation applies the same edit.

The native `audio` method accepts start and frames and returns decoded samples of the selected representation's track. SDL audio on desktop and AudioTrack on Android use the device playback head for the 50 ms media clock. `DocumentPackage.open(context, uri)` accepts one Android URI grant, tries the descriptor directly and streams a private temporary copy for a non-seekable or inaccessible provider. Close the DocumentPackage after releasing its view.

The Python and browser implementations remain historical and differential oracles. The production integration uses the Rust crate. Consult the current capability ledger for per-platform execution evidence and outstanding acceptance gates.

### Neutral document lifecycle (additive authoring)

The host may create a new local file by supplying `{"path":"Notes.asterion","edit":true,"create":{"id":"Notes"}}` to `ast_open` or the same options to the Android constructor. `NativePackage.create(file, id)` is a convenience factory. The optional profile is intelligence (default), knowledge, asset or model. Profiles remain conventions, not content restrictions. Creation uses the existing atomic container writer; the new package has no objects, resources, dependencies, embedded packages, entrypoints or application metadata. Existing files are never replaced. The CLI equivalent is `asterion-store new FILE ID [PROFILE]`; `asterion-studio FILE --new ID` opens the new empty document.

The trusted host may submit `author` with expected (revision) and objects (new object list), or `compileAdd` with expected and source (a complete source unit declaring the existing package ID and profile). Both require an edit grant on the selected root, reject stale writes and commit atomically. Source units are statically checked using the same compiler as new source packages; they can read/call existing local definitions and pinned dependencies but may not overwrite existing definitions or change existing dependency pins. New raw operator IR must go through the compiler; other object types retain their inspectable typed values. The existing `edit` method still applies to eligible editable objects. Domain-specific validation beyond the existing schema/runtime remains explicit, not inferred from the ability to save an object.

`saveAs` accepts expected and path; it duplicates the full committed v2 store, including immutable snapshots and branch heads, into a new host-authorized local file. It requires the current main root, does not overwrite existing files, and does not change the source handle. `asterion-store duplicate FILE DESTINATION` exposes the same operation. The result retains snapshot and package identity (an exact copy, not a distinct namespace). Historical packages require migration first. Filesystem paths are exclusively host inputs; package expressions and Wasm components cannot invoke these host operations. Android SAF write-back and native visual editors are separate integration gates.

#### Portable authoring, history and reusable libraries

The `author` transaction additionally accepts optional `edits` (ID and new value, same edit-authority checks), `resources` (name and host-authorized regular local file path), `embedded` (host-authorized package path and exact revision, optional link=true to add a dependency), `dependencies` (new ID-to-snapshot pins) and `home` (local object ID). New resources and embedded identities cannot replace existing ones. Existing pins cannot silently change. All changes commit together or fail; local resource reads check cancellation. Embedded graph import and compilation still have their own bounded-work and cancellation limitations. A linked embedded package remains executable without supplying its original file. Package paths cannot be supplied by package-executed code. No network lookups occur.

`history` lists immutable ancestry with limit (1–256) and optional start revision, returning a next cursor. `undo` takes expected and moves to its parent, returning the prior revision. `redo` takes expected and target; target must be an existing direct child with the same identity and profile. The host chooses the redo branch from explicit pins; there is no hidden destructive history rewrite.

The initial reusable safe-integer library is `native/stdlib/Core.ast`, compiled to Core.astk by the native distribution workflow. A document can declare its immutable AsterionCore pin, supply the independently installed library, or embed the pinned snapshot for portable sharing. The initial helpers are minimum, maximum, absolute, clamp, dot2 and countBelow. This is a first library package, not the complete universal standard library.

#### Native ordinary-document authoring surface

Pages additionally support heading (text, optional level 1–3), bullet (text) and divider blocks. A table representation may specify a qualified `source` instead of an executable `entry`; the source is resolved from the same semantic environment and its value is a record list. Direct tables do not require activating or writing an operator. Existing computed table representations still use the entrypoint mechanism.

The Android AAR exports `DocumentEditorView(Context, NativePackage)`, a reusable native authoring surface for a host-authorized local package. It offers page blocks, editable table cells, structured object values, additive source compilation, preview using PackageView, revision history and undo/redo. It writes through the same author/compileAdd contract, preserving CAS and object authority. The host owns the package handle and file grants; construct/close the view on the UI thread and close it before the NativePackage. Host file selection, SAF write-back and application integration are separate. The first table editor is bounded to 12 columns and 100 rectangular rows, and pages to 256 blocks. It does not claim complete native visual authoring of graph, simulation, model, 3D or multimedia workspaces.

The [semantic modification profile](SEMANTIC.md) adds isolated preview, checked source-body replacement, bounded local dependency impact and revision-level content comparison through the same native host protocol. The previously approved presentation, semantic editing and computational discovery requirements remain binding.

## Native reading and presentation

Production host opens and desktop Studio now default to reading mode; explicit presentation=false or --inspect retains the historical technical workspace. F2 toggles desktop reading and inspection. The underlying low-level Session constructor remains a technical interface. `presentation` switches between read/inspect; `contents` provides titled section navigation; `publicationPage` selects a zero-based rendered page. Packages without a human-facing representation show a neutral message rather than raw IR. Advanced inspection is always reachable.

`core:representation` kind publication uses a title, optional kicker/subtitle, theme (ivory, midnight, blueprint) and blocks. Responsive pagination uses measured bundled-font glyph widths, margins and content height, with native image, series, table and scalar bindings. Blocks include heading, lead, paragraph, quote, bullet, caption, formula (text glyphs, not a full math typesetter), divider, link, binding, image, series, table and tool. Legacy page blocks use the same clean presentation mode. A binding declares source address, JSON pointer under /value, label and optional editable=true; only an authorized local editable scalar is eligible. A tool block declares source (local core:tool), inputs and optional bindings by parameter. Explicit activation invokes the actual tool, not a static placeholder. Layout is deterministic; themes are a starting system, not a complete typography engine.

`contextSelect` accepts selected publication block index and exact expected revision, resolving its binding internally. `contextPreview` or `contextModify` receives the selected revision and a replacement scalar of the same kind; the common semantic transaction handles validation, authority and impact. Android PackageView presents a native value dialog for eligible contextual selections. Desktop machine context API is available, but desktop native text input dialog is not yet implemented. Specialized projections keep the existing native rendering and controls without the default object sidebar. Full responsive design review, accessibility semantics, native typography shaping and advanced publication authoring are outstanding.

The native reading view uses bundled licensed editorial OpenType fonts and Unicode line breaking. textScale (75–200 percent) controls reader layout. The host accessibilityTree request returns a bounded current-frame tree of visible text/heading/image/chart/button nodes and pixel rectangles; accessibilityAction accepts that exact frame generation and node index, never arbitrary document commands. Android PackageView maps these to native virtual AccessibilityNodeInfo nodes and keyboard/touch focus. Desktop Tab/Shift-Tab and Enter traverse actual controls; +/- adjusts reading scale. Images should declare alt text. Full accessibility conformance requires separate device and screen-reader testing.

The SDK provides a shared DocumentWorkspaceActivity, intended to be subclassed and registered by Nexus, Astra or another native host. It opens an authorized content URI directly in the reading view, supports durable local documents and editable copies, and exports an explicit portable snapshot via the system picker. It is not a standalone launcher. It uses the same PackageView and DocumentEditorView; the host retains URI authorization and release identity.


## Document-defined editors and publication compute

A publication block of kind `editor` names a local `core:editor` declaration with version 1, title, and up to 24 non-overlapping local editable scalar fields. A field names its source and JSON pointer under /value, label, name, kind (integer, choice, text, boolean); integers declare min/max and optional step, choices enumerate allowed strings. The editor may declare candidate postconditions. Prompt/preview/apply/adjust all use the current revision; changes are one semantic transaction and checked against candidate constraints. Read-only viewers show current values without edit controls. The desktop supports in-page numeric adjustment, and Android presents typed controls. The publication supports responsive editorial columns and tool result projections of records, contours or bounded 3D meshes. A compute.wasm tool requires the explicit host session grant; the Android workspace prompts before reopening the exact snapshot with the grant, and never derives permission from package content. See evidence/REMAINING_ACCEPTANCE.md for scope and outstanding gates.

### Shared workspace document creation and duplication

The shared Android workspace offers all four profile conventions when creating a new empty document, with ordinary `.asterion` selected by default. Each new document receives a fresh package identity. Save As offers a local working-document duplicate or a portable export through the host-authorized system picker. Local duplication uses the existing revision-checked `saveAs` operation, reopens and verifies the exact snapshot before adopting the copy, and does not change or overwrite the original. A duplicate retains its package identity and immutable history; it is not a new-identity template. General templates and direct in-place SAF authoring remain separate gates.

### Editorial controls and mathematical display

Publication integer editors use compact labelled value/stepper rows at ordinary reading scales; short editable scalar bindings integrate the edit target into the reading row. Accessible actions retain their semantic names. Native plot projections now label numeric extrema and sample positions. A `formula` block retains required `text` and may declare both `numerator` and `denominator` strings for a displayed fraction (not a general mathematical expression parser). Page evidence follows actual next-page actions; an out-of-range page clamped by the reader is never treated as another captured page. Full mathematical typography, long tables, continuous layout and owner visual acceptance remain open.

### Independent templates

`templateCheck` accepts `expected` and a proposed independent `id`; it checks the supported structural template profile without publishing a file. `instantiateTemplate` additionally accepts an authorized nonexistent local `path`. It creates a new root (null parent) using the existing container, records `metadata.templateOrigin` with the source identity and snapshot, copies resource bytes through verified range reads, retains exact dependency/embedded pins, preserves object authority, and rebinds structural local addresses for supported typed objects and checked core IR. Text and literal data are not globally replaced. The complete candidate is checked before non-overwriting publication. Source identity, history and branches remain untouched. Unknown types, opaque components and unsupported representation kinds fail closed; this is not an arbitrary model or component rebasing claim. Android exposes New document from template separately from exact duplication. The source package need not be writable; only the trusted host chooses the destination.

### Transactional publication and provider boundary

`publishLocal` accepts current `expected` source revision, exact destination `base` revision, and host-authorized local `path`. The same native SQLite format is used at both ends; a single destination transaction checks the expected head, imports verified descendant snapshots and resource chunks, and advances only the main head. Existing histories and unrelated branch heads are preserved. Divergent revisions, incompatible identities, protected base-object changes, and cancellation fail closed. It is an explicit host operation, not a document-granted write. An arbitrary Android SAF provider offers no universal compare-and-swap or atomic replacement guarantee; the shared workspace therefore does not truncate an existing provider document. Its new-file export verifies exact written bytes and the reopened native revision before reporting success. Nexus or another host may integrate a provider-backed transactional path only when the provider supplies an actual durable SQLite/CAS contract; generic SAF in-place synchronization remains open.

## Document-authored native workspace profile 1

A `core:representation` with `kind: workspace`, `version: 1`, human title, optional navigation (`tabs` or `sidebar`) and ordered sections defines its own persistent interface. Each section has a unique ID, human title and a recursive layout of weighted row/column containers, with responsive row breakpoints. Leaf nodes bind human-labelled text, editable scalar values, locally declared tools, live or stored mesh/series/record/text viewports, relations and timeline stages. All leaf identities are private SDK routing keys. The layout scrolls as needed instead of becoming a paginated publication. `workspaceDescribe` exposes the same declaration and runtime state to machines; input events use workspace node IDs and exact revision checks. Tools invoke the existing compute API; optional explicitly declared local editable data outputs use the semantic transaction, and independent package authority remains protected. Live operator views are user-activated, core-only and bounded; no implicit component grant. Context changes, named scalar requests and history use the existing semantic engine. General node/graph editing, custom editor composition, multimedia integration, full desktop text-dialog UX and broader responsive/accessibility qualification remain gates.

### Native model access and hybrid execution

Machine requests `tensorDescribe`, `tensorRead`, `tensorVerify`, `modelGraph`, `modelRun`, `modelState` and `hybridRun` accept qualified addresses in the current pinned environment. The reference CPU backend rejects unavailable devices and operations rather than substituting a model. `tensorRead` returns bounded exact resource bytes; bulk host access uses the underlying verified range API. Model weights and state reside in the same neutral package storage. Floating point inference results are runtime values; persistent canonical objects still use safe integers and typed binary resources, never unrestricted JSON floats. Hybrid pipelines return receipts and never write independently pinned packages. Backend device negotiation, optimizer execution, production neural graph reconstruction/surgery and shared activation cache remain open.
