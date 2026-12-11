"""Owned compiler for grouped E08 case fitting under an exact reviewer pin."""
from __future__ import annotations

import re
from copy import deepcopy

from ..knowledge_providers import C,V,I,Q,R,L,At,Map,Len,Both,Require,Program,fail
from .knowledge_reconstruction_native import G
from .production_native import scoped_request

SHA=re.compile(r"[0-9a-f]{64}")


def pregraph_fit_policy(policy):
    required={"schema","producer","taxonomy","reviewer","orderedFamilies","maximumCases","maximumPatterns",
        "maximumFamilies","minimumClassWorks","simultaneousErrorProbability","maximumConditionalError"}
    if (not isinstance(policy,dict) or set(policy)!=required
            or policy["schema"]!="asterion.pregraph-group-likelihood-policy/1"):
        fail("invalid_calibration_policy","Expected the concrete grouped pregraph identity calibration scope")
    for role in ("producer","taxonomy","reviewer"):
        pin=policy[role]
        fields={"namespace","revision",*({"mechanism"} if role=="producer" else set())}
        if (not isinstance(pin,dict) or set(pin)!=fields or not all(isinstance(pin[k],str) and pin[k] for k in fields)
                or not SHA.fullmatch(pin["revision"])):
            fail("invalid_calibration_policy","Exact signed independent reviewer, producer and K07 pins required",role=role)
    if len({policy[k]["namespace"] for k in ("producer","taxonomy","reviewer")})!=3:
        fail("invalid_calibration_policy","Calibration reviewer cannot be the producer or K07")
    fields=("maximumCases","maximumPatterns","maximumFamilies")
    if any(type(policy[k]) is not int or policy[k]<=0 for k in fields) or policy["maximumPatterns"]>policy["maximumCases"]:
        fail("invalid_calibration_policy","Declare the bounded native fitting frontier")
    works=policy["minimumClassWorks"]
    if (not isinstance(works,dict) or set(works)!={"fit","selection","evaluation"}
            or any(type(n) is not int or not 1<=n<=policy["maximumCases"] for n in works.values())):
        fail("invalid_calibration_policy","Declare independent positive and negative class support in all phases")
    if any(type(policy[k]) not in (int,float) or not 0<policy[k]<1
            for k in ("simultaneousErrorProbability","maximumConditionalError")):
        fail("invalid_calibration_policy","Declare explicit trusted conditional error and simultaneous risk")
    families=policy["orderedFamilies"]
    if (not isinstance(families,list) or not 1<=len(families)<=policy["maximumFamilies"]
            or any(not isinstance(row,dict) or set(row)!={"family","calibration"}
                or not isinstance(row["family"],str) or not row["family"]
                or not isinstance(row["calibration"],str) or not SHA.fullmatch(row["calibration"]) for row in families)
            or len({row["family"] for row in families})!=len(families)):
        fail("invalid_calibration_policy","Declare the exact ordered K07 subject cue group and its observation calibration revisions")
    return deepcopy(policy)


def pregraph_fit_program(policy):
    policy=pregraph_fit_policy(policy)
    sources=I("/reviewedCases")
    handle=V("handle")
    record=At(G(V("page"),"/records"),C(0))
    case=G(V("row"),"/payload/case")
    reviewed=L([
        ("bound",Require(Both(*[Q("eq",G(handle,"/"+key),C(policy["reviewer"][key]))
                               for key in ("namespace","revision")]),handle,"independently-authorized-exact-reviewer-pin")),
        ("page",{"op":"native.query","request":scoped_request(V("bound"),operation=C("get"),kind=C("objects"),
                                                               id=G(handle,"/object"),pointer=C(""))}),
        ("row",Require(Both(G(V("page"),"/complete"),Q("eq",Len(G(V("page"),"/records")),C(1))),
                        record,"actual-signed-independent-pregraph-review")),
    ],Require(Both(Q("eq",G(V("row"),"/type"),C("recognition:grouped-pregraph-case")),
                    Q("eq",G(V("row"),"/id"),G(handle,"/object")),
                    Q("eq",G(V("row"),"/payload/schema"),C("asterion.independently-reviewed-pregraph-case/1")),
                    Q("eq",G(case,"/producer"),C(policy["producer"])),
                    Q("eq",G(case,"/taxonomy"),C(policy["taxonomy"]))),
        R(case=case,partition=G(V("row"),"/payload/partition"),reviewer=C(policy["reviewer"]),
            signedRecordDigest={"op":"digest","domain":"independently-reviewed-pregraph-case","value":V("row")}),
        "actual-frozen-independent-pregraph-case-and-phase"))
    return Program(L([
        ("sources",Require(Both(Q("gt",Len(sources),C(0)),Q("le",Len(sources),C(policy["maximumCases"]))),
                           sources,"bounded-independent-pregraph-cases")),
        ("rows",Map(V("sources"),reviewed,"handle")),
        ("fit",{"op":"statistics.fit-pregraph-group-likelihood","observations":V("rows"),"policy":C(policy)}),
    ],R(state=G(V("fit"),"/state"),revision=G(V("fit"),"/revision",None),
        calibration=G(V("fit"),"/calibration",None),reason=G(V("fit"),"/reason",None),
        canonicalWrite=C(False),promoted=C(False))))
