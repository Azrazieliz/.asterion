"""Future real-container collection association/recovery acceptance source.

These tests require an explicitly granted frozen case containing complete
acquired K01 construction records/chunks and a real K07 file with its actual
owned taxonomy.update/reconcile closures. Missing assets or phase grants fail;
they do not become a skipped or passing product-acceptance observation. No
fixture is constructed and no native code is loaded during the code-only phase.
"""
from copy import deepcopy
from hashlib import sha256
from pathlib import Path
import json
import os
import shutil
import struct
import tempfile

import pytest

from asterion.native_host import NativeLibrary
from asterion.owned.collection import _key
from asterion.owned.contracts import Budget,OwnedFault,canonical
from asterion.owned.independent_package import IndependentPackageReader,Limits,expect
from asterion.store import Fault


@pytest.fixture
def actual_collection_case():
    location=os.environ.get("ASTERION_COLLECTION_ACCEPTANCE_CASE")
    if not location:
        raise OwnedFault("unacquired_acceptance_case","This later-phase test needs its real frozen collection case and actual acquired native files")
    case=json.loads(Path(location).read_text("utf-8"))
    if case.get("schema")!="asterion.collection-acceptance/1" or case.get("executionAuthorized") is not True or case.get("testPublicationGrant") is not True:
        raise OwnedFault("permission_denied","Native collection acceptance execution/publication has no explicit phase grant")
    original=Path(case["taxonomyFile"])
    with original.open("rb") as stream:
        state=sha256()
        for block in iter(lambda:stream.read(65536),b""):state.update(block)
    assert state.hexdigest()==case["taxonomySha256"]
    with tempfile.TemporaryDirectory(dir=case["scratchRoot"],prefix="collection-acceptance-") as temporary:
        directory=Path(temporary)
        taxonomy=directory/"taxonomy.asterion"
        shutil.copyfile(original,taxonomy)
        library=NativeLibrary(case["nativeLibrary"])
        request=deepcopy(case["characterConstruction"])
        assert request["profile"]=="K01" and request["construct"] is True and request["edit"] is True
        request.update(path=str(directory/"character.asterion"),stagingPath=str(directory/"candidate.asterion"),expectedRevision=None)
        staged=library.stage_candidate(request)
        assert staged["state"]=="private_unpublished_candidate" and staged["published"] is False
        published=library.publish_candidate({**request,"publicationGrant":True,
            **{name:staged[name] for name in ("candidateFile","candidateSha256","namespace","revision","manifestChunk")}})
        assert published["byteIdenticalToReviewedCandidate"] is True
        # This source-boundary test makes no empirical quality/release claim.
        assert published["empiricalReleaseVerified"] is False
        yield {**case,"library":library,"taxonomyCopy":taxonomy,"constructed":published,"construction":request}


def get_object(session,revision,identity,kind="objects"):
    value=session.request({"method":"nativeQuery","operation":"get","kind":kind,"id":identity,"revision":revision,"expected":revision,"limit":1})
    assert value["complete"] is True and len(value["records"])==1
    return value["records"][0]


def register(case,session):
    info=session.request({"method":"capabilities"})
    constructed=case["constructed"]
    result=session.request({**case["construction"],"method":"nativeRegisterConstructed","registrationGrant":True,
        **{name:constructed[name] for name in ("namespace","revision","object","manifestChunk","path")},
        "expected":info["revision"],"registrationExpires":case["registrationExpires"],"registrationCost":case["registrationCost"]})
    assert result["receiverUnchanged"] is True
    return result


def propose(case,session,character):
    info=session.request({"method":"capabilities"})
    profile=get_object(session,info["revision"],case["taxonomyProfile"])
    entry=get_object(session,info["revision"],case["entryObject"])
    assert entry["type"]=="taxonomy:candidate"
    assert entry["payload"]["identity"]==case["canonicalIdentity"]
    inputs={"revision":info["revision"],"object":case["entryObject"],"expectedEntryRevision":entry["payload"]["revision"],
        "changes":{"character":character,"associationStatus":"associated"},"evidence":case["evidenceRoots"],
        "retention":case["retention"],"intent":"Frozen later-phase test of exact newly constructed Character association."}
    proposal=session.request({"method":"nativeInvoke","namespace":info["namespace"],"revision":info["revision"],"expected":info["revision"],
        "operation":profile["payload"]["operations"]["taxonomy.update"],"inputs":inputs})["result"]
    assert proposal["state"]=="guarded-native-proposal" and proposal["published"] is False
    return info,proposal


def native_request_digest(domain,value):
    # This fixture statement consists only of actual ASCII UUID/revision/lease
    # strings, so its independent canonical encoding has no float/NFC ambiguity.
    raw=canonical(value)
    assert raw.isascii()
    return sha256(b"ASTERION/request/v1\0"+struct.pack("<Q",len(domain))+domain.encode()+struct.pack("<Q",len(raw))+raw).hexdigest()


def test_new_character_query_clip_survives_private_taxonomy_reconciliation(actual_collection_case):
    case=actual_collection_case
    with case["library"].open(case["taxonomyCopy"],**case["taxonomyOptions"]) as session:
        handle=register(case,session)
        character={name:handle[name] for name in ("namespace","revision","object","manifestChunk")}
        baseline,proposal=propose(case,session,character)
        staged=session.request({"method":"nativeStagePatch","expected":baseline["revision"],"patch":proposal["patch"]})
        assert staged["status"]=="staged" and staged["published"] is False
        assert session.request({"method":"capabilities"})["revision"]==baseline["revision"]
        committed=session.request({"method":"nativeCommitPatch","expected":baseline["revision"],"patchId":staged["patchId"],"publicationGrant":True})
        after=get_object(session,committed["revision"],case["entryObject"])
        assert after["payload"]["character"]==character
        assert after["payload"]["revision"]==proposal["candidateRevision"]
    budget=Budget(**case["inspectionBudget"])
    with Path(case["taxonomyCopy"]).open("rb") as source,IndependentPackageReader(source,budget,
        limits=Limits(**case["independentLimits"]),trusted_keys=case["taxonomyOptions"]["trustedKeys"],revision=committed["revision"]) as reader:
        with reader.semantic_record("objects",case["entryObject"]) as record:
            associated=record.field("payload").field("character")
            assert expect(associated.field("namespace"),"text")==character["namespace"]
            assert expect(associated.field("revision"),"text")==character["revision"]
            assert expect(associated.field("object"),"text")==character["object"]
    assert budget.reservations==0


def test_revoked_constructed_source_cannot_validate_private_taxonomy_candidate(actual_collection_case):
    case=actual_collection_case
    with case["library"].open(case["taxonomyCopy"],**case["taxonomyOptions"]) as session:
        handle=register(case,session)
        character={name:handle[name] for name in ("namespace","revision","object","manifestChunk")}
        baseline,proposal=propose(case,session,character)
        statement={"issuer":handle["namespace"],"lease":handle["lease"]}
        key,public=_key(case["construction"]["signingKeyFile"])
        proof={"publicKey":public,"signature":key.sign(native_request_digest("lease-revocation",statement).encode()).hex()}
        revoked=session.request({"method":"clipRevoke","expected":baseline["revision"],"statement":statement,"proof":proof})
        assert revoked["revoked"]==handle["lease"]
        with pytest.raises(Fault) as failure:
            session.request({"method":"nativeStagePatch","expected":baseline["revision"],"patch":proposal["patch"]})
        assert failure.value.code=="E_PERMISSION"
        assert session.request({"method":"capabilities"})["revision"]==baseline["revision"]


def test_different_character_revision_cannot_borrow_the_admitted_source_clip(actual_collection_case):
    case=actual_collection_case
    with case["library"].open(case["taxonomyCopy"],**case["taxonomyOptions"]) as session:
        handle=register(case,session)
        stale={name:handle[name] for name in ("namespace","revision","object","manifestChunk")}
        stale["revision"]="0"*64 if stale["revision"]!="0"*64 else "1"*64
        baseline,proposal=propose(case,session,stale)
        with pytest.raises(Fault) as failure:
            session.request({"method":"nativeStagePatch","expected":baseline["revision"],"patch":proposal["patch"]})
        assert failure.value.code in {"E_PERMISSION","E_STALE","E_DEPENDENCY","E_UNAVAILABLE"}
        assert session.request({"method":"capabilities"})["revision"]==baseline["revision"]
