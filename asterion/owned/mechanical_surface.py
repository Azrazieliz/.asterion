"""Compile file-owned surface/rig correspondence into actual mechanics terms.

Every emitted world-position expression comes from the actual native mesh,
complete skin influences, morph state and coordinate bindings. No collision
proxy or unverified caller triangle replaces the original surface. This is
source construction of the portable owned program, not a host scene model.
"""
from __future__ import annotations

from .resolver_native import const,var,record,array,get,at,bind,call,compare,branch,map_,concat,merge,require,function
from .production_native import arithmetic,integer,length
from .construction_native import range_,flat,fold,and_,kind_is


def scalar(value):
    return record(op=const("constant"),value=value)


def term(op,*args):
    return record(op=const(op),args=array(*args))


def keyed(value):
    return {"op":"digest","domain":"actual-mechanical-binding-v1","value":value}


def optional(table,key):
    return {"op":"get","value":table,"path":concat(const("/"),key),"default":const(None)}


def surface_functions():
    functions={}
    binding=var("binding")
    normalized=branch(compare("eq",get(binding,"/kind"),const("component")),
        record(kind=get(binding,"/kind"),id=get(binding,"/id"),vertex=get(binding,"/vertex"),axis=get(binding,"/axis"),frame=get(binding,"/frame"),unit=get(binding,"/unit")),
        record(kind=get(binding,"/kind"),id=get(binding,"/id"),path=get(binding,"/path"),axis=get(binding,"/axis"),frame=get(binding,"/frame"),unit=get(binding,"/unit")))
    functions["surface.binding-key"] = function(["binding"],keyed(normalized))
    functions["surface.binding-index"] = function(["bindings"],{"op":"object","entries":map_(range_(length(var("bindings"))),"index",
        array(call("surface.binding-key",at(var("bindings"),var("index"))),record(binding=at(var("bindings"),var("index")),index=var("index"))))})
    functions["surface.coordinate"] = function(["index","requested","original"],bind([
        ("found",optional(var("index"),call("surface.binding-key",var("requested")))),
    ],branch(compare("eq",var("found"),const(None)),scalar(var("original")),
        record(op=const("coordinate"),index=get(var("found"),"/index")))))
    functions["surface.matrix"] = function(["actual","column_major"],map_(range_(const(4)),"row",map_(range_(const(4)),"column",
        scalar(branch(var("column_major"),at(at(var("actual"),var("column")),var("row")),at(at(var("actual"),var("row")),var("column"))))))
    functions["surface.identity"] = function([],const([[{"op":"constant","value":float(row==column)} for column in range(4)] for row in range(4)]))
    functions["surface.multiply"] = function(["left","right"],map_(range_(const(4)),"row",map_(range_(const(4)),"column",
        record(op=const("add"),args=map_(range_(const(4)),"k",term("mul",at(at(var("left"),var("row")),var("k")),at(at(var("right"),var("k")),var("column"))))))))
    functions["surface.transform"] = function(["matrix","point"],map_(range_(const(3)),"row",
        record(op=const("add"),args=concat(map_(range_(const(3)),"axis",term("mul",at(at(var("matrix"),var("row")),var("axis")),at(var("point"),var("axis")))),
            array(at(at(var("matrix"),var("row")),const(3)))))))
    joint=var("joint")
    def joint_value(path,axis,unit):
        return call("surface.coordinate",var("index"),record(kind=const("joint"),id=get(joint,"/id"),path=const(path),axis=const(axis),frame=const("local"),unit=const(unit)),
            at(get(joint,"/"+path),const(axis)))
    q=var("q")
    x,y,z,w=(at(q,const(axis)) for axis in range(4))
    two,one,zero=scalar(const(2.)),scalar(const(1.)),scalar(const(0.))
    rotation=array(
        array(term("sub",one,term("mul",two,term("add",term("mul",y,y),term("mul",z,z)))),term("mul",two,term("sub",term("mul",x,y),term("mul",z,w))),term("mul",two,term("add",term("mul",x,z),term("mul",y,w)))),
        array(term("mul",two,term("add",term("mul",x,y),term("mul",z,w))),term("sub",one,term("mul",two,term("add",term("mul",x,x),term("mul",z,z)))),term("mul",two,term("sub",term("mul",y,z),term("mul",x,w)))),
        array(term("mul",two,term("sub",term("mul",x,z),term("mul",y,w))),term("mul",two,term("add",term("mul",y,z),term("mul",x,w))),term("sub",one,term("mul",two,term("add",term("mul",x,x),term("mul",y,y))))))
    functions["surface.local-joint"] = function(["joint","index"],bind([
        ("raw",array(*(joint_value("rotation",axis,"unit") for axis in range(4)))),
        ("norm",term("sqrt",record(op=const("add"),args=map_(var("raw"),"item",term("mul",var("item"),var("item")))))),
        ("q",map_(var("raw"),"item",term("div",var("item"),var("norm")))),
        ("rotation",rotation),("scale",array(*(joint_value("scale",axis,"unit") for axis in range(3)))),
        ("translation",array(*(joint_value("translation",axis,"m") for axis in range(3)))),
    ],concat(map_(range_(const(3)),"row",concat(map_(range_(const(3)),"column",term("mul",at(at(var("rotation"),var("row")),var("column")),at(var("scale"),var("column")))),
        array(at(var("translation"),var("row"))))),array(array(zero,zero,zero,one)))))
    parent=get(joint,"/parent",None)
    functions["surface.parent"] = function(["joint","joints"],branch(compare("eq",parent,const(None)),const(None),
        branch(kind_is(parent,"integer"),parent,
            at(require(compare("eq",length({"op":"filter","value":range_(length(var("joints"))),"itemName":"j","body":compare("eq",get(at(var("joints"),var("j")),"/id"),parent)}),const(1)),
                {"op":"filter","value":range_(length(var("joints"))),"itemName":"j","body":compare("eq",get(at(var("joints"),var("j")),"/id"),parent)},"actual-parent-joint-identity"),const(0)))))
    slot=var("slot")
    next_world=map_(range_(length(var("joints"))),"slot",branch(compare("ne",at(get(var("state"),"/world"),slot),const(None)),at(get(var("state"),"/world"),slot),bind([
        ("joint",at(var("joints"),slot)),("parent",call("surface.parent",joint,var("joints"))),
        ("ready",branch(compare("eq",var("parent"),const(None)),const(True),compare("ne",at(get(var("state"),"/world"),var("parent")),const(None)))),
    ],branch(var("ready"),bind([("local",call("surface.local-joint",joint,var("index")))],
        branch(compare("eq",var("parent"),const(None)),var("local"),call("surface.multiply",at(get(var("state"),"/world"),var("parent")),var("local")))),const(None)))))
    incomplete=lambda value:{"op":"filter","value":value,"itemName":"matrix","body":compare("eq",var("matrix"),const(None))}
    iteration={"op":"iterate","stateName":"state","initial":record(world=map_(var("joints"),"joint",const(None))),"maximum":length(var("joints")),
        "condition":compare("gt",length(incomplete(get(var("state"),"/world"))),const(0)),"body":record(world=next_world)}
    functions["surface.world-joints"] = function(["joints","index"],bind([("resolved",iteration)],
        require(get(var("resolved"),"/complete"),get(var("resolved"),"/state/world"),"actual-native-rig-is-acyclic-and-complete")))
    component=var("component")
    # `get` defaults below are actual expressions, not literal schema objects.
    targets={"op":"get","value":component,"path":"/morphTargets","default":get(component,"/morph_targets",[])}
    weights={"op":"get","value":component,"path":"/morphWeights","default":{"op":"get","value":component,"path":"/morph_weights","default":map_(var("targets"),"target",const(0.))}}
    morphed=map_(range_(const(3)),"axis",record(op=const("add"),args=concat(array(scalar(at(at(get(component,"/vertices"),var("vertex")),var("axis")))),
        map_(range_(length(var("targets"))),"morph",branch(compare("eq",get(at(var("targets"),var("morph")),"/positions",None),const(None)),zero,
            term("mul",scalar(at(var("morph_weights"),var("morph"))),scalar(at(at(get(at(var("targets"),var("morph")),"/positions"),var("vertex")),var("axis")))))))))
    weighted_matrix=map_(range_(const(4)),"row",map_(range_(const(4)),"column",term("div",
        record(op=const("add"),args=map_(range_(length(var("weights"))),"influence",term("mul",scalar(at(var("weights"),var("influence"))),
            at(at(at(var("skin_matrices"),at(var("palette"),var("influence"))),var("row")),var("column"))))),scalar(var("weight_total")))))
    requested=record(kind=const("component"),id=get(component,"/id"),vertex=var("vertex"),axis=var("axis"),frame=const("world"),unit=const("m"))
    functions["surface.vertex"] = function(["component","vertex","index","skin_matrices"],bind([
        ("targets",targets),("morph_weights",weights),
        ("morph_extent",require(compare("eq",length(var("targets")),length(var("morph_weights"))),const(True),"complete-original-morph-weights")),
        ("point",morphed),
        ("skin",get(component,"/weights",[])),
        ("matrix",branch(compare("eq",length(var("skin")),const(0)),
            branch(compare("eq",get(component,"/transform",None),const(None)),call("surface.identity"),call("surface.matrix",get(component,"/transform"),compare("eq",get(component,"/matrixConvention",None),const("column-major")))),
            bind([("weights",at(var("skin"),var("vertex"))),("palette",at(get(component,"/joint_indices"),var("vertex"))),
                ("paired",require(compare("eq",length(var("weights")),length(var("palette"))),const(True),"complete-actual-skin-influences")),
                ("weight_total",fold(var("weights"),"weight",const(0.),arithmetic("add",var("acc"),var("weight")))),
                ("positive",require(compare("gt",var("weight_total"),const(0.)),const(True),"positive-complete-skin-weight")),
            ],weighted_matrix))),
        ("world",call("surface.transform",var("matrix"),var("point"))),
    ],map_(range_(const(3)),"axis",bind([("found",optional(var("index"),call("surface.binding-key",requested)))],
        branch(compare("eq",var("found"),const(None)),at(var("world"),var("axis")),record(op=const("coordinate"),index=get(var("found"),"/index")))))))
    functions["surface.geometry"] = function(["scene","motion"],bind([
        ("index",call("surface.binding-index",get(var("motion"),"/bindings"))),
        ("joints",get(var("scene"),"/joints",[])),("world",call("surface.world-joints",var("joints"),var("index"))),
        ("inverse",get(var("scene"),"/inverse_bind_matrices",[])),
        ("complete_inverse",require(compare("eq",length(var("world")),length(var("inverse"))),const(True),"all-original-inverse-bind-matrices-retained")),
        ("skin_matrices",map_(range_(length(var("world"))),"joint",call("surface.multiply",at(var("world"),var("joint")),
            call("surface.matrix",at(var("inverse"),var("joint")),compare("eq",get(var("scene"),"/matrixConvention",None),const("column-major")))))),
        ("assembled",fold(get(var("scene"),"/components"),"component",record(vertices=const([]),triangles=const([])),bind([
            ("offset",length(get(var("acc"),"/vertices"))),
            ("physics",at(get(var("motion"),"/surfacePhysics"),get(component,"/id"))),
            ("thickness",require(compare("ge",get(var("physics"),"/thickness"),const(0.)),get(var("physics"),"/thickness"),"actual-owned-surface-thickness")),
            ("vertices",map_(range_(length(get(component,"/vertices"))),"vertex",record(id=record(component=get(component,"/id"),vertex=var("vertex")),
                source=record(component=get(component,"/id"),vertex=var("vertex")),position=call("surface.vertex",component,var("vertex"),var("index"),var("skin_matrices"))))),
            ("triangles",map_(range_(length(get(component,"/triangles"))),"primitive",record(id=record(component=get(component,"/id"),triangle=var("primitive")),
                source=record(component=get(component,"/id"),triangle=var("primitive")),thickness=var("thickness"),
                vertices=map_(at(get(component,"/triangles"),var("primitive")),"vertex",require(compare("lt",var("vertex"),length(get(component,"/vertices"))),
                    integer("add",var("offset"),var("vertex")),"actual-native-face-vertex-index"))))),
        ],record(vertices=concat(get(var("acc"),"/vertices"),var("vertices")),triangles=concat(get(var("acc"),"/triangles"),var("triangles")))))),
    ],merge(record(schema=const("asterion.mechanical-collision-geometry/1"),positionUnit=const("m"),frame=const("world"),
        sourceBindings=get(var("motion"),"/bindings"),surfacePhysics=get(var("motion"),"/surfacePhysics")),var("assembled"))))
    return functions
