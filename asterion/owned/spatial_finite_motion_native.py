"""Play-once E04 native spatial translation driven by a clipped finite K06."""
from ..knowledge_motion import _rational
from ..knowledge_motion_native_finite import OPERATION as SAMPLE,contract as sample_contract
from ..knowledge_providers import A,At,Both,C,Call,Concat,Filter,G,I,L,Len,List,Map,Merge,Q,R,Range,Require,T,V,Z
from .animation_exports import selected_export
from .production_native import native_invocation,native_result,scoped_request,uuid_functions
from .spatial_retained_scene_native import INPUT as SAVED,OBJECT as SAVED_OBJECT,source_functions

CLIP="finiteMotionSource"
KIND="native-finite-spatial-motion"
TASK="native-finite-spatial-motion-task"


def clip_slot():
    return {"id":CLIP,"label":"Observed Motion (play once)","semanticRole":"asterion:motion/system","multiple":False,
        "required":True,"operation":SAMPLE,"requiredProfile":"K06","requiredContract":sample_contract()}


def defaults():
    return {CLIP:None,SAVED:None,SAVED_OBJECT:"","nativeScene":None,"motionSystem":"","motionComponent":"",
        "motionStartMillis":0,"motionDurationMillis":1000,"outputFormat":"apng","playback":"once","view":None}


def build(namespace,plan,operations):
    entries={key:operations[name] for key,name in plan["entries"].items()}
    frames,height,width=plan["extent"]
    f={**uuid_functions(),**source_functions()}
    g=lambda value,path,default=None:G(value,path,C(default))
    row,time=V("item"),V("time")
    motion=I("/"+CLIP)
    inputs=I()
    view=I("/view")
    scene=V("sourceScene")
    start,end,span=V("start"),V("end"),V("span")
    output_component=V("component")
    target=G(output_component,"/id")
    zero=C({"numerator":0,"denominator":1})
    every=lambda rows,p:Q("eq",Len(Filter(rows,p)),Len(rows))
    actual_ordinary=lambda times,system:{"op":"native.invoke","request":scoped_request(motion,
        operation=C(SAMPLE),expectedProfile=C("K06"),expectedRequiredContract=C(sample_contract()),inputs=R(times=times,system=system))}
    def admitted(reply):
        r=G(reply,"/result")
        return Require(Both(Q("eq",G(reply,"/namespace"),G(motion,"/namespace")),Q("eq",G(reply,"/revision"),G(motion,"/revision")),
            Q("eq",G(r,"/state"),C("native-finite-observation")),Q("eq",G(r,"/clockUnits"),C("s")),
            Q("in",G(r,"/units"),C(["m",["m","m","m"]])),Q("eq",G(r,"/wrap"),C(False)),Q("eq",G(r,"/receiverModified"),C(False))),
            r,"actual pinned K06 finite metric source")
    clip_response=V("sample")
    selected=Filter(G(clip_response,"/supportedSegments"),Both(Q("gt",G(row,"/end"),start),Q("lt",G(row,"/start"),end)))
    parts=G(scene,"/components")
    candidate=Filter(parts,T(Q("eq",I("/motionComponent"),C("")),C(True),Q("eq",G(row,"/id"),I("/motionComponent"))))
    unanimated=Q("eq",g(scene,"/timeline"),C(None))
    scene_choice=T(Q("eq",I("/"+SAVED),C(None)),I("/nativeScene"),
        Require(Q("eq",I("/nativeScene"),C(None)),G(Call("retained-scene.read",I("/"+SAVED),I("/"+SAVED_OBJECT)),"/scene"),
            "use one exact saved E03 or supplied native metric scene"))
    from_clock=G(V("range"),"/last")
    span_row=V("spanRow")
    proof={"op":"fold","value":V("supports"),"initial":R(valid=C(True),last=start),
        "itemName":"spanRow","accumulatorName":"range","body":R(
            valid=Both(G(V("range"),"/valid"),Q("le",G(span_row,"/start"),from_clock),
                       Q("gt",G(span_row,"/end"),from_clock)),last=G(span_row,"/end"))}
    knots=Concat(List(start),Map(Filter(V("supports"),Q("lt",G(row,"/end"),end)),G(row,"/end")),List(end))
    relative=lambda t:_rational(t,offset=_rational(start,scale=C(-1)))
    plot=G(V("sampled"),"/samples")
    rest=T(Q("eq",G(V("sampled"),"/domain/quantity"),C("translation-displacement")),
        g(output_component,"/nodeTransform/translation",[0,0,0]),C([0,0,0]))
    xyz=V("xyz")
    translation=Map(plot,L([("point",G(row,"/value"))],
        Map(Range(C(0),C(3)),A("add",At(rest,xyz),At(V("point"),xyz)),"xyz")))
    timeline=R(duration=span,times=Map(V("knots"),relative(row)),units=C({"position":"m","time":"s","rotation":"unit-quaternion-xyzw"}),
        timeUnit=C("s"),encoding=C("rational"),periodic=C(False),duplicateEndpointFrame=C(False),cloth=C([]),
        channels=List(R(target=R(kind=C("component"),id=target),path=C("translation"),interpolation=C("LINEAR"),samples=translation)),
        sourcePins=List(R(namespace=G(motion,"/namespace"),revision=G(motion,"/revision"),operation=C(SAMPLE),system=G(V("sampled"),"/system"))))
    render_view=lambda key:Merge(T(Q("eq",view,C(None)),C({}),view),
        R(animation=C(0),time=_rational(key,floating=True),cameraSourceTime=key,loopAnimation=C(False)))
    def render(key):
        return G(native_invocation(namespace,entries["spatial_render"],R(scene=V("animated"),extent=C([width,height]),
            view=render_view(key),collisionGeometry=C(None))),"/result")
    first_key=_rational(I("/motionStartMillis"),scale=C({"numerator":1,"denominator":1000}))
    duration=_rational(I("/motionDurationMillis"),scale=C({"numerator":1,"denominator":1000}))
    staged=plan.get("kind")==TASK
    controls=Both(Q("in",I("/playback"),C(["once","auto"])),Q("ne",motion,C(None)),
        Q("in",I("/outputFormat"),C(["apng","mov"] if staged else ["apng","gif","mov"])),
        Q("ge",I("/motionStartMillis"),C(0)),Q("gt",I("/motionDurationMillis"),C(0)),
        Q("eq",Z("rem",I("/motionStartMillis"),C(1)),C(0)),Q("eq",Z("rem",I("/motionDurationMillis"),C(1)),C(0)))
    if not staged:
        result=native_result("E04",namespace,plan,payload=R(native3D=C(True),complete=C(True),width=C(width),height=C(height),
        frameCount=C(frames),duration=span,scene=V("animated")),construction=R(scene=V("animated"),sourcePins=G(V("timeline"),"/sourcePins"),
        samples=V("renderTimes"),sourceTimes=V("knots"),durations=V("durations"),renderMetadata=Map(V("rendered"),G(row,"/metadata")),
        trialEndpoint=G(V("endpoint"),"/metadata"),measuredFiniteMotion=V("sampled"),motionInterpretation=C("kinematic-translation-only"),
        collisionClaimed=C(False),playback=R(repeat=C(False),requested=I("/playback")),empiricalAcceptance=C("pending")),
        encoded=V("encoded"),format_=G(V("encoded"),"/format"),medium="media:animation",acquisition_state=C("finite-observed-kinematic-candidate"))
    setup=[
        ("controls",Require(controls,C(True),"finite observed Motion cannot be forced to loop or use an invalid clip clock")),
        ("start",first_key),("span",duration),("end",_rational(start,offset=span)),
        ("sourceScene",scene_choice),
        ("sceneProof",Require(Both(unanimated,Q("eq",G(scene,"/lengthUnit"),C("m"))),C(True),"one editable metric rest scene without conflicting animation")),
        ("component",At(Require(Q("eq",Len(candidate),C(1)),candidate,"choose one actual native scene component"),C(0))),
        ("targetScope",Require(Both(Q("eq",g(output_component,"/parentComponent"),C(None)),
            Q("eq",g(output_component,"/transform"),C(None)),Q("eq",g(output_component,"/flatNodeMatrix"),C(None))),
            C(True),"the finite metric frame must be the actual parentless native component translation frame")),
        ("sample",admitted(actual_ordinary(List(start,end),I("/motionSystem")))),("supports",selected),("cover",proof),
        ("knots",Require(Both(G(V("cover"),"/valid"),Q("ge",G(V("cover"),"/last"),end),
            Q("le",Len(V("supports")),C(plan["maximum_finite_spatial_knots"]-1))),knots,"actual finite source has a continuous observed support window")),
        ("sampled",admitted(actual_ordinary(V("knots"),G(clip_response,"/system")))),
        ("validated",Require(Both(Q("eq",G(V("sampled"),"/system"),G(clip_response,"/system")),
            Q("eq",G(V("sampled"),"/frame"),G(scene,"/frame")),
            Q("in",G(V("sampled"),"/domain/quantity"),C(["translation-displacement","component-origin-translation"])),
            Q("eq",Map(plot,G(row,"/time")),V("knots")),every(plot,Both(
            Q("eq",G(row,"/state"),C("supported-finite-observation")),Q("eq",Len(G(row,"/value")),C(3))))),
            C(True),"compatible 3-axis original displacement in the exact scene frame and source clock")),
        ("timeline",timeline),("animated",Merge(scene,R(timeline=V("timeline")))),
    ]
    if staged:
        from .spatial_finite_motion_continuation import continuation
        prepared=L(setup,R(scene=V("animated"),restScene=V("sourceScene"),knots=V("knots"),duration=span,
            system=G(V("sampled"),"/system"),frame=G(V("sampled"),"/frame"),
            units=G(V("sampled"),"/units"),domain=G(V("sampled"),"/domain"),view=view))
        renew=admitted(actual_ordinary(C([]),V("system")))
        return continuation(namespace,plan,entries,f,prepared,renew)
    body=L(setup+[
        ("renderTimes",Map(Range(C(0),C(frames)),_rational(span,scale=R(numerator=row,denominator=C(frames))))),
        ("rendered",Map(V("renderTimes"),render(row))),("endpoint",render(span)),
        ("durations",Map(Range(C(0),C(frames)),_rational(span,scale=C({"numerator":1,"denominator":frames})))),
        ("encoded",selected_export(namespace,entries,inputs,
            R(width=C(width),height=C(height),frames=Map(V("rendered"),G(row,"/rgba"))),V("durations"),spatial=True,periodic=C(False))),
    ],result)
    return {"schema":"asterion.program/1","numericPolicy":"strict-reference-v1","functions":f,"body":body}
