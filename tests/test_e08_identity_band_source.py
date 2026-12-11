"""Authored source regressions, not retained empirical calibration observations."""
import json

import pytest

from asterion.owned.contracts import OwnedFault
from asterion.owned.identity_band_native import identity_band_program
from asterion.owned.recognition_calibration_native import joint_identity_prediction_program


def test_slate_extraction_is_independent_of_calibrator_installation_and_reads_retained_native_pages():
    declaration=identity_band_program("owned-e08","owned-json-decoder",1<<20)
    text=json.dumps(declaration,sort_keys=True)
    assert "readResource" in text
    assert "authenticated-original-resource-range" in text
    assert "owned:E08-construction" in text
    assert "recognition:identity-band-prediction" in text
    assert "exact-retained-candidate-page-bytes-and-full-scan-frontier" in text
    assert "joint_identity_calibration_pin" not in text
    assert "actual-distinct-leaders-and-complete-retained-examined-roster" in text
    assert "owned-json-decoder" in text


def test_apply_requires_external_exact_fit_pin_and_not_new_record_revision_equal_to_prior_producer():
    with pytest.raises(OwnedFault,match="separately authorized signed fitted artifact"):
        joint_identity_prediction_program(None)
    pin={"namespace":"author","revision":"a"*64,"object":"author:fit","fitRevision":"b"*64}
    program=json.dumps(joint_identity_prediction_program(pin),sort_keys=True)
    assert pin["fitRevision"] in program
    assert "/payload/retainedConstruction/revision" in program
    assert "/payload/slate/producer/revision" in program
    assert "statistics.apply-joint-identity-calibration" in program


def test_retained_identification_uses_exact_scoped_fit_and_actual_native_pages_without_slate_authoring():
    pin={"namespace":"author","revision":"a"*64,"object":"author:fit","fitRevision":"b"*64}
    declaration=identity_band_program("consumer-e08","owned-json-decoder",1<<20,calibration_pin=pin)
    text=json.dumps(declaration,sort_keys=True)
    assert pin["fitRevision"] in text
    assert "/interpretationState" in text
    assert "/calibrationSource" in text and "/constructionSource" in text and "/slateSource" not in text
    assert "actual-owned-signed-joint-fit" in text
    assert "exact-retained-candidate-page-bytes-and-full-scan-frontier" in text
    assert "/maximumExaminedCandidates" in text
    assert "retained-recognition-outside-exact-joint-fit-scope" in text
    assert "statistics.apply-joint-identity-calibration" in text
    assert "recognition:identity-band-prediction" not in text
