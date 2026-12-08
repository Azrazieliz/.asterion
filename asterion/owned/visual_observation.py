"""Independent full-resolution still-image comparisons for frozen visual trials.

Only actual registered, hash-checked original and edited bytes are decoded.
The editable domain comes from the independently frozen truth, never from the
candidate's claimed edit mask. No full pixel tensor is transported to the
separate file-owned evaluator: exact source-code comparisons run here, under
the independent reader's budget, and expose compact measured observations.
"""
from __future__ import annotations

from hashlib import sha256

from .contracts import OwnedFault, digest
from .conformance import reserved
from .conventional_observation import observe_outputs


def fail(code, message, **details):
    raise OwnedFault(code, message, **details)


def selection_rows(width, height, runs):
    """Validate an explicit, sorted, disjoint half-open editable union.

    Independently authored transition pixels must already be included in this
    union. We never infer or expand it from the candidate's actual changes.
    """
    if not isinstance(runs, list) or not runs:
        fail("invalid_observation", "Independent selection requires nonempty explicit row runs")
    previous = (-1, 0)
    count = 0
    for run in runs:
        if (not isinstance(run, list) or len(run) != 3 or any(type(v) is not int for v in run)):
            fail("invalid_observation", "Each editable run must be [row, start, length]")
        y, x, length = run
        if not (0 <= y < height and 0 <= x < width and 0 < length <= width - x):
            fail("invalid_observation", "Independent editable run exceeds its exact source extent")
        if y < previous[0] or y == previous[0] and x < previous[1]:
            fail("invalid_observation", "Independent editable runs must be sorted and disjoint")
        previous = (y, x + length)
        count += length
    if not 0 < count < width * height:
        fail("invalid_observation", "An exact protected-edit trial needs both editable and protected pixels")
    return count


def compare_stills(before, after, policy, budget):
    """Compare every RGBA code in its exact oriented common 16-bit domain."""
    import numpy as np
    width, height = policy["extent"]
    extent = [width, height]
    result = {"extent": [after["width"], after["height"]],
              "originalExtent": [before["width"], before["height"]],
              "sampleFormat": "rgba16-expanded",
              "verdict": "unknown", "changedProtectedPixels": None,
              "changedEditablePixels": None, "protectedPixels": None,
              "editablePixels": None, "points": {}, "alphaEqual": None}
    if result["extent"] != extent or result["originalExtent"] != extent:
        return {**result, "verdict": "false", "reason": "actual_canvas_extent_changed"}
    if any(row.get("sampleFormat") != "rgba16-expanded" or row.get("bitDepth") != 16
           or row.get("colorAuthority") is None for row in (before, after)):
        return {**result, "reason": "actual_exact_color_sample_authority_missing"}
    if before["colorAuthority"] != after["colorAuthority"]:
        return {**result, "verdict": "false", "reason": "actual_color_authority_changed"}
    arrays = [row["rgba"] for row in (before, after)]
    if any(getattr(a, "dtype", None) is None or a.dtype.str != "<u2"
           or a.shape != (height, width, 4) or not a.flags.c_contiguous for a in arrays):
        fail("invalid_observation", "Exact visual comparison requires actual contiguous unsigned RGBA16 samples")
    left, right = arrays
    runs = policy["editableRuns"]
    budget.charge(work=len(runs))
    editable = selection_rows(width, height, runs)
    protected_changed = editable_changed = alpha_changed = 0
    cursor = 0
    # Row-bounded scratch; no complete expanded mask or difference tensor.
    with reserved(budget, width * 16 + 4096):
        mask = np.zeros(width, dtype=np.bool_)
        for y in range(height):
            budget.charge(work=width * 16 + 1)
            mask.fill(False)
            while cursor < len(runs) and runs[cursor][0] == y:
                _, x, length = runs[cursor]
                mask[x:x + length] = True
                cursor += 1
            changed = np.any(left[y] != right[y], axis=1)
            editable_changed += int(np.count_nonzero(changed & mask))
            protected_changed += int(np.count_nonzero(changed & ~mask))
            alpha_changed += int(np.count_nonzero(left[y, :, 3] != right[y, :, 3]))
        for identity, point in policy["protectedPoints"].items():
            budget.charge(work=1)
            x, y = point
            # A protected test point cannot fall inside the independent mask.
            if any(row == y and start <= x < start + length for row, start, length in runs):
                fail("invalid_observation", "Protected sample lies inside the independently editable domain", point=identity)
            a, b = [int(v) for v in left[y, x]], [int(v) for v in right[y, x]]
            result["points"][identity] = {"coordinate": point, "originalRGBA16": a,
                "editedRGBA16": b, "originalRGBA8": [v // 257 for v in a] if all(v % 257 == 0 for v in a) else None,
                "editedRGBA8": [v // 257 for v in b] if all(v % 257 == 0 for v in b) else None}
    return {**result, "verdict": "true" if not protected_changed else "false",
        "protectedPixels": width * height - editable, "editablePixels": editable,
        "changedProtectedPixels": protected_changed, "changedEditablePixels": editable_changed,
        "alphaEqual": alpha_changed == 0, "changedAlphaPixels": alpha_changed,
        "originalRGBA16Digest": before["rgbaSha256"], "editedRGBA16Digest": after["rgbaSha256"],
        "colorAuthority": before["colorAuthority"], "selectionDigest": digest(runs)}


def observe_visual_edits(outcome, policies, truth, budget):
    """Derive compact actual evidence for exact, independently frozen edits."""
    if not isinstance(policies, dict) or not isinstance(truth, dict):
        fail("invalid_observation", "Visual policies and independently frozen truth must be records")
    records = {}
    for identity, policy in policies.items():
        budget.charge(work=1)
        if not isinstance(identity, str) or not identity or not isinstance(policy, dict) or set(policy) != {"original", "edited", "reader", "truthKey"}:
            fail("invalid_observation", "A visual comparison requires exact registered original/output roles")
        original, edited = policy["original"], policy["edited"]
        if original == edited or not {original, edited} <= outcome.outputs.keys():
            fail("invalid_observation", "Visual comparison requires two distinct actual registered artifacts")
        frozen = truth.get(policy["truthKey"])
        if not isinstance(frozen, dict) or set(frozen) != {"extent", "editableRuns", "protectedPoints"}:
            fail("invalid_observation", "Missing independently frozen exact editable domain")
        extent, points = frozen["extent"], frozen["protectedPoints"]
        if (not isinstance(extent, list) or len(extent) != 2 or any(type(n) is not int or n <= 0 for n in extent)
                or not isinstance(points, dict) or not points):
            fail("invalid_observation", "Exact image extent and protected point observations are mandatory")
        width, height = extent
        for name, point in points.items():
            if (not isinstance(name, str) or not name or not isinstance(point, list) or len(point) != 2
                    or any(type(n) is not int for n in point) or not (0 <= point[0] < width and 0 <= point[1] < height)):
                fail("invalid_observation", "Independent protected point exceeds its source extent")
        reader = policy["reader"]
        if (not isinstance(reader, dict) or reader.get("sampleFormat") != "rgba16-expanded"
                or reader.get("maximumFrames") != 1 or type(reader.get("maximumPixels")) is not int
                or reader["maximumPixels"] < width * height):
            fail("invalid_observation", "Exact visual comparison requires a frozen still-image common code reader")
        # Only the independently observed compact record survives this scope.
        # The complete originals remain in the authenticated retained store.
        with observe_outputs(outcome, {original: reader, edited: reader}, budget) as observed:
            source, target = observed.records[original], observed.records[edited]
            frames_a, frames_b = source["decoded"]["frames"], target["decoded"]["frames"]
            if len(frames_a) != 1 or len(frames_b) != 1:
                fail("incompatible_output", "Exact still-image correction cannot substitute a temporal result")
            measured = compare_stills(frames_a[0], frames_b[0], frozen, budget)
            records[identity] = {"scope": "actual independent original/edit RGBA code comparison",
                "decoder": source["decoded"]["decoder"], "originalSha256": source["sha256"],
                "editedSha256": target["sha256"], "originalMediaType": source["mediaType"],
                "editedMediaType": target["mediaType"], "truthDigest": digest(frozen), **measured}
    return records
