"""Actual separate native Character elements with retained source incidence.

Ownership is an acquired semantic annotation. Extraction checks its complete
incidence and copies only the selected actual primitives. It does not infer a
garment through an occluding body, turn a silhouette into geometry, or accept
an independentConsumption flag as an independently usable representation.
"""
from __future__ import annotations

from copy import deepcopy
from .knowledge_providers import (C,V,I,G,Q,R,L,T,At,List,Call,Map,Filter,Fold,Len,Merge,Concat,Both,Require,Range,Entries,Obj,Program,
    finite,fail,digest,owned_profile_domain)


def _owners(rows,count,owner,label):
    if not isinstance(rows,list) or len(rows)!=count:
        fail("unobserved_element_ownership","Every actual primitive requires its complete acquired ownership incidence",representation=label)
    selected=[]
    for index,row in enumerate(rows):
        if not isinstance(row,list) or any(not isinstance(value,str) or not value for value in row) or len(set(row))!=len(row):
            fail("invalid_element_ownership","Native primitive ownership is an exact set of semantic element identities",representation=label,primitive=index)
        if owner in row:
            if row!=[owner]:
                fail("unresolved_element_separation","An actual primitive shared with another element needs genuine geometric or image decomposition",representation=label,primitive=index)
            selected.append(index)
    return selected


def _mesh(native,owner,label,budget):
    vertices=native.get("vertices");faces=native.get("faces")
    if not isinstance(vertices,list) or not isinstance(faces,list) or not vertices or not faces:
        fail("unavailable_element_geometry","Separate element requires actual decoded native coordinates and face incidence",representation=label)
    budget.charge(work=len(vertices)*3+len(faces)*8)
    for point in vertices:
        if not isinstance(point,list) or len(point)!=3:fail("invalid_element_geometry","Three actual native coordinate axes are required")
        for value in point:finite(value)
    for face in faces:
        if not isinstance(face,list) or len(face)!=3 or len(set(face))!=3 or any(type(i) is not int or not 0<=i<len(vertices) for i in face):
            fail("invalid_element_geometry","The source element face has invalid actual triangle incidence")
    selected=_owners(native.get("faceOwnership"),len(faces),owner,label)
    if not selected:fail("empty_element","The actual source contains no owned element surface",representation=label)
    used=sorted({vertex for index in selected for vertex in faces[index]});mapping={old:new for new,old in enumerate(used)}
    keep=("frame","units","material","materials","skeleton","morphWeights","name","skin","skinConvention","matrixConvention","transform","space","deformation")
    result={name:deepcopy(native[name]) for name in keep if name in native}
    result.update(vertices=[deepcopy(vertices[i]) for i in used],faces=[[mapping[i] for i in faces[j]] for j in selected],faceOwnership=[[owner] for _ in selected])
    def subset(rows, indices, source_count, attribute, *, empty=False):
        if not isinstance(rows,list) or (len(rows)!=source_count and not (empty and not rows)):
            fail("invalid_element_attribute","Every retained attribute must have its actual source incidence",attribute=attribute)
        budget.charge(work=len(indices)+1)
        return [deepcopy(rows[i]) for i in indices] if rows else []

    for name in ("normals","tangents","uv","joints","weights","topologyVertices","uvVertices"):
        if name in native:
            result[name]=subset(native[name],used,len(vertices),name,empty=True)
    for name in ("faceLabels","faceMaterials"):
        if name in native:
            result[name]=subset(native[name],selected,len(faces),name)
    for name in ("uvSets","texcoords","colors"):
        if name not in native:
            continue
        data=native[name]
        if name=="colors" and isinstance(data,list):
            result[name]=subset(data,used,len(vertices),name)
        elif isinstance(data,dict):
            result[name]={key:subset(rows,used,len(vertices),f"{name}/{key}") for key,rows in data.items()}
        else:
            fail("invalid_element_attribute","Every named vertex attribute needs its actual source incidence",attribute=name)
    if native.get("morphTargets") is not None:
        result["morphTargets"]=[]
        for target in native["morphTargets"]:
            output={}
            for name,values in target.items():
                if name in ("positions","normals","tangents"):
                    if len(values)!=len(vertices):fail("invalid_element_attribute","Actual morph target incidence differs from its source mesh")
                    output[name]=[deepcopy(values[i]) for i in used]
                else:output[name]=deepcopy(values)
            result["morphTargets"].append(output)
    # Joints are coordinate scaffolding, never body geometry. Keep only the
    # actual influencing ancestor closure and reindex every skin row.
    source_joints=[]
    if result.get("joints"):
        skeleton=result.get("skeleton")
        if not isinstance(skeleton,list) or not skeleton or len(result.get("weights",[]))!=len(used):
            fail("invalid_element_skin","The isolated native skin needs all actual authored inverse binds and weights")
        active=set()
        for ids,weights in zip(result["joints"],result["weights"]):
            if len(ids)!=len(weights) or not ids or any(type(i) is not int or not 0<=i<len(skeleton) for i in ids):
                fail("invalid_element_skin","The isolated skin row must retain its exact joint palette")
            if any(finite(w)<0 for w in weights) or abs(sum(weights)-1)>1e-6:
                fail("invalid_element_skin","The actual source skin is not a nonnegative partition of unity")
            active.update(i for i,w in zip(ids,weights) if w>0)
        for joint in list(active):
            chain=set()
            while joint is not None:
                if joint in chain or type(joint) is not int or not 0<=joint<len(skeleton):fail("invalid_element_skin","Native skeleton has invalid parent incidence")
                chain.add(joint);active.add(joint);joint=skeleton[joint].get("parent")
        indices=sorted(active);source_joints=indices;remap={old:new for new,old in enumerate(indices)}
        result["skeleton"]=[{**deepcopy(skeleton[i]),"parent":None if skeleton[i].get("parent") is None else remap[skeleton[i]["parent"]]} for i in indices]
        result["joints"]=[[remap[i] for i,w in zip(ids,weights) if w>0] for ids,weights in zip(result["joints"],result["weights"])]
        result["weights"]=[[w for w in weights if w>0] for weights in result["weights"]]
    else:result.pop("skeleton",None)
    return result,{"kind":"actual-face-and-vertex-extraction","sourceFaces":selected,"sourceVertices":used,
        "sourceVertexCount":len(vertices),"sourceFaceCount":len(faces),"sourceJoints":source_joints,"sourceDigest":digest(native)}


def _drawing(native,owner,label,budget):
    kept=[];source=[];mapping=[]
    def paths(rows,path,target):
        if not isinstance(rows,list):fail("invalid_element_drawing","Actual illustration layer/path incidence is required")
        output=[]
        for index,row in enumerate(rows):
            budget.charge(work=1)
            if not isinstance(row,dict):fail("invalid_element_drawing","Native illustration primitive must be a record")
            address=[*path,index]
            children=[key for key in ("paths","layers") if key in row]
            if children:
                if row.get("resource") or row.get("commands") or row.get("clipPath") or row.get("mask") or len(children)!=1:fail("unresolved_element_separation","A mixed renderable or clipped group must be explicitly decomposed")
                child=paths(row[children[0]],[*address,children[0]],[*target,len(output),children[0]])
                if child:output.append({**{k:deepcopy(v) for k,v in row.items() if k not in ("paths","layers","owners")},children[0]:child})
            elif _owners([row.get("owners")],1,owner,label):
                if row.get("clipPath") or row.get("mask") or row.get("resource"):
                    fail("unresolved_element_separation","Clipping, mask and raster dependencies must be materialized as their actual independent element primitives")
                if not row.get("commands") and not row.get("points"):fail("unavailable_element_drawing","Native independent path has no actual drawing controls")
                mapping.append({"source":"/"+"/".join(map(str,address)),"target":"/"+"/".join(map(str,[*target,len(output)]))})
                output.append(deepcopy(row));source.append(address)
        return output
    result={key:deepcopy(native[key]) for key in ("width","height","dimensions","frame","units","colorSpace","viewBox") if key in native}
    for name in ("paths","layers"):
        if name in native:result[name]=paths(native[name],[name],[name]);kept.extend(result[name])
    if not kept:fail("empty_element","The actual source contains no independently owned element drawing")
    result["background"]=[0.,0.,0.,0.]
    return result,{"kind":"actual-native-path-extraction","sourcePaths":source,"pathMapping":mapping,"sourceDigest":digest(native)}


def _pixels(native,owner,label,budget):
    pixels=native["pixels"];shape=pixels.get("shape")
    if not isinstance(shape,list) or len(shape)!=4 or shape[:2]!=[1,4] or any(type(n) is not int or n<=0 for n in shape):
        fail("invalid_element_raster","Actual independent image requires explicitly signed-unit NCHW RGBA pixels")
    count=shape[2]*shape[3];values=pixels.get("values")
    if native.get("sampleDomain")!="signed-unit" or not isinstance(values,list) or len(values)!=count*4:
        fail("invalid_element_raster","Actual complete independent RGBA sample domain is required")
    selected=set(_owners(native.get("pixelOwnership"),count,owner,label));budget.charge(work=count*5)
    if not selected:fail("empty_element","The actual image contains no separately owned element samples")
    for value in values:
        if not -1<=finite(value)<=1:fail("invalid_element_raster","The actual signed-unit image sample is out of range")
    result={name:deepcopy(native[name]) for name in ("frame","units","colorSpace","sampleDomain") if name in native}
    result["pixels"]={"shape":shape,"values":[value if i%count in selected else -1. for i,value in enumerate(values)]}
    result["pixelOwnership"]=[[owner] if i in selected else [] for i in range(count)]
    return result,{"kind":"actual-separate-rgba-extraction","sourceDigest":digest(native),"sourcePixelCount":count,"retainedPixels":len(selected)}


def isolate_descriptor(descriptor,owner,label,budget):
    """Materialize the independent native object; original media is provenance.

    Already independent representations still pass exactly the same primitive
    accounting. Native encoded originals alone cannot establish body exclusion.
    The producer must supply their actual authorized decoded native buffers.
    """
    if not isinstance(owner,str) or not owner:fail("unbound_element_identity","An independent item needs its established native element identity")
    native=descriptor.get("native")
    if not isinstance(native,dict):fail("unavailable_element_geometry","Actual decoded native independent representation is required",representation=label)
    if native.get("vertices") is not None:
        extracted,witness=_mesh(native,owner,label,budget)
    elif native.get("paths") is not None or native.get("layers") is not None:
        extracted,witness=_drawing(native,owner,label,budget)
    elif native.get("pixels") is not None:
        extracted,witness=_pixels(native,owner,label,budget)
    else:
        fail("unavailable_element_representation","Independent extraction requires actual native geometric or drawing primitives; the owned producer must prepare them",representation=label)
    witness.update(schema="asterion.element-isolation/1",owner=owner,representation=label,bodyGeometryIncluded=False,
        independentEmpiricalIdentity="pending",sourceBytes=descriptor.get("sha256"))
    extracted["isolation"]=deepcopy(witness)
    # Exporting a retained original source would bypass the extraction. The
    # ordinary native codec is bound to the exact extracted buffers instead.
    result={key:deepcopy(value) for key,value in descriptor.items() if key not in ("path","bytesData","bytes","sha256","resource","mime","exports","native","retainedObject","observedMedia")}
    result.update(native=extracted,provenance={"source":deepcopy(descriptor.get("provenance")),"isolation":witness})
    return result,witness


def remap_correspondences(character,representation,witness):
    """Keep every operational locator on the extracted actual incidence.

    A displacement basis is restricted, never re-fit or guessed. Source rules
    involving absent primitives cannot silently survive as valid independent
    rules; an actually independent owned construction must supply them.
    """
    values=lambda rows:rows.values() if isinstance(rows,dict) else rows
    if witness["kind"]=="actual-native-path-extraction":
        mapping={row["source"]:row["target"] for row in witness["pathMapping"]}
        def pointer(path):
            if not isinstance(path,str) or not path.startswith(("/paths/","/layers/")):return path
            matches=[prefix for prefix in mapping if path==prefix or path.startswith(prefix+"/")]
            if not matches:fail("unbound_element_correspondence","A study pointer addresses a primitive outside the actual independent drawing",representation=representation,path=path)
            prefix=max(matches,key=len);return mapping[prefix]+path[len(prefix):]
        def walk(node):
            if isinstance(node,list):
                for child in node:walk(child)
            elif isinstance(node,dict):
                for key,child in node.items():
                    if key in ("path","pointer"):node[key]=pointer(child)
                    elif key not in ("sourceLocator","sourceGeometry","sourcePath"):walk(child)
        for edge in character.get("correspondences",[]):
            if edge.get("representation")==representation:edge["sourceLocator"]=deepcopy(edge["locator"]);walk(edge["locator"])
        for model in values(character.get("nativeStudies",{}).get("models",{})):
            if model.get("representation")==representation:walk(model)
        return
    if witness["kind"]!="actual-face-and-vertex-extraction":return
    vertices={old:new for new,old in enumerate(witness["sourceVertices"])}
    faces={old:new for new,old in enumerate(witness["sourceFaces"])}
    joints={old:new for new,old in enumerate(witness.get("sourceJoints",[]))}
    def remap(index,lookup):
        if type(index) is not int or index not in lookup:fail("unbound_element_correspondence","An independent item's intrinsic law addresses geometry outside its actual owned representation",representation=representation,index=index)
        return lookup[index]
    def locator(value):
        key,lookup=("vertex",vertices) if value.get("kind")=="mesh-vertex" else ("triangle",faces) if value.get("kind")=="triangle-barycentric" else (None,None)
        return {**value,key:remap(value.get(key),lookup)} if key is not None else deepcopy(value)
    for edge in character.get("correspondences",[]):
        if edge.get("representation")!=representation:continue
        edge["sourceLocator"]=deepcopy(edge.get("locator",{}));edge["locator"]=locator(edge["sourceLocator"])
    changed=len(vertices)!=witness["sourceVertexCount"] or len(faces)!=witness["sourceFaceCount"]
    for rule in values(character.get("articulation",{}).get("rules",{})):
        if rule.get("representation")!=representation:continue
        if rule.get("kind")=="vertex-distance":
            for side in ("left","right"):rule[side]=locator(rule[side])
        elif rule.get("kind")=="triangle-orientation":rule["triangles"]=[remap(index,faces) for index in rule["triangles"]]
        elif rule.get("kind")=="signed-volume-range":rule["vertices"]=[remap(index,vertices) for index in rule["vertices"]]
        elif rule.get("kind")=="matrix-box":rule["joint"]=remap(rule["joint"],joints)
        elif rule.get("kind")=="owned-predicate" and changed:
            fail("unbound_element_intrinsic_program","A source program over removed geometry needs an actual independently constructed native predicate",representation=representation)
    for model in values(character.get("nativeShape",{}).get("models",{})):
        if model.get("representation")!=representation:continue
        base=model.get("baseNative")
        if base is not None and len(base.get("vertices",[]))==witness["sourceVertexCount"]:
            old=deepcopy(base);base["vertices"]=[deepcopy(old["vertices"][i]) for i in witness["sourceVertices"]]
            if len(old.get("faces",[]))!=witness["sourceFaceCount"]:fail("incompatible_shape_topology","Actual corrective reference faces differ from source extraction incidence")
            base["faces"]=[[remap(index,vertices) for index in old["faces"][face]] for face in witness["sourceFaces"]]
            for key in ("normals","tangents","uv","joints","weights"):
                if key in old and old[key]:base[key]=[deepcopy(old[key][i]) for i in witness["sourceVertices"]]
            # The target's exact isolated skin and material fields are already
            # retained by assembly. A corrective base supplies shape only.
            for key in ("skeleton","joints","weights","faceOwnership","isolation","morphTargets","uvSets"):
                base.pop(key,None)
            model["baseNative"]={key:base[key] for key in ("vertices","faces","normals","tangents","uv","frame","units") if key in base}
        for mode in values(model.get("modes",{})):
            deltas=mode.get("deltas",[])
            if len(deltas)==witness["sourceVertexCount"]:mode["deltas"]=[deepcopy(deltas[i]) for i in witness["sourceVertices"]]
            elif len(deltas)!=len(vertices):fail("incompatible_shape_topology","A corrective vector has neither source nor actual isolated vertex incidence")


def compile_element_consumption(profile_id):
    """Read exact isolated native buffers without requiring the Character body."""
    source={"op":"native.query","request":R(operation=C("get"),kind=C("objects"),revision=C("self"),id=V("representation"),limit=C(1))}
    mesh=Both(Q("eq",Len(Filter(G(V("native"),"/faceOwnership",C([])),Q("eq",V("item"),List(V("owner"))))),Len(G(V("native"),"/faces",C([])))),
        Q("gt",Len(G(V("native"),"/faces",C([]))),C(0)))
    return Program(L([("character",owned_profile_domain(profile_id,"character")),
        ("elements",Concat(*[Map(Entries(G(V("character"),"/"+kind,C({}))),At(V("item"),C(1))) for kind in ("clothing","weapons","equipment")])),
        ("matches",Filter(V("elements"),Q("eq",G(V("item"),"/elementIdentity",C(None)),I("/element")))),
        ("element",At(Require(Q("eq",Len(V("matches")),C(1)),V("matches"),"exact-owned-independent-Character-element"),C(0))),
        ("representation",At(G(V("element"),"/representations"),I("/dimension"))),
        ("page",source),("native",G(At(Require(Q("eq",Len(G(V("page"),"/records")),C(1)),G(V("page"),"/records"),"actual-independent-element-buffer"),C(0)),"/payload")),
        ("owner",G(V("native"),"/isolation/owner"))],Require(Both(Q("eq",V("owner"),I("/element")),
            Q("eq",G(V("native"),"/isolation/schema"),C("asterion.element-isolation/1")),
            T(Q("eq",I("/dimension"),C("3d")),mesh,Q("in",G(V("native"),"/isolation/kind"),C(["actual-native-path-extraction","actual-separate-rgba-extraction"])))),
            R(native={"op":"geometry.isolate-element","native":V("native"),"owner":I("/element")},source=R(namespace=G(V("page"),"/namespace"),revision=G(V("page"),"/revision"),object=V("representation")),
                bodyRequired=C(False),receiverTrainingRequired=C(False),canonicalMutation=C(False)),"actual-independent-primitive-ownership-required")))
