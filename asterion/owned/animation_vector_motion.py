"""Use the existing K06 sample-times operation on editable image-native layers."""
from ..knowledge_motion import _rational, period_functions
from ..knowledge_providers import (
    At,Both,C,Call,Concat,Either,Filter,Fold,G,Len,List,L,Map,Obj,Q,R,Require,T,V,
    motion_program_functions,
)
from .production_native import scoped_request


def vector_motion_functions(policy):
    # Reuse K06's rational period solver and exact compiled sample contract.
    f=motion_program_functions()
    period_functions(f)
    define=lambda name,parameters,body:f.update({"vector.motion."+name:{"parameters":parameters,"body":body}})
    def every(rows,predicate,name="item"):
        return Q("eq",Len(Filter(rows,predicate,name)),Len(rows))
    source,samples,src=map(V,("source","times","clip"))
    field=V("field")
    driver=G(field,"/nativeDriver")
    mode=G(field,"/effect")
    fields=lambda reply:G(reply,"/result/fields")
    def invoke(clock,periods):
        return {"op":"native.invoke","request":scoped_request(src,operation=G(src,"/operation"),
            inputs=R(times=clock,start=C({"numerator":0,"denominator":1}),end=V("duration"),
                receiver=C(None),correspondence=C(None),receiverState=C(None),correspondenceState=C(None),
                drivers=G(src,"/drivers",C(None)),periods=periods))}
    first_last=List(At(samples,C(0)),At(samples,{"op":"integer","operator":"sub","args":[Len(samples),C(1)]}))
    target=G(field,"/target")
    layer=V("layer")
    def matches(element):
        return Either(Q("eq",G(element,"/role",C(None)),target),
            Q("eq",G(element,"/feature",C(None)),target))
    select=Filter(G(source,"/layers"),Both(G(layer,"/independentPlanar",C(False)),
        Either(Q("eq",G(layer,"/id"),target),Q("eq",G(layer,"/role",C(None)),target),
            Q("gt",Len(Filter(Concat(G(layer,"/regions",C([])),G(layer,"/paths",C([]))),matches(V("item")))),C(0)))),"layer")
    dim=T(Q("eq",mode,C("opacity")),C(1),C(2))
    compatible=Both(Q("eq",G(field,"/source"),V("pin")),
        Q("eq",G(field,"/frame"),G(source,"/frame")),
        Q("eq",G(driver,"/retarget/required",C(False)),C(False)),
        Q("eq",G(driver,"/stateLaw",C(None)),C(None)),Q("eq",G(field,"/observationPlan",C(None)),C(None)),
        Q("eq",Len(G(field,"/constraints",C([]))),C(0)),Q("eq",Len(G(field,"/forceExpressions",C([]))),C(0)),
        T(Q("eq",mode,C("opacity")),
            Both(Q("in",G(field,"/units"),C(["1","unit","opacity"])),
                 Q("eq",G(driver,"/retarget/valueKind"),C("scalar")),Q("eq",G(driver,"/weightKnots",C(None)),C(None))),
            Both(Q("eq",mode,C("displacement")),Q("eq",G(field,"/units"),C("px")),
                 Q("eq",G(driver,"/retarget/valueKind"),C("offset")))),
        Q("eq",Len(G(field,"/samples")),Len(samples)),
        Q("eq",Map(G(field,"/samples"),G(V("item"),"/time")),samples),
        every(G(field,"/samples"),Both(Q("eq",Len(G(V("item"),"/value")),dim),Q("eq",Len(G(V("item"),"/derivative")),dim))))
    collect=L([
        ("layer",At(Require(Q("eq",Len(select),C(1)),select,"one-actual-original-vector-layer-for-the-clipped-Motion-role"),C(0))),
        ("rows",G(field,"/samples")),
    ],Require(compatible,
        R(layer=G(layer,"/id"),effect=mode,driver=G(field,"/id"),source=V("pin"),
            targetRole=target,frame=G(field,"/frame"),composition=G(driver,"/composition",C("exclusive")),
            weightKnots=G(driver,"/weightKnots",C(None)),samples=V("rows"),
            nativeLawDigest={"op":"digest","domain":"owned-live-vector-Motion/1","value":driver},
            period=G(driver,"/period"),periodChoice=At(V("choices"),G(field,"/id"))),
        "vector-layer-Motion-must-be-a-same-canvas-displacement-or-uniform-opacity-law"))
    initial=V("initial")
    chosen=Obj(Map(fields(initial),L([
        ("choice",Call("motion.period-choice",driver,V("duration"),C(policy["maximumCycles"])))
    ],List(G(field,"/id"),V("choice"))),"field"))
    define("clip",["clip","source","times","duration"],L([
        ("initial",invoke(first_last,C(None))),
        ("pins",G(initial,"/result/source")),
        ("pin",Require(Both(Q("eq",G(V("pins"),"/namespace"),G(src,"/namespace")),
            Q("eq",G(V("pins"),"/revision"),G(src,"/revision")),
            Q("eq",G(initial,"/result/state"),C("native-sampled-fields")),
            Q("gt",Len(fields(initial)),C(0))),V("pins"),"exact-actual-compatible-K06-clip-and-source-revision")),
        ("choices",chosen),
        ("periods",Obj(Map(fields(initial),L([("choice",At(V("choices"),G(field,"/id")))],List(G(field,"/id"),
            T(G(V("choice"),"/valid"),G(V("choice"),"/period"),G(driver,"/period")))),"field"))),
        ("sampled",invoke(samples,V("periods"))),
        ("admitted",Require(Both(Q("eq",G(V("sampled"),"/result/source"),V("pin")),
            Q("eq",G(V("sampled"),"/result/state"),C("native-sampled-fields")),
            Q("eq",G(V("sampled"),"/result/sourceAuthorityUnchanged"),C(True)),
            Q("eq",G(V("sampled"),"/result/receiverModified"),C(False)),
            Q("eq",G(V("sampled"),"/result/clock/times"),samples),
            Q("eq",Map(fields(V("sampled")),G(V("item"),"/id")),Map(fields(initial),G(V("item"),"/id")))),
            fields(V("sampled")),"complete-actual-Motion-result-on-the-shared-exact-vector-clock")),
    ],Map(V("admitted"),collect,"field")))
    clips=V("clips")
    all_fields=Fold(Map(clips,Call("vector.motion.clip",V("item"),source,samples,V("duration"))),
        C([]),Concat(V("acc"),V("item")))
    define("fields",["clips","source","times","duration"],Require(Both(
        Q("le",Len(clips),C(policy["limits"]["motion_sources"])),
        Q("eq",Len({"op":"unique","value":Map(clips,R(namespace=G(V("item"),"/namespace"),
            revision=G(V("item"),"/revision"),operation=G(V("item"),"/operation")))}),Len(clips))),
        L([("fields",all_fields)],
            Require(Q("le",Len(V("fields")),C(policy["limits"]["drivers"])),V("fields"),"bounded-actual-clipped-vector-law-incidence")),
        "bounded-distinct-exact-K06-vector-clip-roster"))
    names=("motion.gcd","motion.period","motion.rational-period","motion.pair","motion.ratio","motion.floor-ratio",
        "motion.ceil-ratio","motion.period-choice")
    return {name:entry for name,entry in f.items() if name in names or name.startswith("vector.motion.")}
