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
    angular=policy.get("angularSource")
    if angular is not None:
        from .knowledge_motion_native_angles import angle_source_functions
        f.update(angle_source_functions(policy))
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
        ("read",Call("read_animation_original",G(V("original"),"/native/nativeResource/source"))),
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
    original=L([("descriptor",G(V("source"),"/native/nativeResource/descriptor")),
        ("bounded",Require(Both(Q("eq",G(V("descriptor"),"/sha256"),G(V("source"),"/sha256")),
            Q("eq",G(V("descriptor"),"/size"),G(V("source"),"/bytes")),Q("le",G(V("descriptor"),"/size"),C(policy["maximumNativeSourceBytes"]))),C(True),"bounded-actual-Motion-source-identity")),
        ("read",Call("read_animation_original",G(V("source"),"/native/nativeResource/source")))],
        Require(Both(Q("eq",G(V("read"),"/metadata/size"),G(V("source"),"/bytes")),
            Q("eq",G(V("read"),"/resourcePin/sha256"),G(V("source"),"/sha256")),
            Q("eq",{"op":"bytes.sha256","value":raw},G(V("source"),"/sha256"))),raw,"unchanged-original-Motion-bytes"))
    define("original-bytes",["source"],original)
    native=G(G(V("source"),"/native",{}),"/payload",G(V("source"),"/native",{}))
    define("decode",["row"],L([("pin",G(V("row"),"/originalMotion")),("kind",G(V("pin"),"/kind")),("source",call("root",V("row")))],
        Require(Q("in",G(V("row"),"/sourceWork"),G(V("source"),"/groups",G(G(V("source"),"/provenance",{}),"/groups",[]))),
            T(Q("eq",V("kind"),C("native-record")),Require(Both(Q("in",G(V("row"),"/epistemic"),C(["retained-signed-native-source","prepared-native-evidence"])),
                Q("eq",G(V("source"),"/native/nativeResource",None),C(None))),native,"inferred-observation-cannot-be-reread-as-independent-native-measurement"),
                L([("bytes",call("original-bytes",V("source")))],
                    T(Q("eq",V("kind"),C("animation-channel")),invoke("geometry_decode",R(bytes=V("bytes"))),
                        Require(Q("eq",V("kind"),C("native-json")),G(invoke("json_decode",R(bytes=V("bytes"))),"/value"),
                            "implemented-actual-Motion-original-kind")))),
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
    angles=G(V("pin"),"/angularChart",None)
    fitted=V("curveSource")
    angular_body=C(None)
    if angular is not None:
        angular_body=L([
            ("selectedNode",At(G(V("decoded"),"/nodes"),G(V("channel"),"/target/node"))),
            ("axis",Require(Both(Q("eq",Len(G(angles,"/axis")),C(3)),
                Q("le",A("abs",A("sub",Call("style.dot",G(angles,"/axis"),G(angles,"/axis")),C(1.))),
                    C(angular["maximumQuaternionNormError"]))),
                Call("style.unit",G(angles,"/axis")),"actual angular Motion axis and original coordinate frame")),
            ("rest",Call("motion.angle.source-quaternion",G(V("selectedNode"),"/rotation"))),
            ("restInverse",List(*(A("neg",At(V("rest"),C(i))) for i in range(3)),At(V("rest"),C(3)))),
            ("state",Require(Both(Q("eq",G(angles,"/schema"),C("asterion.native-original-hinge-angle-chart/1")),
                Q("eq",G(V("channel"),"/target/path"),C("rotation")),Q("eq",G(V("channel"),"/sampleWidth"),C(4)),
                Q("eq",G(angles,"/frame"),G(V("row"),"/frame")),
                Q("eq",G(V("selectedNode"),"/index"),G(V("channel"),"/target/node")),
                Q("in",G(V("row"),"/units"),C(["rad",["rad"]]))),
                Fold(G(fitted,"/samples"),R(samples=C([]),last=C(None)),L([
                    ("entry",Call("motion.angle.measure",V("axis"),V("restInverse"),V("sample"),V("acc")))],
                    R(samples=Concat(G(V("acc"),"/samples"),List(G(V("entry"),"/sample"))),last=G(V("entry"),"/last"))),"sample"),
                "only actual original quaternion rotation in the selected native radian chart is admissible")),
        ],Merge(fitted,R(samples=G(V("state"),"/samples"),extraction=Merge(G(fitted,"/extraction"),R(
            angularChart=angles,actualOriginalRestRotation=G(V("selectedNode"),"/rotation"),coordinateUnits=C("rad"),
            originalQuaternionTangentsRebound=C(True))))))
    define("animation",["row","decoded"],L([("pin",G(V("row"),"/originalMotion")),("channel",channel)],
        Require(Both(Q("eq",G(V("channel"),"/target"),G(V("pin"),"/target")),
            Q("le",Len(G(V("channel"),"/times")),C(policy["maximumObservations"])),Q("gt",G(V("row"),"/measurementSigma"),C(0.0))),
            L([("curveSource",Merge(V("row"),R(samples=Map(Range(C(0),Len(G(V("channel"),"/times"))),animation_sample,"index"),
                representation=C("native-3d"),originalInterpolation=G(V("channel"),"/interpolation"),
                sourceChannelPath=G(V("channel"),"/target/path"),
                extraction=R(kind=C("actual-original-native-animation-accessors"),sourceRoot=G(V("pin"),"/sourceRoot"),
                    sourceSha256=G(V("decoded"),"/sourceSha256"),target=G(V("channel"),"/target"),sourceValuesRecomputed=C(True)))))],
                T(Q("eq",angles,C(None)),fitted,Require(C(angular is not None),angular_body,
                    "actual original hinge chart is outside this signed Motion reconstruction policy"))),
            "actual-native-animation-target-clock-and-measurement-resolution")))

    # Group all semantic selections on one admitted source and real track.
    # The native decoder now measures one display at a time and sends only the
    # compact observed positions/colors/opacity, never a full raster tensor.
    video_pin=G(V("row"),"/originalMotion")
    define("video-key",["row"],R(root=G(video_pin,"/sourceRoot"),track=G(video_pin,"/track",None)))
    region=R(quantity=G(video_pin,"/quantity"),minimumObservedAlphaMass=G(V("row"),"/minimumObservedAlphaMass"),
        samples=G(video_pin,"/samples"))
    valid_region=Both(Q("in",G(video_pin,"/quantity"),C(["position","opacity","color"])),
        Q("in",G(V("row"),"/sourceWork"),G(V("source"),"/groups",G(G(V("source"),"/provenance",{}),"/groups",[]))),
        Q("eq",G(video_pin,"/schedule",None),C(None)),
        T(Q("eq",G(V("source"),"/native/clockEvidence",None),C(None)),C(True),
            Q("in",G(V("source"),"/native/clockEvidence/root"),G(V("row"),"/sourceRoots"))),
        Q("gt",G(V("row"),"/measurementSigma"),C(0.)),
        Q("ge",G(V("row"),"/minimumObservedAlphaMass"),C(0.)))
    observed_row=L([("row",At(V("rows"),V("index"))),("samples",At(G(V("observed"),"/rows"),V("index"))),
        ("requested",G(video_pin,"/samples"))],
        Require(Both(Q("eq",Len(V("samples")),Len(V("requested"))),
            All(Range(C(0),Len(V("requested"))),Q("eq",G(At(V("samples"),V("item")),"/sourceFrame"),
                G(At(V("requested"),V("item")),"/frame")))),
            Merge(V("row"),R(samples=Map(V("samples"),Merge(V("item"),R(sigma=G(V("row"),"/measurementSigma")))),
                representation=T(Q("eq",G(video_pin,"/quantity"),C("position")),C("native-2d"),C("appearance")),
                extraction=R(kind=C("actual-original-frame-pixels"),sourceRoot=G(video_pin,"/sourceRoot"),
                    sourceSha256=G(V("observed"),"/sourceSha256"),sourceValuesRecomputed=C(True),completeOriginalClockObserved=C(True)))),
            "compact Motion measurements must correspond to the same actual requested frame ordinals"))
    define("video-batch",["rows"],L([
        ("first",At(V("rows"),C(0))),("source",call("root",V("first"))),
        ("valid",Require(All(V("rows"),Both(valid_region,Q("eq",G(V("row"),"/sourceWork"),G(V("first"),"/sourceWork"))),"row"),
            C(True),"actual shared attributed work and selectors for each original Motion observation")),
        ("schedule",call("clock",V("first"),V("source"),G(V("first"),"/originalMotion"))),
        ("bytes",call("original-bytes",V("source"))),
        ("observed",invoke("video_decode",R(bytes=V("bytes"),track=G(G(V("first"),"/originalMotion"),"/track",None),
            schedule=V("schedule"),regions=Map(V("rows"),region,"row"))))],
        Require(Both(Q("eq",G(V("observed"),"/sourceSha256"),G(V("source"),"/sha256")),
            G(V("observed"),"/completeOriginalClockObserved"),G(V("observed"),"/originalSourcePreserved"),
            Q("eq",Len(G(V("observed"),"/rows")),Len(V("rows")))),
            Map(Range(C(0),Len(V("rows"))),observed_row,"index"),"actual bounded original Motion frame clock and source identity")))
    native_value={"op":"get","value":V("decoded"),"path":G(V("pin"),"/pointer")}
    native_row=L([("actual",native_value)],Require(Both(Q("eq",G(V("actual"),"/sourceWork"),G(V("row"),"/sourceWork")),
        Q("eq",G(V("actual"),"/schema"),C("asterion.motion-measurement/1"))),
        Merge(V("row"),G(V("actual"),"/measurement"),R(**{key:G(V("row"),"/"+key) for key in
            ("id","system","sourceWork","partition","sourceRoots","sourceMeasurementRoot","extractorRevision","epistemic")}),R(extraction=R(kind=C("actual-original-or-signed-native-measurement"),
            sourceRoot=G(V("pin"),"/sourceRoot"),sourcePath=G(V("pin"),"/pointer"),sourceValuesRecomputed=C(True)))),"actual-attributed-native-motion-observation"))
    prepare=L([("pin",G(V("row"),"/originalMotion")),("decoded",call("decode",V("row")))],
        T(Q("eq",G(V("pin"),"/kind"),C("animation-channel")),call("animation",V("row"),V("decoded")),native_row))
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
    is_video=Q("eq",G(G(V("row"),"/originalMotion",{}),"/kind",None),C("video-region"))
    define("prepare",["rows"],L([
        ("rows",call("disjoint-captures",V("rows"))),
        ("videos",Filter(V("rows"),is_video,"row")),
        ("videoKeys",Unique(Map(V("videos"),call("video-key",V("item"))))),
        ("videoRows",Flat(Map(V("videoKeys"),call("video-batch",Filter(V("videos"),
            Q("eq",call("video-key",V("item")),V("key")))),"key"))),
        ("videoById",Obj(Map(V("videoRows"),List(G(V("item"),"/id"),V("item")))))],
        Call("motion.source.observe-rows",Map(V("rows"),
            T(is_video,At(V("videoById"),G(V("row"),"/id")),T(Q("eq",G(V("row"),"/originalMotion",None),C(None)),direct,prepare)),"row"))))
    return f
