"""File-owned native E04 equation construction, dynamics and frame realization.

The independent temporal-image path remains intact. This path decodes actual
scene-specific coordinates, forces and constitutive equations with E04's owned
model, compiles its bounded expression graph, solves the real state trajectory,
and renders/exports the retained native scene. The numerical kernel contains
no motion library or Character/garment intelligence. Residual convergence is
recorded separately from physical-model validity and independent quality.
"""
from __future__ import annotations

from .contracts import OwnedFault
from .resolver import object_schema
from .resolver_native import const,var,record,array,get,at,bind,call,compare,branch,map_,concat,merge,require,function
from .production_native import arithmetic,integer,length,native_invocation,native_result,uuid_functions,value_functions,resource_functions
from .construction_native import native_functions,condition_bindings,range_,flat,fold,and_,or_


def filter_(value,name,predicate):
    return {"op":"filter","value":value,"itemName":name,"body":predicate}


def all_(value,name,predicate):
    return compare("eq",length(filter_(value,name,{"op":"not","value":predicate})),const(0))


def mechanical_schema(limits):
    number={"type":"number","maxDigits":20}
    nonnegative={**number,"minimum":0}
    positive={**number,"minimum":1e-12}
    integer_={"type":"integer","minimum":0,"maxDigits":20}
    label={"type":"string","minLength":1,"maxLength":limits["label_bytes"]}
    arr=lambda row,n,minimum=0:{"type":"array","items":row,"minItems":minimum,"maxItems":n}
    vector=lambda n:arr(number,n,n)
    time=object_schema({"numerator":integer_,"denominator":{**integer_,"minimum":1}})
    coordinate={**integer_,"maximum":limits["coordinates"]-1}
    node={**integer_,"maximum":limits["expression_nodes"]-1}
    binding={"oneOf":[
        object_schema({"kind":{"const":"component"},"id":label,"vertex":{**integer_,"maximum":limits["vertices"]-1},"axis":{**integer_,"maximum":2},"frame":{"const":"world"},"unit":{"const":"m"}}),
        object_schema({"kind":{"const":"joint"},"id":label,"path":{"enum":["translation","rotation","scale"]},"axis":{**integer_,"maximum":3},"frame":{"const":"local"},"unit":{"enum":["m","unit"]}}),
    ]}
    expressions={"oneOf":[
        object_schema({"kind":{"const":"constant"},"value":number}),
        object_schema({"kind":{"const":"coordinate"},"index":coordinate}),
        object_schema({"kind":{"const":"time"}}),
        object_schema({"kind":{"const":"control"},"source":{**integer_,"maximum":limits["motion_sources"]-1},"path":label}),
        object_schema({"kind":{"const":"operator"},"operator":{"enum":["add","sub","mul","div","neg","sqrt","sin","cos","exp","log","atan2","min","max"]},
            "arguments":arr(node,limits["operands"],1),"tieDerivative":{"const":"left"}}),
    ]}
    constraint=object_schema({"id":label,"kind":{"enum":["equal","nonnegative"]},"compliance":nonnegative,"residualScale":positive,"root":node})
    view=object_schema({"camera":object_schema({"projection":{"const":"perspective"},"position":vector(3),"target":vector(3),"up":vector(3),
        "near":positive,"far":positive,"verticalFovDegrees":{**positive,"maximum":179}}),
        "lighting":object_schema({"ambient":vector(3),"directional":arr(object_schema({"direction":vector(3),"radiance":vector(3)}),limits["lights"]),
            "exposure":positive,"toneMap":{"enum":["linear","aces"]}}),
        "background":arr({"type":"integer","minimum":0,"maximum":255,"maxDigits":3},4,4)})
    step=object_schema({"time":time,"forces":arr(number,limits["coordinates"],1),"damping":nonnegative})
    return object_schema({"bindings":arr(binding,limits["coordinates"],1),"initialCoordinates":arr(number,limits["coordinates"],1),
        "initialVelocity":arr(number,limits["coordinates"],1),"inverseMass":{"oneOf":[arr(nonnegative,limits["coordinates"],1),
            object_schema({"diagonal":arr(nonnegative,limits["coordinates"],1)}),
            object_schema({"matrix":arr(arr(number,limits["coordinates"],1),limits["coordinates"],1)})]},
        "stateScale":arr(positive,limits["coordinates"]*2,2),"fixed":arr(object_schema({"index":{**integer_,"maximum":limits["coordinates"]*2-1},"value":number}),limits["coordinates"]*2),
        "nodes":arr(expressions,limits["expression_nodes"],1),"constraints":arr(constraint,limits["constraints"]),
        "steps":arr(step,limits["steps"],1),"duration":time,"periodic":{"type":"boolean"},"view":view,
        "parameterEvidence":arr(label,limits["evidence"]),"uncertainty":nonnegative,"unresolved":arr(label,limits["evidence"])})


def equation_functions(namespace,plan,entries):
    functions={}
    node=var("node")
    argument=at(var("lowered"),var("argument"))
    valid_argument=require(compare("lt",var("argument"),length(var("lowered"))),argument,"mechanical-expression-topological-order")
    operator=record(op=get(node,"/operator"),args=map_(get(node,"/arguments"),"argument",valid_argument),tieDerivative=get(node,"/tieDerivative"))
    control=get(at(var("controls"),get(node,"/source")),"/result")
    selected_control={"op":"get","value":control,"path":get(node,"/path")}
    expression=branch(compare("eq",get(node,"/kind"),const("constant")),record(op=const("constant"),value=get(node,"/value")),
        branch(compare("eq",get(node,"/kind"),const("coordinate")),require(compare("lt",get(node,"/index"),var("coordinate_count")),
            record(op=const("coordinate"),index=get(node,"/index")),"actual-mechanical-coordinate-reference"),
        branch(compare("eq",get(node,"/kind"),const("time")),record(op=const("constant"),value={"op":"rational","value":var("time"),"float":True}),
        branch(compare("eq",get(node,"/kind"),const("control")),record(op=const("constant"),value=selected_control),
            require(compare("eq",get(node,"/kind"),const("operator")),operator,"mechanical-expression-kind")))))
    functions["motion.expression"] = function(["node","lowered","time","controls","coordinate_count"],expression)
    motion=var("motion")
    functions["motion.controls"] = function(["sources","time"],map_(var("sources"),"source",{
        "op":"native.invoke","request":record(namespace=get(var("source"),"/namespace"),revision=get(var("source"),"/revision"),
            operation=get(var("source"),"/operation"),inputs=record(time=var("time")),
            lease=get(var("source"),"/lease",None),lease_epoch=get(var("source"),"/lease_epoch",None),generation=get(var("source"),"/generation",None),
            binding=get(var("source"),"/binding",None))}))
    lowered=fold(get(motion,"/nodes"),"node",const([]),concat(var("acc"),array(call("motion.expression",node,var("acc"),var("time"),var("controls"),length(get(motion,"/bindings"))))))
    functions["motion.constraints"] = function(["motion","time","controls"],bind([("lowered",lowered)],
        map_(get(motion,"/constraints"),"constraint",require(compare("lt",get(var("constraint"),"/root"),length(var("lowered"))),
            record(id=get(var("constraint"),"/id"),kind=get(var("constraint"),"/kind"),compliance=get(var("constraint"),"/compliance"),
                residualScale=get(var("constraint"),"/residualScale"),expression=at(var("lowered"),get(var("constraint"),"/root"))),"actual-constraint-expression-root"))))
    return functions


def realization_functions(namespace,plan,entries):
    from .construction_native import kind_is
    functions={}
    motion,scene=var("motion"),var("scene")
    binding=var("binding")
    table=branch(compare("eq",get(binding,"/kind"),const("component")),get(scene,"/components"),get(scene,"/joints"))
    selected=filter_(table,"object",compare("eq",get(var("object"),"/id"),get(binding,"/id")))
    part_check=and_(compare("lt",get(binding,"/vertex"),length(get(var("object"),"/vertices"))),compare("lt",get(binding,"/axis"),const(3)),
        compare("eq",get(binding,"/frame"),const("world")),compare("eq",get(binding,"/unit"),const("m")))
    joint_check=and_(compare("lt",get(binding,"/axis"),branch(compare("eq",get(binding,"/path"),const("rotation")),const(4),const(3))),
        compare("eq",get(binding,"/frame"),const("local")),compare("eq",get(binding,"/unit"),branch(compare("eq",get(binding,"/path"),const("translation")),const("m"),const("unit"))))
    functions["motion.binding"] = function(["scene","binding"],bind([
        ("object",at(require(compare("eq",length(selected),const(1)),selected,"mechanical-binding-actual-scene-identity"),const(0))),
    ],require(branch(compare("eq",get(binding,"/kind"),const("component")),part_check,joint_check),binding,"native-mechanical-coordinate-frame")))
    functions["motion.validate"] = function(["scene","motion"],bind([
        ("bindings",map_(get(motion,"/bindings"),"binding",call("motion.binding",scene,binding))),
        ("distinct",require(compare("eq",length({"op":"unique","value":var("bindings")}),length(var("bindings"))),const(True),"one-native-binding-per-coordinate")),
        ("extent",length(var("bindings"))),
        ("shape",require(and_(compare("eq",length(get(motion,"/initialCoordinates")),var("extent")),
            compare("eq",length(get(motion,"/initialVelocity")),var("extent")),
            compare("eq",length(get(motion,"/stateScale")),integer("mul",const(2),var("extent")))),const(True),"actual-native-mechanical-state-extent")),
        ("last_time",fold(get(motion,"/steps"),"step",const({"numerator":0,"denominator":1}),require(and_(
            compare("gt",get(var("step"),"/time"),var("acc")),compare("eq",length(get(var("step"),"/forces")),var("extent"))),get(var("step"),"/time"),"strict-complete-native-step-clock"))),
        ("complete_clock",require(and_(compare("le",var("last_time"),get(motion,"/duration")),compare("ge",var("last_time"),get(motion,"/duration"))),const(True),"mechanical-steps-cover-actual-duration")),
        ("pending",require(compare("eq",length(get(motion,"/unresolved")),const(0)),const(True),"unresolved-motion-equations-require-correction")),
        ("mass",call("motion.mass",get(motion,"/inverseMass"),var("extent"))),
    ],merge(motion,record(inverseMass=var("mass")))))
    mass=var("mass")
    diagonal=branch(kind_is(mass,"array"),mass,get(mass,"/diagonal",None))
    functions["motion.mass"] = function(["mass","extent"],bind([("diagonal",diagonal)],
        branch(compare("ne",var("diagonal"),const(None)),require(compare("eq",length(var("diagonal")),var("extent")),record(diagonal=var("diagonal")),"complete-native-diagonal-mass"),
            require(and_(compare("eq",length(get(mass,"/matrix")),var("extent")),all_(get(mass,"/matrix"),"row",compare("eq",length(var("row")),var("extent")))),mass,"complete-native-generalized-mass"))))
    step=var("step")
    time=get(step,"/time")
    delta={"op":"rational","value":time,"offset":{"op":"rational","value":var("previous_time"),"scale":const(-1)},"float":True}
    functions["motion.step-definition"] = function(["motion","step","previous_time","sources"],bind([
        ("controls",call("motion.controls",var("sources"),time)),
        ("constraints",call("motion.constraints",motion,time,var("controls"))),
    ],record(dt=delta,damping=get(step,"/damping"),forces=get(step,"/forces"),coordinateUnits=map_(get(motion,"/bindings"),"binding",get(binding,"/unit")),
        inverseMass=get(motion,"/inverseMass"),constraints=var("constraints"),controlReceipts=var("controls"))))
    schedule=fold(get(motion,"/steps"),"step",record(time=const({"numerator":0,"denominator":1}),steps=const([])),bind([
        ("definition",call("motion.step-definition",motion,step,get(var("acc"),"/time"),var("sources"))),
    ],record(time=time,steps=concat(get(var("acc"),"/steps"),array(var("definition"))))))
    initial=record(coordinates=get(motion,"/initialCoordinates"),velocity=get(motion,"/initialVelocity"),multipliers=const([]))
    advance=fold(var("definitions"),"definition",record(state=initial,frames=const([])),bind([
        ("updated",get(native_invocation(namespace,entries["mechanical_step"],merge(var("definition"),record(state=get(var("acc"),"/state")))),"/result")),
        ("converged",require(get(var("updated"),"/converged"),const(True),"native-mechanical-substep-residual")),
    ],record(state=get(var("updated"),"/state"),frames=concat(get(var("acc"),"/frames"),array(var("updated"))))))
    periodic=get(native_invocation(namespace,entries["mechanical_cycle"],record(initial=initial,stateScale=get(motion,"/stateScale"),
        fixed=get(motion,"/fixed"),steps=var("definitions"))),"/result")
    functions["motion.solve"] = function(["motion","sources"],bind([
        ("schedule",schedule),("definitions",get(var("schedule"),"/steps")),
        ("solution",branch(get(motion,"/periodic"),periodic,advance)),
        ("closure",require(branch(get(motion,"/periodic"),get(var("solution"),"/converged"),const(True)),const(True),"actual-periodic-shooting-closure")),
    ],record(initial=branch(get(motion,"/periodic"),get(var("solution"),"/initial"),initial),frames=get(var("solution"),"/frames"),
        definitions=var("definitions"),solution=var("solution"),timeUnit=const("s"))))
    matches=filter_(range_(length(get(motion,"/bindings"))),"coordinate",compare("eq",at(get(motion,"/bindings"),var("coordinate")),var("requested")))
    functions["motion.value"] = function(["motion","state","requested","original"],bind([("matches",matches)],
        branch(compare("eq",length(var("matches")),const(0)),var("original"),at(get(var("state"),"/coordinates"),at(var("matches"),const(0))))))
    states=concat(array(get(var("solved"),"/initial")),map_(get(var("solved"),"/frames"),"frame",get(var("frame"),"/state")))
    joint=var("joint")
    path=var("path")
    original=at(at(joint,path),var("axis"))
    requested=record(kind=const("joint"),id=get(joint,"/id"),path=path,axis=var("axis"),frame=const("local"),
        unit=branch(compare("eq",path,const("translation")),const("m"),const("unit")))
    samples=map_(var("states"),"state",map_(range_(branch(compare("eq",path,const("rotation")),const(4),const(3))),"axis",
        call("motion.value",motion,var("state"),requested,original)))
    channels=flat(map_(get(scene,"/joints"),"joint",map_(const(["translation","rotation","scale"]),"path",
        record(target=record(kind=const("joint"),id=get(joint,"/id")),path=path,interpolation=const("LINEAR"),samples=samples))))
    component=var("component")
    affected=filter_(get(scene,"/components"),"component",compare("gt",length(filter_(get(motion,"/bindings"),"binding",and_(
        compare("eq",get(binding,"/kind"),const("component")),compare("eq",get(binding,"/id"),get(component,"/id"))))),const(0)))
    complete_component=all_(range_(length(get(component,"/vertices"))),"vertex",all_(range_(const(3)),"axis",compare("eq",length(filter_(
        get(motion,"/bindings"),"binding",and_(compare("eq",get(binding,"/kind"),const("component")),compare("eq",get(binding,"/id"),get(component,"/id")),
            compare("eq",get(binding,"/vertex"),var("vertex")),compare("eq",get(binding,"/axis"),var("axis"))))),const(1))))
    positions=map_(var("states"),"state",map_(range_(length(get(component,"/vertices"))),"vertex",map_(range_(const(3)),"axis",
        call("motion.value",motion,var("state"),record(kind=const("component"),id=get(component,"/id"),vertex=var("vertex"),axis=var("axis"),frame=const("world"),unit=const("m")),const(None)))))
    fields=map_(affected,"component",require(complete_component,record(component=get(component,"/id"),space=const("world"),deformation=const("final"),
        interpolation=const("LINEAR"),positions=positions),"complete-final-world-component-coordinate-coverage"))
    functions["motion.timeline"] = function(["scene","motion","solved","sources"],bind([("states",states)],merge(scene,record(timeline=record(
        duration=get(motion,"/duration"),times=concat(array(const({"numerator":0,"denominator":1})),map_(get(motion,"/steps"),"step",get(var("step"),"/time"))),
        units=const({"position":"m","time":"s","rotation":"unit-quaternion-xyzw"}),timeUnit=const("s"),encoding=const("rational"),channels=channels,cloth=fields,periodic=get(motion,"/periodic"),
        sourcePins=var("sources"),closure=get(var("solved"),"/solution"),duplicateEndpointFrame=const(False),
        physicalModelValidity=const("requires-independent-evidence"),appearanceClosure=const("requires-independent-verification"))))))
    return functions


def spatial_motion_program(namespace,plan,operations):
    from .geometry_import import imported_geometry_functions
    entries={name:operations[operation] for name,operation in plan["entries"].items()}
    required={"context","construction_labels","construction_fields","spatial_scene","spatial_plan","mechanical_step","mechanical_cycle","spatial_render",
        "spatial_glb","spatial_apng","spatial_ugoira","spatial_mov"}
    if not required<=entries.keys():
        raise OwnedFault("incomplete_plan","Native spatial animation lacks an actual owned planning/constraint/render/export path")
    from .production_native import resource_functions
    functions={**uuid_functions(),**value_functions(),**resource_functions(),**native_functions(namespace,plan,entries),
        **imported_geometry_functions(namespace,plan,entries),
        **equation_functions(namespace,plan,entries),**realization_functions(namespace,plan,entries)}
    inputs={"op":"input","path":""}
    decoded_scene=get(native_invocation(namespace,entries["spatial_scene"],record(context_tensor=get(var("encoded"),"/context"),context_mask=get(var("encoded"),"/mask"))),"/result")
    scene=get(call("choose",decoded_scene,get(inputs,"/seed"),get(inputs,"/deterministic")),"/value")
    frame_count,height,width=plan["extent"]
    times=map_(range_(const(frame_count)),"frame",{"op":"rational","value":get(var("motion"),"/duration"),"scale":record(numerator=var("frame"),denominator=const(frame_count))})
    rendered=map_(var("times"),"time",get(native_invocation(namespace,entries["spatial_render"],record(scene=var("animated"),extent=const([width,height]),
        view=merge(var("view"),record(time={"op":"rational","value":var("time"),"float":True},loopAnimation=get(var("motion"),"/periodic"))))),"/result"))
    values=[
        ("encoded",get(native_invocation(namespace,entries["context"],record(text=get(inputs,"/instruction"))),"/result")),
        ("base_encoded",var("encoded")),
        *condition_bindings(inputs),
        ("imported_geometry",call("geometry.import",get(inputs,"/nativeInputs/geometry",[]),get(inputs,"/sourcePose"))),
        ("scene",branch(compare("eq",var("imported_geometry"),const(None)),
            branch(compare("eq",get(inputs,"/nativeScene",None),const(None)),scene,get(inputs,"/nativeScene")),
            require(compare("eq",get(inputs,"/nativeScene",None),const(None)),call("geometry.world-scene",var("imported_geometry")),"one-authoritative-scene-source-per-operation"))),
        ("scene_context",call("construction.context",record(scene=var("scene"),constraints=get(inputs,"/nativeConstruction",None),motionSources=get(inputs,"/motionSources",[])),
            get(var("base_encoded"),"/context"),get(var("base_encoded"),"/mask"))),
        ("motion",branch(compare("eq",get(inputs,"/nativeDynamics",None),const(None)),bind([
            ("decoded",get(native_invocation(namespace,entries["spatial_plan"],record(context_tensor=get(var("scene_context"),"/context"),context_mask=get(var("scene_context"),"/mask"))),"/result")),
        ],get(call("choose",var("decoded"),get(inputs,"/seed"),get(inputs,"/deterministic")),"/value")),get(inputs,"/nativeDynamics"))),
        ("motion",call("motion.validate",var("scene"),var("motion"))),
        ("solved",call("motion.solve",var("motion"),get(inputs,"/motionSources",[]))),
        ("animated",call("motion.timeline",var("scene"),var("motion"),var("solved"),get(inputs,"/motionSources",[]))),
        ("view",branch(compare("eq",get(inputs,"/view",None),const(None)),get(var("motion"),"/view"),get(inputs,"/view"))),
        ("times",times),("rendered",rendered),
        ("pixels",record(width=const(width),height=const(height),frames=map_(var("rendered"),"frame",get(var("frame"),"/rgba")))),
        ("durations",map_(range_(const(frame_count)),"frame",{"op":"rational","value":get(var("motion"),"/duration"),"scale":const({"numerator":1,"denominator":frame_count})})),
        ("apng",get(native_invocation(namespace,entries["spatial_apng"],record(media=var("pixels"),durations=var("durations"))),"/result")),
        ("ugoira",get(native_invocation(namespace,entries["spatial_ugoira"],record(media=var("pixels"),durations=var("durations"))),"/result")),
        ("mov",get(native_invocation(namespace,entries["spatial_mov"],record(media=var("pixels"),durations=var("durations"))),"/result")),
        ("glb",get(native_invocation(namespace,entries["spatial_glb"],record(media=var("animated"))),"/result")),
    ]
    construction=record(scene=var("animated"),mechanicalPlan=var("motion"),mechanicalResult=var("solved"),view=var("view"),
        samples=var("times"),durations=var("durations"),renderMetadata=map_(var("rendered"),"frame",get(var("frame"),"/metadata")),
        importedGeometry=var("imported_geometry"),sourcePins=get(inputs,"/motionSources",[]),nativeConstruction=get(inputs,"/nativeConstruction",None),ownedOperations=const(entries),empiricalAcceptance=const("pending"))
    body=bind(values,native_result("E04",namespace,plan,payload=merge(var("animated"),record(width=const(width),height=const(height),frameCount=const(frame_count),
        duration=get(var("motion"),"/duration"),native3D=const(True))),construction=construction,encoded=var("apng"),format_="apng",medium="media:animation",
        alternate_exports=(("ugoira",var("ugoira")),("mov",var("mov")),("glb",var("glb")))))
    return {"schema":"asterion.program/1","numericPolicy":"strict-reference-v1","functions":functions,"body":body}
