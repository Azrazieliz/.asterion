"""E09-owned neutral record and portable closure construction.

The neural/symbolic provider supplies actual native objects and operation
programs. This compiler binds identities, materializes real hard-bound Core
bodies, preserves acquired parameter descriptors and outputs exact transfer
obligations. Filesystem staging, independent evaluation and owner signatures
remain separately granted host effects. No output here is an accepted file.
"""
from __future__ import annotations

from .contracts import OwnedFault
from .resolver_native import const, var, record, array, get, at, bind, call, compare, branch, map_, concat, merge, require, function
from .production_native import length, integer, native_invocation, value_functions, scoped_request
from .construction_native import kind_is, and_, or_, flat, range_, fold
from .identification_native import all_, keys, object_


DERIVATIVES = tuple([f"K{i:02}" for i in range(1, 8)] + [f"E{i:02}" for i in range(1, 10)])
KERNELS = ("tensor.program", "tensor.flow", "tensor.acquire", "native.program", "sequence.encode", "sequence.decode",
           "media.encode", "media.decode", "media.render", "media.transport", "media.inverse-transport", "signal.program", "mechanics.program", "geometry.ray-query")
LEARNED = ("tensor.program", "tensor.flow", "sequence.encode", "sequence.decode")


def file_candidate_schema(derivative, **limits):
    """Reuse the lossless value transport; the actual domain stays independent."""
    from ..knowledge_providers import native_candidate_schema
    if derivative not in DERIVATIVES:
        raise OwnedFault("invalid_derivative", "Portable construction targets one of the sixteen established derivatives")
    result = native_candidate_schema("K01", **limits)
    result["properties"]["derivative"] = {"const": derivative}
    return result


def tree_functions():
    functions = {}
    row, kind = var("row"), get(var("row"), "/kind")
    functions["tree.children"] = function(["row"], branch(compare("eq", kind, const("array")), get(row, "/items"),
        branch(compare("eq", kind, const("object")), map_(get(row, "/entries"), "entry", get(var("entry"), "/value")), const([]))))
    functions["tree.child"] = function(["child", "current", "count", "completed"], require(and_(
        compare("gt", var("child"), var("current")), compare("lt", var("child"), var("count"))),
        at(var("completed"), integer("sub", integer("sub", var("child"), var("current")), const(1))), "ordered-native-tree-child"))
    decoded = branch(compare("eq", kind, const("null")), const(None), branch(compare("in", kind, const(["boolean", "integer", "number", "string"])), get(row, "/value"),
        branch(compare("eq", kind, const("array")), map_(get(row, "/items"), "child", call("tree.child", var("child"), var("current"), var("count"), var("completed"))),
            require(compare("eq", kind, const("object")), {"op": "object", "entries": map_(get(row, "/entries"), "entry", array(get(var("entry"), "/key"),
                call("tree.child", get(var("entry"), "/value"), var("current"), var("count"), var("completed"))))}, "typed-native-tree-node"))))
    functions["tree.node"] = function(["row", "current", "count", "completed"], require(compare("eq", get(row, "/id"), var("current")), decoded, "ordered-native-tree-identity"))
    functions["tree.decode"] = function(["proposal"], bind([
        ("nodes", get(var("proposal"), "/nodes")), ("count", length(var("nodes"))),
        ("children", flat(map_(var("nodes"), "row", call("tree.children", row)))),
        ("tree", require(and_(compare("gt", var("count"), const(0)), compare("eq", get(var("proposal"), "/root"), const(0)),
            compare("eq", length(var("children")), integer("sub", var("count"), const(1))),
            compare("eq", length({"op": "unique", "value": var("children")}), length(var("children"))),
            all_(var("children"), "child", and_(compare("gt", var("child"), const(0)), compare("lt", var("child"), var("count"))))), const(True), "one-complete-native-tree")),
        ("values", fold(range_(var("count")), "offset", const([]), bind([
            ("current", integer("sub", integer("sub", var("count"), const(1)), var("offset"))),
        ], concat(array(call("tree.node", at(var("nodes"), var("current")), var("current"), var("count"), var("acc"))), var("acc"))))),
    ], at(var("values"), const(0))))
    return functions


def closure_functions(namespace, *, asset_catalog, maximum_input_bytes, derivative):
    """Compile actual identities/programs/bytes; all source assets are owned pins."""
    from .package import native_dispatch_relocation
    if not isinstance(asset_catalog, dict):
        raise OwnedFault("unacquired", "E09 has no actual acquired construction asset catalog")
    functions = {}
    invocation_inputs = {"op": "input", "path": ""}
    incoming = get(invocation_inputs, "/acquiredAssets", {})
    functions["closure.catalog"] = function([], require(all_(keys(incoming), "key", {"op":"not", "value":compare("in", var("key"), const(sorted(asset_catalog)))}),
        merge(const(asset_catalog), incoming), "new-acquisition-does-not-rewrite-earlier-owned-catalog"))
    functions["closure.media-catalog"] = function([], get(invocation_inputs, "/mediaAssets", {}))
    functions["closure.fit-catalog"] = function([], get(invocation_inputs, "/fittedKnowledge", {}))
    functions["closure.retained-voice"] = function([], get(invocation_inputs, "/retainedVocalKnowledge", {}))
    # Only the actual signed evidence context supplies candidate induction
    # scopes. A provider cannot invent a measured mechanism identity.
    source=var("source")
    functions["closure.measurement-declaration"]=function(["source"],bind([
        ("direct",get(source,"/native/payload/mechanismEvidence",None)),
        ("plan",get(source,"/native/payload/mechanismMeasurementPlan",None)),
    ],require(or_(compare("eq",var("direct"),const(None)),compare("eq",var("plan"),const(None))),
        branch(compare("ne",var("direct"),const(None)),var("direct"),
            branch(compare("ne",var("plan"),const(None)),var("plan"),const({}))),
        "unambiguous-signed-mechanism-observation")))
    observed=call("closure.measurement-declaration",source)
    observed_sources={"op":"filter","value":get(invocation_inputs,"/evidence"),"itemName":"source",
        "body":and_(compare("eq",get(source,"/epistemic",None),const("retained-signed-native-source")),
            compare("in",get(observed,"/schema",None),const(["asterion.mechanism-observation/1","asterion.mechanism-measurement-plan/1"])),
            compare("eq",get(observed,"/derivative",None),const(derivative)))}
    functions["closure.induction-catalog"]=function([],{"op":"unique","value":map_(observed_sources,"source",record(
        mechanism=get(observed,"/mechanism"),contract=get(observed,"/contract"),
        inputs=get(observed,"/inputs"),outputs=get(observed,"/outputs")))})
    functions["closure.fit-resources"] = function([],object_(flat(map_(keys(call("closure.fit-catalog")),"fit",
        map_(get(at(call("closure.fit-catalog"),var("fit")),"/resources",[]),"resource",record(
            name=concat(var("fit"),const("/"),get(var("resource"),"/name")),resource=var("resource"),fit=var("fit"))))),
        "row",get(var("row"),"/name"),var("row")))
    functions["closure.fit-resource-id"] = function(["name","kind"],{"op":"identity",
        "namespace":get(invocation_inputs,"/objective/namespace"),"seed":branch(compare("gt",length(call("closure.retained-voice")),const(0)),
            record(name=var("name"),kind=var("kind"),retainedRevision=get(call("closure.retained-voice"),"/source/revision")),
            record(name=var("name"),kind=var("kind"))),"stream":"E09-fitted-native-resource"})
    characters = {character: ord(character) for character in "0123456789abcdef-:"}
    functions["closure.ascii-id"] = function(["identity"], require(compare("eq", length(var("identity")), const(73)),
        record(nativeBytes=map_({"op": "text.chars", "value": var("identity")}, "character", at(const(characters), var("character")))), "actual-neutral-semantic-id"))
    emitted = require(const(False), const(None), "unknown-portable-kernel")
    for kernel in reversed(KERNELS):
        relocation = native_dispatch_relocation(max_input_bytes=maximum_input_bytes, kernel=kernel)
        body = {"op": "bytes.concat", "args": [const({"nativeBytes": list(relocation["prefix"])}), call("closure.ascii-id", var("program_id")), const({"nativeBytes": list(relocation["suffix"])})]}
        emitted = branch(compare("eq", var("kernel"), const(kernel)), body, emitted)
    functions["closure.core-body"] = function(["kernel", "program_id"], emitted)
    value = var("value")
    is_object, is_array = kind_is(value, "object"), kind_is(value, "array")
    native_ref = and_(is_object, compare("eq", keys(value), const(["nativeRef"])))
    asset_ref = and_(is_object, compare("eq", keys(value), const(["ownedAsset"])))
    resource_ref = and_(is_object, compare("eq", keys(value), const(["nativeResource"])))
    fitted_ref = and_(is_object, compare("eq", keys(value), const(["nativeFit"])))
    fitted_resource_ref = and_(is_object,compare("eq",keys(value),const(["nativeFitResource"])))
    owner_ref = and_(is_object, compare("eq", keys(value), const(["nativeOwner"])), compare("eq", get(value, "/nativeOwner"), const(True)))
    # A selected original design is executable construction evidence. Install
    # its actual native fragments in the K01 objects/programs, not an image
    # reconstruction or a metadata reference to a foreign Methodology.
    retained_original = and_(is_object, compare("eq", keys(value), const(["retainedOriginal"])))
    originals = {"op":"filter","value":get(invocation_inputs,"/evidence"),"itemName":"source",
        "body":compare("eq",get(var("source"),"/epistemic",None),const("retained-original-native-construction"))}
    original_pointer=var("pointer")
    def below(prefix):
        return and_(compare("ge",length(original_pointer),const(len(prefix))),
            compare("eq",{"op":"text.slice","value":original_pointer,"start":const(0),"end":const(len(prefix))},const(prefix)))
    functions["closure.original-source"]=function([],require(and_(const(derivative=="K01"),
        compare("eq",length(originals),const(1))),at(originals,const(0)),"one-authenticated-original-Character-source"))
    functions["closure.original-fragment"]=function(["pointer"],require(and_(kind_is(original_pointer,"string"),
        or_(compare("eq",original_pointer,const("/candidate/native")),below("/candidate/native/"),
            below("/realization/result/objects/"))),
        get(get(call("closure.original-source"),"/native"),original_pointer),"actual-native-original-fragment-scope"))
    # Explicit, bijective local identity relocation is applied to keys and
    # values; no other strings, geometry coordinates or material values change.
    original_value=var("fragment")
    relocations=var("relocations")
    def relocated(term):
        return branch(and_(kind_is(term,"string"),compare("in",term,keys(relocations))),at(relocations,term),term)
    original_entries={"op":"entries","value":original_value}
    functions["closure.original-relocate"]=function(["fragment","relocations"],
        branch(kind_is(original_value,"array"),map_(original_value,"child",call("closure.original-relocate",var("child"),relocations)),
        branch(kind_is(original_value,"object"),object_(original_entries,"pair",relocated(at(var("pair"),const(0))),
            call("closure.original-relocate",at(var("pair"),const(1)),relocations)),relocated(original_value))))
    marker=var("marker")
    local_map=get(marker,"/identities",{})
    functions["closure.original-bind"]=function(["marker","ids"],bind([
        ("relocations",object_({"op":"entries","value":local_map},"pair",at(var("pair"),const(0)),
            at(var("ids"),at(var("pair"),const(1)))))],
        require(compare("eq",length({"op":"unique","value":map_(keys(relocations),"key",at(relocations,var("key")))}),length(keys(relocations))),
            call("closure.original-relocate",call("closure.original-fragment",get(marker,"/pointer")),relocations),
            "bijective-local-original-identity-relocation")))
    functions["closure.bind-value"] = function(["value", "ids"], branch(retained_original,
        call("closure.original-bind",get(value,"/retainedOriginal"),var("ids")),
        branch(native_ref, at(var("ids"), get(value, "/nativeRef")),
        branch(asset_ref, get(at(call("closure.catalog"), get(value, "/ownedAsset")), "/descriptor"),
        branch(resource_ref, get(at(call("closure.media-catalog"), get(value, "/nativeResource")), "/descriptor"),
        branch(fitted_ref, get(at(call("closure.fit-catalog"), get(value, "/nativeFit")), "/value"),
        branch(fitted_resource_ref,bind([("resource",at(call("closure.fit-resources"),get(value,"/nativeFitResource")))],
            call("closure.fit-resource-id",get(var("resource"),"/name"),const("asset"))),
        branch(owner_ref, {"op":"text.slice", "value":at(var("ids"), const("$profile")), "start":const(0), "end":const(36)},
        branch(is_array, map_(value, "child", call("closure.bind-value", var("child"), var("ids"))),
        branch(is_object, object_({"op": "entries", "value": value}, "pair", at(var("pair"), const(0)), call("closure.bind-value", at(var("pair"), const(1)), var("ids"))), value))))))))))
    functions["closure.fits"] = function(["value"], branch(fitted_ref, array(get(value,"/nativeFit")),
        branch(is_array, flat(map_(value,"child",call("closure.fits",var("child")))),
        branch(is_object,flat(map_({"op":"entries","value":value},"pair",call("closure.fits",at(var("pair"),const(1))))),const([])))))
    # Only references in the actual native program body or reachable called
    # functions discharge operational use. An unused function, profile data,
    # acquisition label or mechanism metadata cannot satisfy this obligation.
    expressions=get(var("program"),"/functions",{})
    function_name=get(value,"/name",False)
    called=and_(is_object,compare("eq",get(value,"/op",False),const("call")),
        compare("in",function_name,keys(expressions)),{"op":"not","value":compare("in",function_name,var("seen"))})
    direct=branch(fitted_ref,array(get(value,"/nativeFit")),branch(is_array,flat(map_(value,"child",call("closure.reachable-fits",var("program"),var("child"),var("seen")))),
        branch(is_object,flat(map_({"op":"entries","value":value},"pair",call("closure.reachable-fits",var("program"),at(var("pair"),const(1)),var("seen")))),const([]))))
    functions["closure.reachable-fits"]=function(["program","value","seen"],concat(direct,branch(called,
        call("closure.reachable-fits",var("program"),get(at(expressions,function_name),"/body"),concat(var("seen"),array(function_name))),const([]))))
    functions["closure.resource-fits"]=function(["value"],branch(fitted_resource_ref,array(get(value,"/nativeFitResource")),
        branch(is_array,flat(map_(value,"child",call("closure.resource-fits",var("child")))),
        branch(is_object,flat(map_({"op":"entries","value":value},"pair",call("closure.resource-fits",at(var("pair"),const(1))))),const([])))))
    # These records construct an executable AST, not a textual fallback claim.
    # The attempted new fit is pure and catches only native predicate failures.
    # A resource, cancellation, authority or runtime error never selects the
    # old law. It remains callable with the exact original native performance.
    fallback_ast = record(op=const("get"),path=const("/result"),value=record(op=const("native.invoke"),request=record(
        op=const("record"),fields=record(operation=record(op=const("const"),value=get(var("retained"),"/publicOperation")),
            revision=const(const("self")),inputs=const(record(performance={"op":"input","path":"/performance"}))))))
    retained_body=record(op=const("let"),bindings=array(record(name=const("retainedVoiceAttempt"),
        value=record(op=const("attempt"),value=get(var("fit"),"/program/body")))),body=record(op=const("if"),
            condition=const(get(var("retainedVoiceAttempt"),"/accepted")),then=const(get(var("retainedVoiceAttempt"),"/value")),
            **{"else":fallback_ast}))
    # An induced-program request selects a mechanism observation identity only.
    # The native kernel reconstructs the executable law from the granted signed
    # records, not from any generated expression, tolerance or claimed score.
    functions["closure.induce-program"] = function(["row"],require(and_(
        compare("eq",get(var("row"),"/kernel"),const("native.program")),
        compare("eq",get(var("row"),"/contract/effects"),const([]))),bind([
            ("mechanism",get(var("row"),"/program/nativeInduction")),
            ("checkpoints",get(invocation_inputs,"/inductionCheckpoints",{})),
            ("declarations",{"op":"filter","value":observed_sources,"itemName":"source",
                "body":compare("eq",get(observed,"/mechanism"),var("mechanism"))}),
            ("measurementRoots",concat(map_(var("declarations"),"source",get(source,"/root")),
                flat(map_(var("declarations"),"source",branch(
                    compare("eq",get(observed,"/schema"),const("asterion.mechanism-measurement-plan/1")),
                    get(observed,"/sourceRoots"),const([])))))),
            ("measurements",{"op":"filter","value":get(invocation_inputs,"/evidence"),"itemName":"source",
                "body":compare("in",get(source,"/root"),var("measurementRoots"))}),
        ],{"op":"mechanism.induce","evidence":var("measurements"),
            "mechanism":var("mechanism"),"derivative":const(derivative),
            "contract":get(var("row"),"/contract"),
            "search":branch(compare("in",var("mechanism"),keys(var("checkpoints"))),
                record(operation=const("finalize"),checkpoint=at(var("checkpoints"),var("mechanism"))),const(None))}),
        "pure-owned-observed-mechanism-induction"))
    functions["closure.fit-program"] = function(["row"],bind([("program",get(var("row"),"/program"))],
        branch(compare("eq",keys(var("program")),const(["nativeFitProgram"])),bind([
            ("fit",at(call("closure.fit-catalog"),get(var("program"),"/nativeFitProgram"))),
            ("retained",call("closure.retained-voice")),
            ("contract",require(and_(compare("eq",get(var("row"),"/kernel"),const("native.program")),
                compare("eq",get(var("row"),"/contract"),get(var("fit"),"/contract"))),const(True),"exact-owned-fitted-program-contract")),
        ],branch(and_(compare("eq",get(var("program"),"/nativeFitProgram"),const("character.vocalIdentity")),
            compare("ne",get(var("retained"),"/publicOperation",None),const(None))),
            require(compare("eq",get(var("fit"),"/contract"),get(var("retained"),"/publicContract")),
                merge(get(var("fit"),"/program"),record(body=retained_body,retainedVocalBinding=get(var("retained"),"/bindingDigest"))),
                "same-native-performance-meaning-for-retained-vocal-continuation"),get(var("fit"),"/program"))),
        branch(compare("eq",keys(var("program")),const(["nativeInduction"])),
            call("closure.induce-program",var("row")),var("program")))))
    functions["closure.fit-resource"] = function(["name"],bind([
        ("sample",get(at(call("closure.fit-resources"),var("name")),"/resource")),("bytes",get(var("sample"),"/bytes")),
        ("size",{"op":"bytes.length","bytes":var("bytes")}),("sha",{"op":"bytes.sha256","bytes":var("bytes")}),
        ("valid",require(and_(compare("gt",var("size"),const(0)),compare("eq",var("sha"),get(var("sample"),"/sha256"))),const(True),"actual-fitted-native-media-bytes")),
        ("digest",{"op":"chunk.digest","kind":const(6),"bytes":var("bytes")}),
        ("resource",call("closure.fit-resource-id",var("name"),const("resource"))),("asset",call("closure.fit-resource-id",var("name"),const("asset"))),
    ],record(records=array(record(id=var("resource"),kind=const("Object"),type=const("native:resource"),payload=record(
            mime=get(var("sample"),"/mime"),size=var("size"),sha256=var("sha"),chunks=array(record(chunk=var("digest"),kind=const(6),bytes=var("size"))))),
        record(id=var("asset"),kind=const("Object"),type=const("knowledge:representation"),payload=record(
            resource=var("resource"),mime=get(var("sample"),"/mime"),bytes=var("size"),sha256=var("sha"),title=get(var("sample"),"/name"),
            attribution=get(var("sample"),"/attribution"),source=get(var("sample"),"/source"),evidence=get(var("sample"),"/evidence"),
            provenance=get(var("sample"),"/derivation"),claimsCanonicalTruth=const(False)))),
        chunk=record(kind=const(6),bytes=var("bytes"),expectedSha256=var("sha")),ownedRoot=var("digest"))))
    functions["closure.assets"] = function(["value"], branch(asset_ref, array(get(value, "/ownedAsset")),
        branch(is_array, flat(map_(value, "child", call("closure.assets", var("child")))),
        branch(is_object, flat(map_({"op": "entries", "value": value}, "pair", call("closure.assets", at(var("pair"), const(1))))), const([])))))
    functions["closure.native-resources"] = function(["value"], branch(resource_ref, array(get(value, "/nativeResource")),
        branch(is_array, flat(map_(value, "child", call("closure.native-resources", var("child")))),
        branch(is_object, flat(map_({"op":"entries", "value":value}, "pair", call("closure.native-resources", at(var("pair"), const(1))))), const([])))))
    functions["closure.native-resource"] = function(["name"], bind([
        ("asset", at(call("closure.media-catalog"), var("name"))), ("handle", get(var("asset"), "/resource")),
        ("scope", require(and_(compare("eq", get(var("asset"), "/origin"), const("observed-input")),
            compare("eq", get(var("asset"), "/state"), const("materialized-evidence")), compare("eq", get(var("asset"), "/claimsCanonicalTruth"), const(False)),
            compare("gt", length(get(var("asset"), "/evidence")), const(0))), const(True), "actual-authorized-native-media-input")),
        ("info", get({"op":"native.query", "request":scoped_request(var("handle"),
            id=get(var("handle"), "/object"), operation=const("resourceInfo"))}, "/info")),
        ("actual", require(and_(compare("eq", get(var("info"), "/size"), get(var("asset"), "/descriptor/size")),
            compare("eq", get(var("info"), "/size"), get(var("asset"), "/descriptor/bytes")),
            compare("eq", get(var("info"), "/sha256"), get(var("asset"), "/descriptor/sha256")),
            compare("eq", get(var("info"), "/chunks"), get(var("asset"), "/descriptor/chunks"))), const(True), "actual-complete-native-media-chunks")),
    ], merge(var("asset"), record(name=var("name")))))
    functions["closure.asset"] = function(["name", "source_revision"], bind([
        ("asset", at(call("closure.catalog"), var("name"))),
        ("acquisition", get(var("asset"), "/acquisition")),
        ("owned", require(and_(compare("eq", get(var("asset"), "/origin"), const("asterion-developed")),
            compare("in", get(var("asset"), "/state"), const(["trained_candidate", "accepted"])),
            compare("gt", get(var("acquisition"), "/updates"), const(0)), compare("gt", length(get(var("acquisition"), "/evidence")), const(0)),
            compare("gt", length(get(var("acquisition"), "/objectives")), const(0))), const(True), "actual-acquired-owned-parameter")),
        ("handle", branch(kind_is(get(var("asset"), "/resource"), "string"),
            record(namespace=const(namespace), revision=var("source_revision"), object=get(var("asset"), "/resource")), get(var("asset"), "/resource"))),
        ("info", get({"op":"native.query", "request":scoped_request(var("handle"),
            id=get(var("handle"), "/object"), operation=const("resourceInfo"))}, "/info")),
        ("actual", require(and_(compare("eq", get(var("info"), "/size"), get(var("asset"), "/descriptor/bytes")),
            compare("eq", get(var("info"), "/sha256"), get(var("asset"), "/descriptor/sha256")),
            compare("eq", get(var("info"), "/chunks"), get(var("asset"), "/descriptor/chunks"))), const(True), "actual-immutable-acquired-resource-bytes")),
    ], merge(var("asset"), record(name=var("name"), resource=var("handle")))))
    functions["closure.record"] = function(["row", "kind", "ids"], record(id=at(var("ids"), get(var("row"), "/key")), kind=var("kind"),
        type=get(var("row"), "/type"), payload=call("closure.bind-value", get(var("row"), "/payload"), var("ids"))))
    functions["closure.mechanism"] = function(["row", "ids", "target_namespace", "seed", "source_revision"], bind([
        ("id", at(var("ids"), get(var("row"), "/key"))),
        ("program_id", {"op": "identity", "namespace": var("target_namespace"), "seed": branch(and_(
            compare("eq",get(var("row"),"/program",{}),const({"nativeFitProgram":"character.vocalIdentity"})),
            compare("gt",length(call("closure.retained-voice")),const(0))),record(seed=var("seed"),key=get(var("row"),"/key"),mechanism=var("id")),
            record(seed=var("seed"), key=get(var("row"), "/key"))), "stream": "E09-owned-program"}),
        ("source_program",call("closure.fit-program",var("row"))),
        ("assets", branch(compare("eq",keys(get(var("row"),"/program")),const(["nativeInduction"])),const([]),
            {"op": "unique", "value": call("closure.assets", var("source_program"))})),
        ("acquired", map_(var("assets"), "asset", call("closure.asset", var("asset"), var("source_revision")))),
        ("learned", compare("in", get(var("row"), "/kernel"), const(list(LEARNED)))),
        ("weights", require(branch(var("learned"), compare("gt", length(var("assets")), const(0)), const(True)), const(True), "actual-owned-learned-closure-parameters")),
        # Do not reinterpret measured literal values or alter an evidence-bound
        # induced program via proposal relocation markers.
        ("program", branch(compare("eq",keys(get(var("row"),"/program")),const(["nativeInduction"])),
            var("source_program"),call("closure.bind-value", var("source_program"), var("ids")))),
        ("contract", call("closure.bind-value", get(var("row"), "/contract"), var("ids"))),
        ("contract_valid", require(and_(compare("eq", get(var("contract"), "/owner_revision"), const("self")),
            compare("eq", get(var("contract"), "/numeric_policy"), const("strict-reference-v1"))), const(True), "actual-self-bound-operation-contract")),
        ("acquisition_valid", require(branch(compare("eq", get(var("row"), "/kernel"), const("tensor.acquire")),
            and_(compare("eq", get(var("contract"), "/effects"), const(["candidate:parameters"])),
                compare("eq", get(var("program"), "/schema"), const("asterion.native-acquisition/1"))), const(True)), const(True), "separately-authorized-native-acquisition-effect")),
        ("body", call("closure.core-body", get(var("row"), "/kernel"), var("program_id"))),
        ("digest", {"op": "chunk.digest", "kind": const(6), "bytes": var("body")}),
        ("sha256", {"op": "bytes.sha256", "bytes": var("body")}),
        ("size", {"op": "bytes.length", "bytes": var("body")}),
    ], record(program=record(id=var("program_id"), kind=const("Object"), type=const("owned:constructed-program"), payload=var("program")),
        mechanism=record(id=var("id"), kind=const("Mechanism"), type=branch(var("learned"), const("owned:learned-closure"), const("owned:program-closure")),
            payload=record(contract=var("contract"), program=var("program_id"), body=record(chunk=var("digest"), kind=const(6), bytes=var("size")),
                bodySha256=var("sha256"), entry=const("run"), abi=const("asterion.native/1"), imports=const(["length", "read", "allocate", "write", "request"]),
                numericalPolicy=const("strict-reference-v1"), mode=get(var("row"), "/mode"), effects=get(var("contract"), "/effects"),
                nativeKernel=get(var("row"), "/kernel"),
                origin=const("asterion-developed"), acquisitionState=branch(var("learned"), const("trained_candidate"), const("source-constructed")),
                acquisitionGrantRequired=compare("eq", get(var("row"), "/kernel"), const("tensor.acquire")),
                acquiredAssets=var("acquired"))),
        chunk=record(kind=const(6), bytes=var("body"), expectedSha256=var("sha256")), ownedRoot=var("digest"), assets=var("assets"))))
    return functions


def full_file_program(namespace, plan, operations):
    """Return real neutral construction payloads from E09's owned inference."""
    derivative = plan["derivative"]
    if derivative not in DERIVATIVES:
        raise OwnedFault("invalid_derivative", "Full native file construction derivative")
    decoder = operations[plan["entries"]["construction"]]
    catalog = plan["construction_asset_catalog"]
    functions = {**value_functions(), **tree_functions(), **closure_functions(namespace,
        asset_catalog=catalog, maximum_input_bytes=plan["mechanism_max_input_bytes"], derivative=derivative)}
    if derivative == "K01":
        from .character_reconstruction_profile import character_profile_functions
        functions.update(character_profile_functions())
    inputs = {"op": "input", "path": ""}
    # The durable host continuation is not a new decoder feature or a
    # candidate-provided law. Only the exact native finalizer consumes it.
    decoder_task = object_({"op":"filter","value":{"op":"entries","value":inputs},"itemName":"entry",
        "body":compare("ne",at(var("entry"),const(0)),const("inductionCheckpoints"))},
        "entry",at(var("entry"),const(0)),at(var("entry"),const(1)))
    proposal = var("proposal")
    groups = ("objects", "assertions", "relations", "mechanisms")
    identity = {"op": "identity", "namespace": var("target_namespace"), "seed": record(seed=get(inputs, "/seed"), key=var("key")), "stream": "E09-owned-record"}
    rows = {}
    for name, kind in zip(groups[:3], ("Object", "Assertion", "Relation")):
        rows[name] = map_(get(proposal, "/" + name), "row", call("closure.record", var("row"), const(kind), var("ids")))
    values = [
        ("target_namespace", get(inputs, "/objective/namespace")),
        ("retained_voice",call("closure.retained-voice")),
        ("retained_scope",require(branch(compare("gt",length(var("retained_voice")),const(0)),and_(const(derivative=="K01"),
            compare("eq",get(var("retained_voice"),"/schema"),const("asterion.retained-vocal-knowledge/1")),
            compare("eq",get(var("retained_voice"),"/source/namespace"),var("target_namespace")),
            compare("eq",get(var("retained_voice"),"/canonicalIdentity"),get(inputs,"/objective/identity")),
            compare("eq",get(var("retained_voice"),"/claimsNewAcquisition"),const(False)),
            compare("eq",get(var("retained_voice"),"/currentIndependentAcceptance"),const("required")),
            compare("eq",get(var("retained_voice"),"/closure/complete"),const(True))),const(True)),const(True),"actual-retained-Character-vocal-owner-scope")),
        ("decoded", get(native_invocation(namespace, decoder, record(captured_context=record(task=decoder_task,
            availableAssets=call("closure.catalog"), availableResources=call("closure.media-catalog"),
            fittedKnowledge=call("closure.fit-catalog"),fittedResources=call("closure.fit-resources"),retainedVocalKnowledge=var("retained_voice"),
            observedMechanisms=call("closure.induction-catalog"),
            nativeKernels=const(list(KERNELS)), semanticReferences=const({"local":"nativeRef","ownedParameter":"ownedAsset","nativeResource":"nativeResource","fittedKnowledge":"nativeFit","fittedProgram":"nativeFitProgram","inducedProgram":"nativeInduction","originalFragment":"retainedOriginal","fittedResource":"nativeFitResource","owner":"nativeOwner","profile":"$profile"})))), "/result")),
        ("choice", call("choose", var("decoded"), get(inputs, "/seed"), get(inputs, "/deterministic", True))),
        ("proposal", call("tree.decode", get(var("choice"), "/value"))),
        ("profile", require(compare("eq", get(proposal, "/derivative"), const(derivative)), const(True), "actual-construction-derivative")),
        ("induction_catalog",call("closure.induction-catalog")),
        ("induction_coverage",require(all_(var("induction_catalog"),"observed",
            compare("eq",length({"op":"filter","value":get(proposal,"/mechanisms"),"itemName":"row","body":and_(
                compare("eq",get(var("row"),"/program"),record(nativeInduction=get(var("observed"),"/mechanism"))),
                compare("eq",get(var("row"),"/contract"),get(var("observed"),"/contract")),
                compare("eq",get(var("row"),"/kernel"),const("native.program")))}),const(1))),const(True),
            "every-applicable-granted-mechanism-observation-must-be-independently-compiled")),
        
        ("fit_catalog",call("closure.fit-catalog")),
        ("reconstruction",get(inputs,"/reconstruction",{})),
        ("reconstruction_valid",require(branch(compare("gt",length(var("reconstruction")),const(0)),and_(
            compare("eq",get(var("reconstruction"),"/fittedKnowledge"),var("fit_catalog")),
            compare("eq",get(var("reconstruction"),"/derivative"),const(derivative)),
            compare("eq",get(var("reconstruction"),"/sourceRevision"),get(inputs,"/revision")),
            compare("eq",get(var("reconstruction"),"/canonicalWrite"),const(False)),
            compare("eq",get(var("reconstruction"),"/evidence"),map_(get(inputs,"/evidence"),"source",get(var("source"),"/root")))),
            compare("eq",length(var("fit_catalog")),const(0))),const(True),"actual-native-fit-result-context")),
        ("fit_valid",require(all_(keys(var("fit_catalog")),"name",bind([("fit",at(var("fit_catalog"),var("name")))],and_(
            compare("eq",get(var("fit"),"/schema"),const("asterion.native-fitted-knowledge/1")),
            compare("eq",get(var("fit"),"/derivative"),const(derivative)),
            compare("eq",get(var("fit"),"/independentlyAccepted"),const(False)),
            compare("gt",length(get(var("fit"),"/sourceScope/sourceRoots")),const(0)),
            all_(get(var("fit"),"/sourceScope/sourceRoots"),"root",compare("in",var("root"),flat(map_(get(inputs,"/evidence"),"source",
                concat(array(get(var("source"),"/root")),get(var("source"),"/provenance/sources",[]))))))))),
            const(True),"actual-sourced-native-fit-envelopes")),
        ("fit_uses",map_(get(proposal,"/mechanisms"),"mechanism",record(key=get(var("mechanism"),"/key"),
            fits={"op":"unique","value":branch(compare("eq",get(var("mechanism"),"/kernel"),const("native.program")),
                branch(compare("eq",keys(get(var("mechanism"),"/program")),const(["nativeInduction"])),const([]),
                    bind([("program",call("closure.fit-program",var("mechanism")))],concat(
                        branch(compare("eq",keys(get(var("mechanism"),"/program")),const(["nativeFitProgram"])),
                            array(get(var("mechanism"),"/program/nativeFitProgram")),const([])),
                        call("closure.reachable-fits",var("program"),get(var("program"),"/body"),const([]))))),
                call("closure.fits",get(var("mechanism"),"/program")))}))),
        ("used_fits",{"op":"unique","value":flat(map_(var("fit_uses"),"use",get(var("use"),"/fits")))}),
        ("used_fit_resources",{"op":"unique","value":concat(call("closure.resource-fits",array(get(proposal,"/content"),get(proposal,"/objects"))),
            keys(call("closure.fit-resources")) if derivative == "K01" else const([]))}),
        ("operative_fits",require(and_(all_(keys(var("fit_catalog")),"name",branch(compare("eq",get(at(var("fit_catalog"),var("name")),"/kind"),const("vocal-samples")),
            all_(get(at(var("fit_catalog"),var("name")),"/resources"),"sample",compare("in",concat(var("name"),const("/"),get(var("sample"),"/name")),var("used_fit_resources"))),
            compare("in",var("name"),var("used_fits")))),
            all_(var("used_fits"),"name",compare("in",var("name"),keys(var("fit_catalog"))))),const(True),"each-actual-fit-consumed-by-executable-mechanism")),
        ("fit_resources",map_(var("used_fit_resources"),"name",call("closure.fit-resource",var("name")))),
        ("keys", concat(*(map_(get(proposal, "/" + name), "row", get(var("row"), "/key")) for name in groups))),
        ("unique", require(and_(compare("eq", length(var("keys")), length({"op": "unique", "value": var("keys")})),
            {"op":"not", "value":compare("in", const("$profile"), var("keys"))}), const(True), "unique-constructed-semantic-keys")),
        ("known", get(inputs, "/objective/identities", {})),
        ("retained_identity_keys",map_({"op":"filter","value":get(proposal,"/objects"),"itemName":"row","body":compare("eq",get(var("row"),"/type"),const("character:identity"))},"row",get(var("row"),"/key"))),
        ("vocal_fit_keys",map_({"op":"filter","value":get(proposal,"/mechanisms"),"itemName":"row","body":compare("eq",get(var("row"),"/program"),const({"nativeFitProgram":"character.vocalIdentity"}))},"row",get(var("row"),"/key"))),
        ("profile_id", branch(compare("gt",length(var("retained_voice")),const(0)),get(var("retained_voice"),"/source/profile"),
            branch(compare("in", const("$profile"), keys(var("known"))), at(var("known"), const("$profile")),
                {"op": "identity", "namespace": var("target_namespace"), "seed": get(inputs, "/seed"), "stream": "E09-owned-profile"}))),
        ("ids", object_(var("keys"), "key", var("key"), branch(and_(compare("gt",length(var("retained_voice")),const(0)),compare("in",var("key"),var("retained_identity_keys"))),
            get(var("retained_voice"),"/source/identityObject"),branch(and_(compare("gt",length(var("retained_voice")),const(0)),compare("in",var("key"),var("vocal_fit_keys"))),
                {"op":"identity","namespace":var("target_namespace"),"seed":record(seed=get(inputs,"/seed"),key=var("key"),retainedRevision=get(var("retained_voice"),"/source/revision"),
                    fit={"op":"digest","domain":"native-vocal-fit-identity","value":get(at(var("fit_catalog"),const("character.vocalIdentity")),"/value")}),"stream":"E09-enriched-vocal-mechanism"},
                branch(compare("in", var("key"), keys(var("known"))), at(var("known"), var("key")), identity))))),
        ("ids", merge(var("ids"), record(**{"$profile":var("profile_id")}))),
        ("owned", require(all_({"op": "entries", "value": var("ids")}, "pair", compare("eq", {"op": "text.slice", "value": at(var("pair"), const(1)), "start": const(0), "end": const(37)},
            concat(var("target_namespace"), const(":")))), const(True), "independent-target-semantic-authority")),
        ("mechanisms", map_(get(proposal, "/mechanisms"), "row", call("closure.mechanism", var("row"), var("ids"), var("target_namespace"), get(inputs, "/seed"), get(inputs, "/revision")))),
        ("asset_names", {"op": "unique", "value": call("closure.assets", proposal)}),
        ("assets", map_(var("asset_names"), "asset", call("closure.asset", var("asset"), get(inputs, "/revision")))),
        ("media_names", {"op":"unique", "value":call("closure.native-resources", proposal)}),
        ("assets", concat(var("assets"), map_(var("media_names"), "name", call("closure.native-resource", var("name"))))),
        ("objects", concat(rows["objects"], map_(var("mechanisms"), "item", get(var("item"), "/program")),
            flat(map_(var("fit_resources"),"item",get(var("item"),"/records"))))),
        ("assertions", rows["assertions"]), ("relations", rows["relations"]),
        ("operations", call("closure.bind-value", get(proposal, "/operations"), var("ids"))),
        ("content", call("closure.bind-value", get(proposal, "/content"), var("ids"))),
        ("data", call("closure.bind-value", get(proposal, "/data"), var("ids"))),
        ("fit_uncertainty",get(var("reconstruction"),"/uncertainty",[])),
        ("data",merge(var("data"),branch(compare("gt",length(var("reconstruction")),const(0)),record(knowledgeReconstruction=record(
            state=get(var("reconstruction"),"/state"),sourceRevision=get(inputs,"/revision"),evidence=get(var("reconstruction"),"/evidence"),
            uncertainty=var("fit_uncertainty"),sourceScopes=object_(keys(var("fit_catalog")),"name",var("name"),get(at(var("fit_catalog"),var("name")),"/sourceScope")),
            independentlyAccepted=const(False))),const({})))),
        *([("character",branch(or_(compare("gt",length(var("reconstruction")),const(0)),compare("gt",length(var("retained_voice")),const(0))),call("closure.character-voice",var("objects"),var("content"),var("operations"),
            var("data"),var("fit_catalog"),get(proposal,"/mechanisms"),var("ids"),var("retained_voice")),record(objects=var("objects"),content=var("content"),operations=var("operations"),data=var("data"),uncertainty=const([])))),
            ("objects",get(var("character"),"/objects")),("content",get(var("character"),"/content")),("operations",get(var("character"),"/operations")),
            ("data",get(var("character"),"/data")),("fit_uncertainty",concat(var("fit_uncertainty"),get(var("character"),"/uncertainty")))] if derivative == "K01" else []),
        ("data", merge(var("data"),record(constructionIdentityMap=var("ids")),
            branch(compare("eq",get(inputs,"/objective/collectionSource",None),const(None)),const({}),
                record(collectionSource=get(inputs,"/objective/collectionSource"))))),
        ("profile_record", record(id=var("profile_id"), kind=const("Object"), type=const("asterion:profile"), payload=record(content=var("content"), data=var("data"), operations=var("operations")))),
        ("objects", concat(var("objects"), array(var("profile_record")))),
        ("mechanism_rows", map_(var("mechanisms"), "item", get(var("item"), "/mechanism"))),
        ("exports", call("closure.bind-value", get(proposal, "/exports"), var("ids"))),
        *([("vocal_export",get(var("operations"),"/character.voice",None)),
            ("vocal_export_scope",require(branch(compare("eq",var("vocal_export"),const(None)),
                {"op":"not","value":compare("in",const("character.voice"),keys(var("exports")))},
                branch(compare("in",const("character.voice"),keys(var("exports"))),compare("eq",get(var("exports"),"/character.voice/object"),var("vocal_export")),const(True))),
                const(True),"actual-Character-vocal-export-binding")),
            ("exports",branch(compare("eq",var("vocal_export"),get(var("retained_voice"),"/publicOperation",None)),
                object_({"op":"filter","value":{"op":"entries","value":var("exports")},"itemName":"pair","body":compare("ne",at(var("pair"),const(0)),const("character.voice"))},
                    "pair",at(var("pair"),const(0)),at(var("pair"),const(1))),var("exports"))),
            ("exports",merge(var("exports"),branch(and_(compare("gt",length(var("reconstruction")),const(0)),compare("ne",var("vocal_export"),const(None)),
                compare("ne",var("vocal_export"),get(var("retained_voice"),"/publicOperation",None))),
                record(**{"character.voice":record(object=var("vocal_export"),contract=get(at(var("fit_catalog"),const("character.vocalIdentity")),"/contract"),
                    policy=branch(compare("ne",get(var("retained_voice"),"/publicOperation",None),const(None)),get(var("retained_voice"),"/exports/character.voice/policy"),get(inputs,"/objective/export_policy")),
                    closureRoots=array(record(table=const("mechanisms"),id=var("vocal_export"))))}),const({}))))] if derivative == "K01" else []),
        ("resolver", require(const(derivative == "K07") if derivative == "K07" else compare("in", const("asterion.request.resolve"), keys(var("exports"))), const(True), "actual-human-request-resolver-closure")),
        ("exports", merge(var("exports"), record(**{"asterion.profile": record(object=var("profile_id"), contract=get(inputs, "/objective/profile_contract"),
            policy=get(inputs, "/objective/export_policy"), closureRoots=concat(array(record(table=const("objects"), id=var("profile_id"))),
                map_(var("mechanism_rows"), "mechanism", record(table=const("mechanisms"), id=get(var("mechanism"), "/id")))))}))),
        ("records", record(**{name: object_(var("mechanism_rows") if name == "mechanisms" else var(name), "row", get(var("row"), "/id"), var("row")) for name in groups})),
    ]
    constructed = record(portableClosure=const(True), namespace=var("target_namespace"), derivative=const(derivative), records=var("records"), content=var("content"), data=var("data"),
        operations=var("operations"), profile_id=var("profile_id"), identities=var("ids"), exports=var("exports"),
        chunks=concat(map_(var("mechanisms"), "mechanism", get(var("mechanism"), "/chunk")),map_(var("fit_resources"),"item",get(var("item"),"/chunk"))),
        ownedRoots=concat(map_(var("mechanisms"), "mechanism", get(var("mechanism"), "/ownedRoot")),
            flat(map_(var("assets"), "asset", map_(get(var("asset"), "/descriptor/chunks"), "chunk", get(var("chunk"), "/chunk")))),
            map_(var("fit_resources"),"item",get(var("item"),"/ownedRoot")),get(var("retained_voice"),"/closureRoots",[])),
        assetTransfers=var("assets"), uncertainty=concat(get(proposal, "/uncertainty"),var("fit_uncertainty")), evidence=get(inputs, "/evidence"),
        discovery=get(proposal, "/discovery"), construction=record(proposal=proposal, provider=const(namespace), sourceRevision=get(inputs, "/revision"), seed=get(inputs, "/seed"),
            retainedVocalKnowledge=var("retained_voice"),
            inducedMechanisms=map_({"op":"filter","value":var("mechanisms"),"itemName":"item",
                "body":compare("eq",get(var("item"),"/program/payload/induction/schema",None),const("asterion.induced-mechanism/1"))},
                "item",record(mechanism=get(var("item"),"/mechanism/id"),program=get(var("item"),"/program/id"),
                    witness=get(var("item"),"/program/payload/induction"))),
            reconstruction=record(fittedKnowledge=var("fit_catalog"),uses=map_(var("fit_uses"),"use",record(
                mechanism=at(var("ids"),get(var("use"),"/key")),fits=get(var("use"),"/fits"))),
                resourceUses=map_(var("used_fit_resources"),"name",record(name=var("name"),object=call("closure.fit-resource-id",var("name"),const("asset")))),
                sourceRevision=get(inputs,"/revision"),independentlyAccepted=const(False))),
        acceptance=const("requires-private-materialization-and-independent-evaluation"))
    return {"schema": "asterion.program/1", "numericPolicy": "strict-reference-v1", "functions": functions,
            "body": bind(values, record(nativeCandidate=constructed, derivative=const(derivative), sourceRevision=get(inputs, "/revision"),
                state=const("unaccepted-native-closure"), canonicalWrite=const(False), acquisitionPerformed=const(False)))}
