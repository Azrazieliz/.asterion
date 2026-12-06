"""E02-owned calibrated construction, transport and display realization.

Native image generation remains a separate complete path. This optional spatial
route constructs an actual independent spectral scene with E02's own model,
uses real camera/material/light transport, and preserves both the radiometric
state and the exact display conversion. It does not substitute a viewer's
approximate lights for physical inference or silently accept Monte Carlo noise.
"""
from __future__ import annotations

from .contracts import OwnedFault
from .resolver import object_schema
from .resolver_native import const,var,record,array,get,at,bind,call,compare,branch,map_,concat,merge,require,function
from .production_native import arithmetic,integer,length,native_invocation,native_result,uuid_functions,value_functions,resource_functions
from .construction_native import native_functions,condition_bindings,range_,flat,and_


def physical_schema(limits, spectral_count):
    number={"type":"number","maxDigits":20}
    positive={**number,"minimum":1e-12}
    nonnegative={**number,"minimum":0}
    integer_={"type":"integer","minimum":0,"maxDigits":20}
    arr=lambda row,n,minimum=0:{"type":"array","items":row,"minItems":minimum,"maxItems":n}
    vector=lambda n:arr(number,n,n)
    spectral=lambda row:arr(row,spectral_count,spectral_count)
    medium=object_schema({"absorptionPerMeter":spectral(nonnegative),"scatteringPerMeter":spectral(nonnegative),
        "anisotropy":spectral({**number,"minimum":-0.999999,"maximum":0.999999}),"refractiveIndex":spectral(positive)})
    material=object_schema({"kind":{"enum":["diffuse","conductor","dielectric"]},"albedo":spectral({**number,"minimum":0,"maximum":1}),
        "refractiveIndex":spectral(positive),"extinctionCoefficient":spectral(nonnegative),"emissionRadiance":spectral(nonnegative),
        "roughness":{**number,"minimum":0,"maximum":1},"twoSidedEmission":{"type":"boolean"},
        "interiorMedium":{"oneOf":[{"type":"null"},{**integer_,"maximum":limits["media"]-1}]}})
    triangle=object_schema({"vertices":arr(vector(3),3,3),"material":{**integer_,"maximum":limits["materials"]-1},
        "object":{**integer_,"maximum":limits["objects"]-1}})
    camera=object_schema({"lengthUnit":{"const":"m"},"projection":{"const":"thin-lens"},"position":vector(3),"target":vector(3),"up":vector(3),
        "focalLength":positive,"sensorWidth":positive,"sensorHeight":positive,"focusDistance":positive,"apertureRadius":nonnegative,
        "principalPoint":vector(2),"radialDistortion":vector(3),"tangentialDistortion":vector(2),
        "inverseDistortionTolerance":positive,"inverseDistortionIterations":{**integer_,"minimum":1,"maximum":limits["lens_iterations"]},
        "containingMedia":arr(object_schema({"object":{**integer_,"maximum":limits["objects"]-1},"medium":{**integer_,"maximum":limits["media"]-1}}),limits["media"])})
    scene=object_schema({"lengthUnit":{"const":"m"},"spectralUnit":{"const":"per-nm"},
        "triangles":arr(triangle,limits["triangles"],1),"materials":arr(material,limits["materials"],1),"media":arr(medium,limits["media"]),
        "environmentRadiance":spectral(nonnegative),"pointLights":arr(object_schema({"position":vector(3),"spectralIntensity":spectral(nonnegative)}),limits["point_lights"])})
    return object_schema({"scene":scene,"camera":camera,"uncertainty":nonnegative,
        "evidence":arr({"type":"string","minLength":1,"maxLength":limits["evidence_bytes"]},limits["evidence_roots"]),
        "unobserved":arr({"type":"string","minLength":1,"maxLength":limits["evidence_bytes"]},limits["unobserved_regions"])})


def radiance_program(namespace,plan,operations):
    entries={name:operations[operation] for name,operation in plan["entries"].items()}
    required={"context","construction_labels","construction_fields","physical_scene","physical_source","source_decode","transport","physical_export"}
    if not required<=entries.keys():
        raise OwnedFault("incomplete_plan","Physical realization lacks an actual owned scene, optics or transport closure")
    functions={**uuid_functions(),**value_functions(),**resource_functions(),**native_functions(namespace,plan,entries)}
    inputs={"op":"input","path":""}
    height,width=plan["extent"]
    source_count=plan["physical_context_count"]
    native_count=plan["context_shape"][1]+plan["construction_profile"]["nodes"]
    actual_source=bind([
        ("handle",require(compare("eq",length(var("source_handles")),const(1)),at(var("source_handles"),const(0)),"one-calibrated-source-image")),
        ("raw",call("read_resource",var("handle"))),
        ("image",get(native_invocation(namespace,entries["source_decode"],record(bytes=get(var("raw"),"/bytes"))),"/result")),
        ("fields",get(native_invocation(namespace,entries["physical_source"],record(media=get(var("image"),"/pixels"))),"/result/outputs/context")),
    ],record(context=var("fields"),mask=const([1.0]*source_count),source=var("handle"),sourceSha256=get(var("image"),"/sourceSha256")))
    # Masked zero fields mean no supplied reference. They are never presented
    # as acquired content or a substitute for any materialized parameter.
    no_source=record(context=const({"shape":[1,source_count,plan["context_width"]],"values":[0.0]*(source_count*plan["context_width"])}),
        mask=const([0.0]*source_count),source=const(None),sourceSha256=const(None))
    inference=bind([
        ("proposals",get(native_invocation(namespace,entries["physical_scene"],record(
            context_tensor=record(shape=const([1,native_count+source_count,plan["context_width"]]),
                values=concat(get(var("encoded"),"/context/values"),get(var("source"),"/context/values"))),
            context_mask=record(shape=const([1,1,1,native_count+source_count]),values=concat(get(var("encoded"),"/mask/values"),get(var("source"),"/mask"))))),"/result")),
    ],get(call("choose",var("proposals"),get(inputs,"/seed"),get(inputs,"/deterministic")),"/value"))
    linear=arithmetic("max",const(0.0),arithmetic("mul",var("sample"),get(inputs,"/exposure")))
    tone=branch(compare("eq",get(inputs,"/toneMapping"),const("linear")),linear,
        require(compare("eq",get(inputs,"/toneMapping"),const("reinhard")),arithmetic("div",linear,arithmetic("add",const(1.),linear)),"owned-explicit-display-transfer"))
    srgb=branch(compare("le",var("linear"),const(0.0031308)),arithmetic("mul",var("linear"),const(12.92)),
        arithmetic("sub",arithmetic("mul",const(1.055),arithmetic("pow",var("linear"),const(1/2.4))),const(0.055)))
    functions["radiance.display"] = function(["sample"],bind([("linear",tone)],srgb))
    values=[
        ("encoded",get(native_invocation(namespace,entries["context"],record(text=get(inputs,"/instruction"))),"/result")),
        *condition_bindings(inputs),
        ("source_handles",get(inputs,"/nativeInputs/source",[])),
        ("source",branch(compare("eq",length(var("source_handles")),const(0)),no_source,actual_source)),
        ("physical",branch(compare("eq",get(inputs,"/physicalScene",None),const(None)),inference,get(inputs,"/physicalScene"))),
        ("seed_bytes",{"op":"digest","domain":"owned-E02-spectral-transport","bytes":True,"value":record(seed=get(inputs,"/seed"),scene=var("physical"),revision=get(inputs,"/revision"))}),
        ("transport",get(native_invocation(namespace,entries["transport"],record(scene=get(var("physical"),"/scene"),camera=get(var("physical"),"/camera"),extent=const([width,height]),seed=var("seed_bytes"))),"/result")),
        ("display_policy",require(compare("gt",get(inputs,"/exposure"),const(0)),const(True),"positive-explicit-sensor-display-exposure")),
        ("display",record(shape=const([1,3,height,width]),values=map_(get(var("transport"),"/radiance/values"),"sample",call("radiance.display",var("sample"))))),
        ("output",get(native_invocation(namespace,entries["physical_export"],record(media=var("display"))),"/result")),
    ]
    construction=record(physical=var("physical"),radiance=get(var("transport"),"/radiance"),varianceOfMean=get(var("transport"),"/varianceOfMean"),
        transport=get(var("transport"),"/transport"),clock=get(var("transport"),"/clock"),reference=var("source"),
        nativeConstruction=get(var("construction_context"),"/retained"),display=record(exposure=get(inputs,"/exposure"),toneMapping=get(inputs,"/toneMapping"),encoding=const("sRGB")),
        ownedOperations=const(entries),seed=get(inputs,"/seed"),empiricalAcceptance=const("pending"))
    body=bind(values,native_result("E02",namespace,plan,payload=record(width=const(width),height=const(height),radiometricConstruction=var("physical"),
        transport=get(var("transport"),"/transport")),construction=construction,encoded=var("output"),format_="png",medium="media:image"))
    return {"schema":"asterion.program/1","numericPolicy":"strict-reference-v1","functions":functions,"body":body}
