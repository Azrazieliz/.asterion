"""Direct K01 native Character body and selected element reuse by the E03 producer."""
from __future__ import annotations

from ..knowledge_providers import Both,C,Call,G,I,L,Len,Merge,Program,Q,R,Require,T,V,ordinary_contract
from .geometry_surface_native import surface_policy
from .motion_native import (character_element_selection_set_function,character_scene_function,
    character_scene_supplement_function,editable_character_scene_function,retained_character_element_functions)
from .production_native import native_invocation,native_result,uuid_functions


def character_geometry_slots():
    """Compatible inputs share the exact K01 provider contracts with E04."""
    return [
        {"id":"nativeCharacterScene","label":"Measured Character body and rig",
         "semanticRole":"asterion:character/spatialSceneSource","requiresQuery":True,"multiple":False,"required":False,
         "requiredContract":ordinary_contract("character","surface-read-matched-rig-appearance",["request"],
             ["state","nativeMesh","bindingGeometryDigest","rigCatalogDigest","supportedNativeFaces",
              "unresolvedNativeFaces","spatialSceneSource","source","receiverTrainingRequired","canonicalMutation"])},
        {"id":"nativeEditableCharacterScene","label":"Reconstructed Character in its registered pose",
         "semanticRole":"asterion:character/spatialSceneSource","requiresQuery":True,"multiple":False,"required":False,
         "requiredContract":ordinary_contract("character","surface-read-editable-reconstruction",["request"],
             ["state","asset","bindingGeometryDigest","attachmentCorrespondenceDigest","inferenceAndEvidence",
              "inferredEditRegions","appearanceCoverage","reconstructionIdentity","spatialSceneSource",
              "source","receiverTrainingRequired","canonicalMutation"])},
    ]


def inherited_character_geometry_program(namespace,plan,operations):
    entries={key:operations[name] for key,name in plan["entries"].items()}
    limits=plan["surface_limits"]
    f=uuid_functions()
    # Pure portable terms shared with E04, with no E04 file/runtime dependency.
    f["motion.read-native-character-scene"]=character_scene_function()
    f["motion.read-editable-character-scene"]=editable_character_scene_function()
    f["motion.compose-character-supplement"]=character_scene_supplement_function(limits)
    f.update(retained_character_element_functions())
    f["motion.compose-character-element-set"]=character_element_selection_set_function(limits["components"])
    def invoke(ident, **inputs):
        return G(native_invocation(namespace,entries[ident],R(**inputs)),"/result")
    rigged=I("/nativeCharacterScene");frozen=I("/nativeEditableCharacterScene");elements=I("/nativeCharacterElements")
    chosen=V("character")
    source=G(chosen,"/nativeCharacterSource")
    policy=C(surface_policy(plan["surface_preparation"]))
    allowed_elements=["asterion.e04-k01-native-element-selection/1","asterion.e04-k01-native-element-selection-set/1"]
    body=L([
        ("select",Require(Q("ne",Q("eq",rigged,C(None)),Q("eq",frozen,C(None))),C(True),
            "select exactly one independent measured-rig or frozen K01 source")),
        ("body",T(Q("ne",rigged,C(None)),Call("motion.read-native-character-scene",rigged),
            Call("motion.read-editable-character-scene",frozen))),
        ("character",T(Q("eq",elements,C(None)),V("body"),
            Call("motion.compose-character-element-set",V("body"),Require(Q("in",G(elements,"/schema"),C(allowed_elements)),
                elements,"selected independent owner-bound Character elements, not raw replacement geometry")))),
        ("exact",Require(Both(Q("ne",G(source,"/namespace"),C(namespace)),Q("eq",G(source,"/receiverTrainingRequired"),C(False)),
            Q("gt",Len(G(chosen,"/components")),C(0)),
            Q("le",Len(G(chosen,"/components")),C(limits["components"])),
            Q("le",Len(G(chosen,"/joints")),C(limits["joints"])),
            Q("le",Len(G(chosen,"/materials")),C(limits["materials"]))),C(True),
            "actual immutable K01 native geometry, surface appearance and articulation are directly consumable by E03")),
        ("original",Merge(chosen,R(lengthUnit=C("m")))),
        ("prepared",{"op":"geometry.prepare-retained-surface","asset":V("original"),"policy":policy}),
        ("asset",Require(Both(Q("eq",G(V("prepared"),"/state"),C("prepared")),
            Q("eq",G(V("prepared"),"/ownedGeometryRefitted"),C(False))),G(V("prepared"),"/asset"),
            "actual Character geometry must reopen without remeshing, skin replacement or receiver fitting")),
        ("requirements",G(V("prepared"),"/requirements")),
        ("encoded",invoke("export",media=V("asset"))),
        ("decoded",invoke("export_decode",bytes=G(V("encoded"),"/bytes"))),
        ("pinned",Require(Q("eq",G(V("encoded"),"/sha256"),G(V("decoded"),"/sourceSha256")),C(True),
            "exact conventional bytes of the direct K01 native result")),
        ("verification",{"op":"geometry.verify-export","asset":V("asset"),"decoded":V("decoded"),
            "requirements":V("requirements"),"policy":policy}),
        ("observed",Require(Q("eq",G(V("verification"),"/state"),C("verified-structure")),
            V("verification"),"actual inherited editable structure and rig must survive independent conventional reopening")),
    ],native_result("E03",namespace,plan,payload=Merge(V("asset"),R(nativeStateRetained=C(True),
            reconstructionStatus=C("direct-editable-Character-source"),independentGeometryVerification=C("pending-qualification"))),
        construction=R(asset=V("asset"),surfaceSourceAsset=V("original"),surfaceProducer=C(plan["operation"]),
            surfacePreparation=G(V("prepared"),"/observations"),surfaceRequirements=V("requirements"),exportVerification=V("observed"),
            rigRequirements=C({"components":[],"jointAnchors":[],"poses":[]}),nativeCharacterSource=source,
            nativeCharacterSupplements=G(chosen,"/nativeCharacterSupplements",C([])),depthSources=C([]),
            receiverTrainingRequired=C(False),canonicalMutation=C(False),learnedProposalUsed=C(False),
            epistemic=C("direct native Character inheritance; original authority remains with K01"),empiricalAcceptance=C("pending")),
        encoded=V("encoded"),format_="glb",medium="media:mesh",acquisition_state=C("direct_native_Character_candidate")))
    return Program(body,f)
