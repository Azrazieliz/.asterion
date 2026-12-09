"""Portable bounded local rotations observed in actual signed native rig animation."""
from .knowledge_providers import A,At,Both,C,Call,Fold,G,L,Len,Map,Q,R,Range,Require,T,V

QUANTITY="joint-local-quaternion"
UNITS="unit-quaternion-xyzw"


def functions():
    f={}
    def define(name,parameters,body):
        f["motion.finite.q-"+name]={"parameters":parameters,"body":body}
    def call(name,*args):
        return Call("motion.finite.q-"+name,*args)
    left,right=V("left"),V("right")
    k=V("qLane")
    axis=Range(C(0),C(4))
    dot=Fold(axis,C(0.0),A("add",V("acc"),A("mul",At(left,k),At(right,k))),"qLane")
    define("dot",["left","right"],dot)
    q=V("q")
    scaled=lambda value,num:Map(axis,A("mul",At(value,k),num),"qLane")
    define("unit",["q"],L([("norm",A("sqrt",call("dot",q,q)))],
        Require(Both(Q("eq",Len(q),C(4)),Q("ge",V("norm"),C(.999)),Q("le",V("norm"),C(1.001))),
            scaled(q,A("div",C(1.),V("norm"))),"actual original unit quaternion")))
    dominant=Fold(Range(C(1),C(4)),C(0),
        T(Q("gt",A("abs",At(q,k)),A("abs",At(q,V("acc")))),k,V("acc")),"qLane")
    define("canonical",["q"],L([("dominant",dominant)],
        T(Q("lt",At(q,V("dominant")),C(0.)),scaled(q,C(-1.)),q)))
    define("align",["left","right"],T(Q("lt",call("dot",left,right),C(0.)),scaled(right,C(-1.)),right))
    cosine=A("max",C(0.),A("min",C(1.),A("abs",call("dot",left,right))))
    define("distance",["left","right"],A("mul",C(2.),A("acos",cosine)))
    angle=V("angle")
    da=V("dq")
    fraction=V("fraction")
    direction=Map(axis,A("sub",At(V("z"),k),A("mul",da,At(left,k))),"qLane")
    slerp=Map(axis,A("add",A("mul",At(left,k),A("cos",A("mul",angle,fraction))),
        A("mul",At(V("delta"),k),A("div",A("sin",A("mul",angle,fraction)),V("sine")))),"qLane")
    lerp=Map(axis,A("add",At(left,k),A("mul",fraction,A("sub",At(V("z"),k),At(left,k)))),"qLane")
    unit_safe=L([("norm",A("sqrt",call("dot",V("raw"),V("raw"))))],
        scaled(V("raw"),A("div",C(1.),V("norm"))))
    define("slerp",["left","right","fraction"],L([
        ("z",call("align",left,right)),("dq",cosine),("angle",A("acos",da)),("sine",A("sin",angle)),
        ("delta",direction),("raw",T(Q("le",V("sine"),C(1e-8)),lerp,slerp)),
    ],unit_safe))
    return f


def call(name,*args):
    return Call("motion.finite.q-"+name,*args)
