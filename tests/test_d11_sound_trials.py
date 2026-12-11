"""D11 controlled Sound qualification source, not native audio execution."""
from copy import deepcopy

import pytest

from asterion.owned.contracts import Budget, OwnedFault, digest
from asterion.owned.d11_sound_trials import (
    MODES, TRUTH, DEVELOPMENT_WORKED, compile_route, compile_development, freeze_route, _logical_motif, _measure_return)
from asterion.owned.wp04_instrument_enrollment import TRIAL_ENROLLMENT_KEY


def _case():
    source={"namespace":"sound-owner","revision":"1"*64,"mechanism":"retained-e05-mechanism-id"}
    route={"producer":"sound","maximumFrames":4096,"maximumChannels":2,"maximumAudioBytes":1<<20}
    response={"sampleRate":48000,"originFrame":0,"frames":1024,"channels":1,
              "audio":[[float((i%3)-1)/8] for i in range(1024)]}
    enrolled={"evidence":"held-out-sound-original","source":source,
              "stems":{"music":["motif","harmony"],"acoustic":["impulse"]},

              "truePeak":{"phases":[[0,1],[.5,.5]],"ceiling":.98},
              "arrivals":{"referenceSha256":digest(response),"response":response,
                          "windows":[{"startFrame":32,"endFrame":64},{"startFrame":512,"endFrame":544}]}}
    takes={mode:{"method":"nativeInvoke","operation":"produce/sound","revision":source["revision"],"seed":3,
                 "inputs":{"seed":3,"revision":source["revision"],"soundMode":mode,"instruction":"Distinct "+mode+" brief"}}
           for mode in MODES}
    return dict(route=route,enrolled=enrolled,takes=takes,export_policy={},max_input_bytes=32<<20,
                 tolerances={"arrivals":.5},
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
    assert "worked" not in compiled["truth"]
    assert not {"D11/motif_onsets_seconds","D11/inverted_midi_notes"} & set(specs)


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
    motif={"source":"motif","events":["first","second","third"]}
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


def test_d11_development_reuses_the_ordinary_original_audition_not_an_answer():
    route = {"era":"original", "bars":4, "seed":"1"*64, "maximumEvents":128, "ticksPerBeat":480,
             "maximumFrames":600000, "maximumChannels":2, "maximumAudioBytes":8<<20}
    artist = {"namespace":"artist", "revision":"1"*64, "closureDigest":"2"*64, "manifestChunk":"3"*64,
              "compose":"compose", "audition":"audition", "articulate":"articulate", "profileObject":"artist-profile"}
    sound = {"namespace":"sound", "revision":"4"*64, "closureDigest":"5"*64, "manifestChunk":"6"*64,
             "operation":"produce/sound", "mechanism":"emit"}
    enrolled = {"evidence":"independent", "sources":{"artist":artist,"sound":sound},
                "instruments":{"lead":"strings","bass":"bass","third":"third"},
                "parts":{"plucked":"lead","low":"bass","suspension":"third"}}
    result = compile_development(route=route,enrolled=enrolled,export_policy={},max_input_bytes=32<<20)
    query, audition = result["request"]["experiments"]["candidate"]["steps"]
    assert query["request"]["method"] == "nativeQuery"
    assert audition["request"]["operation"] == "artist.audition"
    assert len(audition["artifacts"]) == 5
    assert "motif" not in audition["request"]["inputs"]
    assert "nativeScore" not in audition["request"]["inputs"]["producer"]["inputs"]
    assert set(result["truth"]["worked"]["D11"]) == {"motif_onsets_seconds","inverted_midi_notes"}
    assert "motif_development" in DEVELOPMENT_WORKED
    with pytest.raises(OwnedFault):
        freeze_route(result["request"], {"fixtures":["D11"]}, result["truth"], Budget(1<<20,1<<20,0))


def test_d11_rejects_a_single_inverted_triple_and_undoubled_return():
    def note(identity, source, pitch, start, duration):
        return {"id":identity, "kind":"note", "source":source, "frequency_hz":440*2**((pitch-69)/12),
                "start":{"numerator":start,"denominator":16}, "duration":{"numerator":duration,"denominator":16}}
    roles = {"plucked":"lead","low":"bass","suspension":"third"}
    score = {"events":[note("c","lead",60,0,10), note("d","lead",62,10,5), note("f","lead",65,15,5),
                       note("e","lead",64,40,20), note("d2","lead",62,60,10), note("b","lead",59,70,10),
                       note("base","bass",52,40,40), note("hold","third",57,40,20), note("resolve","third",56,60,20)]}
    head, back = ["c","d","f"], ["e","d2","b"]
    budget = Budget(1<<20,1<<20,0)
    onsets, notes = _measure_return(score,head,back,roles,budget)
    assert onsets == [0,.625,.9375] and notes == pytest.approx([64,62,59])
    with pytest.raises(OwnedFault):
        _measure_return(score,back,back,roles,budget)
    score["events"][4]["duration"]["numerator"] = 5
    with pytest.raises(OwnedFault):
        _measure_return(score,head,back,roles,budget)
