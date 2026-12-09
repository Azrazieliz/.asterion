"""Future compiler fixture for exact pinned reuse of observed mixed subregions."""
import pytest

from asterion.knowledge_character_hull import install_retained_mixed_subregions
from asterion.owned.contracts import OwnedFault


class InstalledCharacterOperations:
    def __init__(self):
        self.operations = {}

    def program(self, name, program, contract):
        self.operations[name] = program, contract


def nodes(value):
    yield value
    if isinstance(value, dict):
        for child in value.values():
            yield from nodes(child)
    elif isinstance(value, (list, tuple)):
        for child in value:
            yield from nodes(child)


def test_retained_native_region_call_is_a_scoped_read_not_a_reconstruction_or_receiver_fit():
    operations = InstalledCharacterOperations()
    approval = {"schema": "asterion.character-retained-measured-subregions/1", "candidateDigest": "a" * 64,
                "candidate": {"namespace": "scope", "revision": "checkpoint", "object": "scope:candidate"},
                "evidenceRoot": "observed-candidate", "maximumReadRegions": 2}
    membership = {"maximumMixedFacetSubcells": 16, "characterForm": "form", "registeredPoseSha256": "b" * 64,
                  "bareConfigurationSha256": "c" * 64, "equippedConfigurationSha256": "d" * 64}
    install_retained_mixed_subregions(operations, approval, membership, {"observed-candidate"})
    compiled, _ = operations.operations["character.surface.read-measured-subregions"]
    expressions = [x for x in nodes(compiled) if isinstance(x, dict)]
    assert sum(x.get("op") == "native.query" for x in expressions) == 1
    assert not any(x.get("op") == "geometry.infer-character-hull" for x in expressions)
    assert any(x.get("domain") == "K01-retained-measured-mixed-subregions/v1" for x in expressions)
    approval["candidate"]["revision"] = "self"
    with pytest.raises(OwnedFault, match="exact prior revision"):
        install_retained_mixed_subregions(operations, approval, membership, {"observed-candidate"})


def test_attached_body_reuse_has_distinct_scope_and_does_not_reconstruct():
    operations = InstalledCharacterOperations()
    approval = {"schema": "asterion.character-retained-measured-body-attachments/1",
                "candidateDigest": "a" * 64, "candidate": {"namespace": "scope", "revision": "checkpoint", "object": "scope:candidate"},
                "evidenceRoot": "verified-body", "maximumReadRegions": 2}
    membership = {"maximumMixedFacetSubcells": 16, "characterForm": "form", "registeredPoseSha256": "b" * 64,
                  "bareConfigurationSha256": "c" * 64, "equippedConfigurationSha256": "d" * 64}
    with pytest.raises(OwnedFault, match="original controlled acquisition enrollment"):
        install_retained_mixed_subregions(operations, approval, membership, {"verified-body"}, body_attachment=True)
    membership["independentBody"] = {"maximumCrossIntersectionPairs": 128}
    with pytest.raises(OwnedFault, match="original controlled acquisition enrollment"):
        install_retained_mixed_subregions(operations, approval, membership, {"verified-body"})
    install_retained_mixed_subregions(operations, approval, membership, {"verified-body"}, body_attachment=True)
    operation, _ = operations.operations["character.surface.read-measured-body-attachments"]
    expressions = [x for x in nodes(operation) if isinstance(x, dict)]
    assert sum(x.get("op") == "native.query" for x in expressions) == 1
    assert not any(x.get("op") == "geometry.infer-character-hull" for x in expressions)
    assert any(x.get("domain") == "K01-retained-measured-body-attachments/v1" for x in expressions)
    assert any(isinstance(x, str) and x.endswith("/actualLocallyAttachedMeasuredSurfaces") for x in nodes(operation))
