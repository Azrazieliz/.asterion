"""Use the existing K06 sample-times operation on editable image-native layers."""
from ..knowledge_motion import _rational, period_functions
from ..knowledge_providers import (
    At,Both,C,Call,Concat,Either,Filter,Fold,G,Len,List,L,Map,Merge,Obj,Q,R,Require,T,V,
    motion_program_functions,
)
from .production_native import scoped_request


def vector_motion_functions(policy):
    # Reuse K06's rational period solver and exact compiled sample contract.
    from .animation_vector_motion_retarget import vector_retarget_functions
    f={**motion_program_functions(),**vector_retarget_functions()}
    period_functions(f)
    define=lambda name,parameters,body:f.update({"vector.motion."+name:{"parameters":parameters,"body":body}})
    def every(rows,predicate,name="item"):
        return Q("eq",Len(Filter(rows,predicate,name)),Len(rows))
    source,samples,src=map(V,("source","times","clip"))
    field=V("field")
    driver=G(field,"/nativeDriver")
    mode=G(field,"/effect")
    fields=lambda reply:G(reply,"/result/fields")
    def invoke(clock,periods,receiver,correspondence):
        return {"op":"native.invoke","request":scoped_request(src,operation=G(src,"/operation"),
            inputs=R(times=clock,start=C({"numerator":0,"denominator":1}),end=V("duration"),
                receiver=C(None),correspondence=C(None),receiverState=receiver,correspondenceState=correspondence,
                drivers=G(src,"/drivers",C(None)),periods=periods))}
    first_last=List(At(samples,C(0)),At(samples,{"op":"integer","operator":"sub","args":[Len(samples),C(1)]}))
    target=G(field,"/target")
    layer=V("layer")
    def matches(element,selector):
        return Either(*(Q("eq",G(element,"/"+key,C(None)),selector) for key in ("id","role","feature")))
    def all_curves(value):
        return Concat(G(value,"/regions",C([])),G(value,"/paths",C([])))
    whole=lambda value,selector:Either(*(Q("eq",G(value,"/"+key,C(None)),selector) for key in ("id","role")))
    define("curves",["layer","selector"],T(whole(layer,V("selector")),all_curves(layer),
        Filter(all_curves(layer),matches(V("item"),V("selector")))))
    select=Filter(G(source,"/layers"),Both(G(layer,"/independentPlanar",C(False)),
        Q("gt",Len(Call("vector.motion.curves",layer,target)),C(0))),"layer")
    define("layer",["source","field"],At(Require(Q("eq",Len(select),C(1)),select,
        "one-actual-original-vector-layer-for-the-clipped-Motion-role"),C(0)))
    pigment=Q("eq",mode,C("pigment"))
    sample_value=G(V("item"),"/value")
    dim=T(Q("eq",mode,C("opacity")),C(1),C(2))
    opacity_units=["1","ratio","unit","unitless","opacity","coverage","normalized","normalized-opacity","opacity-factor"]
    temporal_paint=Both(Q("in",G(field,"/units"),C(["linear-rgb","srgb-unit"])),
        Q("in",G(driver,"/appearanceOperator",C(None)),C(["add","multiply"])),
        Q("in",G(driver,"/appearanceBoundary",C(None)),C(["clamp","reject"])),
        Q("eq",G(driver,"/weightKnots",C(None)),C(None)))
    compatible=Both(Q("eq",G(field,"/source"),V("pin")),
        Q("eq",G(field,"/frame"),G(source,"/frame")),
        T(V("retargeted"),Both(Q("eq",G(field,"/transfer/state"),C("native-correspondence-transferred")),
            Q("eq",G(field,"/transfer/source"),V("pin")),
            Q("eq",G(field,"/transfer/receiver/digest"),{"op":"digest","domain":"motion-receiver-state/v1",
                "value":G(V("mapping"),"/receiver")}),
            Q("eq",G(field,"/transfer/correspondence/digest"),{"op":"digest","domain":"motion-correspondence-state/v1",
                "value":G(V("mapping"),"/correspondence")})),Q("eq",G(driver,"/retarget/required",C(False)),C(False))),
        Q("eq",G(driver,"/stateLaw",C(None)),C(None)),Q("eq",G(field,"/observationPlan",C(None)),C(None)),
        Q("eq",Len(G(field,"/constraints",C([]))),C(0)),Q("eq",Len(G(field,"/forceExpressions",C([]))),C(0)),
        T(pigment,temporal_paint,T(Q("eq",mode,C("opacity")),
            Both(Q("in",G(field,"/units"),C(opacity_units)),
                 Q("eq",G(driver,"/retarget/valueKind"),C("scalar")),Q("eq",G(driver,"/weightKnots",C(None)),C(None))),
            Both(Q("eq",mode,C("displacement")),Q("eq",G(field,"/units"),C("px")),
                 Q("eq",G(driver,"/retarget/valueKind"),C("offset"))))),
        Q("eq",Len(G(field,"/samples")),Len(samples)),
        Q("eq",Map(G(field,"/samples"),G(V("item"),"/time")),samples),
        every(G(field,"/samples"),Both(
            T(pigment,Q("in",Len(sample_value),C([1,3])),Q("eq",Len(sample_value),dim)),
            Q("eq",Len(G(V("item"),"/derivative")),Len(sample_value)))))
    collect=L([
        ("layer",Call("vector.motion.layer",source,field)),
        ("rows",G(field,"/samples")),
    ],Require(compatible,
        Merge(R(layer=G(layer,"/id"),effect=mode,driver=G(field,"/id"),source=V("pin"),
            targetRole=target,frame=G(field,"/frame"),composition=G(driver,"/composition",C("exclusive")),
            weightKnots=G(driver,"/weightKnots",C(None)),samples=V("rows"),
            nativeLawDigest={"op":"digest","domain":"owned-live-vector-Motion/1","value":driver},
            period=G(driver,"/period"),periodChoice=At(V("choices"),G(field,"/id")),
            correspondenceDigest=T(V("retargeted"),{"op":"digest","domain":"E04-owned-vector-retarget-proof/v1",
                "value":G(field,"/transfer")},C(None))),
            T(pigment,R(units=G(field,"/units"),appearanceOperator=G(driver,"/appearanceOperator"),
                        appearanceBoundary=G(driver,"/appearanceBoundary")),R())),
        "vector-layer-Motion-must-be-an-owned-displacement-opacity-or-typed-pigment-law"))
    initial=V("initial")
    chosen=Obj(Map(fields(initial),L([
        ("choice",Call("motion.period-choice",driver,V("duration"),C(policy["maximumCycles"])))
    ],List(G(field,"/id"),V("choice"))),"field"))
    define("clip",["clip","source","sourcePin","times","duration"],L([
        ("initial",invoke(first_last,C(None),C(None),C(None))),
        ("pins",G(initial,"/result/source")),
        ("pin",Require(Both(Q("eq",G(V("pins"),"/namespace"),G(src,"/namespace")),
            Q("eq",G(V("pins"),"/revision"),G(src,"/revision")),
            Q("eq",G(initial,"/result/state"),C("native-sampled-fields")),
            Q("gt",Len(fields(initial)),C(0))),V("pins"),"exact-actual-compatible-K06-clip-and-source-revision")),
        ("choices",chosen),
        ("periods",Obj(Map(fields(initial),L([("choice",At(V("choices"),G(field,"/id")))],List(G(field,"/id"),
            T(G(V("choice"),"/valid"),G(V("choice"),"/period"),G(driver,"/period")))),"field"))),
        ("retargeted",Q("gt",Len(Filter(fields(initial),Either(
            Q("eq",G(G(V("item"),"/nativeDriver"),"/retarget/required",C(False)),C(True)),
            Q("ne",G(V("item"),"/frame"),G(source,"/frame"))))),C(0))),
        ("mapping",T(V("retargeted"),Call("vector.motion.retarget",source,V("sourcePin"),src,V("pin"),fields(initial)),C(None))),
        ("sampled",invoke(samples,V("periods"),G(V("mapping"),"/receiver",C(None)),G(V("mapping"),"/correspondence",C(None)))),
        ("admitted",Require(Both(Q("eq",G(V("sampled"),"/result/source"),V("pin")),
            Q("eq",G(V("sampled"),"/result/state"),C("native-sampled-fields")),
            Q("eq",G(V("sampled"),"/result/sourceAuthorityUnchanged"),C(True)),
            Q("eq",G(V("sampled"),"/result/receiverModified"),C(False)),
            Q("eq",G(V("sampled"),"/result/clock/times"),samples),
            Q("eq",Map(fields(V("sampled")),G(V("item"),"/id")),Map(fields(initial),G(V("item"),"/id")))),
            fields(V("sampled")),"complete-actual-Motion-result-on-the-shared-exact-vector-clock")),
    ],Map(V("admitted"),collect,"field")))
    clips=V("clips")
    all_fields=Fold(Map(clips,Call("vector.motion.clip",V("item"),source,V("sourcePin"),samples,V("duration"))),
        C([]),Concat(V("acc"),V("item")))
    define("fields",["clips","source","sourcePin","times","duration"],Require(Both(
        Q("le",Len(clips),C(policy["limits"]["motion_sources"])),
        Q("eq",Len({"op":"unique","value":Map(clips,R(namespace=G(V("item"),"/namespace"),
            revision=G(V("item"),"/revision"),operation=G(V("item"),"/operation")))}),Len(clips))),
        L([("fields",all_fields)],
            Require(Q("le",Len(V("fields")),C(policy["limits"]["drivers"])),V("fields"),"bounded-actual-clipped-vector-law-incidence")),
        "bounded-distinct-exact-K06-vector-clip-roster"))
    names=("motion.gcd","motion.period","motion.rational-period","motion.pair","motion.ratio","motion.floor-ratio",
        "motion.ceil-ratio","motion.period-choice")
    return {name:entry for name,entry in f.items() if name in names or name.startswith("vector.motion.")}
