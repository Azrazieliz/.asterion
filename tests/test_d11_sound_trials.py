"""D11 controlled Sound qualification source, not native audio execution."""
from copy import deepcopy

import pytest

from asterion.owned.contracts import Budget, OwnedFault, digest
from asterion.owned.d11_sound_trials import MODES, TRUTH, compile_route, freeze_route, _logical_motif
from asterion.owned.wp04_instrument_enrollment import TRIAL_ENROLLMENT_KEY


def _case():
    source={"namespace":"sound-owner","revision":"1"*64,"mechanism":"retained-e05-mechanism-id"}
    route={"producer":"sound","maximumFrames":4096,"maximumChannels":2,"maximumAudioBytes":1<<20}
    response={"sampleRate":48000,"originFrame":0,"frames":1024,"channels":1,
              "audio":[[float((i%3)-1)/8] for i in range(1024)]}
    enrolled={"evidence":"held-out-sound-original","source":source,
              "stems":{"music":["motif","harmony"],"acoustic":["impulse"]},
              "motif":{"source":"motif","events":["first","second","third"]},"impulseStem":"impulse",
              "truePeak":{"phases":[[0,1],[.5,.5]],"ceiling":.98},
              "arrivals":{"referenceSha256":digest(response),"response":response,
                          "windows":[{"startFrame":32,"endFrame":64},{"startFrame":512,"endFrame":544}]}}
    takes={mode:{"method":"nativeInvoke","operation":"produce/sound","revision":source["revision"],"seed":3,
                 "inputs":{"seed":3,"revision":source["revision"],"soundMode":mode,"instruction":"Distinct "+mode+" brief"}}
           for mode in MODES}
    return dict(route=route,enrolled=enrolled,takes=takes,export_policy={},max_input_bytes=32<<20,
                tolerances={"motif_onsets_seconds":.00001,"inverted_midi_notes":.001,"arrivals":.5},
                arrival_policy={"maximumLag":8,"lagScaleFrames":2,"levelScaleDb":3,"correlationScale":.25,
                                "minimumMeanSquare":1e-8,"missingArrivalLoss":3.})


def _admission(compiled):
    request = deepcopy(compiled["request"])
    request[TRIAL_ENROLLMENT_KEY] = {}  # Dispatch verifies the actual live enrolled definitions, not this source fixture.
    frozen = {"profile":"E05","gate":"G07","evidence":compiled["truth"][TRUTH]["evidence"],
              "fixtures":["D11"],"instruments":{"measure":{"owner":"independent-once-opened"}}}
    return request,frozen


def test_d11_frozen_route_connects_original_modes_full_stems_and_independent_waveform_measures():
    compiled=compile_route(**_case())
    request,frozen=_admission(compiled)
    bound=freeze_route(request,frozen,compiled["truth"],Budget(1<<20,1<<20,0))
    assert [step["id"] for step in bound["steps"]]==list(MODES)
    assert [len(step["artifacts"]) for step in bound["steps"]]==[4,3]
    assert request["experiments"]["candidate"]["immutableReceivers"]==["sound"]
    readers=request["outputObservations"]["candidate"]
    assert readers["d11-music-wav"]["truePeakPhases"]==[[0,1],[.5,.5]]
    assert readers["d11-music-flac"]["pcm24Container"]=="flac"
    specs={item["specification"]["metric"]:item["specification"] for item in compiled["independent_measurements"]}
    actual=specs["G07/D11/nonmusic_impulses"]
    assert actual["measure"]=="acoustic-arrivals" and actual["actual"].endswith("/acousticArrivalInput")
    assert set(compiled["truth"]["worked"]["D11"])=={"motif_onsets_seconds","inverted_midi_notes"}


@pytest.mark.parametrize("defect",("missing-stem","reader-substitution","arrival-substitution","self-rating","supplied-score"))
def test_d11_rejects_altered_scope_before_production(defect):
    compiled=compile_route(**_case())
    request,frozen=_admission(compiled)
    truth=deepcopy(compiled["truth"])
    if defect=="missing-stem":
        request["experiments"]["candidate"]["steps"][0]["artifacts"].pop()
    elif defect=="reader-substitution":
        request["outputObservations"]["candidate"]["d11-music-wav"]["truePeakPhases"]=[[1,0],[.5,.5]]
    elif defect=="arrival-substitution":
        truth[TRUTH]["arrivals"]["response"]["audio"][0]=[0.5]
    elif defect=="self-rating":
        frozen["instruments"]["measure"]["owner"]="sound-owner"
    else:
        request["experiments"]["candidate"]["steps"][0]["request"]["inputs"]["nativeScore"]={"score":"supplied"}
    with pytest.raises(OwnedFault):
        freeze_route(request,frozen,truth,Budget(1<<20,1<<20,0))


def test_d11_worked_modification_reads_actual_note_incidence_not_expected_label():
    motif=_case()["enrolled"]["motif"]
    frequencies=[440 * 2**((midi-69)/12) for midi in (64,62,59)]
    score={"events":[{"id":identity,"kind":"note","source":"motif","frequency_hz":hz,
                      "start":{"numerator":i,"denominator":1}} for i,(identity,hz) in
                     enumerate(zip(motif["events"],frequencies,strict=True))]}
    budget=Budget(1<<20,1<<20,0)
    times,notes=_logical_motif(score,motif,budget)
    assert times==[0,1,2]
    assert notes==pytest.approx([64,62,59])
    score["events"][1]["source"]="harmony"
    with pytest.raises(OwnedFault):
        _logical_motif(score,motif,budget)
