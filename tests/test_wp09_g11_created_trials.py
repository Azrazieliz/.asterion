from copy import deepcopy
import unittest

from asterion.owned.contracts import Budget, OwnedFault
from asterion.owned.g11_created_trials import frozen_route
from asterion.owned.g11_clean_sound import pcm_digest, score_clock


class G11CreatedTrackSourceTest(unittest.TestCase):
    def fixture(self):
        target = "private-writer"
        body = {"target": "qualified-writer", "derivative": "E07", "mode": "original",
                "objective": {"namespace": target}}
        start = {"id":"begin","file":"creator","request":{"method":"nativeCreator","operation":"start",
                "hostBinding":"begin-grant","job":"writer-job","request":body}}
        finish = {"id":"finish","file":"creator","request":{"method":"nativeCreator","operation":"inspect",
                  "hostBinding":"inspect-grant","job":"writer-job"}}
        capture = {"id":"package","file":"creator","kind":"captureCreatedPackage","artifact":"writer",
                   "target":"qualified-writer","source":{"observedStep":"finish","pointer":""},
                   "observeRequiredManifestProfiles":True}
        clean = {"id":"write","file":"creator","kind":"g11CleanWriting","created":{"observedStep":"package","pointer":""},
                 "writing":{"operation":"produce/prose","inputs":{"instruction":"Write from a separate held-out brief"},"seed":17}}
        request = {"experiments":{"candidate":{"schema":"asterion.native-experiment/1","steps":[start,finish,capture,clean]}},
                   "g11CreatedPackage":{"producer":"creator","namespace":target,"artifact":"writer",
                                        "start":"begin","finish":"finish","capture":"package"}}
        frozen = {"gate":"G11","profile":"E07","constructionMode":"original","observables":["all_sixteen_original"]}
        return request, frozen

    def test_exact_writer_construction_scope_has_no_empirical_verdict(self):
        request, frozen = self.fixture()
        route = frozen_route(request, frozen)
        self.assertEqual((route["profile"],route["mode"],route["job"]),("E07","original","writer-job"))
        self.assertEqual(route["clean"], "write")
        self.assertNotIn("accepted",route)

    def test_substituted_target_mode_job_or_package_reference_is_rejected(self):
        request, frozen = self.fixture()
        for index, key, value in ((0,"file","writer"),(2,"target","another-target"),(2,"source",{"observedStep":"begin","pointer":""}),
                                  (2,"observeRequiredManifestProfiles",False)):
            altered=deepcopy(request)
            altered["experiments"]["candidate"]["steps"][index][key]=value
            with self.assertRaises(OwnedFault):
                frozen_route(altered, frozen)
        altered=deepcopy(request)
        altered["experiments"]["candidate"]["steps"][1]["request"]["job"]="different"
        with self.assertRaises(OwnedFault):
            frozen_route(altered, frozen)
        with self.assertRaises(OwnedFault):
            frozen_route(request,{**frozen,"constructionMode":"reconstruction"})

    def test_writer_cannot_reuse_creator_brief_or_escape_exact_clean_open(self):
        request, frozen = self.fixture()
        experiment = request["experiments"]["candidate"]
        steps = experiment["steps"]
        steps[0]["request"]["request"]["objective"]["goals"] = {"instruction":steps[3]["writing"]["inputs"]["instruction"]}
        with self.assertRaises(OwnedFault):
            frozen_route(request,frozen)
        del steps[0]["request"]["request"]["objective"]["goals"]
        steps[3]["writing"]["inputs"]["memoryHandle"] = {"namespace":"creator"}
        with self.assertRaises(OwnedFault):
            frozen_route(request,frozen)
        del steps[3]["writing"]["inputs"]["memoryHandle"]
        experiment["immutableReceivers"] = ["creator"]
        with self.assertRaises(OwnedFault):
            frozen_route(request,frozen)

    def test_exact_voice_terminal_probe_has_separate_playable_artifact_and_no_borrowed_identity(self):
        request, frozen = self.fixture()
        steps=request["experiments"]["candidate"]["steps"]
        steps[0]["request"]["request"]["derivative"]="E06"
        frozen["profile"]="E06"
        steps[3]={"id":"speak","file":"creator","kind":"g11CleanVoice",
            "created":{"observedStep":"package","pointer":""},
            "voice":{"operation":"produce/voice","inputs":{"transcript":"A distinctly held-out speech passage."},
                     "seed":17,"wavArtifact":"voice","maximumAudioBytes":65536,"maximumFrames":8192}}
        route=frozen_route(request,frozen)
        self.assertEqual((route["clean"],route["voice"]["wavArtifact"]),("speak","voice"))
        steps[3]["voice"]["wavArtifact"]="writer"
        with self.assertRaises(OwnedFault):
            frozen_route(request,frozen)
        steps[3]["voice"]["wavArtifact"]="voice"
        steps[3]["voice"]["inputs"]["voiceIdentity"]={"namespace":"other"}
        with self.assertRaises(OwnedFault):
            frozen_route(request,frozen)

    def test_exact_sound_probe_cannot_borrow_artist_or_replace_the_mastered_output_slot(self):
        request, frozen = self.fixture()
        steps=request["experiments"]["candidate"]["steps"]
        steps[0]["request"]["request"]["derivative"]="E05"
        frozen["profile"]="E05"
        steps[3]={"id":"sound","file":"creator","kind":"g11CleanSound",
            "created":{"observedStep":"package","pointer":""},
            "sound":{"operation":"produce/acoustic","inputs":{"instruction":"Held-out wood crackle","soundMode":"acoustic"},
                     "seed":17,"wavArtifact":"master","maximumAudioBytes":65536,"maximumFrames":8192,"maximumChannels":2}}
        route=frozen_route(request,frozen)
        self.assertEqual((route["clean"],route["sound"]["wavArtifact"]),("sound","master"))
        steps[3]["sound"]["inputs"]["nativeScore"]={"namespace":"other"}
        with self.assertRaises(OwnedFault):
            frozen_route(request,frozen)


    def test_exact_animation_clean_open_rejects_borrowed_sources_and_artifact_alias(self):
        request, frozen = self.fixture()
        steps = request["experiments"]["candidate"]["steps"]
        steps[0]["request"]["request"]["derivative"] = frozen["profile"] = "E04"
        steps[3] = {"id": "animate", "file": "creator", "kind": "g11CleanAnimation",
                    "created": {"observedStep": "package", "pointer": ""},
                    "animation": {"operation": "produce/planar", "inputs": {
                        "instruction": "Follow a distinct held-out planar motion brief.",
                        "duration": {"numerator": 1, "denominator": 4}},
                        "seed": 17, "apngArtifact": "playback", "maximumFrames": 2,
                        "maximumPixels": 2, "maximumBytes": 4096}}
        route = frozen_route(request, frozen)
        self.assertEqual((route["clean"], route["animation"]["apngArtifact"]), ("animate", "playback"))
        for key in ("nativeArtwork", "motionSources", "nativeInputs"):
            altered = deepcopy(request)
            altered["experiments"]["candidate"]["steps"][3]["animation"]["inputs"][key] = [{"ref": "external"}]
            with self.assertRaises(OwnedFault):
                frozen_route(altered, frozen)
        steps[3]["animation"]["apngArtifact"] = "writer"
        with self.assertRaises(OwnedFault):
            frozen_route(request, frozen)

    def test_exact_animation_playback_catches_frame_clock_and_invisible_motion(self):
        from hashlib import sha256
        from struct import pack
        import zlib
        from asterion.owned.g11_clean_animation import independently_observe_playback, native_frame_fingerprints

        def chunk(name, data):
            return pack(">I", len(data)) + name + data + pack(">I", zlib.crc32(name + data) & 0xFFFFFFFF)

        def apng(samples, delays):
            header = chunk(b"IHDR", pack(">IIBBBBB", 1, 1, 8, 6, 0, 0, 0))
            control = chunk(b"acTL", pack(">II", 2, 1))
            playback = [b"\x89PNG\r\n\x1a\n", header, control]
            for i, rgba in enumerate(samples):
                playback.append(chunk(b"fcTL", pack(">IIIIIHHBB", i, 1, 1, 0, 0, *delays[i], 0, 0)))
                encoded = zlib.compress(b"\0" + rgba)
                playback.append(chunk(b"IDAT", encoded) if i == 0 else chunk(b"fdAT", pack(">I", 2) + encoded))
            return b"".join([*playback, chunk(b"IEND", b"")])

        budget = Budget(32 << 20, 1_000_000, 32 << 20)
        delays = [[1, 8], [1, 8]]
        animation = {"maximumFrames": 2, "maximumPixels": 2, "inputs": {"duration": {"numerator": 1, "denominator": 4}}}
        first, second = b"\xff\0\0\xff", b"\0\x80\xff\xff"
        native = {"shape": [1, 3, 2, 1, 1], "values": [1, -1, -1, 0, -1, 1]}
        observed = {"width": 1, "height": 1, "frameCount": 2, "nativeDelays": delays,
                    "nativeRgbaFrameSha256": native_frame_fingerprints(native, 2, 1, 1, budget)}
        self.assertEqual(observed["nativeRgbaFrameSha256"], [sha256(row).hexdigest() for row in (first, second)])
        playback = independently_observe_playback(apng([first, second], delays), observed, animation, budget)
        self.assertEqual(playback["frameRgbaSha256"], observed["nativeRgbaFrameSha256"])
        with self.assertRaises(OwnedFault):
            independently_observe_playback(apng([second, first], delays), observed, animation, budget)
        with self.assertRaises(OwnedFault):
            independently_observe_playback(apng([first, second], [[1, 16], [3, 16]]), observed, animation, budget)
        invisible = [first[:3] + b"\0", second[:3] + b"\0"]
        with self.assertRaises(OwnedFault):
            independently_observe_playback(apng(invisible, delays),
                {**observed, "nativeRgbaFrameSha256": [sha256(row).hexdigest() for row in invisible]}, animation, budget)

    def test_independent_sound_clock_and_full_interleaved_signal(self):
        budget=Budget(8 << 20, 1_000_000, 8 << 20)
        time=lambda n,d:{"numerator":n,"denominator":d}
        score={"sections":[{"id":"form","start":time(0,1),"duration":time(1,2)}],
               "sources":[{"id":"wood"}],
               "events":[{"id":"first","kind":"impact","source":"wood","start":time(0,1),"duration":time(1,4),"causes":[]},
                         {"id":"tail","kind":"resonance","source":"wood","start":time(1,4),"duration":time(1,4),"causes":["first"]}]}
        self.assertEqual(score_clock(score,8,6,"acoustic",budget)["tailSamples"],2)
        score["events"][0]["causes"]=["tail"]
        with self.assertRaises(OwnedFault):
            score_clock(score,8,6,"acoustic",budget)
        native=[[0.0,1.0],[-0.5,0.25]]
        measured=[[0.0,1.0-2**-23],[-0.5,0.25]]
        fingerprint=pcm_digest(2,2,lambda i,c:native[i][c],budget,native=True)
        self.assertEqual(fingerprint,pcm_digest(2,2,lambda i,c:measured[i][c],budget,native=False))
        self.assertNotEqual(fingerprint,pcm_digest(2,2,lambda i,c:measured[i][1-c],budget,native=False))
