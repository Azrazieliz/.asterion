"""Lower reviewed written Methodology predicates into the signed native program.

The author document is evidence for E09 and exact source spans remain
inspectable. Only reviewed typed rules execute during construction.
"""
from __future__ import annotations

from hashlib import sha256
import re

from .knowledge_providers import At, Both, C, Either, Filter, G, I, L, Len, List, Q, R, Range, T, V, Z, fail


_SCHEMA = "asterion.written-method-rules/1"
_COMPOSED_SCHEMA = "asterion.written-method-rules/2"
_RATIO_SCHEMA = "asterion.written-method-rules/3"
_PROCEDURE_SCHEMA = "asterion.written-method-rules/4"
_MAX_BOOLEAN_DEPTH = 16
_I64_MIN, _I64_MAX = -(1 << 63), (1 << 63) - 1
_ID = re.compile(r"[A-Za-z0-9._-]{1,128}")
_COMPARATORS = {"eq", "ne", "lt", "le", "gt", "ge"}


def _exact(value, required, optional=()):
    if not isinstance(value, dict) or not set(required) <= value.keys() or value.keys() - set(required) - set(optional):
        fail("invalid_written_rule", "Expected exact reviewed written-rule fields")


def _utf8(value):
    try:
        return value.encode("utf-8")
    except (AttributeError, UnicodeError):
        fail("invalid_written_rule", "Authored text and positions must use exact UTF-8")


def bind_written_source(method, evidence, *, budget=None):
    """Attach the verified writing; the decoder emits rules, not a document copy."""
    written = [row for row in evidence if row.get("role") == "written-methodology"]
    policy = method.get("writtenPolicy")
    if not written and policy is None:
        return
    if len(written) != 1:
        fail("unbound_written_methodology", "A first written Methodology requires one exact retained source and its reviewed rules")
    selected = written[0]
    if selected.get("mime") not in {"text/plain", "text/markdown"} or not isinstance(selected.get("text"), str):
        fail("unbound_written_methodology", "Written Methodology requires an authorized UTF-8 document")
    document = selected["text"]
    raw = _utf8(document)
    if type(selected.get("bytes")) is not int or len(raw) != selected["bytes"] or sha256(raw).hexdigest() != selected.get("sha256"):
        fail("unbound_written_methodology", "The retained writing no longer matches the original source bytes")
    if policy is None and method.get("writtenObservationBindings") is not None:
        from .knowledge_written_induction import induce_written_rules
        policy = induce_written_rules(document, method["writtenObservationBindings"], budget=budget)
    _exact(policy, {"schema", "rules"}, {"source"})
    if "source" in policy and policy["source"] != document:
        fail("unbound_written_methodology", "The reviewed rules must preserve the exact authorized writing")
    method["writtenPolicy"] = {**policy, "source": document}


def _typed(value, name):
    return G({"op": "match", "value": value, "pattern": {"$var": "writtenTyped", "$type": name}}, "/matched")


def _predicate(rule):
    _exact(rule, {"from", "path", "op", "value"}, {"unit"})
    scope, path, op, expected = (rule[k] for k in ("from", "path", "op", "value"))
    if not isinstance(scope, str) or scope not in {"case", "native"} or not isinstance(path, str) or not path.startswith("/") \
            or len(_utf8(path)) > 2048 or re.search(r"~(?![01])", path) or not isinstance(op, str) or op not in _COMPARATORS:
        fail("invalid_written_rule", "An authored rule needs a typed evaluation path and comparator")
    if type(expected) is int and _I64_MIN <= expected <= _I64_MAX:
        kind = "integer"
    elif type(expected) is bool:
        kind = "boolean"
    elif isinstance(expected, str) and len(_utf8(expected)) <= 4096 and "\0" not in expected:
        kind = "string"
    else:
        fail("invalid_written_rule", "A rule operand must be an exact integer, boolean or bounded literal")
    if op not in {"eq", "ne"} and kind != "integer":
        fail("invalid_written_rule", "Only exact integer quantities have ordered written-rule comparators")

    observed = G(I("/context" if scope == "case" else "/native"), path, C(None))
    if "unit" in rule:
        unit = rule["unit"]
        if kind != "integer" or not isinstance(unit, str) or not unit.strip() or len(_utf8(unit)) > 64:
            fail("invalid_written_rule", "A written quantity needs an exact integer threshold and unit")
        observed = L([("writtenQuantity", observed)],
            T(Q("eq", G(V("writtenQuantity"), "/unit", C(None)), C(unit)),
              G(V("writtenQuantity"), "/value", C(None)), C(None)))
    typed = _typed(V("writtenValue"), kind)
    if kind == "integer":
        typed = T(typed, Both(Q("ge", V("writtenValue"), C(_I64_MIN)),
                             Q("le", V("writtenValue"), C(_I64_MAX))), C(False))
    return L([("writtenValue", observed)], T(typed, Q(op, V("writtenValue"), C(expected)), C(None)))


def _dimension(address, unit):
    _exact(address, {"from", "path"})
    scope, path = address["from"], address["path"]
    if scope not in ("case", "native") or not isinstance(path, str) or not path.startswith("/") \
            or len(_utf8(path)) > 2048 or re.search(r"~(?![01])", path):
        fail("invalid_written_rule", "A ratio needs an exact observed dimension")
    raw = G(I("/context" if scope == "case" else "/native"), path, C(None))
    if unit is None:
        return raw
    return L([("dimension", raw)], T(Q("eq", G(V("dimension"), "/unit", C(None)), C(unit)),
                                   G(V("dimension"), "/value", C(None)), C(None)))


def _ratio(rule):
    _exact(rule, {"left", "right", "op", "numerator", "denominator"}, {"unit"})
    n, d, op = (rule[k] for k in ("numerator", "denominator", "op"))
    if type(n) is not int or type(d) is not int or not 1 <= n <= _I64_MAX or not 1 <= d <= _I64_MAX \
            or not isinstance(op, str) or op not in _COMPARATORS:
        fail("invalid_written_rule", "A written proportion needs a positive exact ratio and comparator")
    unit = rule.get("unit")
    if "unit" in rule and (not isinstance(unit, str) or not unit.strip() or len(_utf8(unit)) > 64):
        fail("invalid_written_rule", "A written proportion needs a valid common unit")

    # Compare left*d with right*n. Neither product need fit an i64 or a
    # JSON number. Carry base-2^31 limbs using only existing VM exact integers.
    mask = (1 << 31) - 1
    def product(term, multiplier, prefix):
        carry, bindings, digits = C(0), [], []
        scale = [(multiplier >> (31 * j)) & mask for j in range(3)]
        for position in range(5):
            accum = carry
            for j in range(3):
                k = position - j
                if 0 <= k < 3 and scale[k]:
                    piece = Z("and", Z("shr", term, C(31 * j)), C(mask))
                    accum = Z("add", accum, Z("mul", piece, C(scale[k])))
            key = prefix + str(position)
            bindings.append((key, accum))
            digits.append(Z("and", V(key), C(mask)))
            carry = Z("shr", V(key), C(31))
        return bindings, [*digits, carry]

    a, left = product(V("ratioLeft"), d, "ratioL")
    b, right = product(V("ratioRight"), n, "ratioR")
    order = C(0)
    for x, y in zip(left, right):
        order = T(Q("eq", x, y), order, T(Q("lt", x, y), C(-1), C(1)))
    def admitted(name, minimum):
        value = V(name)
        return T(_typed(value, "integer"), Both(Q("ge", value, C(minimum)),
                                               Q("le", value, C(_I64_MAX))), C(False))
    return L([("ratioLeft", _dimension(rule["left"], unit)), ("ratioRight", _dimension(rule["right"], unit))],
        T(Both(admitted("ratioLeft", 0), admitted("ratioRight", 1)),
            L([*a, *b], Q(op, order, C(0))), C(None)))


def _procedure(rule):
    _exact(rule, {"trace", "before", "after"})
    before, after = rule["before"], rule["after"]
    if not all(isinstance(step, str) and step.strip() and len(_utf8(step)) <= 4096 and "\0" not in step
               for step in (before, after)) or before == after:
        fail("invalid_written_rule", "Procedural order must refer to two distinct exact step identities")
    trace = _dimension(rule["trace"], None)
    def positions(step):
        return Filter(Range(C(0), Len(V("writtenOrder"))),
                      Q("eq", At(V("writtenOrder"), V("stepIndex")), C(step)), "stepIndex")
    # Require both steps to have been observed exactly once. Absence or a
    # repeated identity (for example a repair loop) is not evidence of order.
    return L([("writtenOrder", trace)],
        T(_typed(V("writtenOrder"), "array"),
          L([("invalidSteps", Filter(V("writtenOrder"), Q("eq", _typed(V("item"), "string"), C(False)))),
             ("beforeSteps", positions(before)), ("afterSteps", positions(after))],
            T(Both(Q("eq", Len(V("invalidSteps")), C(0)),
                   Q("eq", Len(V("beforeSteps")), C(1)), Q("eq", Len(V("afterSteps")), C(1))),
              Q("lt", At(V("beforeSteps"), C(0)), At(V("afterSteps"), C(0))), C(None))), C(None)))


def _condition(rule, version, depth=0):
    """Lower authored Boolean structure without treating missing facts as false."""
    if depth > _MAX_BOOLEAN_DEPTH:
        fail("invalid_written_rule", "Authored expression nesting exceeds the admitted depth")
    if version >= 2 and isinstance(rule, dict) and len(rule) == 1:
        key, value = next(iter(rule.items()))
        if key == "ratio" and version >= 3:
            return _ratio(value)
        if key == "procedure" and version >= 4:
            return _procedure(value)
        if key == "not":
            child = _condition(value, version, depth + 1)
            return L([("writtenChild", child)],
                T(Q("eq", V("writtenChild"), C(None)), C(None), Q("eq", V("writtenChild"), C(False))))
        if key in {"all", "any"}:
            if not isinstance(value, list) or not value:
                fail("invalid_written_rule", "Authored Boolean groups must have operands")
            rows = List(*(_condition(child, version, depth + 1) for child in value))
            decisive = key == "any"
            return L([("writtenChildren", rows)], T(Q("in", C(decisive), V("writtenChildren")), C(decisive),
                T(Q("in", C(None), V("writtenChildren")), C(None), C(not decisive))))
    return _predicate(rule)


def compile_written_evaluation(policy):
    """Emit the real native VM expression used by production and Laboratory."""
    _exact(policy, {"schema", "source", "rules"})
    source = _utf8(policy["source"])
    rules = policy["rules"]
    schemas = (_SCHEMA, _COMPOSED_SCHEMA, _RATIO_SCHEMA, _PROCEDURE_SCHEMA)
    if policy["schema"] not in schemas or not policy["source"].strip() or not isinstance(rules, list) or not 1 <= len(rules) <= 4096:
        fail("invalid_written_methodology", "Expected a written Methodology and an admitted rule collection")
    version = schemas.index(policy["schema"]) + 1
    seen, rows = set(), []
    for rule in rules:
        _exact(rule, {"id", "kind", "span", "condition"}, {"exceptions"})
        identity, kind, span = (rule[k] for k in ("id", "kind", "span"))
        if not isinstance(identity, str) or not _ID.fullmatch(identity) or identity in seen or kind not in ("constraint", "preference"):
            fail("invalid_written_rule", "An authored rule needs a unique identifier and an explicit obligation")
        seen.add(identity)
        _exact(span, {"startByte", "endByte"})
        start, end = span["startByte"], span["endByte"]
        if type(start) is not int or type(end) is not int or not 0 <= start < end <= len(source):
            fail("unanchored_written_rule", "Reviewed rules must address their exact source span")
        try:
            if not source[start:end].decode("utf-8").strip():
                fail("unanchored_written_rule", "A written rule cannot point to an empty source span")
        except UnicodeDecodeError:
            fail("unanchored_written_rule", "A written rule cannot split a source character")

        exceptions = rule.get("exceptions", [])
        if not isinstance(exceptions, list) or len(exceptions) > 64 or ("exceptions" in rule and not exceptions):
            fail("invalid_written_rule", "Written-rule exceptions require a nonempty admitted list")
        values = List(*(_condition(exception, version) for exception in exceptions))
        first = C(None)
        for index in reversed(range(len(exceptions))):
            first = T(Q("eq", {"op":"at","value":V("writtenExceptions"),"key":C(index)}, C(True)), C(index), first)
        condition = _condition(rule["condition"], version)
        status = T(Q("ne", V("writtenExemption"), C(None)), C("exempt"),
            T(Q("eq", V("writtenPrimary"), C(True)), C("satisfied"),
              T(Either(Q("eq", V("writtenPrimary"), C(None)), Q("in", C(None), V("writtenExceptions"))),
                C("insufficient-observation"), C("not-satisfied"))))
        rows.append(L([("writtenPrimary", condition), ("writtenExceptions", values), ("writtenExemption", first)],
            R(rule=C(identity), kind=C(kind), span=C(span), status=status, matchedException=V("writtenExemption"))))
    failures = Filter(V("writtenTrace"), Both(Q("eq", G(V("item"), "/kind"), C("constraint")),
        Q("ne", G(V("item"), "/status"), C("exempt")),
        Q("ne", G(V("item"), "/status"), C("satisfied"))))
    return L([("writtenTrace", List(*rows))], R(schema=C("asterion.written-method-evaluation/1"),
        constraintsSatisfied=Q("eq", Len(failures), C(0)), trace=V("writtenTrace")))
