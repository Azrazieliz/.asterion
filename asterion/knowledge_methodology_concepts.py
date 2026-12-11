"""Actual owned taxonomy-leaf construction, with literal/canonical separation.

A selected leaf's generators and validators execute under the file's existing
native authority. Their actual fragments become the joint constructor's native
inputs. The original taxonomy and frozen selection stay unchanged. No operation
name, descriptive fragment, or generated success flag substitutes for a call.
"""
from __future__ import annotations

from copy import deepcopy

from .knowledge_providers import (
    C, V, I, G, Q, R, L, T, At, List, Call, Map, Filter, Len, Merge, Concat,
    Both, Require, Program, keyed, fail, owned_profile_domain,
)


def compile_concept_materialization(methodology, profile_id, operations):
    """Bind every actual local signature; preserve returned native state.

    An existing state->native operation has an exact default binding. Other
    operators declare their native input expressions/result port in the leaf's
    ``constructionBindings``. Those declarations compile to calls, not prompts.
    ``kind: validate`` executes an actual predicate result between generators.
    All supplied signatures are reconciled against the enrolled owned contract.
    """
    entries = keyed(methodology["taxonomy"]["entries"])
    functions = {}
    unavailable = R(available=C(False), binding=V("binding"), contributions=C([]),
        unavailable=C("unknown-canonical-methodology-leaf"))
    for identity, entry in reversed(sorted(entries.items())):
        chain = R(available=C(True), fragment=C(entry["fragment"]), contributions=C([]), unavailable=C(None))
        declared = entry.get("constructionBindings", {})
        for ordinal, name in enumerate(entry["constructionOperations"]):
            if name not in operations:
                fail("unacquired_concept", "A selected leaf requires its actual owned construction operation", leaf=identity, operation=name)
            operation, contract = operations[name]
            if contract.get("effects"):
                fail("effectful_concept_constructor", "Temporary concept construction cannot authorize canonical or foreign state changes", leaf=identity, operation=name)
            declaration = declared.get(name)
            if declaration is None:
                if set(contract["inputs"]) != {"state"} or not {"native", "receiverModified"} <= set(contract["outputs"]):
                    fail("unbound_concept_signature", "The leaf must bind each actual native input and output of its specialist operation", leaf=identity, operation=name)
                inputs = R(state=Merge(V("state"), R(selectedBindings=List(V("binding")), conceptBinding=V("binding"),
                    fragment=G(V("prior"), "/fragment"), sharedContext=V("state"))))
                kind, result_path = "construct", "/native"
            else:
                if not isinstance(declaration, dict) or declaration.get("kind") not in ("construct", "validate"):
                    fail("unbound_concept_signature", "A specialist step needs an actual generator or validator result", leaf=identity, operation=name)
                supplied = declaration.get("inputs", {})
                if set(supplied) != set(contract["inputs"]) or any(not isinstance(value, dict) or not value.get("op") for value in supplied.values()):
                    fail("unbound_concept_signature", "A leaf's native input expressions must bind its exact declared ports", leaf=identity, operation=name)
                result_path = declaration.get("resultPath", "")
                if not result_path.startswith("/") or result_path.split("/")[1].replace("~1", "/").replace("~0", "~") not in contract["outputs"]:
                    fail("unbound_concept_signature", "The specialist result must be read from an actual output port", leaf=identity, operation=name)
                kind, inputs = declaration["kind"], R(**deepcopy(supplied))
            call = {"op": "native.invoke", "request": R(operation=C(operation), revision=C("self"), inputs=inputs,
                seed={"op": "digest", "bytes": True, "domain": "Methodology-leaf-operation-seed/v1", "value": R(
                    seed=G(V("state"), "/seed"), slot=G(V("binding"), "/slot"), leaf=C(identity), operation=C(operation), ordinal=C(ordinal))})}
            value = G(V("call"), "/result" + result_path, C(None))
            valid = Q("eq", V("value"), C(True)) if kind == "validate" else Q("ne", V("value"), C(None))
            executed = L([("fragment", G(V("prior"), "/fragment")), ("leaf", C(entry)),
                ("controls", G(V("state"), "/controls", C({}))), ("seed", G(V("state"), "/seed")),
                ("call", call), ("value", value), ("valid", valid)],
                R(available=V("valid"), fragment=G(V("prior"), "/fragment") if kind == "validate" else V("value"),
                    unavailable=T(V("valid"), C(None), C("owned-leaf-validator-rejected" if kind == "validate" else "owned-leaf-construction-unavailable")),
                    contributions=Concat(G(V("prior"), "/contributions"), List(R(leaf=C(identity), operation=C(operation), kind=C(kind),
                        nativeResult=G(V("call"), "/result"), resultPath=C(result_path), receipt=G(V("call"), "/receipt"),
                        available=V("valid"), canonicalWrite=C(False))))))
            chain = L([("prior", chain)], T(G(V("prior"), "/available"), executed, V("prior")))
        body = Require(Q("eq", G(V("binding"), "/native"), C(entry)), L([("materialized", chain)],
            R(available=G(V("materialized"), "/available"),
                binding=Merge(V("binding"), R(native=Merge(C(entry), R(fragment=G(V("materialized"), "/fragment"))),
                    materialization=G(V("materialized"), "/contributions"), taxonomyUnchanged=C(True))),
                contributions=G(V("materialized"), "/contributions"), unavailable=G(V("materialized"), "/unavailable"))),
            "selected-canonical-leaf-must-be-the-current-owned-entry")
        function = "methodology.leaf/" + identity
        functions[function] = {"parameters": ["binding", "state"], "body": body}
    # K02 must service the entire local registry. A linear if/else spine makes
    # later leaves unreachable at the VM depth limit even for a single draw.
    # Compile a balanced tree of static owned calls. Never derive a function
    # name from a caller string; preserve exact native-entry checks above.
    ordered = sorted(entries)
    def branch(start, stop):
        if start == stop:
            return unavailable
        if start + 1 == stop:
            return Call("methodology.leaf/" + ordered[start], V("binding"), V("state"))
        middle = (start + stop) // 2
        return T(Q("lt", V("ordinal"), C(middle)), branch(start, middle), branch(middle, stop))
    dispatch = L([("identity", G(V("binding"), "/identity"))],
        T(Q("in", V("identity"), C(ordered)),
            L([("ordinal", At(C({identity: i for i, identity in enumerate(ordered)}), V("identity")))],
                branch(0, len(ordered))), unavailable))
    literal = R(available=Q("ne", G(V("binding"), "/native", C(None)), C(None)), binding=V("binding"),
        contributions=List(R(kind=C("temporary-literal"), fragment=G(V("binding"), "/native", C(None)),
            evidence=G(V("binding"), "/literalEvidence", C(None)), receipt=G(V("binding"), "/literalReceipt", C(None)), canonicalAdmission=C(False))),
        unavailable=T(Q("eq", G(V("binding"), "/native", C(None)), C(None)), C("unresolved-temporary-literal"), C(None)))
    functions["methodology.materialize-binding"] = {"parameters": ["binding", "state"], "body":
        T(Q("eq", G(V("binding"), "/selection/kind"), C("canonical")), dispatch,
            Require(Q("eq", G(V("binding"), "/selection/kind"), C("temporary-literal")), literal, "explicit-canonical-or-temporary-concept-scope"))}
    rows = Map(G(I("/state"), "/selectedBindings"), Call("methodology.materialize-binding", V("item"), I("/state")))
    return Program(L([("current", owned_profile_domain(profile_id, "methodology"))],
        Require(Q("eq", G(V("current"), "/taxonomy"), C(methodology["taxonomy"])), L([("rows", rows)],
            R(state=Merge(I("/state"), R(selectedBindings=Map(V("rows"), G(V("item"), "/binding")),
                conceptMaterializations=V("rows"))), available=Q("eq", Len(Filter(V("rows"), G(V("item"), "/available"))), Len(V("rows"))),
                contributions=V("rows"), unavailable=Filter(V("rows"), {"op": "not", "value": G(V("item"), "/available")}),
                taxonomyUnchanged=C(True), canonicalMutation=C(False))), "current-owned-specialist-taxonomy")), functions)


def compile_specialist_constructor(materialization, construction, *, prepared=False):
    """Compose the complete specialist call over its retained core intelligence."""
    invoke = lambda operation, inputs: {"op": "native.invoke", "request": R(operation=C(operation), revision=C("self"), inputs=inputs,
        seed={"op": "digest", "domain": "Methodology-native-call-seed/v1", "bytes": True,
            "value": R(operation=C(operation), seed=G(I("/state"), "/seed"))})}
    construct = L([("call", invoke(construction, R(state=G(V("materialized"), "/result/state"))))],
        R(native=T(Q("eq", G(V("call"), "/result/native", C(None)), C(None)), C(None),
            Merge(G(V("call"), "/result/native"), R(conceptConstruction=R(
                bindings=G(V("materialized"), "/result/state/selectedBindings"),
                contributions=G(V("materialized"), "/result/contributions"), materializationReceipt=G(V("materialized"), "/receipt"),
                constructionReceipt=G(V("call"), "/receipt"), taxonomyUnchanged=C(True))))),
            receiverModified=C(False), concepts=G(V("materialized"), "/result"),
            **({"preparation": G(V("call"), "/result/preparation")} if prepared else {})))
    return Program(L([("materialized", invoke(materialization, R(state=I("/state"))))],
        T(G(V("materialized"), "/result/available"), construct,
            R(native=C(None), receiverModified=C(False), concepts=G(V("materialized"), "/result"),
              **({"preparation": R(state=C("unavailable-concept-materialization"), direction=C(None))} if prepared else {})))))
