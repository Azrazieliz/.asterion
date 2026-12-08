"""Lower enrolled spatial hold/clear actions into operative native constraints.

Only actions explicitly opting into this solver authority affect motion.
Geometry/visibility and the original action window remain separately
observed. These are squared-distance constraints, not contact or grip laws.
"""
from .construction_native import and_, fold, range_
from .production_native import arithmetic, integer, length
from .resolver_native import (array, at, bind, branch, call, compare, concat, const, filter_, function, get, map_,
                              merge, record, require, var)


def constraint_functions():
    definitions={}
    define=lambda name,args,body:definitions.update({"spatial.action."+name:function(args,body)})
    scalar=lambda value:record(op=const("constant"), value=value)
    expr=lambda op,*args:record(op=const(op),args=array(*args))
    rational=lambda value,scale=1:{"op":"rational","value":value,
        "scale":const({"numerator":scale,"denominator":1})}
    difference=lambda a,z:get({"op":"rational","value":a,"offset":rational(z,-1)},"/numerator")
    bound=var("anchor")
    denominator=get(bound,"/denominator")
    weights=get(bound,"/weights")
    define("anchor",["anchor"],bind([
        ("denominator",require(compare("in",denominator,const([1<<i for i in range(32)])),denominator,
            "actual-dyadic-spatial-solver-anchor")),
        ("weights",require(and_(compare("eq",length(weights),const(3)),
            *[compare("ge",at(weights,const(i)),const(0)) for i in range(3)],
            compare("eq",integer("add",integer("add",at(weights,const(0)),at(weights,const(1))),at(weights,const(2))),var("denominator"))),
            weights,"actual-exact-nonnegative-native-anchor-weights")),
    ],record(component=get(bound,"/component"),triangle=get(bound,"/triangle"),
        barycentric=map_(var("weights"),"weight",{"op":"rational",
            "value":record(numerator=var("weight"),denominator=var("denominator")),"float":True}))))
    a=var("action")
    limits=get(a,"/solverConstraint")
    event_kind=get(a,"/kind")
    near=get(a,"/distance/nearMetres")
    far=get(a,"/distance/farMetres")
    margin=get(limits,"/marginMetres")
    derive_limit=branch(compare("eq",event_kind,const("hold")),arithmetic("sub",near,margin),arithmetic("add",far,margin))
    define("one",["geometry","programId","action"],bind([
        ("safe",require(and_(compare("in",event_kind,const(["hold","clear"])),
            compare("eq",get(limits,"/schema"),const("asterion.spatial-distance-solver-authority/1")),
            compare("gt",near,const(0.)),compare("gt",far,near),
            compare("gt",margin,const(0.)),branch(compare("eq",event_kind,const("hold")),compare("lt",margin,near),const(True)),
            compare("gt",get(limits,"/residualScale"),const(0.))),
            const(True),"explicit-spatial-hold-clear-solver-authority-and-positive-physical-margin")),
        ("actor",call("contact.anchor",var("geometry"),call("spatial.action.anchor",get(a,"/actor")))),
        ("target",call("contact.anchor",var("geometry"),call("spatial.action.anchor",get(a,"/target")))),
        ("distinct",require(compare("ne",get(var("actor"),"/selected"),get(var("target"),"/selected")),const(True),
            "actual-distinct-spatial-action-material-faces")),
        ("difference",call("contact.diff",get(var("actor"),"/point"),get(var("target"),"/point"))),
        ("distance2",call("contact.dot",var("difference"),var("difference"))),
        ("derived",derive_limit),
        ("limit",require(branch(compare("eq",event_kind,const("hold")),
            and_(compare("gt",var("derived"),const(0.)),compare("lt",var("derived"),near)),
            compare("gt",var("derived"),far)),scalar(var("derived")),"actual-positive-separation-from-observed-action-threshold")),
        ("limit2",expr("mul",var("limit"),var("limit"))),
    ],record(id=concat(const("spatial-action/"),{"op":"digest","domain":"native-E04-authored-action-constraint/v1",
        "value":record(program=var("programId"),action=get(a,"/id"))}),kind=const("nonnegative"),compliance=const(0.),
        unit=const("m^2"),residualScale=get(limits,"/residualScale"),continuousTolerance=const(0.),friction=const(None),
        expression=branch(compare("eq",event_kind,const("hold")),expr("sub",var("limit2"),var("distance2")),
            expr("sub",var("distance2"),var("limit2"))))))
    native=var("program")
    action=var("scoped")
    active=filter_(get(native,"/actions"),"scoped",branch(compare("ne",get(action,"/solverConstraint",None),const(None)),
        and_(compare("ge",difference(var("left"),get(action,"/window/start")),const(0)),
             compare("ge",difference(get(action,"/window/end"),var("right")),const(0))),const(False)))
    define("step-constraints",["geometry","programs","left","right"],fold(var("programs"),"program",const([]),
        concat(var("acc"),map_(active,"scoped",call("spatial.action.one",var("geometry"),get(native,"/id"),action)))))
    define("bind-plan",["motion","requirements"],branch(compare("eq",var("requirements"),const(None)),
        branch(compare("eq",get(var("motion"),"/spatialActionPrograms",None),const(None)),var("motion"),
            merge(var("motion"),record(spatialActionPrograms=const([])))),
        merge(var("motion"),record(spatialActionPrograms=filter_(var("requirements"),"program",
            compare("eq",get(native,"/schema"),const("asterion.spatial-anchor-action-program/1")))))))
    return definitions
