"""File-owned imported geometry selection without replacing its source authority."""
from __future__ import annotations

from .contracts import OwnedFault
from .resolver_native import const,var,record,array,get,at,bind,call,compare,branch,map_,concat,merge,require,function
from .production_native import length,native_invocation
from .construction_native import range_,and_,fold


def imported_geometry_functions(namespace,plan,entries):
    from ..knowledge_geometry import gltf_pose_functions
    if "geometry_decode" not in entries:
        raise OwnedFault("incomplete_plan","Native geometry import lacks its actual owned codec entry")
    functions=gltf_pose_functions("source-gltf")
    functions["geometry.import"] = function(["handles","pose"],branch(compare("eq",length(var("handles")),const(0)),const(None),bind([
        ("handle",at(require(compare("eq",length(var("handles")),const(1)),var("handles"),"one-explicit-source-geometry-per-operation"),const(0))),
        ("raw",call("read_resource",var("handle"))),
        ("decoded",get(native_invocation(namespace,entries["geometry_decode"],record(bytes=get(var("raw"),"/bytes"))),"/result")),
        ("posed",call("source-gltf.pose",var("decoded"),var("pose"))),
    ],record(source=var("handle"),original=var("decoded"),posed=var("posed"),pose=var("pose"),sourcePreserved=const(True),canonicalMutation=const(False)))))
    part=var("part")
    identity=call("identity",const(namespace),const(0),record(resource=get(var("imported"),"/original/sourceSha256"),node=get(part,"/node"),
        mesh=get(part,"/mesh"),primitive=get(part,"/primitive"),role=const("posed-world-component")))
    component=merge(part,record(id=identity,triangles=require(compare("ne",get(part,"/faces"),const(None)),get(part,"/faces"),"this-physical-component-requires-actual-surface-incidence"),
        frame=get(var("imported"),"/posed/frame"),space=const("world"),deformation=const("final"),joint_indices=const([]),weights=const([]),
        originalSkin=get(part,"/appliedSkin"),source=record(resource=get(var("imported"),"/source"),node=get(part,"/node"),mesh=get(part,"/mesh"),primitive=get(part,"/primitive"))))
    material=var("material")
    materials=map_(get(var("imported"),"/original/document/materials",[]),"material",record(
        id=call("identity",const(namespace),const(0),record(resource=get(var("imported"),"/original/sourceSha256"),material=var("index"))),
        gltf=material,source=record(resource=get(var("imported"),"/source"),material=var("index")),
        # These are normative glTF material defaults, not acquired appearance.
        # Every authored texture/extension stays in the original glTF record.
        base_color=get(material,"/pbrMetallicRoughness/baseColorFactor",[1.,1.,1.,1.]),
        metallic=get(material,"/pbrMetallicRoughness/metallicFactor",1.),roughness=get(material,"/pbrMetallicRoughness/roughnessFactor",1.)))
    functions["geometry.world-scene"] = function(["imported"],record(components=map_(get(var("imported"),"/posed/parts"),"part",component),materials=materials,
        joints=const([]),inverse_bind_matrices=const([]),frame=get(var("imported"),"/posed/frame"),
        lengthUnit=const("m"),matrixConvention=const("row-major"),componentCoordinates=const("final-world"),skinConvention=const("already-posed-source-retained"),
        sourceGltf=record(document=get(var("imported"),"/original/document"),images=get(var("imported"),"/original/images")),
        originalGeometry=var("imported"),sourceRigRetainedIndependently=const(True),worldComponentsAreDerived=const(True)))
    return functions
