"""Finite observed K06 fields. No modular phase, extrapolation or hidden motion."""
from .knowledge_providers import A,At,Both,C,Call,Filter,Fold,I,L,Len,List,Map
from .knowledge_providers import Merge,Program,Q,R,Range,Require,T,V,Z,ordinary_contract
from .knowledge_motion import _rational
from .owned.knowledge_reconstruction_native import All,G as DefaultG,Not

FIT_KIND="finite-observed-field"
OPERATION="motion.sample-observed-interval"
PROGRAM_ROLE="wp04:finite-motion-observed-interval"
SCHEMA="asterion.fitted-native-finite-motion/1"


def finite_motion_functions(policy):
    """Use the actual original measurements already admitted to Motion fitting."""
    g=DefaultG
    f={}
    define=lambda name,args,body:f.update({"motion.finite."+name:{"parameters":args,"body":body}})
    call=lambda name,*args:Call("motion.finite."+name,*args)
    fit,selection,segment,knot,time,coordinate=(V(v) for v in ("fit","selection","segment","knot","time","coordinate"))
    start,end=g(segment,"/start"),g(segment,"/end")
    p0,p1=g(segment,"/first"),g(segment,"/last")
    difference=A("sub",At(p1,coordinate),At(p0,coordinate))
    interp=lambda value:A("add",At(p0,coordinate),A("mul",difference,A("div",A("sub",value,start),A("sub",end,start))))
    define("point",["segment","time"],
        Map(Range(C(0),Len(p0)),interp(time),"coordinate"))
    define("visible",["knot"],Both(Q("gt",Len(g(knot,"/value")),C(0)),
        Q("eq",Len(g(knot,"/value")),Len(g(knot,"/visible"))),All(g(knot,"/visible"),Q("eq",V("item"),C(True)))))
    a,b=V("left"),V("right")
    close=Q("le",A("sub",g(b,"/time"),g(a,"/time")),C(policy["maximumInterpolationGap"]))
    # Piecewise affine reconstruction is explicit. Gaps caused by obscured
    # endpoints or exceeded range are never crossed, even when bracketing
    # supported knots exist farther away.
    intervals=Map(Range(C(1),Len(g(fit,"/samples"))),L([
        ("left",At(g(fit,"/samples"),Z("sub",V("i"),C(1)))),("right",At(g(fit,"/samples"),V("i")))],
        T(Both(call("visible",a),call("visible",b),close),
            R(start=g(a,"/time"),end=g(b,"/time"),first=g(a,"/value"),last=g(b,"/value"),
                sigma=A("max",g(a,"/sigma"),g(b,"/sigma"))),C(None))),"i")
    normalized=A("div",A("abs",A("sub",At(g(knot,"/value"),V("i")),At(V("prediction"),V("i")))),
                 A("max",g(knot,"/sigma"),g(segment,"/sigma")))
    residual=Fold(Range(C(0),Len(V("prediction"))),C(0.0),A("max",V("acc"),normalized),"i")
    selected_knots=Filter(g(V("work"),"/samples"),Both(
        call("visible",V("item")),Q("gt",g(V("item"),"/time"),start),Q("lt",g(V("item"),"/time"),end)))
    measured=L([("prediction",call("point",segment,g(knot,"/time")))],
               R(work=g(V("work"),"/sourceWork"),time=g(knot,"/time"),maximumNormalizedError=residual))
    checks=Fold(selection,C([]),L([("work",V("item"))],
        {"op":"concat","args":[V("acc"),Map(selected_knots,measured,"knot")]}))
    within=All(V("checks"),Q("le",g(V("item"),"/maximumNormalizedError"),C(policy["maximumSelectionRms"])))
    qualified=L([("checks",checks)],T(Both(Q("gt",Len(V("checks")),C(0)),within),
        Merge(segment,R(selectionObservations=V("checks"))),C(None)))
    rows=V("rows")
    select=lambda partition:Filter(rows,Q("eq",g(V("item"),"/partition"),C(partition)))
    independent=Both(Q("eq",Len(V("fits")),C(1)),
        Q("ge",Len(Call("fit.works",selection)),C(policy["minimumSelectionWorks"])),
        Q("eq",C(policy["minimumFitWorks"]),C(1)),
        All(Call("fit.works",selection),Not(Q("in",V("item"),Call("fit.works",V("fits"))))),
        All(Call("fit.roots",selection),Not(Q("in",V("item"),Call("fit.roots",V("fits"))))),
        All(selection,Both(Q("eq",g(V("item"),"/domain"),g(At(V("fits"),C(0)),"/domain")),
            Q("eq",g(V("item"),"/frame"),g(At(V("fits"),C(0)),"/frame")),
            Q("eq",g(V("item"),"/units"),g(At(V("fits"),C(0)),"/units")),
            Q("eq",Len(g(At(g(V("item"),"/samples"),C(0)),"/value")),
                Len(g(At(g(At(V("fits"),C(0)),"/samples"),C(0)),"/value"))))))
    define("reconstruct",["rows"],L([
        ("rows",Map(rows,Call("motion.track",V("item")))),("fits",select("fit")),("selection",select("selection")),
        ("admitted",Require(independent,C(True),"finite-Motion-needs-separate-commensurable-observed-works")),
        ("fit",At(V("fits"),C(0))),
        ("pieces",Filter(intervals,Q("ne",V("item"),C(None)))),
        ("pieces",Filter(Map(V("pieces"),qualified,"segment"),Q("ne",V("item"),C(None)))),
    ],Require(Q("gt",Len(V("pieces")),C(0)),R(schema=C(SCHEMA),basis=C("observed-piecewise-affine"),starts=g(At(V("pieces"),C(0)),"/start"),
        ends=g(At(V("pieces"),Z("sub",Len(V("pieces")),C(1))),"/end"),segments=V("pieces"),
        domain=g(fit,"/domain"),frame=g(fit,"/frame"),units=g(fit,"/units"),period=C(None),
        wrap=C(False),extrapolation=C(False),forceEvidence=C(False),clockUnits=C("s")),
        "finite-Motion-needs-actual-supported-unseen-between-knot-observations")))
    return f


def contract():
    return ordinary_contract("motion","sample-observed-interval",["system","times"],
        ["state","system","clockUnits","sourceInterval","frame","units","wrap","samples","receiverModified","empiricalAcceptance"])


def program(laws):
    """Portable normal operation. Exact owned law; receiver never fits it."""
    point,g=V("time"),DefaultG
    segment=V("item")
    # Each endpoint may have two measured one-sided tangents. No invented
    # differentiability at knots, or a forced wrap on the last sample.
    contains=lambda low,high:Both(Q(low,point,g(segment,"/start")),Q(high,point,g(segment,"/end")))
    slope=Map(Range(C(0),Len(g(V("segment"),"/first"))),A("div",A("sub",
        At(g(V("segment"),"/last"),V("i")),At(g(V("segment"),"/first"),V("i"))),
        A("sub",g(V("segment"),"/end"),g(V("segment"),"/start"))),"i")
    position=Map(Range(C(0),Len(g(V("use"),"/first"))),A("add",At(g(V("use"),"/first"),V("i")),A("mul",
        At(Call("slope",V("use")),V("i")),A("sub",point,g(V("use"),"/start")))),"i")
    segments=g(V("law"),"/segments")
    sample=L([("time",_rational(V("exactTime"),floating=True)),("hits",Filter(segments,contains("ge","le")))],T(Q("gt",Len(V("hits")),C(0)),
        L([("use",At(V("hits"),C(0))),("fromLeft",Filter(V("hits"),contains("gt","le"))),
            ("fromRight",Filter(V("hits"),contains("ge","lt")))],
            R(time=V("exactTime"),state=C("supported-finite-observation"),value=position,
                derivativeFromLeft=T(Q("eq",Len(V("fromLeft")),C(1)),Call("slope",At(V("fromLeft"),C(0))),C(None)),
                derivativeFromRight=T(Q("eq",Len(V("fromRight")),C(1)),Call("slope",At(V("fromRight"),C(0))),C(None)))),
        R(time=V("exactTime"),state=C("out-of-observation-support"),value=C(None),derivativeFromLeft=C(None),derivativeFromRight=C(None))))
    monotone=All(Range(C(1),Len(V("times"))),
        Q("gt",At(V("times"),V("i")),At(V("times"),Z("sub",V("i"),C(1)))),"i")
    result=R(state=C("native-finite-observation"),system=I("/system"),clockUnits=C("s"),
        sourceInterval=List(g(V("law"),"/starts"),g(V("law"),"/ends")),frame=g(V("law"),"/frame"),units=g(V("law"),"/units"),
        wrap=C(False),samples=Map(V("times"),sample,"exactTime"),receiverModified=C(False),empiricalAcceptance=C("required"))
    body=L([("laws",laws),("law",At(V("laws"),I("/system"))),("times",Map(I("/times"),_rational(V("item"))))],
        Require(Both(Q("eq",g(V("law"),"/schema"),C(SCHEMA)),Q("gt",Len(V("times")),C(0)),monotone),
            result,"ordered-real-finite-Motion-sample-clock"))
    return Program(body,{"slope":{"parameters":["segment"],"body":slope}})
