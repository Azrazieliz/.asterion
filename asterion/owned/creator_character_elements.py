"""Port independently admitted K01 elements without generating ownership tags."""
from ..knowledge_providers import (At, Both, C, Filter, G, I, L, Len, List, Map, Q, R, Require, T, V,
    Z, fail, ordinary_contract, Program)
from .knowledge_reconstruction_native import All, G as optional_get
from .construction_native import kind_is
from .production_native import scoped_request
from .resolver_native import const, get

OPERATION="character.element.measured"
ROLES=("clothing","weapons","equipment")


def element_contract():
    return ordinary_contract("character","measured-element",["element","dimension"],
        ["native","source","bodyRequired","receiverTrainingRequired","canonicalMutation","spatiallySelectable"])


def prepare_elements(raw,scope,authorized,occupied,register):
    if raw is None:
        return []
    if not isinstance(raw,dict) or not raw or len(raw)>256:
        fail("unscoped_creator_elements","Choose existing independently observed Character elements")
    pose=scope["registeredPose"]
    if len(pose)!=64 or any(ch not in "0123456789abcdef" for ch in pose):
        fail("unscoped_creator_elements","An independently observed element must bind the exact signed Character rest pose")
    result=[]
    for owner,row in raw.items():
        required=("evidenceRoot","candidateDigest","role","source","pointer")
        if (not isinstance(owner,str) or not 1<=len(owner)<=256 or not isinstance(row,dict)
                or set(row)!=set(required) or row["role"] not in ROLES):
            fail("unscoped_creator_elements","Independent elements need an exact signed identity and owner-assigned Character role")
        root=row["evidenceRoot"]
        sha=row["candidateDigest"]
        if (not isinstance(root,str) or root not in authorized or root in occupied
                or not isinstance(sha,str) or len(sha)!=64 or any(c not in "0123456789abcdef" for c in sha) or sha in occupied):
            fail("unscoped_creator_elements","Use distinct previously authorized element sources with exact result digests")
        handle=row["source"]
        keys=("namespace","revision","object")
        flags=("lease","lease_epoch","generation","selector","binding")
        if (not isinstance(handle,dict) or any(not isinstance(handle.get(k),str) or not handle[k] for k in keys)
                or handle["revision"]=="self" or not handle["object"].startswith(handle["namespace"]+":")):
            fail("unscoped_creator_elements","An independently observed element's immutable source handle is required")
        lane=tuple(handle[k] for k in keys)
        if lane in occupied:
            fail("unscoped_creator_elements","An element source witness cannot fill another evidence lane")
        pointer=row["pointer"]
        if not isinstance(pointer,str) or not 8<=len(pointer)<=512 or not (pointer=="/payload" or pointer.startswith("/payload/")):
            fail("unscoped_creator_elements","Read the actually retained independent extraction result from the source payload")
        occupied.update((root,sha,lane))
        register(handle)
        result.append({"owner":owner,"role":row["role"],"source":{k:handle[k] for k in keys+flags if handle.get(k) is not None},
            "pointer":pointer,"evidenceRoot":root,"candidateDigest":sha})
    return result


def element_acquisition_function():
    grant,scope=V("grant"),V("scope")
    handle=G(grant,"/source")
    owner=G(grant,"/owner")
    record=V("observed")
    native=V("native")
    pick=G(record,"/nativeEquipment")
    geometry={"op":"geometry.isolate-element","native":pick,"owner":owner}
    detached=Q("eq",G(record,"/schema"),C("asterion.character-detached-element-reuse/1"))
    admitted=T(detached,
        Both(Q("eq",G(record,"/state"),C("independent-original-with-registered-worn-correspondence")),
            Q("eq",G(record,"/elementIdentity"),owner),Q("eq",G(record,"/originalNativeAttributesRetained"),C(True))),
        Both(Q("eq",G(record,"/schema"),C("asterion.character-independent-equipment-representation/1")),
            Q("eq",G(record,"/state"),C("independently-verified-observed-element-geometry")),
            Q("eq",G(record,"/existingEquipmentIdentity"),owner),Q("eq",G(record,"/exactNativeElementIsolationReopened"),C(True)),
            Q("eq",G(record,"/unobservedCapsAdded"),C(False))))
    moved_raw=Both(Q("in",G(native,"/space"),C(["world","rig-bind-world"])),
        Q("in",optional_get(native,"/transform",None),C([None,[[1,0,0,0],[0,1,0,0],[0,0,1,0],[0,0,0,1]]])))
    no_unproved_skin=T(detached,
        Q("eq",Len(optional_get(native,"/weights",[])),C(0)),C(True))
    catalog=optional_get(native,"/materials",[])
    own_material=optional_get(native,"/material",None)
    inline=kind_is(own_material,"object")
    count=Z("add",Len(catalog),T(inline,C(1),C(0)))
    slot=lambda v:T(kind_is(v,"integer"),Both(Q("ge",v,C(0)),Q("lt",v,count)),C(False))
    faces=optional_get(native,"/faceMaterials",[])
    native_material=Both(Q("gt",count,C(0)),T(Q("gt",Len(faces),C(0)),
        Both(Q("eq",Len(faces),Len(G(native,"/faces"))),All(faces,slot(V("item")))),
        T(inline,C(True),slot(own_material))))
    return {"parameters":["grant","scope"],"body":L([
        ("page",{"op":"native.query","request":scoped_request(handle,operation=const("get"),kind=const("objects"),
            id=get(handle,"/object"),pointer=G(grant,"/pointer"))}),
        ("observed",G(At(Require(Both(Q("eq",G(V("page"),"/complete"),C(True)),
            Q("eq",Len(G(V("page"),"/records")),C(1))),G(V("page"),"/records"),
            "one-actual-independently-retained-element-extraction"),C(0)),"/value")),
        ("native",Require(Both(admitted,Q("eq",G(record,"/canonicalMutation"),C(False)),
            Q("eq",G(record,"/characterForm"),G(scope,"/canonicalForm")),
            Q("eq",G(record,"/registeredPoseSha256"),G(scope,"/registeredPose")),
            Q("eq",G(grant,"/candidateDigest"),{"op":"digest","domain":"K01-retained-independent-element/v1","value":record})),
            geometry,"exact-independent-element-result-identity-form-and-rest-pose")),
        ("same",Require(Both(Q("eq",G(native,"/vertices"),G(pick,"/vertices")),
            Q("eq",G(native,"/faces"),G(pick,"/faces")),
            Q("eq",G(native,"/faceOwnership"),G(pick,"/faceOwnership")),
            Q("eq",G(native,"/isolation/bodyGeometryIncluded"),C(False)),
            Q("eq",G(native,"/isolation/owner"),owner),Q("eq",G(native,"/units"),C("m")),
            Q("eq",G(native,"/frame"),G(scope,"/frame"))),C(True),"element-reopen-excludes-foreign-geometry-and-preserves-original-buffer"))],
        R(element=owner,role=G(grant,"/role"),native=native,source=handle,evidenceRoot=G(grant,"/evidenceRoot"),
            sourceDigest=G(grant,"/candidateDigest"),canonicalMutation=C(False),
            independent2DAcquired=C(False),appliedToCharacterBody=C(False),
            e04Selectable=Both(moved_raw,no_unproved_skin,native_material)))}


def portable_element_program():
    # The constructed closure binds the profile ID and the selected element
    # representation object. Both are in the new K01, not the E09 producer.
    profile=C({"nativeRef":"$profile"})
    return Program(L([
        ("profile",{"op":"native.query","request":R(operation=C("get"),kind=C("objects"),revision=C("self"),
            id=profile,pointer=C("/payload/data/character/measuredMetricAcquisition/independentElements"))}),
        ("catalog",G(At(Require(Both(Q("eq",G(V("profile"),"/complete"),C(True)),
            Q("eq",Len(G(V("profile"),"/records")),C(1))),G(V("profile"),"/records"),"actual-K01-measured-element-catalog"),C(0)),"/value")),
        ("choice",Filter(V("catalog"),Q("eq",G(V("item"),"/element"),I("/element")))),
        ("selected",At(Require(Both(Q("eq",I("/dimension"),C("3d")),Q("eq",Len(V("choice")),C(1))),
            V("choice"),"exact-independent-measured-3D-element-selection"),C(0))),
        ("representation",G(V("selected"),"/object")),
        ("page",{"op":"native.query","request":R(operation=C("get"),kind=C("objects"),revision=C("self"),
            id=V("representation"),pointer=C("/payload"))}),
        ("original",G(At(Require(Both(Q("eq",G(V("page"),"/complete"),C(True)),
            Q("eq",Len(G(V("page"),"/records")),C(1))),G(V("page"),"/records"),"actual-independent-element-buffer"),C(0)),"/value")),
        ("native",{"op":"geometry.isolate-element","native":V("original"),"owner":I("/element")}),
    ],Require(Both(Q("eq",G(V("native"),"/faces"),G(V("original"),"/faces")),
        Q("eq",G(V("native"),"/vertices"),G(V("original"),"/vertices")),
        Q("eq",G(V("native"),"/isolation/bodyGeometryIncluded"),C(False))),
        R(native=V("native"),source=R(namespace=G(V("page"),"/namespace"),revision=G(V("page"),"/revision"),
            object=V("representation")),bodyRequired=C(False),receiverTrainingRequired=C(False),canonicalMutation=C(False),
            spatiallySelectable=G(V("selected"),"/e04Selectable")),
            "actual-independent-measured-K01-element-reopened-without-body")))
