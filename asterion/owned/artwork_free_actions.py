"""Owner-authored native E04 trajectories on actual artwork regions.

A receiver-owned reach/release is not a clipped K06 source. Timed fields feed
the same spatial solver, independent contact inspection, original-paint
sampling, exact window replay and protected editing as other planar input.
"""
from __future__ import annotations

from ..knowledge_providers import A, At, Both, C, Call, Concat, Either, Filter, Fold, G, L, Len, List, Map, Merge, Q, R, Range, Require, T, V, Z
from ..knowledge_motion import _rational
from .resolver import object_schema

PORT="nativePlanarActions"


def control_defaults():
    return {"planarActionMode":"none","planarActionRegion":"","planarActionStart":0,"planarActionReach":25,
        "planarActionRelease":65,"planarActionEnd":100,"planarActionReachX":0.,"planarActionReachY":0.,
        "planarActionRecovery":"return","planarActionReachOpacity":100,"planarActionEndOpacity":100}


def controls(layouts,policy):
    regions={}
    for layout in layouts:
        for region in layout["artwork"]["regions"]:
            regions.setdefault(region["id"],region["role"])
    if not regions:
        return []
    def choice(id,label,options,default):
        return {"id":id,"label":label,"type":"choice","options":[{"value":v,"label":name} for v,name in options],"default":default}
    def slider(id,label,maximum=100,minimum=0,units="%",kind="integer"):
        return {"id":id,"label":label,"type":kind,"minimum":minimum,"maximum":maximum,"units":units,"default":control_defaults()[id]}
    extent=policy["numerics"]["maximumDisplacement"]
    return [choice("planarActionMode","Original artwork motion",[("none","No authored motion"),("translate","Move the selected layer"),
        ("articulate","Move around the measured attachment")],"none"),
        choice("planarActionRegion","Affected artwork layer",[("","Choose a layer"),*((k,v) for k,v in sorted(regions.items()))],""),
        slider("planarActionStart","Start"),slider("planarActionReach","Reach target"),slider("planarActionRelease","Release"),
        slider("planarActionEnd","Finish"),slider("planarActionReachX","Horizontal movement",extent,-extent,"px","number"),
        slider("planarActionReachY","Vertical movement",extent,-extent,"px","number"),
        choice("planarActionRecovery","At the end",[("return","Return to rest"),("hold","Hold the new position")],"return"),
        slider("planarActionReachOpacity","Opacity at reach"),slider("planarActionEndOpacity","Opacity at the end")]

def schema(policy):
    label={"type":"string","minLength":1,"maxLength":policy["limits"]["label_bytes"]}
    frame={"type":"integer","minimum":0,"maxDigits":12}
    unit={"type":"number","minimum":0,"maximum":1,"maxDigits":20}
    pair={"type":"array","minItems":2,"maxItems":2,"items":{"type":"number","maxDigits":20}}
    return {"type":"array","maxItems":policy["limits"]["drivers"],"items":object_schema({
        "id":label,"region":label,"mode":{"enum":["translate","articulate"]},
        "startFrame":frame,"reachFrame":frame,"releaseFrame":frame,"endFrame":frame,
        "reachOffsetPx":pair,"endOffsetPx":pair,"opacity":{"oneOf":[{"type":"null"},
            object_schema({"atReach":unit,"atEnd":unit})]}})}


def functions(policy):
    f={}
    def define(name,parameters,body):
        f["artwork.free."+name]={"parameters":parameters,"body":body}
    def call(name,*args):
        return Call("artwork.free."+name,*args)
    def every(items,predicate,var="item"):
        return Q("eq",Len(Filter(items,predicate,var)),Len(items))
    def number(x):
        return G({"op":"match","value":x,"pattern":{"$var":"valid","$type":"number"}},"/matched")
    def eqn(left,right):return Both(Q("ge",left,right),Q("le",left,right))
    def vec(x):
        return Both(Q("eq",Len(x),C(2)),every(x,number(V("item"))))
    request=lambda key,default:G(V("request"),"/"+key,C(default))
    control=control_defaults()
    def setting(key):return request(key,control[key])
    direct=request(PORT,[])
    mode_control=setting("planarActionMode")
    amount=List(setting("planarActionReachX"),setting("planarActionReachY"))
    percentages=("planarActionStart","planarActionReach","planarActionRelease","planarActionEnd","planarActionReachOpacity","planarActionEndOpacity")
    frame_index=lambda key:Z("div",Z("mul",V("count"),setting(key)),C(100))
    action=R(id=C("owner-timed-region"),region=setting("planarActionRegion"),mode=mode_control,startFrame=frame_index("planarActionStart"),
        reachFrame=frame_index("planarActionReach"),releaseFrame=frame_index("planarActionRelease"),endFrame=frame_index("planarActionEnd"),
        reachOffsetPx=amount,endOffsetPx=T(Q("eq",setting("planarActionRecovery"),C("hold")),amount,C([0.,0.])),
        opacity=T(Both(Q("eq",setting("planarActionReachOpacity"),C(100)),Q("eq",setting("planarActionEndOpacity"),C(100))),C(None),
            R(atReach=A("div",setting("planarActionReachOpacity"),C(100)),atEnd=A("div",setting("planarActionEndOpacity"),C(100)))))
    define("request",["request","count"],T(Q("gt",Len(direct),C(0)),direct,
        T(Q("eq",mode_control,C("none")),C([]),
            Require(Both(Q("in",mode_control,C(["translate","articulate"])),
                Q("in",setting("planarActionRecovery"),C(["hold","return"])),
                Q("ne",setting("planarActionRegion"),C("")),
                *[Both(Q("ge",setting(k),C(0)),Q("le",setting(k),C(100)),Q("eq",Z("rem",setting(k),C(1)),C(0)))
                    for k in percentages]),List(action),"valid-button-authored-animation-region-and-percentages"))))
    q=V("action")
    clock_keys=("startFrame","reachFrame","releaseFrame","endFrame")
    time=lambda key:G(q,"/"+key)
    interval=Both(Q("ge",time("startFrame"),C(0)),Q("lt",time("startFrame"),time("reachFrame")),
        Q("le",time("reachFrame"),time("releaseFrame")),Q("lt",time("releaseFrame"),time("endFrame")),
        Q("le",time("endFrame"),V("count")),
        *[Q("eq",Z("rem",time(k),C(1)),C(0)) for k in clock_keys])
    displacement=lambda role:G(q,"/"+role)
    offset=displacement("reachOffsetPx");destination=displacement("endOffsetPx")
    amplitude=A("max",Call("style.norm",offset),Call("style.norm",destination))
    opac=G(q,"/opacity",C(None))
    exact=Filter(G(V("artwork"),"/regions"),Q("eq",G(V("item"),"/id"),G(q,"/region")))
    semantic=Filter(G(V("artwork"),"/regions"),Q("eq",G(V("item"),"/role"),G(q,"/region")))
    chosen=T(Q("eq",Len(exact),C(0)),semantic,exact)
    mode=G(q,"/mode")
    weights=G(V("region"),"/points")
    anchor_weights=every(G(V("region"),"/anchors"),eqn(G(At(weights,V("item")),"/coordinate"),C(0.)))

    define("admit-actions",["actions","artwork","count"],L([
        ("quantity",Require(Both(Q("gt",Len(V("actions")),C(0)),Q("le",Len(V("actions")),C(policy["limits"]["drivers"])),
            Q("eq",Len({"op":"unique","value":Map(V("actions"),G(V("item"),"/id"))}),Len(V("actions")))),
            C(True),"distinct-bounded-owner-authored-planar-role-actions")),
        ("admitted",Map(V("actions"),L([("regions",chosen),("region",At(Require(Q("eq",Len(V("regions")),C(1)),
            V("regions"),"free-action-identifies-one-actual-original-artwork-region"),C(0)))],
            Require(Both(interval,vec(offset),vec(destination),Q("in",mode,C(["translate","articulate"])),
                Q("le",amplitude,C(policy["numerics"]["maximumDisplacement"])),
                T(Q("eq",amplitude,C(0.)),C(True),
                    T(Q("eq",mode,C("translate")),Q("eq",Len(G(V("region"),"/anchors")),C(0)),
                        Both(Q("gt",Len(G(V("region"),"/anchors")),C(0)),anchor_weights,
                            every(weights,Both(Q("ge",G(V("item"),"/coordinate"),C(0.)),Q("le",G(V("item"),"/coordinate"),C(1.)))),
                            Q("gt",Len(Filter(weights,Q("gt",G(V("item"),"/coordinate"),C(0.)))),C(0))))),
                T(Q("ne",opac,C(None)),Both(*[Both(Q("ge",G(opac,"/"+k),C(0.)),Q("le",G(opac,"/"+k),C(1.))) for k in ("atReach","atEnd")]),C(True)),
                Either(Q("gt",amplitude,C(0.)),T(Q("ne",opac,C(None)),
                    Either(Q("lt",G(opac,"/atReach"),C(1.)),Q("lt",G(opac,"/atEnd"),C(1.))),C(False)))),
                Merge(q,R(region=G(V("region"),"/id"),maximumOffset=amplitude)),"free-action-timing-target-and-articulation-envelope")),"action"))],
        Require(every(G(V("artwork"),"/regions"),Q("le",G({"op":"numeric.sum","values":Map(Filter(
            V("admitted"),Q("eq",G(V("item"),"/region"),G(V("region"),"/id"))),G(V("item"),"/maximumOffset"))},"/value"),
            C(policy["numerics"]["maximumDisplacement"])),"region"),V("admitted"),
            "additive-owner-actions-stay-inside-actual-per-region-motion-grant")))

    define("curve",["frame","first","last","from","to","delay"],L([
        ("span",Z("sub",V("last"),V("first"))),
        ("u",A("div",Z("sub",V("frame"),V("first")),V("span"))),
        ("u2",A("mul",V("u"),V("u"))),
        ("f",A("mul",V("u2"),A("sub",C(3.),A("mul",C(2.),V("u"))))),
        ("slope",A("div",A("mul",C(6.),V("u"),A("sub",C(1.),V("u"))),
            A("mul",V("span"),_rational(V("delay"),floating=True)))),
        ("delta",Call("style.sub",V("to"),V("from")))],
        R(value=Call("style.add",V("from"),Call("style.scale",V("delta"),V("f"))),
            derivative=Call("style.scale",V("delta"),V("slope")))))
    hold=lambda value:R(value=value,derivative=Map(value,C(0.)))
    tick=V("frame")
    at=lambda key:G(V("action"),"/"+key)
    define("sample",["action","frame","rest","reach","end","delay"],
        T(Q("le",tick,at("startFrame")),hold(V("rest")),
            T(Q("lt",tick,at("reachFrame")),call("curve",tick,at("startFrame"),at("reachFrame"),V("rest"),V("reach"),V("delay")),
                T(Q("le",tick,at("releaseFrame")),hold(V("reach")),
                    T(Q("lt",tick,at("endFrame")),call("curve",tick,at("releaseFrame"),at("endFrame"),V("reach"),V("end"),V("delay")),
                        hold(V("end")))))))
    proof=R(kind=C("receiver-owned-authored-planar-action"),action=G(q,"/id"),source=G(V("artwork"),"/sourceSha256"))
    samples=lambda rest,reach,end:Map(Range(C(0),Z("add",V("count"),C(1))),
        Merge(call("sample",q,V("item"),rest,reach,end,V("delay")),R(time=At(V("times"),V("item")))))
    basic=lambda effect,units:R(id=Concat(G(q,"/id"),C(":"+effect)),effect=C(effect),units=C(units),frame=G(V("artwork"),"/frame"),
        source=proof,mapping=R(region=G(q,"/region"),targetPoints=C([])))
    movement=Merge(basic("displacement","px"),R(
        nativeDriver=R(retarget=R(valueKind=C("offset")),weightKnots=T(Q("eq",mode,C("articulate")),C([[0.,0.],[1.,1.]]),C(None)),
            composition=C("additive"),stateLaw=C(None)),
        samples=samples(C([0.,0.]),offset,destination)))
    opacity=Merge(basic("opacity","unit"),R(nativeDriver=R(composition=C("multiplicative"),stateLaw=C(None)),
        samples=samples(C([1.]),List(G(opac,"/atReach")),List(G(opac,"/atEnd")))))
    fields=Fold(V("admitted"),C([]),Concat(V("acc"),T(Q("ne",G(q,"/opacity",C(None)),C(None)),List(movement,opacity),List(movement))),"action")
    end_matches=every(V("admitted"),Both(eqn(At(G(V("item"),"/endOffsetPx"),C(0)),C(0.)),
        eqn(At(G(V("item"),"/endOffsetPx"),C(1)),C(0.)),
        eqn(G(V("item"),"/opacity/atEnd",C(1.)),C(1.))))
    define("timeline",["artwork","actions","duration","count"],L([
        ("scope",Require(Both(Q("gt",V("count"),C(0)),
            Q("le",V("count"),C(policy.get("maximumFrames",policy["frames"]))),Q("eq",Z("rem",V("count"),C(1)),C(0))),
            C(True),"bounded-owner-authored-original-animation-clock")),
        ("duration",_rational(V("duration"))),
        ("clock",Require(Q("gt",V("duration"),C({"numerator":0,"denominator":1})),C(True),"positive-authored-animation-duration")),
        ("delay",_rational(V("duration"),scale=R(numerator=C(1),denominator=V("count")))),
        ("times",Map(Range(C(0),Z("add",V("count"),C(1))),_rational(V("delay"),scale=V("item")))),
        ("admitted",call("admit-actions",V("actions"),V("artwork"),V("count")))],
        R(duration=V("duration"),times=V("times"),fields=fields,calls=C([]),placements=C([]),frameCount=V("count"),
            authoredPlayback=R(schema=C("asterion.native-e04-owner-action-timeline/1"),sourceSha256=G(V("artwork"),"/sourceSha256"),
                actions=V("admitted"),proposedClosedEnd=end_matches,interpolation=C("native-cubic-smoothstep-rest-reach-release")),
            duplicatePlaybackEndpoint=C(False),clockAuthority=C("exact-authored-frame-and-seconds-clock"))))
    return f
