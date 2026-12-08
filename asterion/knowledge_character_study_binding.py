"""Join actual observed world-surface locators to independent native 2D content.

Only an exact signed registration from that original capture to the selected
study revision can make a ray eligible. The actual readonly native study path
is rendered privately by the separate membership verifier; the complete mapped
source-cell/error patch must lie inside it. The result is a scoped candidate
correspondence, not a feature, artwork, or authority mutation.
"""
from .knowledge_providers import (A, At, Both, C, Call, Concat, Entries, Filter, Fold, G, L, Len, Map, Q, R, Require, T, V, Z,
    fail, finite)
from .owned.production_native import scoped_request
from .owned.resolver_native import const, get


def prepare_study_binding(profile, character, witnesses, allowed):
    if profile is None:
        return None
    if not isinstance(profile,dict) or profile.get("schema")!="asterion.character-depth-study-binding-policy/1":
        fail("invalid_character_study_binding","World-to-study correspondence requires an actual independently registered owned policy")
    models=character.get("nativeStudies",{}).get("models",{})
    declarations=profile.get("bindings")
    if not isinstance(declarations,dict) or not declarations:
        fail("invalid_character_study_binding","Study bindings need an enrolled independent editable representation")
    limits={}
    for key in ("maximumBindings","maximumMappedRaysPerBinding","maximumPatchRadiusPixels"):
        value=profile.get(key)
        if type(value) is not int or not 0<value<=2**63-1:
            fail("invalid_character_study_binding","Study correspondence needs explicit aggregate native observation bounds")
        limits[key]=value
    if limits["maximumBindings"]*limits["maximumMappedRaysPerBinding"]>2**63-1:
        fail("invalid_character_study_binding","Aggregate world-to-study observation allowance exceeds its native domain")
    for key in ("minimumAbsoluteDeterminant","maximumRegisteredErrorPixels"):
        value=finite(profile.get(key))
        if value<=0:
            fail("invalid_character_study_binding","Study correspondence requires a positive invertibility and calibrated error allowance")
        limits[key]=value
    prepared={}
    for name,declaration in declarations.items():
        if not isinstance(name,str) or not 0<len(name)<=128 or not isinstance(declaration,dict):
            fail("invalid_character_study_binding","Use an exact typed native binding identity")
        model_name=declaration.get("model")
        model=models.get(model_name) if isinstance(model_name,str) else None
        anchor_name=declaration.get("anchor")
        anchors=[] if model is None else [row for row in model.get("boundAnchors",()) if row["id"]==anchor_name]
        if len(anchors)!=1 or model["units"]!="px":
            fail("invalid_character_study_binding","A registered image-region link needs one actual known pixel-authored study anchor")
        anchor=anchors[0]
        path=anchor["locator"]["path"]
        obj=model["geometry"]["paths"].get(path)
        if obj is None or obj["id"]!=anchor["locator"]["id"]:
            fail("invalid_character_study_binding","The declared 2D feature has no exact retained native path")
        registration=declaration.get("registrationWitnesses")
        if not isinstance(registration,dict) or len(registration)<2 or not set(registration)<=set(witnesses):
            fail("invalid_character_study_binding","Select separate signed mapping witnesses for admitted fit and heldout captures")
        pins={};roots=set()
        for capture,handle in registration.items():
            required=("namespace","revision","object","evidenceRoot")
            optional=("lease","lease_epoch","generation","selector","binding")
            if (not isinstance(handle,dict) or any(not isinstance(handle.get(key),str) or not handle[key] for key in required)
                or handle["revision"]=="self" or not handle["object"].startswith(handle["namespace"]+":")
                or handle["evidenceRoot"] not in allowed or handle["evidenceRoot"] in roots):
                fail("unscoped_character_study_binding","Original-to-study registration must use exact signed independently authorized evidence")
            roots.add(handle["evidenceRoot"])
            pins[capture]={key:handle[key] for key in required+optional if handle.get(key) is not None}
        local=declaration.get("requireLocalizedAnchor",False)
        if type(local) is not bool:
            fail("invalid_character_study_binding","Choose whether this native study needs a separately corroborated localized anchor")
        prepared[name]={"path":path,"pathId":obj["id"],"feature":anchor["feature"],"representation":model["representation"],
            "frame":model["frame"],"scope":anchor["scope"],"registrationWitnesses":pins,"requireLocalizedAnchor":local}
    return {**limits,"bindings":prepared}


def study_binding_functions(namespace, policy):
    functions={}
    define=lambda name,params,body:functions.update({"hull.study."+name:{"parameters":params,"body":body}})
    call=lambda name,*args:Call("hull.study."+name,*args)
    if policy is None:
        define("resolve",["textureHull","requested"],Require(Q("eq",Len(V("requested")),C(0)),C([]),
            "actual-enrolled-world-to-independent-study-binding"))
        return functions
    profile=policy["bindings"]
    hull, declaration, target, ray=map(V,("textureHull","declaration","target","ray"))
    signed=V("signed")
    reg=V("registration")
    finite_elements=lambda values:Q("eq",Len(values),Len(Filter(values,G(
        {"op":"match","value":V("item"),"pattern":{"$var":"number","$type":"number"}},"/matched"))))
    matrix=G(reg,"/matrix")
    a,b,u,v=(At(At(matrix,C(y)),C(x)) for y,x in ((0,0),(0,1),(1,0),(1,1)))
    first_d=A("mul",a,v)
    second_d=A("mul",b,u)
    determinant=A("sub",A("abs",A("sub",first_d,second_d)),
        A("mul",C(64*2**-52),A("add",C(1.),A("abs",first_d),A("abs",second_d))))
    pin=V("pin")
    define("read-registration",["pin"],L([
        ("page",{"op":"native.query","request":scoped_request(pin,operation=const("get"),kind=const("objects"),
            id=get(pin,"/object"),pointer=const("/payload"),limit=const(1))}),
    ],G(At(Require(Both(G(V("page"),"/complete"),Q("eq",Len(G(V("page"),"/records")),C(1))),
        G(V("page"),"/records"),"actual-signed-independent-study-registration"),C(0)),"/value")))
    view=V("view")
    pixel=G(ray,"/pixel")
    row=V("row")
    row_weight=A("add",A("abs",At(row,C(0))),A("abs",At(row,C(1))))
    pad=A("add",G(reg,"/maximumErrorPixels"),V("numberError"),A("mul",C(.5),row_weight))
    number_error=A("mul",C(64*2**-52),A("add",C(1.),A("abs",V("p")),A("abs",V("q")),A("abs",At(row,C(2)))))
    corner_map=Map(C([0,1]),L([
        ("row",At(matrix,V("axis"))),
        ("x",A("add",At(pixel,C(0)),C(0.5))),("y",A("add",At(pixel,C(1)),C(0.5))),
        ("p",A("mul",At(row,C(0)),V("x"))),
        ("q",A("mul",At(row,C(1)),V("y"))),
        ("mapped",A("add",V("p"),V("q"),At(row,C(2)))),
        ("numberError",number_error),
        ("pad",pad),
    ],R(center=V("mapped"),pad=V("pad"))),"axis")
    as_int=lambda value:G({"op":"rational","value":value},"/numerator")
    map_pad=A("max",G(At(V("mapped"),C(0)),"/pad"),G(At(V("mapped"),C(1)),"/pad"))
    define("map-ray",["ray","registration","view"],L([
        ("actualRay",Require(Both(Q("eq",Len(pixel),C(2)),Q("eq",Len(G(ray,"/barycentricEnclosure")),C(3))),
            C(True),"actual-registered-first-hit-image-and-surface-ray")),
        ("mapped",corner_map),
        # Integer-cell membership uses the enclosing whole mapped source
        # cell and registration error, not only its center.
        ("radius",as_int(A("ceil",A("add",C(1.),map_pad)))),
        ("admission",Require(Q("le",V("radius"),C(policy["maximumPatchRadiusPixels"])),C(True),
            "actual-protected-study-patch-precision-admission")),
    ],R(pixel=Map(V("mapped"),as_int(A("floor",G(V("item"),"/center")))),radius=V("radius"),ray=ray,
        evidenceRoot=G(view,"/root"),sourceMediaSha256=G(view,"/sourceMediaSha256"),partition=G(view,"/partition"),
        registrationEvidenceRoot=G(reg,"/evidenceRoot"),mappedCentre=Map(V("mapped"),G(V("item"),"/center")))))
    matrix_shape=Both(Q("eq",Len(matrix),C(2)),
        Q("eq",Len(Filter(matrix,Both(Q("eq",Len(row),C(3)),finite_elements(row)),"row")),C(2)))
    known_ray=lambda var:Filter(G(var,"/observation/matchedCornerRays",C([])),Q("ne",V("item"),C(None)))
    define("map-view",["view","declaration","target","pin"],L([
        ("registration",call("read-registration",pin)),
        ("identity",Require(Both(Q("eq",G(reg,"/schema"),C("asterion.character-original-to-study-registration/1")),
            Q("eq",G(reg,"/evidenceRoot"),G(pin,"/evidenceRoot")),Q("eq",G(reg,"/captureRoot"),G(view,"/root")),
            Q("eq",G(reg,"/sourceMediaSha256"),G(view,"/sourceMediaSha256")),Q("eq",G(reg,"/studyRevision"),G(target,"/revision")),
            Q("eq",G(reg,"/studyObject"),G(target,"/object")),Q("eq",G(reg,"/studyPathId"),G(declaration,"/pathId")),
            Q("eq",G(reg,"/studyFrame"),G(declaration,"/frame")),Q("eq",G(reg,"/feature"),G(declaration,"/feature")),
            Q("eq",G(reg,"/studyUnits"),C("px")),Q("eq",G(reg,"/sampleConvention"),C("top-left-pixel-centre")),
            Q("ge",G(reg,"/maximumErrorPixels"),C(0.)),Q("le",G(reg,"/maximumErrorPixels"),C(policy["maximumRegisteredErrorPixels"])),
            matrix_shape,Q("ge",determinant,C(policy["minimumAbsoluteDeterminant"]))),C(True),"exact-heldout-capture-study-registration")),
        ("rays",known_ray(view)),
    ],Map(V("rays"),call("map-ray",V("item"),reg,view))))
    req=V("binding")
    semantics=V("semantic")
    face=V("face")
    qualified=V("qualified")
    enrolled=V("registrations")
    rays=V("rays")
    study=V("study")
    capture_location=G(V("item"),"/pixel")
    radius=G(V("item"),"/radius")
    in_canvas=Both(*[Both(Q("ge",Z("sub",At(capture_location,C(k)),radius),C(0)),
        Q("lt",Z("add",At(capture_location,C(k)),radius),G(study,"/"+axis))) for k,axis in enumerate(("width","height"))])
    path=V("path")
    commands=G(path,"/commands",C([]))
    closed=T(Q("eq",G(path,"/closed",C(False)),C(True)),C(True),
        T(Q("gt",Len(commands),C(0)),Q("in",G(At(commands,Z("sub",Len(commands),C(1))),"/op"),C(["close","Z"])),C(False)))
    define("verify-target",["target","declaration","rays","face"],L([
        ("page",{"op":"native.query","request":scoped_request(target,operation=const("get"),kind=const("objects"),
            id=get(target,"/object"),limit=const(1))}),
        ("source",Require(Both(G(V("page"),"/complete"),Q("eq",Len(G(V("page"),"/records")),C(1))),
            At(G(V("page"),"/records"),C(0)),"actual-signed-independent-study-binding-target")),
        ("study",Require(Both(Q("eq",G(V("source"),"/id"),G(declaration,"/representation")),
            Q("eq",G(V("source"),"/authority"),C(namespace)),Q("eq",G(V("source"),"/payload/frame"),G(declaration,"/frame")),
            Q("eq",G(V("source"),"/payload/units"),C("px"))),G(V("source"),"/payload"),"actual-independent-study-target-authority")),
        ("path",Require(Q("eq",G(G(study,G(declaration,"/path")),"/id"),G(declaration,"/pathId")),
            G(study,G(declaration,"/path")),"actual-retained-study-feature-path")),
        ("canObserve",R(closed=closed,inCanvas=Q("eq",Len(Filter(rays,in_canvas)),Len(rays)))),
        ("observed",T(Both(G(V("canObserve"),"/closed"),G(V("canObserve"),"/inCanvas")),
            {"op":"media.verify-plate-coverage","request":R(path=path,
                width=G(study,"/width"),height=G(study,"/height"),witnesses=rays)},
            R(complete=C(False),reason=T(G(V("canObserve"),"/closed"),C("mapped-uncertainty-crosses-the-native-canvas"),
                C("the-independent-path-does-not-declare-a-closed-native-region"))))),
    ],R(state=T(G(V("observed"),"/complete"),C("independently-supported-world-to-study-region-candidate"),C("unresolved-observed-study-membership")),
        feature=G(declaration,"/feature"),meshFace=face,studySource=target,studyPath=G(declaration,"/path"),
        registrationEvidence=T(G(V("observed"),"/complete"),rays,C([])),verification=V("observed"),
        scope=C("signed original-image first-hit rays linked to actual independent authored path membership; no new canonical correspondence"),
        canonicalMutation=C(False))))
    local_view=V("localView")
    define("corroborated-views",["semantic","face","declaration"],L([
        ("anchors",Filter(Map(G(semantics,"/regions"),G(V("item"),"/independentLocalizedAnchor",C(None))),
            Both(Q("eq",G(V("item"),"/triangle",C(None)),face),Q("eq",G(V("item"),"/feature",C(None)),G(declaration,"/feature")),
                 Q("eq",G(V("item"),"/state",C(None)),C("source-localized-feature-anchor-with-independent-heldout-containment"))))),
    ],T(Q("eq",Len(V("anchors")),C(1)),L([
        ("anchor",At(V("anchors"),C(0))),
    ],Concat(*[Map(G(V("anchor"),"/"+field),
        R(root=G(local_view,"/evidenceRoot"),sourceMediaSha256=G(local_view,"/sourceMediaSha256"),
          partition=C(partition),observation=R(matchedCornerRays={"op":"array","items":[G(local_view,"/ray")]})),"localView")
        for field,partition in (("fitOriginals","fit"),("heldoutOriginals","heldout"))])),C([]))))
    define("qualified-face",["semantic","face","declaration","target"], L([
        ("registrations",Entries(G(declaration,"/registrationWitnesses"))),
        ("roots",Map(enrolled,At(V("item"),C(0)))),
        ("views",Filter(T(G(declaration,"/requireLocalizedAnchor",C(False)),
            call("corroborated-views",semantics,face,declaration),
            Filter(G(At(G(semantics,"/faceObservations"),face),"/views"),
                Q("eq",G(V("item"),"/observation/state"),C("full-corner-support")))),
            Q("in",G(V("item"),"/root"),V("roots")))),
        ("aggregateRays",Fold(V("views"),C(0),Z("add",V("acc"),Len(known_ray(view))),"view")),
        ("extent",Require(Q("le",V("aggregateRays"),C(policy["maximumMappedRaysPerBinding"])),C(True),"bounded-actual-fit-and-heldout-study-rays")),
        ("rays",Fold(V("views"),C([]),Concat(V("acc"),call("map-view",view,declaration,target,
            At(G(declaration,"/registrationWitnesses"),G(view,"/root")))),"view")),
        ("fit",Filter(rays,Q("eq",G(V("item"),"/partition"),C("fit")))),
        ("heldout",Filter(rays,Q("eq",G(V("item"),"/partition"),C("heldout")))),
    ],T(Both(Q("gt",Len(V("fit")),C(0)),Q("gt",Len(V("heldout")),C(0))),
        call("verify-target",target,declaration,rays,face),
        R(state=C("unresolved-missing-fit-or-heldout-registration-rays"),meshFace=face,canonicalMutation=C(False)))))
    resolve_face=L([
        ("face",Require(Both(Q("ge",G(req,"/face"),C(0)),Q("lt",G(req,"/face"),Len(G(semantics,"/faceAssignments"))),
            Q("eq",Z("rem",G(req,"/face"),C(1)),C(0))),G(req,"/face"),"actual-observed-mesh-face-selection")),
        ("qualified",At(G(semantics,"/faceAssignments"),face)),
    ],T(Both(Q("ne",qualified,C(None)),Q("eq",G(qualified,"/feature",C(None)),G(declaration,"/feature"))),
        call("qualified-face",semantics,face,declaration,target),
        R(state=C("unresolved-unqualified-world-feature"),meshFace=face,canonicalMutation=C(False))))
    define("one",["textureHull","binding"],L([
        ("selected",Require(Q("in",G(req,"/binding"),C(sorted(profile))),G(req,"/binding"),"actual-owned-world-to-study-binding-id")),
        ("declaration",At(C(profile),V("selected"))),
        ("target",G(req,"/studySource")),
        ("scope",Require(Both(Q("eq",G(target,"/namespace"),C(namespace)),Q("eq",Len(G(target,"/revision")),C(64)),
            Q("eq",G(target,"/object"),G(declaration,"/representation"))),C(True),"exact-signed-independent-study-target-scope")),
        ("semantic",G(hull,"/representation/semanticRegions",C(None))),
    ],T(Q("eq",semantics,C(None)),R(state=C("unresolved-no-observed-world-semantic-region"),canonicalMutation=C(False)),resolve_face)))
    define("resolve",["textureHull","requested"],Require(Q("le",Len(V("requested")),C(policy["maximumBindings"])),
        Map(V("requested"),call("one",hull,V("item"))),"actual-bounded-world-to-independent-study-relation-count"))
    return functions
