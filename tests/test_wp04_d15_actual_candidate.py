"""Future D15 normal portable candidate workflow with actual existing providers."""
import json
import os
from pathlib import Path
import tempfile
from dataclasses import replace

import pytest

from asterion.native_host import NativeLibrary
from asterion.owned.contracts import Budget,NativeContext,NativeHandle,Offer,OwnedFault
from asterion.owned.creator import WorkItem
from asterion.owned.checkpoint19_wp04_scenarios import observe_worked_scenario,validate_worked_request
from asterion.owned.full_product_validation import ObservedProduct
from asterion.owned.native_backend import SessionBackend
from asterion.owned.native_experiments import ExperimentFile,ExperimentGrant,NativeExperimentSession
from asterion.owned.package import OwnedNeutralMaterializer
from asterion.owned.portable_creator import NativeConstructionProvider
from asterion.owned.wp04_d15_candidate import prepare_d15_candidate
from asterion.owned.wp04_spatial_qualification import (
    compile_spatial_qualification,seal_spatial_task,spatial_measurement_input,
)
from asterion.owned.wp04_instrument_enrollment import bind_wp04_instruments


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
    with tempfile.TemporaryDirectory(dir=case["scratchRoot"],prefix="private-d15-") as directory:
        scratch=Path(directory)
        with library.open(creator["path"],**{**creator["opening"],"revision":creator["revision"]}) as session:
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
                fit_roots=case["fitCaptureDigests"],selection_roots=case["selectionCaptureDigests"],heldout_roots=case["heldoutCaptureDigests"],
                motion_options=case["readOnlyMotionOptions"],maximum_signed_bytes=case["maximumSignedBytes"],
                budget=budget,phase_grants=grants)
        compiled=compile_spatial_qualification("D15",prepared_motion=prepared,**case["trial"])
        assert compiled["truth"]["wp04PreparedD15Motion"]["revision"]==prepared.experiment_file.revision
        assert prepared.prepared["candidate"]["published"] is False
        assert prepared.experiment_file.allowed_effects==frozenset()
        assert not (scratch/"not-published.asterion").exists()

        # The replay host gets only the exact three additional readonly roles.
        # The Creator used to construct the signed candidate has closed above.
        replay=case["replayFiles"]
        assert set(replay)=={"creator","original","receiver"}
        assert (replay["creator"]["namespace"], replay["creator"]["revision"])==(creator["namespace"],creator["revision"])
        files={role:ExperimentFile(Path(row["path"]),row["namespace"],row["revision"],row["profile"],row["opening"])
               for role,row in replay.items()}
        files["motion"]=prepared.experiment_file
        trial_grant=ExperimentGrant(**case["experimentGrant"])
        evaluator=case["instrumentFile"]
        with library.open(evaluator["path"],**{**evaluator["openOptions"],"revision":evaluator["revision"]}) as evaluation:
            backend=SessionBackend(evaluation,expected_namespace=evaluator["namespace"],expected_revision=evaluator["revision"])
            offers=tuple(Offer(**{**row,"input_roles":tuple(row["input_roles"]),"output_roles":tuple(row["output_roles"]),
                "effects":frozenset(row.get("effects",()))}) for row in evaluator["offers"])
            handle=NativeHandle(**evaluator["profileHandle"])
            context=backend.context(pins={evaluator["namespace"]:evaluator["revision"]},
                handles=(handle,),offers=offers,grants=grants,budget=budget)
            instruments=bind_wp04_instruments(compiled,context,handle,path=evaluator["path"],trust=evaluator["openOptions"],
                candidates={(f.namespace,f.revision) for f in files.values()},budget=budget,
                read_bytes=evaluator["independentReadBytes"])
            row,task=seal_spatial_task(compiled,**case["allocation"],instruments=instruments,budget=budget)
            request=task["request"]
            experiment=request["experiments"]["candidate"]
            assert validate_worked_request(request,row)["primary"]=="motion"
            with NativeExperimentSession(library,files,primary="motion",grant=trial_grant,
                                        phase_grants=grants,budget=budget) as runner, runner.run(experiment) as actual:
                assert "creator" not in runner.sessions
                result=observe_worked_scenario("D15",actual.native_state,{},budget,truth=task["truth"],sources=actual.sources)
                assert result["actualPreparedMotion"]["actualCandidateManifest"]==prepared.enrollment["manifestChunk"]
                assert result["actualPreparedMotion"]["actualCreatorSessionRetired"] is True
                product=ObservedProduct(actual.profile,actual.native_state,actual.outputs,actual.receipts,{"wp04-worked-observation":result})
                measure_task,observation=spatial_measurement_input(task,row,product)
                for assignment in row["instruments"].values():
                    answer=instruments[assignment["identity"]].measure(measure_task,None,observation,budget)
                    assert answer["verdict"]=="true" and answer["receipt"]

            # Even opening an apparently valid source clip with Creator
            # reachable as an ambient host dependency is not clean reuse.
            contaminated={**files,"motion":replace(files["motion"],options={**files["motion"].options,
                "dependencies":[{"path":str(files["creator"].path),"revision":files["creator"].revision}]})}
            with NativeExperimentSession(library,contaminated,primary="motion",grant=trial_grant,
                                         phase_grants=grants,budget=budget) as runner:
                with pytest.raises(OwnedFault,match="package mounts"):
                    runner.run(experiment)
