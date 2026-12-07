"""E03-owned actual multiview conditioning and editable native construction."""
from __future__ import annotations

import math
from .contracts import OwnedFault
from .resolver_native import const,var,record,array,get,at,bind,call,compare,branch,map_,concat,merge,require,function
from .production_native import arithmetic,integer,length,native_invocation,native_result,uuid_functions,value_functions,resource_functions
from .construction_native import native_functions,range_,flat,and_


def surface_program(namespace,plan,operations):
    from .geometry_import import imported_geometry_functions
    entries={name:operations[operation] for name,operation in plan["entries"].items()}
    if not {"context","construction_labels","construction_fields","reference_decode","reference_fields","structure","export"}<=entries.keys():
        raise OwnedFault("incomplete_plan","Spatial construction lacks independent acquired visual reconstruction and native structure mechanisms")
    functions={**uuid_functions(),**value_functions(),**resource_functions(),**native_functions(namespace,plan,entries),
        **imported_geometry_functions(namespace,plan,entries)}
    inputs={"op":"input","path":""}
    profile=plan["reference_profile"]
    views,count,width=profile["maximum_views"],plan["reference_context_count"],plan["context_width"]
    positions=[]
    for view in range(views):
        positions.append([(math.sin if channel%2==0 else math.cos)(view*math.exp(-math.log(10000.)*(channel//2*2)/width)) for channel in range(width)])
    conditioned=bind([
        ("handle",at(var("handles"),var("view"))),
        ("raw",call("read_resource",var("handle"))),
        ("decoded",get(native_invocation(namespace,entries["reference_decode"],record(bytes=get(var("raw"),"/bytes"))),"/result")),
        ("fields",get(native_invocation(namespace,entries["reference_fields"],record(media=get(var("decoded"),"/pixels"))),"/result/outputs/context")),
    ],record(values=map_(range_(const(count*width)),"element",arithmetic("add",at(get(var("fields"),"/values"),var("element")),
        at(at(const(positions),var("view")),integer("rem",var("element"),const(width))))),
        mask=const([1.0]*count),reference=record(handle=var("handle"),sha256=get(var("decoded"),"/sourceSha256"),native=get(var("decoded"),"/native"))))
    absent=record(values=const([0.0]*(count*width)),mask=const([0.0]*count),reference=const(None))
    native_count=plan["context_shape"][1]+plan["construction_profile"]["nodes"]
    values=[
        ("encoded",get(native_invocation(namespace,entries["context"],record(text=get(inputs,"/instruction"))),"/result")),
        ("imported_geometry",call("geometry.import",get(inputs,"/nativeInputs/geometry",[]),get(inputs,"/sourcePose"))),
        ("handles",get(inputs,"/nativeInputs/source",[])),
        ("view_count",require(compare("le",length(var("handles")),const(views)),length(var("handles")),"complete-multiview-resource-profile-required")),
        ("calibration_count",require(and_(compare("le",length(get(inputs,"/referenceCameras",[])),var("view_count")),
            {"op":"or","items":[compare("eq",length(get(inputs,"/referenceCameras",[])),const(0)),compare("eq",length(get(inputs,"/referenceCameras",[])),var("view_count"))]}),const(True),"every-calibrated-source-has-one-actual-camera")),
        ("construction_context",call("construction.context",record(nativeConstruction=get(inputs,"/nativeConstruction",None),referenceCameras=get(inputs,"/referenceCameras",[]),
            sourcePins=var("handles"),sourceGeometry=var("imported_geometry")),get(var("encoded"),"/context"),get(var("encoded"),"/mask"))),
        ("references",map_(range_(const(views)),"view",branch(compare("lt",var("view"),var("view_count")),conditioned,absent))),
        ("context",record(shape=const([1,native_count+views*count,width]),values=concat(get(var("construction_context"),"/context/values"),
            flat(map_(var("references"),"reference",get(var("reference"),"/values")))))),
        ("mask",record(shape=const([1,1,1,native_count+views*count]),values=concat(get(var("construction_context"),"/mask/values"),
            flat(map_(var("references"),"reference",get(var("reference"),"/mask")))))),
        ("decoded",get(native_invocation(namespace,entries["structure"],record(context_tensor=var("context"),context_mask=var("mask"))),"/result")),
        ("selected",call("choose",var("decoded"),get(inputs,"/seed"),get(inputs,"/deterministic"))),
        ("proposed_asset",get(var("selected"),"/value")),
        ("surface_fit",branch(compare("eq",get(inputs,"/surfaceFit",None),const(None)),
            record(state=const("not-requested"),asset=var("proposed_asset")),
            {"op":"geometry.fit-surface","asset":var("proposed_asset"),"cameras":get(inputs,"/referenceCameras",[]),
             "sources":map_(range_(var("view_count")),"i",get(at(var("references"),var("i")),"/reference")),"request":get(inputs,"/surfaceFit")})),
        ("asset",require({"op":"or","items":[compare("eq",get(var("surface_fit"),"/state"),const("not-requested")),
            compare("eq",get(var("surface_fit"),"/state"),const("fitted"))]},get(var("surface_fit"),"/asset"),
            "requested-independent-reprojection-fit-required-before-export")),
        ("encoded_output",get(native_invocation(namespace,entries["export"],record(media=var("asset"))),"/result")),
    ]
    construction=record(asset=var("asset"),tokens=get(var("selected"),"/tokens"),seed=get(inputs,"/seed"),
        referenceObservations=map_(var("references"),"reference",get(var("reference"),"/reference")),referenceCameras=get(inputs,"/referenceCameras",[]),
        epistemic=branch(compare("eq",var("view_count"),const(0)),const("original-construction"),const("derived-reconstruction-with-unobserved-inference")),
        surfaceFit=record(state=get(var("surface_fit"),"/state"),fitRmsSigma=get(var("surface_fit"),"/fitRmsSigma",None),
            heldoutRmsSigma=get(var("surface_fit"),"/heldoutRmsSigma",None),fitViews=get(var("surface_fit"),"/fitViews",[]),
            heldoutViews=get(var("surface_fit"),"/heldoutViews",[]),termination=get(var("surface_fit"),"/termination",None),
            acceptedIterations=get(var("surface_fit"),"/acceptedIterations",0),request=get(inputs,"/surfaceFit",None)),
        importedGeometry=var("imported_geometry"),nativeConstruction=get(var("construction_context"),"/retained"),ownedOperations=const(entries),empiricalAcceptance=const("pending"))
    body=bind(values,native_result("E03",namespace,plan,payload=merge(var("asset"),record(nativeStateRetained=const(True))),
        construction=construction,encoded=var("encoded_output"),format_="glb",medium="media:mesh"))
    return {"schema":"asterion.program/1","numericPolicy":"strict-reference-v1","functions":functions,"body":body}
