"""Fit signed local SO(3) from independent originals at different frame rates.

A bounded intervening interval can corroborate an actual measurement but is
never an observation. Source holes and disagreements remain hard barriers.
"""
from .knowledge_providers import A,At,Both,C,Call,Filter,Fold,L,Len,Map,Merge,Q,R,T,V,Z
from .knowledge_motion import _rational
from .owned.knowledge_reconstruction_native import All,G
from .knowledge_motion_finite_rotation import call as quaternion_call


def original_orientation_fit_functions(policy):
    f={}
    def define(name,args,body):
        f["motion.finite.orientation."+name]={"parameters":args,"body":body}
    target=V("target")
    state=V("state")
    knots=G(V("track"),"/samples")
    index=V("i")
    left=V("left")
    right=V("right")
    epoch=lambda item:G(item,"/time")
    sigma=lambda item:G(item,"/sigma")
    value=lambda item:G(item,"/value")
    visible=lambda item:Call("motion.finite.visible",item)
    define("first-at-or-after",["track","target"],G({"op":"iterate",
        "initial":R(lo=C(0),hi=Len(knots)),
        "condition":Q("lt",G(state,"/lo"),G(state,"/hi")),
        "body":L([("mid",Z("add",G(state,"/lo"),Z("div",Z("sub",G(state,"/hi"),G(state,"/lo")),C(2))))],
            T(Q("lt",epoch(At(knots,V("mid"))),target),R(lo=Z("add",V("mid"),C(1)),hi=G(state,"/hi")),
                R(lo=G(state,"/lo"),hi=V("mid")))),
        "stateName":"state","maximum":C(max(1,policy["maximumObservations"].bit_length()+1))},"/state/lo"))
    speed=G(V("track"),"/domain/maximumAngularSpeedRadiansPerSecond")
    dt=A("sub",epoch(right),epoch(left))
    before=A("sub",target,epoch(left))
    after=A("sub",epoch(right),target)
    left_radius=A("add",sigma(left),A("mul",speed,before))
    right_radius=A("add",sigma(right),A("mul",speed,after))
    distance=quaternion_call("distance",value(left),value(right))
    # A missing original between the neighbors cannot lie inside the cell.
    # Both neighboring source knots must genuinely have been visible and
    # their advance must fit the independently calibrated speed envelope.
    bracket=L([("left",At(knots,Z("sub",index,C(1)))),("right",At(knots,index))],
        T(Both(visible(left),visible(right),Q("gt",before,C(0.)),Q("gt",after,C(0.)),
            Q("le",dt,C(policy["maximumInterpolationGap"])),Q("le",distance,A("add",A("mul",speed,dt),sigma(left),sigma(right))),
            Q("lt",left_radius,C(3.141592653589793)),Q("lt",right_radius,C(3.141592653589793))),
            R(kind=C("between-visible-originals"),first=value(left),last=value(right),firstRadius=left_radius,lastRadius=right_radius),
            C(None)))
    exact=At(knots,index)
    define("support",["track","target","exactTime"],L([
        ("i",orientation_fit_call("first-at-or-after",V("track"),target))],
        T(Q("lt",index,Len(knots)),
            T(Q("eq",G(exact,"/exactTime"),V("exactTime")),
                T(visible(exact),R(kind=C("exact-original"),sample=exact),C(None)),
                T(Q("gt",index,C(0)),bracket,C(None))),C(None))))
    sample=V("candidate")
    support=V("support")
    def consistent(point,radius):
        return Q("le",quaternion_call("distance",value(sample),point),A("add",sigma(sample),radius))
    define("consistent",["candidate","support"],T(Q("eq",G(support,"/kind"),C("exact-original")),
        consistent(value(G(support,"/sample")),sigma(G(support,"/sample"))),
        Both(consistent(G(support,"/first"),G(support,"/firstRadius")),consistent(G(support,"/last"),G(support,"/lastRadius")))))
    original=G(V("item"),"/sample")
    direct=Filter(V("supports"),Q("eq",G(V("item"),"/kind"),C("exact-original")))
    candidates=Map(direct,original)
    all_consistent=Filter(V("candidates"),All(V("supports"),orientation_fit_call("consistent",sample,V("item"))),"candidate")
    ranked={"op":"sort","order":"numeric","value":V("eligible"),"key":sigma(V("item"))}
    chosen=V("selected")
    extra=A("add",sigma(V("item")),quaternion_call("distance",value(chosen),value(V("item"))))
    declare=L([("selected",At(ranked,C(0)))],Merge(chosen,R(
        sigma=Fold(V("candidates"),sigma(chosen),A("max",V("acc"),extra)),
        originalFitState=C("actual-original-rotation-with-independent-constraints"),
        fitObservations=Len(V("candidates")),
        boundedFitWorks=Z("sub",Len(V("supports")),Len(V("candidates"))))))
    define("knot",["fits","exactTime","empty"],L([
        ("target",_rational(V("exactTime"),floating=True)),
        ("supports",Map(V("fits"),orientation_fit_call("support",V("item"),target,V("exactTime"))))],
        T(All(V("supports"),Q("ne",V("item"),C(None))),L([
            ("candidates",candidates),("eligible",all_consistent)],
            T(Q("gt",Len(V("eligible")),C(0)),declare,V("empty"))),V("empty"))))
    return f


def orientation_fit_call(name,*args):
    return Call("motion.finite.orientation."+name,*args)
