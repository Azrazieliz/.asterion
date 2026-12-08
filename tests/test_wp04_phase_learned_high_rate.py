"""Deferred high-rate E04 actual-journal and exact conventional output witness."""
from copy import deepcopy
from fractions import Fraction
from hashlib import file_digest, sha256
import json
import os
from pathlib import Path
import struct
import tempfile
import zlib

from asterion.native_host import NativeLibrary
from asterion.owned.contracts import OwnedFault
from test_artwork_motion_native import read_apng_clock
from test_wp04_planar_correction_qualification import _value


def intact_still_pngs(apng):
    """Rebuild the signed canonical PNGs using only the actual APNG chunks."""
    def chunk(tag, payload):
        body = tag+payload
        return struct.pack(">I",len(payload))+body+struct.pack(">I",zlib.crc32(body)&0xffffffff)
    header = srgb = control = None
    decoded = []
    current = []
    offset = 8
    while offset<len(apng):
        size = struct.unpack_from(">I",apng,offset)[0]
        tag = bytes(apng[offset+4:offset+8])
        body = bytes(apng[offset+8:offset+8+size])
        if tag==b"IHDR":
            header=body
        elif tag==b"sRGB":
            srgb=body
        elif tag==b"acTL":
            control=struct.unpack(">II",body)
        elif tag in (b"fcTL",b"IEND") and current:
            assert header is not None and srgb==b"\x00"
            original=b"\x89PNG\r\n\x1a\n"+chunk(b"IHDR",header)+chunk(b"sRGB",srgb)
            original+=b"".join(chunk(b"IDAT",data) for data in current)+chunk(b"IEND",b"")
            decoded.append(sha256(original).hexdigest())
            current=[]
        elif tag==b"IDAT":
            current.append(body)
        elif tag==b"fdAT":
            current.append(body[4:])
        offset+=size+12
    return control, decoded


def test_native_high_rate_task_reuses_one_verified_boundary_and_streams_exact_original_keys():
    filename = os.environ.get("ASTERION_WP04_LEARNED_HIGH_RATE_QUALIFICATION_CASE")
    if not filename:
        raise OwnedFault("unacquired_acceptance_case", "Exact source-built E04, signed prior output and authorized high-rate task are required")
    case = json.loads(Path(filename).read_text("utf-8"))
    if case.get("schema") != "asterion.e04-phase-learned-high-rate-qualification/1" or case.get("executionAuthorized") is not True:
        raise OwnedFault("permission_denied", "Actual learned phase execution requires the separately authorized phase")
    library = NativeLibrary(case["nativeLibrary"])
    executable = Path(case["executable"])
    pins = case["sourceFiles"]
    assert any(Path(entry["path"]).resolve() == executable.resolve() for entry in pins)
    for pin in pins:
        with Path(pin["path"]).open("rb") as source:
            assert file_digest(source, "sha256").hexdigest() == pin["sha256"]

    def fraction(expr):
        return Fraction(expr["numerator"], expr["denominator"])

    candidate = case["candidate"]
    with library.open(candidate["package"], **candidate["openOptions"]) as session:
        originals = _value(session,candidate,"/payload/phaseRasterReplay")
    task_spec = deepcopy(case["taskSpecification"])
    task = task_spec["id"]
    request = task_spec["request"]
    assert task_spec["entry"]["operation"].startswith("produce/planar-phase-learned-high-rate-task/")
    assert task_spec["continuation_protocol"] == "asterion.continuation/1"
    assert request["subdivisions"] >= 3 and request["outputFormat"] == "apng"
    subdivisions = request["subdivisions"]
    old_count = originals["frameCount"]
    expected = old_count * subdivisions

    with tempfile.TemporaryDirectory(dir=case["scratchRoot"], prefix="wp04-learned-high-rate-") as directory:
        host = {**case["hostOptions"], "journal": str(Path(directory) / "journal")}
        library.task({**host, "operation": "submit", "spec": task_spec})
        current, committed = [], []
        active = None
        for cursor in range(expected+2):
            with library.open(executable, **case["openOptions"]) as session:
                for clip in case["clipRequests"]:
                    assert clip["method"] == "clipAttach"
                    assert session.request(clip)["receiverUnchanged"] is True
                session.request({**host, "method": "nativeTask", "operation": "run", "task": task})
            observed = library.task({**host, "operation": "state", "task": task})
            snapshot = observed["checkpoint"]
            state = snapshot["native_state"]
            stage_number = observed["task"]["stage"]
            if cursor == expected+1:
                assert observed["task"]["status"] == "completed"
                break
            assert observed["task"]["status"] == "queued"
            assert state["completedFrames"] == cursor and not state["outputs"]
            frontier = snapshot["continuation"]
            assert frontier["schema"] == "asterion.planar-learned-high-rate-state/1"
            assert frontier["frames"][:len(current)] == current
            assert len(frontier["frames"]) == cursor
            if cursor:
                row = frontier["frames"][-1]
                index = cursor-1
                assert row["index"] == index
                assert fraction(row["time"]) == (fraction(originals["delay"])/subdivisions)*index
                if index % subdivisions == 0:
                    assert row["kind"] == "byte-identical-retained-original-anchor"
                    assert row["sha256"] == originals["frames"][index//subdivisions]["sha256"]
                    assert row["observation"]["leftDecodedPixelsExact"] is True
                    assert row["observation"]["rightDecodedEndpointWithinPolicy"] is True
                    active = frontier["activeBoundary"]
                else:
                    assert row["kind"] == "actual-verified-learned-fractional-sample"
                    assert row["observation"]["learnedEndpointCorrespondenceTestedHere"] is False
                    assert fraction(row["observation"]["fraction"]) == Fraction(index%subdivisions,subdivisions)
                    if cursor % subdivisions:
                        assert frontier["activeBoundary"] == active
                    else:
                        assert frontier["activeBoundary"] is None
            if cursor == 1:
                library.task({**host, "operation": "pause", "task": task, "reason": {"fixture":"after-retained-endpoint-proof"}})
                assert library.task({**host, "operation": "state", "task": task})["checkpoint"] == snapshot
                library.task({**host, "operation": "resume", "task": task})
            current = frontier["frames"]
            committed.append((stage_number,snapshot))
        else:
            raise AssertionError("A complete source-built high-rate clip was not produced")
        for stage_number, snapshot in committed:
            reopened = library.task({**host, "operation": "checkpoint", "task": task, "stage": stage_number})
            assert reopened["checkpoint"] == snapshot
        construction = next(row["payload"] for row in state["objects"] if row["id"] == state["construction"])
        assert construction["frameJournal"] == current
        assert construction["continuousLearnedTrajectoryProved"] is False
        assert construction["conventionalEncoding"]["plays"] == 1
        artifact = next(row for row in state["artifacts"] if row["filename"].endswith(".apng"))
        query = {**host, "task":task, "artifact":artifact["taskArtifactName"],"stage":stage_number}
        info = library.task({**query, "operation":"artifactInfo"})
        octets = bytearray()
        for start in range(0,info["bytes"],65536):
            piece = library.task({**query,"operation":"readArtifact","start":start,"end":min(start+65536,info["bytes"])})
            assert piece["actual"]
            octets.extend(piece["bytes"])
        assert sha256(octets).hexdigest() == artifact["sha256"]
        delays = read_apng_clock(octets)
        (declared,plays), exact_frames = intact_still_pngs(octets)
        assert declared == len(delays) == len(exact_frames) == expected
        assert plays == 1
        assert exact_frames == [row["sha256"] for row in current]
        assert all(t == fraction(originals["delay"])/subdivisions for t in delays)
        assert sum(delays) == fraction(originals["period"])
