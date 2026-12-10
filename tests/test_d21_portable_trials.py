"""Authored source regressions only, not D21 evidence or empirical qualification."""
from copy import deepcopy

import pytest

from asterion.owned.contracts import Budget, OwnedFault, digest
from asterion.owned.d21_portable_trials import (
    OFFLINE_SCOPE, OUTPUT, PACKAGES, d21_offline_trial, d21_package_trial, observe_d21_pixel,
)


def pins(roles):
    return {role: {"namespace": "fixture-" + role, "revision": digest(role + "-revision"),
                   "signedManifestChunk": digest(role + "-manifest"), "closureDigest": digest(role + "-closure")}
            for role in roles}


def limits():
    return {"maximumStages": 4, "maximumAttempts": 8, "runBudget": {"work": 1}, "resultBudget": {"work": 1},
            "recoveryBudget": {"work": 1}, "maximumEventPages": 4, "eventPageSize": 2}


def process(cpu=True):
    return {**{field: 1 << 20 for field in ("maximumAddressSpaceBytes", "maximumRssBytes", "maximumCpuNanoseconds",
              "maximumWallNanoseconds", "maximumRecordBytes", "maximumWork", "maximumOutputBytes")},
            "requireCpuDispatch": cpu}


def knowledge():
    return {"characterSources": [{"native": "separate-character"}], "characterSelections": [{"form": "test-form"}],
            "themeSource": {"native": "separate-theme"}, "themeSelection": {"version": "test-theme"},
            "styleKnowledgeSource": {"native": "separate-style"}, "styleSelection": {"directRealization": "drawing"}}


def clipped(**changes):
    args = {"pins": pins(PACKAGES), "policy": process(), "library_sha256": "a" * 64, "instruction": "composition",
            "seed": 7, "extent": [640, 480], "pixel": [7, 11], "limits": limits(), "maximum_bytes": 1 << 20,
            "knowledge": knowledge()}
    args.update(changes)
    return d21_offline_trial("ordinary-visual", **args)


def test_d21_reads_actual_packages_separately_from_isolated_product():
    selected = pins(PACKAGES)
    packaged = d21_package_trial(pins=selected, essential_omissions={"visual": "b" * 64})
    assert "processTrials" not in packaged["request"]
    psteps = packaged["request"]["experiments"]["candidate"]["steps"]
    assert {row["file"] for row in psteps if row["kind"] == "threeReaders"} == set(PACKAGES)
    assert [row["variant"] for row in psteps if row["kind"] == "closureVariant"] == ["d21-essential-visual"]
    offline = clipped(pins=selected)
    request = offline["request"]
    actual = request["experiments"]["candidate"]
    assert actual["executionScope"] == OFFLINE_SCOPE
    assert actual["d21PortablePins"] == packaged["truth"]["D21PackagePins"]
    assert all(row.get("kind") != "threeReaders" for row in actual["steps"])
    assert request["processTrials"]["candidate"]["requireCpuDispatch"] is True
    assert set(request["outputObservations"]["candidate"]) == {OUTPUT}
    assert offline["truth"]["processObservation"]["experiment"] == digest(actual)


def test_d21_unclipped_defaults_do_not_borrow_knowledge_or_pixel():
    trial = clipped(pins=pins(["visual"]), knowledge=None, pixel=None)
    experiment = trial["request"]["experiments"]["candidate"]
    assert experiment["immutableReceivers"] == ["visual"]
    assert "D21OfflineSample" not in trial["truth"]
    assert "characterSources" not in experiment["steps"][0]["request"]["inputs"]
    with pytest.raises(OwnedFault):
        clipped(pins=pins(["visual"]), knowledge=None)


def test_d21_rejects_allocation_substitutions():
    with pytest.raises(OwnedFault):
        clipped(policy=process(False))
    with pytest.raises(OwnedFault):
        clipped(pins=pins(["visual", "theme", "style"]))
    with pytest.raises(OwnedFault):
        clipped(pixel=[640, 0])
    duplicate = pins(PACKAGES)
    duplicate["style"]["revision"] = duplicate["theme"]["revision"]
    with pytest.raises(OwnedFault):
        clipped(pins=duplicate)


def test_d21_independent_code_uses_actual_pixel_and_rejects_changed_transfer_and_authority():
    np = pytest.importorskip("numpy")
    actual_codes = np.array([[[154 * 257, 116 * 257, 89 * 257, 65535]]], dtype="<u2")
    record = {"mediaType": "image/png", "namespace": "visual", "revision": "a" * 64, "sha256": "b" * 64,
              "decoded": {"decoder": "independent-still-expanded-rgba16/1",
                          "frames": [{"width": 1, "height": 1, "sampleFormat": "rgba16-expanded",
                                      "decodedSourceBitDepth": 8, "colorAuthority": {"kind": "srgb"}, "rgba": actual_codes}]}}
    sample = {"extent": [1, 1], "pixel": [0, 0]}
    pin = {"namespace": "visual", "revision": "a" * 64}
    budget = Budget(4 << 20, 1 << 20, 1 << 20)
    assert observe_d21_pixel(record, sample, source_pin=pin, budget=budget)["exactEncodedComposite"] is True
    alternative = deepcopy(record)
    alternative["decoded"]["frames"][0]["rgba"][0, 0, 0] += 257
    result = observe_d21_pixel(alternative, sample, source_pin=pin, budget=budget)
    assert result["exactEncodedComposite"] is False
    alternative["decoded"]["frames"][0]["colorAuthority"] = {"kind": "untagged"}
    with pytest.raises(OwnedFault):
        observe_d21_pixel(alternative, sample, source_pin=pin, budget=budget)
    with pytest.raises(OwnedFault):
        observe_d21_pixel(record, sample, source_pin={**pin, "revision": "c" * 64}, budget=budget)
