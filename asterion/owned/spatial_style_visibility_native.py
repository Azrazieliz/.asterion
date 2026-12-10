"""File-owned K04 highlight intervals, consuming real E04 posed surface views."""
from ..knowledge_providers import A, At, Both, C, Call, Either, Filter, Fold, G, I, L, Len, List, Map, Q, R, Range, Require, T, V


def style_highlight_program(rule,identity,profile_id):
    """Reuse K04 contour clipping on one exact materially attached segment."""
    from ..knowledge_providers import Program, owned_profile_domain
    from ..knowledge_style import compile_contours, style_math

    functions=style_math()
    compile_contours(rule,identity,functions)
    prefix="style.contour."+identity
    call=lambda name,*args:Call(prefix+"."+name,*args)
    native=V("native")
    target=I("/target")
    part=V("part")
    triangle=G(target,"/triangle")
    role=G(target,"/role")
    basis=V("vertices")
    tolerance=C(rule["cameraTolerance"])
    weight=V("weight")
    roster=G(target,"/weights")
    valid=Both(Q("eq",Len(weight),C(3)),Q("eq",Len(Filter(weight,Both(Q("ge",V("item"),C(0.)),
        Q("le",V("item"),C(1.))))),C(3)),
        Q("le",A("abs",A("sub",Fold(weight,C(0.),A("add",V("acc"),V("item"))),C(1.))),tolerance))
    weighted=A("mul",At(weight,V("corner")),At(At(basis,V("corner")),V("axis")))
    coordinate=Fold(C([0,1,2]),C(0.),A("add",V("acc"),weighted),"corner")
    point=Require(valid,Map(C([0,1,2]),coordinate,"axis"),
        "signed-K04-highlight-stays-on-one-original-posed-triangle")
    probe=G(target,"/parameter")
    camera=G(V("prepared"),"/camera")
    sub=lambda a,b:Call("style.sub",a,b)
    # A sampled raster comparison can only accept an interior parameter.
    # Touching interval boundaries remain explicitly unresolved.
    touching=Q("gt",Len(Filter(G(V("visibility"),"/intervals"),Either(
        Q("le",A("abs",A("sub",probe,G(V("item"),"/minimum"))),tolerance),
        Q("le",A("abs",A("sub",probe,G(V("item"),"/maximum"))),tolerance)))),C(0))
    interior=Q("gt",Len(Filter(G(V("visibility"),"/intervals"),Both(
        Q("gt",probe,G(V("item"),"/minimum")),Q("lt",probe,G(V("item"),"/maximum"))))),C(0))
    # Resolve actual renderer primitive by source component and face-role,
    # then use its exact ordered triangle and the renderer's real camera.
    start=At(At(V("points"),C(0)),V("item"))
    end=At(At(V("points"),C(1)),V("item"))
    point_at_parameter=Map(C([0,1,2]),A("add",start,A("mul",probe,A("sub",end,start))))
    body=L([
        ("current",owned_profile_domain(profile_id,"style")),
        ("native",I("/native")),
        ("parts",Filter(G(native,"/parts"),Q("eq",G(V("item"),"/sourceComponent"),G(target,"/component")))),
        ("part",At(Require(Both(Q("eq",G(native,"/schema"),C("asterion.native-style-projection/1")),
            Q("eq",At(G(V("current"),"/rules"),C(identity)),C(rule)),Q("eq",Len(V("parts")),C(1))),V("parts"),
            "actual-K04-contour-closure-and-distinct-source-component"),C(0))),
        ("face",At(G(part,"/faces"),triangle)),
        ("vertices",Map(V("face"),At(G(part,"/vertices"),V("item")))),
        ("faceScope",At(G(part,"/faceSemantics"),triangle)),
        ("weights",Require(Both(Q("eq",Len(roster),C(2)),Q("eq",G(V("faceScope"),"/role"),role),
            Q("gt",probe,C(0.)),Q("lt",probe,C(1.)),Call("style.matches",R(role=role,feature=G(V("faceScope"),"/feature"),
                material=G(V("faceScope"),"/material")),C(rule))),roster,"K04-highlight-role-and-admitted-original-face")),
        ("points",Map(V("weights"),point,"weight")),
        ("prepared",call("prepare-occluders",native)),
        ("adjacent",List(R(part=G(part,"/id"),face=triangle))),
        ("segment",R(a=At(V("points"),C(0)),b=At(V("points"),C(1)),adjacent=V("adjacent"))),
        ("span",Require(Both(Q("gt",Call("style.norm",sub(At(V("points"),C(0)),At(V("points"),C(1)))),tolerance),
            Q("eq",Len(Filter(V("points"),Both(Q("ge",call("depth",camera,V("item")),G(camera,"/near")),
                Q("le",call("depth",camera,V("item")),G(camera,"/far"))))),C(2))),V("segment"),
                "independently-evaluable-K04-highlight-nondegenerate-in-camera-depth")),
        ("visibility",call("visible",camera,V("span"),G(V("prepared"),"/occluders"))),
        ("probe",point_at_parameter),
    ],R(sourceClock=G(native,"/sourceClock"),sourceComponent=G(target,"/component"),role=role,
        authoredRule=C(identity),triangle=triangle,nativeRenderedFace=G(V("faceScope"),"/nativeRenderedFace"),
        posedAnchors=V("points"),actualProbePositionMetres=V("probe"),
        projectedProbe=call("project",camera,V("probe")),probeParameter=probe,
        visibleIntervals=G(V("visibility"),"/intervals"),occludedIntervals=G(V("visibility"),"/occlusionIntervals"),
        probeVisibility=T(touching,C("boundary-unresolved"),T(interior,C("visible"),C("occluded"))),
        receiverModified=C(False)))
    return Program(body,functions)


def style_sampling_functions(producer_namespace):
    """Bind bounded requested K04 phases to exact ordinary E04 renderer frames."""
    from .construction_native import all_,and_,length
    from .production_native import scoped_request
    from .resolver_native import at, bind, branch, compare, const, function, get, map_, record, require, var
    style=var("style")
    requested=get(style,"/times")
    sampled=var("sampled")
    exact=lambda value:{"op":"rational","value":value}
    admission=branch(compare("eq",style,const(None)),const(None),bind([
        ("phases",map_(requested,"phase",exact(var("phase")))),
        ("source",get(style,"/source")),
        ("bounded",require(and_(compare("ne",get(var("source"),"/namespace"),const(producer_namespace)),
            compare("gt",length(var("phases")),const(0)),compare("le",length(var("phases")),const(16)),
            compare("eq",length(var("phases")),length({"op":"unique","value":var("phases")})),
            all_(var("phases"),"phase",compare("in",var("phase"),var("renderClocks")))),const(True),
            "K04-real-style-projection-must-bind-bounded-actual-render-clocks")),
    ],record(source=var("source"),operation=get(style,"/operation"),projection=get(style,"/projection"),
             target=get(style,"/target"),times=var("phases"))))
    scope=var("scope")
    actual=get(sampled,"/metadata/posedStyleProjection")
    reply={"op":"native.invoke","request":scoped_request(get(scope,"/source"),operation=get(scope,"/operation"),
                inputs=record(native=actual,target=get(scope,"/target")))}
    run=bind([("reply",reply),("result",get(var("reply"),"/result")),("clock",get(actual,"/sourceClock")),("source",get(scope,"/source"))],
        require(and_(compare("eq",get(var("reply"),"/namespace"),get(var("source"),"/namespace")),
            compare("eq",get(var("reply"),"/revision"),get(var("source"),"/revision")),
            compare("eq",get(var("result"),"/sourceClock"),var("clock")),
            compare("eq",get(var("result"),"/receiverModified"),const(False))),record(
                clock=var("clock"),namespace=get(var("source"),"/namespace"),revision=get(var("source"),"/revision"),
                mechanism=get(var("reply"),"/mechanism"),result=var("result")),
            "K04-native-style-observation-cannot-substitute-renderer-or-source-clock"))
    return {"spatial.style.admit":function(["style","renderClocks"],admission),
            "spatial.style.observe":function(["scope","sampled"],run)}
