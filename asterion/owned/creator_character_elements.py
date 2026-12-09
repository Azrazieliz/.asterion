"""Port independently admitted K01 elements without generating ownership tags."""
from ..knowledge_providers import (At, Both, C, Filter, G, I, L, Len, List, Map, Merge, Q, R, Require, T, V,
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
    required={"evidenceRoot","candidateDigest","source","pointer"}
    def pin(row):
        root,sha=row["evidenceRoot"],row["candidateDigest"]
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
        if not isinstance(pointer,str) or not 8<=len(pointer.encode("utf-8"))<=512 or not (pointer=="/payload" or pointer.startswith("/payload/")):
            fail("unscoped_creator_elements","Read the actually retained independent extraction result from the source payload")
        occupied.update((root,sha,lane))
        register(handle)
        return {"source":{k:handle[k] for k in keys+flags if handle.get(k) is not None},
            "pointer":pointer,"evidenceRoot":root,"candidateDigest":sha}
    result=[]
    for owner,row in raw.items():
        if (not isinstance(owner,str) or not 1<=len(owner)<=256 or not isinstance(row,dict)
                or set(row)-{"illustration"}!=(required|{"role"}) or row["role"] not in ROLES):
            fail("unscoped_creator_elements","Independent elements need an exact signed identity and owner-assigned Character role")
        source=pin(row)
        illustration=row.get("illustration")
        if "illustration" in row:
            if not isinstance(illustration,dict) or set(illustration)!=required:
                fail("unscoped_creator_elements","An optional independent illustration must have its own exact original evidence pin")
            illustration=pin(illustration)
        result.append(dict(source,owner=owner,role=row["role"],illustration=illustration))
    return result


def _query_pinned_element(grant):
    handle=G(grant,"/source")
    return {"op":"native.query","request":scoped_request(handle,operation=const("get"),kind=const("objects"),
        id=get(handle,"/object"),pointer=G(grant,"/pointer"))}


def _single_element_record(page, code):
    return G(At(Require(Both(Q("eq",G(page,"/complete"),C(True)),
        Q("eq",Len(G(page,"/records")),C(1))),G(page,"/records"),code),C(0)),"/value")


def _element_plate(grant, owner, scope, mesh, mesh_digest):
    # This first portable source profile is actual self-contained vector data;
    # reject media refs or reconstruction from the chosen mesh. The original
    # palette and legend travel with it, independently of the 3D source.
    evidence=V("plate_record")
    original=G(evidence,"/illustration")
    predicate=Both(
        Q("eq",G(evidence,"/schema"),C("asterion.character-independent-element-illustration/1")),
        Q("eq",G(evidence,"/elementIdentity"),owner),
        Q("eq",G(evidence,"/characterForm"),G(scope,"/canonicalForm")),
        Q("eq",G(evidence,"/registeredPoseSha256"),G(scope,"/registeredPose")),
        Q("eq",G(evidence,"/sourceKind"),C("independently-authored-native-illustration")),
        Q("eq",G(evidence,"/bodyGeometryIncluded"),C(False)),
        Q("eq",G(evidence,"/canonicalMutation"),C(False)),
        Q("eq",G(grant,"/candidateDigest"),{"op":"digest","domain":"K01-retained-independent-element-illustration/v1","value":evidence}))
    registration=optional_get(evidence,"/measuredRegistration",None)
    links=T(Q("eq",registration,C(None)),C([]),Require(
        Q("eq",G(registration,"/meshCandidateDigest"),mesh_digest),
        {"op":"geometry.observe-independent-element-links","mesh":mesh,"plate":original,"request":registration},
        "exact-measured-element-plate-links-authorized-for-same-3D-source"))
    return L([("plate_page",_query_pinned_element(grant)),
        ("plate_record",_single_element_record(V("plate_page"),"one-actual-independently-retained-element-illustration"))],
        Require(predicate,R(native={"op":"media.verify-independent-element-plate","native":original},links=links,
            nativeDigest={"op":"digest","domain":"K01-verified-portable-element-plate/v1","value":original},
            source=R(**{key:G(grant,"/source/"+key) for key in ("namespace","revision","object")}),
            originalEvidenceRoot=G(grant,"/evidenceRoot"),
            originalCandidateDigest=G(grant,"/candidateDigest")),
            "exact-independent-element-illustration-identity-form-and-rest-pose"))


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
        ("page",_query_pinned_element(grant)),
        ("observed",_single_element_record(V("page"),"one-actual-independently-retained-element-extraction")),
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
            Q("eq",G(native,"/frame"),G(scope,"/frame"))),C(True),"element-reopen-excludes-foreign-geometry-and-preserves-original-buffer")),
        ("plate",T(Q("ne",G(grant,"/illustration"),C(None)),_element_plate(G(grant,"/illustration"),owner,scope,native,G(grant,"/candidateDigest")),C(None)))],
        R(element=owner,role=G(grant,"/role"),native=native,source=handle,evidenceRoot=G(grant,"/evidenceRoot"),
            sourceDigest=G(grant,"/candidateDigest"),canonicalMutation=C(False),
            independent2DAcquired=Q("ne",V("plate"),C(None)), illustration=V("plate"),appliedToCharacterBody=C(False),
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
        ("selected",At(Require(Both(Q("in",I("/dimension"),C(["2d","3d"])),Q("eq",Len(V("choice")),C(1))),
            V("choice"),"exact-independent-measured-element-selection"),C(0))),
        ("planar",Q("eq",I("/dimension"),C("2d"))),
        ("representation",T(V("planar"),Require(Q("eq",G(V("selected"),"/independent2DAcquired"),C(True)),
            G(V("selected"),"/illustration/object"),"independent-element-illustration-not-available"),G(V("selected"),"/object"))),
        ("page",{"op":"native.query","request":R(operation=C("get"),kind=C("objects"),revision=C("self"),
            id=V("representation"),pointer=C("/payload"))}),
        ("original",G(At(Require(Both(Q("eq",G(V("page"),"/complete"),C(True)),
            Q("eq",Len(G(V("page"),"/records")),C(1))),G(V("page"),"/records"),"actual-independent-element-buffer"),C(0)),"/value")),
        # Construction already ran the actual raster and sealed the verified
        # vector digest. Reopening its exact signed closure needs a byte
        # identity check, never whole-canvas allocation on every clip.
        ("native",T(V("planar"),Require(Q("eq",G(V("selected"),"/illustration/nativeDigest"),
            {"op":"digest","domain":"K01-verified-portable-element-plate/v1","value":V("original")}),
            V("original"),"actual-verified-element-illustration-content-identity"),
            {"op":"geometry.isolate-element","native":V("original"),"owner":I("/element")})),
    ],Require(T(V("planar"),Q("eq",V("native"),V("original")),Both(Q("eq",G(V("native"),"/faces"),G(V("original"),"/faces")),
        Q("eq",G(V("native"),"/vertices"),G(V("original"),"/vertices")),
        Q("eq",G(V("native"),"/isolation/bodyGeometryIncluded"),C(False)))),
        R(native=T(V("planar"),V("native"),Merge(V("native"),
            R(semanticBindings=optional_get(V("original"),"/semanticBindings",[])))),
            source=R(namespace=G(V("page"),"/namespace"),revision=G(V("page"),"/revision"),
            object=V("representation")),bodyRequired=C(False),receiverTrainingRequired=C(False),canonicalMutation=C(False),
            spatiallySelectable=T(V("planar"),C(False),G(V("selected"),"/e04Selectable"))),
            "actual-independent-measured-K01-element-reopened-without-body")))
