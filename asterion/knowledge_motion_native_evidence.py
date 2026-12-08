"""Phone-native Motion measurements from exact admitted originals.

An acquired observer chooses source roles and locators. Numerical positions,
pixel statistics, native animation samples and closure observations are then
read again from the actual original or signed prepared native record. Learned
target numbers cannot replace that read. Fit/selection source works remain
separate through the ordinary native reconstruction envelope.
"""
from __future__ import annotations

from .knowledge_providers import C,V,I,A,Z,Q,R,L,T,At,List,Call,Map,Filter,Fold,Len,Merge,Concat,Both,Require,Range,Obj,fail
from .owned.knowledge_reconstruction_native import G,All,Flat,Sum,Unique
from .owned.construction_native import kind_is
from .owned.production_native import resource_functions,native_invocation


def motion_source_functions(namespace,plan,operations):
    policy=plan["reconstruction_policy"]
    for key in ("maximumNativeSourceBytes","maximumPixelsPerObservation"):
        if type(policy.get(key)) is not int or policy[key]<=0:
            fail("unbounded_motion_source","Native Motion acquisition needs bounded actual original measurements",field=key)
    entries={key:operations[value] for key,value in plan["entries"].items()}
    if not {"geometry_decode","video_decode","json_decode","motion_observe"}<=entries.keys():
        fail("unavailable_motion_source_decoder","Native Motion acquisition needs its actual geometry, animation and prepared-measurement decoders")
    f=resource_functions()
    define=lambda name,args,body:f.update({"motion.source."+name:{"parameters":args,"body":body}})
    call=lambda name,*args:Call("motion.source."+name,*args)
    define("root",["row"],L([("pin",G(V("row"),"/originalMotion")),
        ("matches",Filter(I("/evidence"),Q("eq",G(V("item"),"/root"),G(V("pin"),"/sourceRoot"))))],
        Require(Both(Q("eq",Len(V("matches")),C(1)),Q("in",G(V("pin"),"/sourceRoot"),G(V("row"),"/sourceRoots"))),
            At(V("matches"),C(0)),"one-authorized-original-Motion-evidence-root")))
    invoke=lambda name,fields:G(native_invocation(namespace,entries[name],fields),"/result")
    companion=L([
        ("matches",Filter(I("/evidence"),Q("eq",G(V("item"),"/root"),G(V("clock"),"/root")))),
        ("original",Require(Q("eq",Len(V("matches")),C(1)),At(V("matches"),C(0)),"one-actual-Ugoira-clock-original")),
        ("descriptor",G(V("original"),"/native/nativeResource/descriptor")),
        ("scope",Require(Both(Q("in",G(V("clock"),"/root"),G(V("row"),"/sourceRoots")),
            Q("eq",G(V("descriptor"),"/sha256"),G(V("clock"),"/sha256")),
            Q("eq",G(V("original"),"/sha256"),G(V("clock"),"/sha256")),
            Q("le",G(V("descriptor"),"/size"),C(policy["maximumNativeSourceBytes"])),
            Q("in",G(V("row"),"/sourceWork"),G(V("original"),"/groups",G(G(V("original"),"/provenance",{}),"/groups",[])))),
            C(True),"Ugoira-clock-original-shares-the-actual-work-and-byte-pin")),
        ("read",Call("read_resource",G(V("original"),"/native/nativeResource/source"))),
        ("same",Require(Both(Q("eq",G(V("read"),"/metadata/size"),G(V("descriptor"),"/size")),
            Q("eq",{"op":"bytes.sha256","value":G(V("read"),"/bytes")},G(V("clock"),"/sha256"))),C(True),"original-Ugoira-timing-bytes-unchanged")),
        ("value",G(invoke("json_decode",R(bytes=G(V("read"),"/bytes"))),"/value"))],
        Require(Q("gt",Len(G(V("value"),"/frames")),C(0)),V("value"),"actual-original-Ugoira-frame-clock"))
    define("clock",["row","source","pin"],L([("clock",G(V("source"),"/native/clockEvidence",None))],
        Require(Q("eq",G(V("pin"),"/schedule",None),C(None)),
            T(Q("eq",V("clock"),C(None)),Require(
                Q("eq",Q("in",G(V("source"),"/mime"),C(["application/zip","application/x-ugoira"])),C(False)),
                C(None),"Ugoira-needs-its-actual-original-companion-clock"),companion),
            "learned-schedule-values-cannot-replace-an-original-clock")))
    raw=G(V("read"),"/bytes")
    decoded=T(Q("eq",V("kind"),C("animation-channel")),invoke("geometry_decode",R(bytes=raw)),
        T(Q("eq",V("kind"),C("video-region")),invoke("video_decode",R(bytes=raw,track=G(V("pin"),"/track",None),schedule=call("clock",V("row"),V("source"),V("pin")))),
            Require(Q("eq",V("kind"),C("native-json")),G(invoke("json_decode",R(bytes=raw)),"/value"),"implemented-actual-Motion-original-kind")))
    native=G(G(V("source"),"/native",{}),"/payload",G(V("source"),"/native",{}))
    original=L([("descriptor",G(V("source"),"/native/nativeResource/descriptor")),
        ("bounded",Require(Both(Q("eq",G(V("descriptor"),"/sha256"),G(V("source"),"/sha256")),
            Q("eq",G(V("descriptor"),"/size"),G(V("source"),"/bytes")),Q("le",G(V("descriptor"),"/size"),C(policy["maximumNativeSourceBytes"]))),C(True),"bounded-actual-Motion-source-identity")),
        ("read",Call("read_resource",G(V("source"),"/native/nativeResource/source"))),
        ("same",Require(Both(Q("eq",G(V("read"),"/metadata/size"),G(V("source"),"/bytes")),
            Q("eq",{"op":"bytes.sha256","value":raw},G(V("source"),"/sha256"))),C(True),"unchanged-original-Motion-bytes"))],decoded)
    define("decode",["row"],L([("pin",G(V("row"),"/originalMotion")),("kind",G(V("pin"),"/kind")),("source",call("root",V("row")))],
        Require(Q("in",G(V("row"),"/sourceWork"),G(V("source"),"/groups",G(G(V("source"),"/provenance",{}),"/groups",[]))),
            T(Q("eq",V("kind"),C("native-record")),Require(Both(Q("in",G(V("row"),"/epistemic"),C(["retained-signed-native-source","prepared-native-evidence"])),
                Q("eq",G(V("source"),"/native/nativeResource",None),C(None))),native,"inferred-observation-cannot-be-reread-as-independent-native-measurement"),original),
            "same-actual-source-work-for-native-Motion-measurement")))

    # Retain exact authored controls for actual source-curve sampling.
    channel=At(G(At(G(V("decoded"),"/animations"),G(V("pin"),"/animation")),"/channels"),G(V("pin"),"/channel"))
    cubic=Q("eq",G(V("channel"),"/interpolation"),C("CUBICSPLINE"))
    tangent_index=Z("mul",V("index"),C(3))
    animation_sample=R(time=At(G(V("channel"),"/times"),V("index")),
        value=At(G(V("channel"),"/samples"),T(cubic,Z("add",tangent_index,C(1)),V("index"))),
        incoming=T(cubic,At(G(V("channel"),"/samples"),tangent_index),C(None)),
        outgoing=T(cubic,At(G(V("channel"),"/samples"),Z("add",tangent_index,C(2))),C(None)),
        visible=Map(Range(C(0),G(V("channel"),"/sampleWidth")),C(True)),sigma=G(V("row"),"/measurementSigma"))
    define("animation",["row","decoded"],L([("pin",G(V("row"),"/originalMotion")),("channel",channel)],
        Require(Both(Q("eq",G(V("channel"),"/target"),G(V("pin"),"/target")),
            Q("le",Len(G(V("channel"),"/times")),C(policy["maximumObservations"])),Q("gt",G(V("row"),"/measurementSigma"),C(0.0))),
            Merge(V("row"),R(samples=Map(Range(C(0),Len(G(V("channel"),"/times"))),animation_sample,"index"),
                representation=C("native-3d"),originalInterpolation=G(V("channel"),"/interpolation"),
                sourceChannelPath=G(V("channel"),"/target/path"),
                extraction=R(kind=C("actual-original-native-animation-accessors"),sourceRoot=G(V("pin"),"/sourceRoot"),
                    sourceSha256=G(V("decoded"),"/sourceSha256"),target=G(V("channel"),"/target"),sourceValuesRecomputed=C(True)))),
            "actual-native-animation-target-clock-and-measurement-resolution")))

    shape=G(V("decoded"),"/frames/shape")
    offset=Z("add",Z("mul",Z("add",Z("mul",V("component"),V("frames")),G(V("sample"),"/frame")),Z("mul",V("height"),V("width"))),
        Z("add",Z("mul",At(V("pixel"),C(1)),V("width")),At(V("pixel"),C(0))))
    pixel=Require(Both(Q("eq",Len(V("pixel")),C(2)),All(V("pixel"),Both(Q("ge",V("item"),C(0)),Q("eq",Z("rem",V("item"),C(1)),C(0)))),
        Q("lt",At(V("pixel"),C(0)),V("width")),Q("lt",At(V("pixel"),C(1)),V("height"))),
        Map(C([0,1,2,3]),A("mul",C(.5),A("add",C(1.),At(G(V("decoded"),"/frames/values"),offset))),"component"),"actual-original-motion-pixel-location")
    # Per-frame masks are an attributed semantic selection, never an assertion
    # that an occluded body was observed. Alpha and all measured colour values
    # come from the original complete decoded presentation frame.
    measured=L([("pixels",G(V("sample"),"/pixels")),("unique",Unique(V("pixels")))],Require(Both(
        Q("gt",Len(V("pixels")),C(0)),Q("le",Len(V("pixels")),C(policy["maximumPixelsPerObservation"])),Q("eq",Len(V("pixels")),Len(V("unique"))),
        Q("ge",G(V("sample"),"/frame"),C(0)),Q("lt",G(V("sample"),"/frame"),V("frames"))),L([
            ("rgba",Map(V("pixels"),pixel,"pixel")),("mass",Sum(Map(V("rgba"),At(V("item"),C(3))))),
            ("visible",Q("gt",V("mass"),G(V("row"),"/minimumObservedAlphaMass"))),
            ("weights",Map(V("rgba"),T(V("visible"),A("div",At(V("item"),C(3)),V("mass")),C(0.0))))],
            R(time=At(G(V("decoded"),"/positions"),G(V("sample"),"/frame")),
                value=T(Q("eq",G(V("pin"),"/quantity"),C("position")),Map(C([0,1]),Sum(Map(Range(C(0),Len(V("pixels"))),
                    A("mul",At(V("weights"),V("i")),At(At(V("pixels"),V("i")),V("axis"))),"i")),"axis"),
                    T(Q("eq",G(V("pin"),"/quantity"),C("opacity")),List(A("div",V("mass"),Len(V("pixels")))),
                        Require(Q("eq",G(V("pin"),"/quantity"),C("color")),Map(C([0,1,2]),Sum(Map(Range(C(0),Len(V("pixels"))),
                            A("mul",At(V("weights"),V("i")),At(At(V("rgba"),V("i")),V("axis"))),"i")),"axis"),"actual-observed-Motion-pixel-quantity"))),
                visible=Map(Range(C(0),T(Q("eq",G(V("pin"),"/quantity"),C("position")),C(2),T(Q("eq",G(V("pin"),"/quantity"),C("opacity")),C(1),C(3)))),V("visible")),
                sigma=G(V("row"),"/measurementSigma"),sourceFrame=G(V("sample"),"/frame"),
                semanticSelection=C("owned-inferred-region-membership;actual-original-pixel-measurement"))),"bounded-actual-video-region-selection"))
    define("video",["row","decoded"],L([("pin",G(V("row"),"/originalMotion")),
        ("frames",At(shape,C(2))),("height",At(shape,C(3))),("width",At(shape,C(4)))],
        Require(Both(Q("eq",Len(shape),C(5)),Q("eq",At(shape,C(0)),C(1)),Q("eq",At(shape,C(1)),C(4)),
            Q("eq",Len(G(V("decoded"),"/positions")),V("frames")),Q("le",Len(G(V("pin"),"/samples")),C(policy["maximumObservations"])),
            Q("gt",G(V("row"),"/measurementSigma"),C(0.0)),Q("ge",G(V("row"),"/minimumObservedAlphaMass"),C(0.0))),
            Merge(V("row"),R(samples=Map(G(V("pin"),"/samples"),measured,"sample"),
                representation=T(Q("eq",G(V("pin"),"/quantity"),C("position")),C("native-2d"),C("appearance")),
                extraction=R(kind=C("actual-original-frame-pixels"),sourceRoot=G(V("pin"),"/sourceRoot"),
                    sourceSha256=G(V("decoded"),"/sourceSha256"),sourceValuesRecomputed=C(True)))),"actual-complete-video-clock-and-colour-domain")))
    native_value={"op":"get","value":V("decoded"),"path":G(V("pin"),"/pointer")}
    native_row=L([("actual",native_value)],Require(Both(Q("eq",G(V("actual"),"/sourceWork"),G(V("row"),"/sourceWork")),
        Q("eq",G(V("actual"),"/schema"),C("asterion.motion-measurement/1"))),
        Merge(V("row"),G(V("actual"),"/measurement"),R(**{key:G(V("row"),"/"+key) for key in
            ("id","system","sourceWork","partition","sourceRoots","sourceMeasurementRoot","extractorRevision","epistemic")}),R(extraction=R(kind=C("actual-original-or-signed-native-measurement"),
            sourceRoot=G(V("pin"),"/sourceRoot"),sourcePath=G(V("pin"),"/pointer"),sourceValuesRecomputed=C(True)))),"actual-attributed-native-motion-observation"))
    prepare=L([("pin",G(V("row"),"/originalMotion")),("decoded",call("decode",V("row")))],
        T(Q("eq",G(V("pin"),"/kind"),C("animation-channel")),call("animation",V("row"),V("decoded")),
            T(Q("eq",G(V("pin"),"/kind"),C("video-region")),call("video",V("row"),V("decoded")),native_row)))
    source_matches=Filter(I("/evidence"),Q("eq",G(V("item"),"/root"),G(V("row"),"/sourceMeasurementRoot")))
    direct=L([("sources",source_matches),("source",Require(Q("eq",Len(V("sources")),C(1)),At(V("sources"),C(0)),"one-actual-prepared-Motion-source")),
        ("matches",Filter(G(native,"/reconstructionEvidence/observations"),Q("eq",G(V("item"),"/id"),G(V("row"),"/id"))))],
        Require(Both(Q("in",G(V("row"),"/epistemic"),C(["retained-signed-native-source","prepared-native-evidence"])),
            Q("eq",Len(V("matches")),C(1)),Q("eq",G(At(V("matches"),C(0)),"/sourceWork"),G(V("row"),"/sourceWork"))),
            Merge(V("row"),At(V("matches"),C(0)),R(**{key:G(V("row"),"/"+key) for key in
                ("id","system","sourceWork","partition","sourceRoots","sourceMeasurementRoot","extractorRevision","epistemic")}),
                R(extraction=R(kind=C("actual-original-or-signed-native-measurement"),sourceRoot=G(V("source"),"/root"),
                    sourcePath=C("/reconstructionEvidence/observations"),sourceValuesRecomputed=C(True)))),
            "inferred-Motion-targets-require-actual-original-source-extraction"))
    from .knowledge_motion_native_observer import native_observer_functions
    f.update(native_observer_functions(namespace,plan,operations))
    # Partition by the byte and capture lineage exposed by the actual
    # authorized evidence descriptors, not just by caller-defined work names.
    root=V("root")
    optional_keys=List(G(V("source"),"/sha256",None),G(V("source"),"/source_hash",None),
        G(V("source"),"/provenance/originalSha256",None))
    nonempty=lambda value:T(kind_is(value,"string"),Q("gt",Len(value),C(0)),C(False))
    define("capture-keys",["root"],L([
        ("matches",Filter(I("/evidence"),Q("eq",G(V("item"),"/root"),root))),
        ("source",Require(Q("eq",Len(V("matches")),C(1)),At(V("matches"),C(0)),"actual-pinned-Motion-capture-descriptor")),
        ("lineage",G(V("source"),"/provenance/captureLineage",[]))],
        Concat(List(R(kind=C("root"),value=root)),
            Map(Filter(optional_keys,nonempty(V("item"))),R(kind=C("original-byte-identity"),value=V("item"))),
            Map(Filter(V("lineage"),nonempty(V("item"))),R(kind=C("capture-lineage"),value=V("item"))))))
    capture_roots=List(G(V("row"),"/originalMotion/sourceRoot",G(V("row"),"/sourceMeasurementRoot",None)))
    links=Flat(Map(V("rows"),Map(Flat(Map(capture_roots,call("capture-keys",V("item")))),
        R(key=V("item"),partition=G(V("row"),"/partition"))),"row"))
    keys=Map(V("links"),G(V("item"),"/key"))
    define("disjoint-captures",["rows"],L([("links",links)],
        Require(Q("eq",Len(Unique(V("links"))),Len(Unique(keys))),V("rows"),
            "one-original-capture-cannot-cross-Motion-acquisition-partitions")))
    define("prepare",["rows"],Call("motion.source.observe-rows",Map(call("disjoint-captures",V("rows")),
        T(Q("eq",G(V("row"),"/originalMotion",None),C(None)),direct,prepare),"row")))
    return f
