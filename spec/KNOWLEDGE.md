# Operational knowledge contracts and temporary applications

This is an optional semantic interface over the existing universal container,
object graph, language and runtime. It does not impose a required schema on
`.astk`, restrict any extension to one content kind, or create a second package
composition system. Unknown versions remain available through ordinary object
inspection. Independent package revisions are resolved by the existing exact-pin
environment, including portable embedded snapshots.

## Source authority

A `knowledge:contract` version 1 has a `subject` with human `title` and open
`domain`, and a `facets` map. Each named facet declares `target` (qualified object
address), exact `type`, semantic `interface`, an optional RFC 6901 `path` under
`/value`, and optional Boolean `required` (default true). Every facet resolves
under its own contract package's direct-import authority. A contract cannot
export undeclared transitive knowledge. Its complete original object remains
authoritative: domain-specific fields, relationships, provenance, uncertainty,
rejected examples, materials, perceptual features and representations are not
normalized into the common interface.

Optional `operations` map names to `target` and semantic `interface`. Targets
may be existing core operations, sandboxed components, model graphs or typed
hybrid pipelines. Declaring an operation is not evidence that it is compatible
with the current device or competent at a domain task.

`knowledgeDescribe` resolves the contract, facets, exact source object hashes,
revisions and authority. `verifyResources:true` additionally streams and verifies
facets backed by `core:binary`. The binary semantic interface must match the
facet's declared interface. Other object content is hash-verified; no claim is
made that all opaque resources referenced by arbitrary custom content have been
verified. The unchanged generic `verify` operation checks complete reachable
container storage.

There is deliberately no built-in character template, style palette schema,
theme mood model or universal concept-fusion formula. A domain can expose
many complementary operational facets and executable capabilities, including
full binary geometry, original images, typed perceptual tensors and specialized
construction mechanisms. The compatible domain component still has to exist
and demonstrate the required competence.

## Typed temporary composition

A root-authored `knowledge:composition` version 1 has:

- `members`: named independent contracts, each with a `contract` address.
- `bindings`: operation-input names mapped to a `member`, `facet`, exact
  `interface`, exact source `type`, and `delivery`.
- `execution`: `kind:core` with an exported operation `target`, or `kind:hybrid`
  with a root-owned existing `core:pipeline` target.
- Optional `checks`: separately pinned exported evaluators.
- Optional `losses`: explicit omitted required facets, each naming its member,
  facet and human reason.

Delivery is `value` (the selected typed value), `object` (the complete source
object), or `reference` (an exact source address/revision/hash, semantic
interface, selector and contract pin). Binary payloads are not converted into
text. A specialized component can consume verified spans through
[`wasm/buffers-v1`](BINARY_COMPONENTS.md). Reference delivery preserves access
and semantic authority; it does not prove that the authored algorithm used the
reference correctly.

`knowledgeCompose` checks all bindings and describes the complete source pins.
It rejects a required facet that is neither bound nor explicitly declared lost.
Runtime inputs cannot override a knowledge binding. Different package roles
retain independent identity; no global prompt, averaged embedding, taxonomy
normalization or destructive source merge is produced. An explicit omission is
reported as a loss, not as full-fidelity composition.

`knowledgeApply` takes the same address, current `expected` root revision,
optional extra `inputs`, seed, resource verification and host `executionBudget`.
It uses the existing executor or hybrid pipeline. Core calls to an imported
methodology require both direct visibility and a declared export, while its
internal reads and calls remain scoped to that methodology's own imports.
The optional core budget is a host grant, never a document privilege. Hybrid
pipelines keep their separate published budget contract and reject an unrelated
core budget instead of ignoring it.

## Evaluation and immutable results

Each check contains `entry`, optional fixed `inputs`, `resultParameter`, `equals`
and a human `claim`. The actual result is supplied to that parameter; an authored
input cannot replace it. By default the evaluator must have a separately pinned
package identity from the executing methodology. A same-package check must
explicitly declare `independent:false`. Separate identities establish distinct
pinned authorities, not universal independence of algorithmic reasoning.

Checks run without a component grant. Their exact operator hashes, revisions,
execution receipts and observed results are retained. Failed checks cannot
publish a result. Aggregate core steps and receipt bytes are bounded by the
selected host budget. These observations are classified as **computational
verification**, never silently as formal proof, artistic quality or owner
acceptance.

With a new `id` and an existing writable-root grant, a successful application
commits one fixed `knowledge:result` through the existing SQLite transaction and
expected-head check. It retains the full normalized invocation, source pins,
execution receipt, evaluator receipts and receipt digest. Independent sources
are never written. Without `id` the operation is temporary and read-only.

`knowledgeReplay` takes a local result `id`, verifies its receipt digest, reopens
the exact original input revision, reruns the original application with the
caller's current capabilities and compares the complete receipt. It neither
changes the currently selected revision nor infers remembered capability grants.
Reopening with embedded sources needs no original file paths.

## Authored native tool surfaces

An ordinary root-owned `core:tool` may declare `capability:compute.knowledge`
and an `entry` naming a local `knowledge:composition`. The existing `tools`,
`invokeTool` and native workspace tool controls then use the same checked
application path. No document-specific host screen or runtime rebuild is needed.
Extra inputs remain separate from protected facet bindings. Independent checks,
current component grants and host budgets remain in force; there is no core
cache shortcut for knowledge composition.

The returned `computation.result` is the canonical result and
`computation.execution` retains the complete knowledge receipt. Invocation alone
is read-only. An authored workspace output binding can explicitly save its result
through the existing semantic edit path; the immutable full-receipt storage and
replay contract remains `knowledgeApply` with a new result `id`.

## Qualification is separate from representability

The API keeps the directive's gates distinct: source storage, operational
knowledge, reconstruction, generalization, selective modification, composition
and qualitative sufficiency. It does not promote a stored reference, declared
interface, hash, passing predicate or saved result into all seven gates.
`ownerAcceptance` remains `not-established` for new runtime-generated receipts.
Actual owner evaluations must be recovered and recorded as their own authority.

The initial contract inspector allows 512 facets and bindings, 128 members,
256 declared operations and 64 evaluation checks per request. These are bounded
inspection/application limits, not limits on the neutral storage format or
the richness of objects or binary assets. Larger contracts can remain
inspectable as ordinary objects, and missing execution profiles remain explicit.

Native regression coverage: `native/tests/operational_knowledge.rs` exercises
actual independent scientific knowledge, methodology and symbolic model files,
typed binding rejection, undeclared knowledge loss, independent evaluations,
failed-result rollback, source preservation, deterministic replay, portable
reopening, a multi-chunk `.asta` original, and future-version inspection.
These are universal runtime tests. They do not qualify complete character,
art-style, theme or Mutation Creation intelligence.
