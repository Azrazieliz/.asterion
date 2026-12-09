"""Future D15 normal portable candidate workflow with actual existing providers."""
import json
import os
from pathlib import Path
import tempfile

from asterion.native_host import NativeLibrary
from asterion.owned.contracts import Budget,NativeContext,OwnedFault
from asterion.owned.creator import WorkItem
from asterion.owned.native_backend import SessionBackend
from asterion.owned.package import OwnedNeutralMaterializer
from asterion.owned.portable_creator import NativeConstructionProvider
from asterion.owned.wp04_d15_candidate import prepare_d15_candidate
from asterion.owned.wp04_spatial_qualification import compile_spatial_qualification


def test_actual_d15_creator_fit_materializes_and_enrolls_exact_signed_private_motion():
    config=os.environ.get("ASTERION_WP04_D15_PORTABLE_CANDIDATE_CASE")
    if not config:
        raise OwnedFault("unacquired_acceptance_case","D15 needs the actual enrolled stereo, K06 constructor and E09 file")
    case=json.loads(Path(config).read_text(encoding="utf-8"))
    grants=frozenset(case.get("phaseGrants",()))
    if (case.get("schema")!="asterion.wp04.d15-portable-candidate/1" or not
            {"product_execution","independent_evaluation","private_fixture_construction"}<=grants):
        raise OwnedFault("execution_not_authorized","D15 actual private signed candidate preparation is a later qualification operation")
    library=NativeLibrary(case["nativeLibrary"])
    budget=Budget(**case["observationBudget"])
    creator=case["creator"]
    with tempfile.TemporaryDirectory(dir=case["scratchRoot"],prefix="private-d15-") as directory, library.open(
            creator["path"],**{**creator["opening"],"revision":creator["revision"]}) as session:
        scratch=Path(directory)
        backend=SessionBackend(session,expected_namespace=creator["namespace"],expected_revision=creator["revision"])
        context=NativeContext(backend,{creator["namespace"]:creator["revision"]},(),(),grants,budget)
        item=WorkItem(**case["workItem"])
        provider=NativeConstructionProvider("K06",creator["fileOperation"],None,scratch/"copied",
            maximum_chunk_bytes=case["maximumChunkBytes"],authority=case["creatorAuthority"],
            acquired_assets=case.get("acquiredAssets"),acquired_graphs=case.get("acquiredGraphs"),
            reconstruction_operation=creator["fitOperation"],source_records=case["fitSourceRecords"])
        publication={**case["privatePublication"],"namespace":item.authority,
                     "path":str(scratch/"not-published.asterion"),"stagingPath":str(scratch/"candidate.asterion")}
        materializer=OwnedNeutralMaterializer(library,publication,None,budget=budget)
        prepared=prepare_d15_candidate(provider,materializer,item,context,system=case["system"],
            fit_roots=case["fitCaptureDigests"],heldout_roots=case["heldoutCaptureDigests"],
            motion_options=case["readOnlyMotionOptions"],maximum_signed_bytes=case["maximumSignedBytes"],
            budget=budget,phase_grants=grants)
        compiled=compile_spatial_qualification("D15",prepared_motion=prepared,**case["trial"])
        assert compiled["truth"]["wp04PreparedD15Motion"]["revision"]==prepared.experiment_file.revision
        assert compiled["request"]["experiments"]["candidate"]["steps"][0]["id"]=="d15-prepared-motion"
        assert prepared.prepared["candidate"]["published"] is False
        assert prepared.experiment_file.allowed_effects==frozenset()
        assert not (scratch/"not-published.asterion").exists()
