"""E03-owned bounded skin acquisition and untouched numerical pose checks.

Source support, Dirichlet seeds and semantic joint anchors are emitted by the
owned geometric reconstruction mechanism. Heldout pose cases never participate
in the harmonic solve. Their numeric checks establish the requested deformation
predicates, not source authenticity, intended anatomy or empirical acceptance.
Those remain independently evaluated through the file's acceptance machinery.
"""
from __future__ import annotations

from copy import deepcopy
import math
from .contracts import OwnedFault
from .resolver import object_schema
from .resolver_native import const,var,record,get,bind,call,compare,branch,map_,filter_,concat,merge,function,require
from .construction_native import flat
from .production_native import length,integer


def skin_policy(value):
    counts=("maximumVertices","maximumFaces","maximumJoints","maximumInfluences","maximumComponents","maximumPoses",
        "maximumIterations","maximumPairChecks","maximumPolarIterations")
    positive=("minimumEdgeLength","minimumDoubleArea","minimumScale","maximumScale","weightTolerance","quaternionTolerance",
        "matrixTolerance","inverseTolerance","polarTolerance","solverTolerance","minimumEdgeRatio","maximumEdgeRatio",
        "minimumAreaRatio","maximumAreaRatio")
    fields=set(counts+positive)|{"maximumDualLinearDifference"}
    if not isinstance(value,dict) or not fields<=set(value) or set(value)-fields-{"continuousCapPoseChecks"}:
        raise OwnedFault("invalid_resource_profile","Native rig acquisition requires every actual solver, memory, deformation and export tolerance")
    if "continuousCapPoseChecks" in value:
        config=value["continuousCapPoseChecks"]
        limits={"schema","maximumIntervalCells","maximumPairIntervalCells","maximumSubdivisionDepth","maximumSweptPairs"}
        if not isinstance(config,dict) or set(config)!=limits or config["schema"] not in {"asterion.native-decoded-cap-affine-path-proof/1",
                "asterion.native-decoded-cap-affine-or-common-rigid-path-proof/1","asterion.native-decoded-cap-local-arc-path-proof/1",
                "asterion.native-decoded-cap-relative-rig-path-proof/1","asterion.native-decoded-cap-relative-trs-path-proof/1",
                "asterion.native-decoded-cap-directed-trs-path-proof/1"}:
            raise OwnedFault("invalid_resource_profile","Continuous decoded cap coverage needs the signed path and proof budgets")
        if any(type(config[k]) is not int or config[k]<=0 for k in limits-{"schema"}) or config["maximumSubdivisionDepth"]>24:
            raise OwnedFault("invalid_resource_profile","Continuous cap proof limits must be positive and bounded")
        if type(value["maximumPairChecks"]) is not int or config["maximumSweptPairs"]>value["maximumPairChecks"]:
            raise OwnedFault("invalid_resource_profile","Continuous cap sweep cannot exceed the native rig pair admission")
    if any(type(value[k]) is not int or value[k]<=0 for k in counts):
        raise OwnedFault("invalid_resource_profile","Actual native rig work and influence bounds must be explicit")
    if any(type(value[k]) not in (int,float) or not math.isfinite(value[k]) or value[k]<=0 for k in positive):
        raise OwnedFault("invalid_resource_profile","Actual rig numerical tolerances must be finite and positive")
    difference=value["maximumDualLinearDifference"]
    if type(difference) not in (int,float) or not math.isfinite(difference) or difference<0:
        raise OwnedFault("invalid_resource_profile","Actual conventional/native deformation error must be measured and bounded")
    if value["minimumScale"]>=value["maximumScale"] or value["minimumEdgeRatio"]>1 or value["maximumEdgeRatio"]<1 or value["minimumAreaRatio"]>1 or value["maximumAreaRatio"]<1:
        raise OwnedFault("invalid_resource_profile","Rig constraints must admit their actual undeformed source")
    if any(value[k]>=1 for k in ("weightTolerance","quaternionTolerance","inverseTolerance")):
        raise OwnedFault("invalid_resource_profile","Actual normalized rig tolerances must preserve their invariants")
    return deepcopy(value)


def skin_schema(base,policy,limits):
    p=skin_policy(policy)
    label={"type":"string","minLength":1,"maxLength":limits["label_bytes"]}
    scalar={"type":"number","maxDigits":24}
    integer={"type":"integer","minimum":0,"maxDigits":20}
    vertex={**integer,"maximum":limits["vertices"]-1}
    joint={**integer,"maximum":limits["joints"]-1}
    sequence=lambda item,n,minimum=0:{"type":"array","items":item,"minItems":minimum,"maxItems":n}
    vec=lambda n:sequence(scalar,n,n)
    seed=object_schema({"vertex":vertex,"joints":sequence(joint,p["maximumInfluences"],1),
        "weights":sequence({**scalar,"minimum":0,"maximum":1},p["maximumInfluences"],1)})
    component=object_schema({"component":label,"mode":{"enum":["articulated","rigid-independent"]},
        "support":sequence(sequence(joint,p["maximumInfluences"],1),limits["vertices"]),
        "seeds":sequence(seed,limits["vertices"])})
    anchor=object_schema({"joint":joint,"component":label,"samples":sequence(object_schema({"vertex":vertex,
        "weight":{**scalar,"exclusiveMinimum":0}}),limits["vertices"],1),"minimum":vec(3),"maximum":vec(3)})
    local=object_schema({"translation":vec(3),"rotation":vec(4),"scale":sequence({**scalar,"exclusiveMinimum":0},3,3)})
    pose=object_schema({"id":label,"partition":{"const":"heldout"},"independent":{"const":True},
        "evidence":sequence(label,limits["joints"],1),"joints":sequence(local,limits["joints"],1)})
    out=deepcopy(base)
    out["properties"]["rigConstruction"]=object_schema({"components":sequence(component,limits["components"]),
        "jointAnchors":sequence(anchor,limits["joints"]),"poses":sequence(pose,p["maximumPoses"])})
    out["required"]=sorted([*out["required"],"rigConstruction"])
    return out


def skin_functions(policy,limits):
    """Keep the source incidence of every fitted rig boundary through remeshing.

    The post-remeshing check uses transferred actual weights and the untouched
    pose bank; it does not rerun fitting against a different vertex numbering.
    """
    schema=skin_schema({"properties":{},"required":[]},policy,limits)["properties"]["rigConstruction"]
    component=schema["properties"]["components"]["items"]
    # This schema is derived from the actual post-reconstruction mesh. Decoder
    # proposals from an earlier vertex count cannot become skin incidence.
    dynamic=function(["asset"],bind([
        ("joint_count",length(get(var("asset"),"/joints"))),
        ("components",map_(get(var("asset"),"/components"),"part",bind([
            ("count",length(get(var("part"),"/vertices"))),
            ("support",merge(const(component["properties"]["support"]),record(minItems=var("count"),maxItems=var("count"),
                items=merge(const(component["properties"]["support"]["items"]),record(items=record(type=const("integer"),minimum=const(0),maxDigits=const(20),maximum=integer("sub",var("joint_count"),const(1)))))))),
        ],record(oneOf={"op":"array","items":[
            merge(const(component),record(properties=merge(const(component["properties"]),record(component=record(const=get(var("part"),"/id")),mode=record(const=const("articulated")),support=var("support"))))),
            merge(const(component),record(properties=merge(const(component["properties"]),record(component=record(const=get(var("part"),"/id")),mode=record(const=const("rigid-independent")),
                support=const({"type":"array","items":{"type":"null"},"maxItems":0}),seeds=const({"type":"array","items":{"type":"null"},"maxItems":0}))))),
        ]})))),
    ],merge(const(schema),record(properties=merge(const(schema["properties"]),record(components=record(type=const("array"),
        minItems=length(var("components")),maxItems=length(var("components")),items=record(oneOf=var("components")))))))))
    return {"skin.schema":dynamic,"skin.protect":function(["surface","rig"],merge(var("surface"),record(
        components=map_(get(var("surface"),"/components"),"component",bind([
            ("seeds",flat(map_(filter_(get(var("rig"),"/components"),"r",compare("eq",get(var("r"),"/component"),get(var("component"),"/component"))),"r",get(var("r"),"/seeds",[])))),
            ("anchors",flat(map_(filter_(get(var("rig"),"/jointAnchors"),"r",compare("eq",get(var("r"),"/component"),get(var("component"),"/component"))),"r",get(var("r"),"/samples")))),
        ],merge(var("component"),record(protectedVertices={"op":"unique","value":concat(
            get(var("component"),"/protectedVertices"),map_(concat(var("seeds"),var("anchors")),"p",get(var("p"),"/vertex")))})))))))}
