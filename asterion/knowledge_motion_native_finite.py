"""Finite observed K06 fields. No modular phase, extrapolation or hidden motion."""
from .knowledge_providers import A,At,Both,C,Call,Filter,Fold,I,L,Len,List,Map
from .knowledge_providers import Concat,Merge,Program,Q,R,Range,Require,T,V,Z,ordinary_contract
from .knowledge_motion import _rational
from .owned.knowledge_reconstruction_native import All,Flat,G as DefaultG,Max,Not,Unique
from .knowledge_motion_finite_rotation import QUANTITY as JOINT_ORIENTATION,functions as quaternion_functions,call as quaternion_call
from .knowledge_motion_native_orientation_fit import original_orientation_fit_functions,orientation_fit_call

FIT_KIND="finite-observed-field"
OPERATION="motion.sample-observed-interval"
PROGRAM_ROLE="wp04:finite-motion-observed-interval"
SCHEMA="asterion.fitted-native-finite-motion/1"


def finite_motion_functions(policy):
    """Use the actual original measurements already admitted to Motion fitting."""
    g=DefaultG
    f=quaternion_functions()
    f.update(original_orientation_fit_functions(policy))
    define=lambda name,args,body:f.update({"motion.finite."+name:{"parameters":args,"body":body}})
    call=lambda name,*args:Call("motion.finite."+name,*args)
    fit,selection,segment,knot,time,coordinate=(V(v) for v in ("fit","selection","segment","knot","time","coordinate"))
    start,end=g(segment,"/start"),g(segment,"/end")
    p0,p1=g(segment,"/first"),g(segment,"/last")
    difference=A("sub",At(p1,coordinate),At(p0,coordinate))
    interp=lambda value:A("add",At(p0,coordinate),A("mul",difference,A("div",A("sub",value,start),A("sub",end,start))))
    define("point",["segment","time"],
        T(Q("eq",g(segment,"/interpolation",None),C("quaternion-shortest-arc")),
            quaternion_call("slerp",p0,p1,A("div",A("sub",time,start),A("sub",end,start))),
            Map(Range(C(0),Len(p0)),interp(time),"coordinate")))
    define("visible",["knot"],Both(Q("gt",Len(g(knot,"/value")),C(0)),
        Q("eq",Len(g(knot,"/value")),Len(g(knot,"/visible"))),All(g(knot,"/visible"),Q("eq",V("item"),C(True)))))
    a,b=V("left"),V("right")
    close=Q("le",A("sub",g(b,"/time"),g(a,"/time")),C(policy["maximumInterpolationGap"]))
    rotation=Q("eq",g(fit,"/domain/quantity",None),C(JOINT_ORIENTATION))
    speed=g(fit,"/domain/maximumAngularSpeedRadiansPerSecond",None)
    cap=g(fit,"/domain/maximumRestDeviationRadians",None)
    rest=g(fit,"/domain/restQuaternion",None)
    qa,qb=g(a,"/value"),g(b,"/value")
    safe_arc=Both(Q("gt",quaternion_call("dot",qa,qb),C(1e-6)),
        Q("le",A("add",quaternion_call("distance",rest,qa),g(a,"/sigma")),cap),
        Q("le",A("add",quaternion_call("distance",rest,qb),g(b,"/sigma")),cap),
        Q("le",A("add",quaternion_call("distance",qa,qb),g(a,"/sigma"),g(b,"/sigma")),
            A("mul",speed,A("sub",g(b,"/time"),g(a,"/time")))))
    # Scalar/vector intervals are piecewise affine. Unit rotations use a
    # shortest geodesic inside the admitted rest cap: nonnegative signed
    # endpoint dot and the convex spherical cap prove the intervening arc.
    intervals=Map(Range(C(1),Len(g(fit,"/samples"))),L([
        ("left",At(g(fit,"/samples"),Z("sub",V("i"),C(1)))),("right",At(g(fit,"/samples"),V("i")))],
        T(Both(call("visible",a),call("visible",b),Q("gt",g(b,"/time"),g(a,"/time")),close,T(rotation,safe_arc,C(True))),
            Merge(R(start=g(a,"/time"),end=g(b,"/time"),startClock=g(a,"/exactTime"),endClock=g(b,"/exactTime"),
                first=qa,last=qb,sigma=A("max",g(a,"/sigma"),g(b,"/sigma"))),
                T(rotation,R(interpolation=C("quaternion-shortest-arc"),
                    originalFitSupport=List(R(actualWorks=g(a,"/fitObservations",1),constrainedBetweenVisibleWorks=g(a,"/boundedFitWorks",0)),
                        R(actualWorks=g(b,"/fitObservations",1),constrainedBetweenVisibleWorks=g(b,"/boundedFitWorks",0)))),C({}))),C(None))),"i")
    normalized=A("div",A("abs",A("sub",At(g(knot,"/value"),V("i")),At(V("prediction"),V("i")))),
                 A("max",g(knot,"/sigma"),g(segment,"/sigma")))
    residual=Fold(Range(C(0),Len(V("prediction"))),C(0.0),A("max",V("acc"),normalized),"i")
    selected_knots=Filter(g(V("work"),"/samples"),Both(
        call("visible",V("item")),Q("gt",g(V("item"),"/time"),start),Q("lt",g(V("item"),"/time"),end)))
    measured=L([("prediction",call("point",segment,g(knot,"/time")))],
               R(work=g(V("work"),"/sourceWork"),time=g(knot,"/time"),
                   maximumNormalizedError=T(Q("eq",g(segment,"/interpolation",None),C("quaternion-shortest-arc")),
                       A("div",quaternion_call("distance",g(knot,"/value"),V("prediction")),
                           A("max",g(knot,"/sigma"),g(segment,"/sigma"))),residual)))
    checks=Fold(selection,C([]),L([("work",V("item"))],
        {"op":"concat","args":[V("acc"),Map(selected_knots,measured,"knot")]}))
    within=All(V("checks"),Q("le",g(V("item"),"/maximumNormalizedError"),C(policy["maximumSelectionRms"])))
    # Previously asynchronous fitted works had to share every clock and no
    # actual intermediate fit sample could check the resulting shortest arc.
    # Those samples now recheck the model without counting as holdout.
    other_fit_checks=Fold(V("fits"),C([]),L([("work",V("item"))],
        Concat(V("acc"),Map(selected_knots,measured,"knot"))))
    within_fit=All(V("fitChecks"),Q("le",g(V("item"),"/maximumNormalizedError"),C(policy["maximumSelectionRms"])))
    selection_floor=T(Q("eq",g(segment,"/interpolation",None),C("quaternion-shortest-arc")),
        Q("ge",Len(Unique(Map(V("checks"),g(V("item"),"/work")))),C(policy["minimumSelectionWorks"])),
        Q("gt",Len(V("checks")),C(0)))
    qualified=L([("checks",checks),
        ("fitChecks",T(Q("eq",g(segment,"/interpolation",None),C("quaternion-shortest-arc")),other_fit_checks,C([])))],
        T(Both(selection_floor,within,within_fit),Merge(segment,R(selectionObservations=V("checks"),fitBetweenKnotObservations=V("fitChecks"))),C(None)))
    rows=V("rows")
    select=lambda partition:Filter(rows,Q("eq",g(V("item"),"/partition"),C(partition)))
    fits=V("fits")
    first_fit=At(fits,C(0))
    same_domain=lambda track:Both(Q("eq",g(track,"/domain"),g(first_fit,"/domain")),
        Q("eq",g(track,"/frame"),g(first_fit,"/frame")),
        Q("eq",g(track,"/units"),g(first_fit,"/units")),
        Q("eq",Len(g(At(g(track,"/samples"),C(0)),"/value")),Len(g(At(g(first_fit,"/samples"),C(0)),"/value"))))
    independent=Both(Q("ge",Len(Call("fit.works",fits)),C(policy["minimumFitWorks"])),
        Q("eq",Len(Call("fit.works",fits)),Len(fits)),
        Q("eq",Len(Call("fit.roots",fits)),Fold(fits,C(0),Z("add",V("acc"),
            Len(Call("fit.roots",List(V("item"))))))),
        Q("ge",Len(Call("fit.works",selection)),C(policy["minimumSelectionWorks"])),
        Q("eq",Len(Call("fit.works",selection)),Len(selection)),
        All(Call("fit.works",selection),Not(Q("in",V("item"),Call("fit.works",fits)))),
        All(Call("fit.roots",selection),Not(Q("in",V("item"),Call("fit.roots",fits)))),
        All(fits,same_domain(V("item"))),All(selection,same_domain(V("item"))))
    # Additive scalar/vector coordinates still require actual shared
    # clocks. Their uncertainty boxes are intersected, not averaged.
    track=V("track")
    matching=Flat(Map(fits,Filter(g(track,"/samples"),
        Both(Q("eq",g(V("item"),"/exactTime"),V("exactTime")),call("visible",V("item")))),"track"))
    matched=V("matched")
    earlier=At(matched,C(0))
    lower=lambda row:A("sub",At(g(row,"/value"),coordinate),g(row,"/sigma"))
    upper=lambda row:A("add",At(g(row,"/value"),coordinate),g(row,"/sigma"))
    overlap=R(lo=Fold(matched,lower(earlier),A("max",V("acc"),lower(V("item")))),
        hi=Fold(matched,upper(earlier),A("min",V("acc"),upper(V("item")))))
    dimensions=Len(g(At(g(first_fit,"/samples"),C(0)),"/value"))
    empty=R(time=time,exactTime=V("exactTime"),value=Map(Range(C(0),dimensions),C(0.)),
        visible=Map(Range(C(0),dimensions),C(False)),sigma=g(At(g(first_fit,"/samples"),C(0)),"/sigma"),
        originalFitState=C("unknown-or-conflicting-originals"))
    lo,hi=g(V("item"),"/lo"),g(V("item"),"/hi")
    centers=Map(V("enclosures"),A("mul",C(.5),A("add",lo,hi)))
    radii=Map(V("enclosures"),A("mul",C(.5),A("sub",hi,lo)))
    combined=L([("enclosures",Map(Range(C(0),dimensions),overlap,"coordinate"))],
        T(All(V("enclosures"),Q("le",lo,hi)),
            R(time=time,exactTime=V("exactTime"),value=centers,visible=Map(V("enclosures"),C(True)),
                sigma=A("max",C(1e-12),Max(radii)),originalFitState=C("intersected-independent-originals"),
                fitObservations=Len(matched)),empty))
    rotation_fit=Q("eq",g(first_fit,"/domain/quantity",None),C(JOINT_ORIENTATION))
    # The reference work supplies observed quaternion knot times. Other
    # works contribute exact observations or conservative intervening
    # constraints. Any explicit source occlusion remains a barrier.
    define("joint-knot",["fits","exactTime"],L([("time",_rational(V("exactTime"),floating=True))],
        T(rotation_fit,orientation_fit_call("knot",fits,V("exactTime"),empty),
            L([("matched",matching)],T(Q("ge",Len(matched),C(policy["minimumFitWorks"])),combined,empty)))))
    all_clock=Flat(Map(fits,Map(g(V("track"),"/samples"),g(V("item"),"/exactTime")),"track"))
    first_clock=Map(g(first_fit,"/samples"),g(V("item"),"/exactTime"))
    barriers=Flat(Map(fits,Map(Filter(g(V("track"),"/samples"),Not(call("visible",V("item")))),
        g(V("item"),"/exactTime")),"track"))
    clock={"op":"sort","order":"numeric","value":Unique(T(rotation_fit,Concat(first_clock,barriers),all_clock)),
        "key":_rational(V("item"),floating=True)}
    joint=L([("clock",Require(Q("le",Len(clock),C(policy["maximumObservations"])),clock,"bounded actual union of finite Motion clocks"))],
        Merge(first_fit,R(samples=Map(V("clock"),call("joint-knot",fits,V("item"))))))
    fixed_hinge=Q("in",g(first_fit,"/domain/quantity",None),C(["component-hinge-angle","joint-hinge-angle","relative-joint-hinge-angle"]))
    hinge_proof=lambda track:Both(Q("in",g(track,"/extraction/fixedHingeWitness/state",None),C(["verified-original-fixed-hinge-binding","verified-original-relative-joint-binding"])),
        Q("eq",g(track,"/extraction/fixedHingeWitness/domain",None),g(track,"/domain")))
    fixed_sources=T(fixed_hinge,All(rows,hinge_proof(V("item"))),C(True))
    local_sources=T(rotation_fit,Both(
        Q("eq",Len(Call("fit.roots",selection)),Fold(selection,C(0),Z("add",V("acc"),
            Len(Call("fit.roots",List(V("item"))))))),
        All(rows,Both(
            Q("eq",g(V("item"),"/extraction/state",None),C("actual-original-local-skeleton-orientation-reopened")),
            Q("eq",g(V("item"),"/extraction/signedLocalOrientationDomain",None),g(V("item"),"/domain"))))),C(True))
    exact_sample=Merge(V("item"),R(exactTime=_rational(g(V("item"),"/time"))))
    exact_track=Merge(V("track"),R(samples=Map(g(V("track"),"/samples"),exact_sample)))
    exact_observations=Map(rows,Call("motion.track",exact_track),"track")
    define("reconstruct",["rows"],L([
        ("rows",exact_observations),("fits",select("fit")),("selection",select("selection")),
        ("admitted",Require(Both(independent,fixed_sources,local_sources),C(True),"finite-Motion-needs-separate-commensurable-observed-works")),
        ("fit",T(Q("eq",Len(V("fits")),C(1)),first_fit,joint)),
        ("pieces",Filter(intervals,Q("ne",V("item"),C(None)))),
        ("pieces",Filter(Map(V("pieces"),qualified,"segment"),Q("ne",V("item"),C(None)))),
    ],Require(Q("gt",Len(V("pieces")),C(0)),R(schema=C(SCHEMA),basis=T(rotation_fit,C("observed-quaternion-shortest-arc"),C("observed-piecewise-affine")),starts=g(At(V("pieces"),C(0)),"/start"),
        ends=g(At(V("pieces"),Z("sub",Len(V("pieces")),C(1))),"/end"),segments=V("pieces"),
        domain=g(fit,"/domain"),frame=g(fit,"/frame"),units=g(fit,"/units"),period=C(None),
        fixedHingeOriginalWitnesses=T(fixed_hinge,Map(rows,g(V("item"),"/extraction/fixedHingeWitness")),C([])),
        localOrientationOriginalWitnesses=T(rotation_fit,Map(rows,R(work=g(V("item"),"/sourceWork"),
            partition=g(V("item"),"/partition"),root=g(V("item"),"/extraction/sourceRoot"),
            companionRoot=g(V("item"),"/extraction/companionRoot",None),
            cameraRoots=g(V("item"),"/extraction/cameraRoots",[]),
            orientationObservation=g(V("item"),"/extraction/orientationObservation",None),
            sha256=g(V("item"),"/extraction/sourceSha256"),pixelOriginals=g(V("item"),"/extraction/pixelOriginals",[]),
            target=g(V("item"),"/extraction/target"))),C([])),
        wrap=C(False),extrapolation=C(False),forceEvidence=C(False),clockUnits=C("s")),
        "finite-Motion-needs-actual-supported-unseen-between-knot-observations")))
    return f


def contract():
    return ordinary_contract("motion","sample-observed-interval",["system","times"],
        ["state","system","clockUnits","sourceInterval","supportedSegments","frame","units","domain","wrap","samples","receiverModified","empiricalAcceptance"])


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
    orientation=Q("eq",g(V("use"),"/interpolation",None),C("quaternion-shortest-arc"))
    fraction=A("div",A("sub",point,g(V("use"),"/start")),A("sub",g(V("use"),"/end"),g(V("use"),"/start")))
    affine_point=Map(Range(C(0),Len(g(V("use"),"/first"))),
        A("add",At(g(V("use"),"/first"),V("i")),A("mul",At(V("rate"),V("i")),A("sub",point,g(V("use"),"/start")))),"i")
    position=T(orientation,quaternion_call("slerp",g(V("use"),"/first"),g(V("use"),"/last"),fraction),
        L([("rate",Call("slope",V("use")))],affine_point))
    segments=g(V("law"),"/segments")
    def body_rate(key):
        chosen=At(V(key),C(0))
        return T(Q("eq",Len(V(key)),C(1)),quaternion_call("body-rate",g(chosen,"/first"),g(chosen,"/last"),
            A("sub",g(chosen,"/end"),g(chosen,"/start"))),C(None))
    supported=R(time=V("exactTime"),state=C("supported-finite-observation"),value=position,
        derivativeFromLeft=T(Both(Q("eq",orientation,C(False)),Q("eq",Len(V("fromLeft")),C(1))),
            Call("slope",At(V("fromLeft"),C(0))),C(None)),
        derivativeFromRight=T(Both(Q("eq",orientation,C(False)),Q("eq",Len(V("fromRight")),C(1))),
            Call("slope",At(V("fromRight"),C(0))),C(None)))
    rotational_rates=R(angularVelocityFromLeft=body_rate("fromLeft"),angularVelocityFromRight=body_rate("fromRight"),
        angularVelocityUnits=C("rad/s"),angularVelocityFrame=C("local-joint-body"))
    present=L([("use",At(V("hits"),C(0))),("fromLeft",Filter(segments,contains("gt","le"))),
        ("fromRight",Filter(segments,contains("ge","lt")))],
        Merge(supported,T(orientation,rotational_rates,C({}))))
    outside=R(time=V("exactTime"),state=C("out-of-observation-support"),value=C(None),
        derivativeFromLeft=C(None),derivativeFromRight=C(None))
    sample=L([("time",_rational(V("exactTime"),floating=True)),("hits",Filter(segments,contains("ge","le")))],
        T(Q("gt",Len(V("hits")),C(0)),present,outside))
    monotone=All(Range(C(1),Len(V("times"))),
        Q("gt",At(V("times"),V("i")),At(V("times"),Z("sub",V("i"),C(1)))),"i")
    result=R(state=C("native-finite-observation"),system=V("selected"),clockUnits=C("s"),
        sourceInterval=List(g(V("law"),"/starts"),g(V("law"),"/ends")),frame=g(V("law"),"/frame"),units=g(V("law"),"/units"),
        domain=g(V("law"),"/domain"),
        supportedSegments=T(Q("eq",Len(V("times")),C(0)),C([]),
            Map(segments,R(start=g(segment,"/startClock"),end=g(segment,"/endClock")))),
        wrap=C(False),samples=Map(V("times"),sample,"exactTime"),receiverModified=C(False),empiricalAcceptance=C("required"))
    keys={"op":"keys","value":V("laws")}
    selected=T(Q("eq",I("/system"),C("")),At(Require(Q("eq",Len(keys),C(1)),keys,
        "choose-one-actual-finite-Motion-system"),C(0)),I("/system"))
    body=L([("laws",laws),("selected",selected),("law",At(V("laws"),V("selected"))),
            ("times",Map(I("/times"),_rational(V("item"))))],
        Require(Both(Q("eq",g(V("law"),"/schema"),C(SCHEMA)),monotone),
            result,"ordered-real-finite-Motion-sample-clock"))
    return Program(body,{**quaternion_functions(),"slope":{"parameters":["segment"],"body":slope}})
