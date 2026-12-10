"""Future independent D24 paint-observer proof and rejection fixtures."""
from copy import deepcopy
from hashlib import sha256
import base64
import struct
import unittest
import zlib

from asterion.owned.contracts import Budget, OwnedFault
from asterion.owned.wp04_d24_registered_paint import d24_registered_paint_reference, observe_d24_registered_paint


class D24RegisteredPaintReader(unittest.TestCase):
    def setUp(self):
        def chunk(name,body):
            return struct.pack(">I",len(body))+name+body+struct.pack(">I",zlib.crc32(name+body))
        self.held_colors=[(23,121,88,255),(59,176,112,255)]
        png=(b"\x89PNG\r\n\x1a\n"+chunk(b"IHDR",struct.pack(">IIBBBBB",2,1,8,6,0,0,0))+
             chunk(b"IDAT",zlib.compress(b"\0"+bytes(v for color in self.held_colors for v in color)))+chunk(b"IEND",b""))
        self.external=sha256(png).hexdigest()
        self.source="a"*64
        self.original=(7,5,49,255)
        probes=[{"frame":16,"point":[0,0],"disposition":"registered","referencePoint":[0,0],
                 "maximumByteDifference":1,"contributors":["first","second"]},
                {"frame":48,"point":[0,0],"disposition":"registered","referencePoint":[1,0],
                 "maximumByteDifference":1,"contributors":["second"]},
                {"frame":48,"point":[1,0],"disposition":"unsupported","referencePoint":None,
                 "maximumByteDifference":0,"contributors":[]},
                {"frame":16,"point":[2,0],"disposition":"protected","referencePoint":None,
                 "maximumByteDifference":0,"contributors":[]}]
        self.truth={"wp04RegisteredPaintAcceptance":{"schema":"asterion.wp04-d24-registered-paint-acceptance/1",
            "heldOutOriginal":{"sha256":self.external,"pngBase64":base64.b64encode(png).decode(),
                               "maximumBytes":1024,"maximumPixels":2},"probes":probes}}
        self.plate={"width":3,"height":1,"rgba":bytes(self.original*3)}
        self.frames=[dict(self.plate) for _ in range(120)]
        def material(views):
            return {"contributingViews":views,"isOriginalObservation":False,"chartId":"atlas"}
        self.first={"pixelIndex":0,"values":[v/127.5-1. for v in self.held_colors[0]],"materials":[material(["first","second"])],
            "evidenceSha256":["b"*64,"c"*64],"inferred":True,"protectedOriginal":False,"isOriginalObservation":False}
        self.second={"pixelIndex":0,"values":[v/127.5-1. for v in self.held_colors[1]],"materials":[material(["second"])],
            "evidenceSha256":["c"*64],"inferred":True,"protectedOriginal":False,"isOriginalObservation":False}
        self.rejected={"pixelIndex":1,"values":[v/127.5-1. for v in self.original],"materials":[],
            "evidenceSha256":[],"inferred":True,"protectedOriginal":False,"isOriginalObservation":False}
        self.protected={"pixelIndex":2,"values":[v/127.5-1. for v in self.original],"materials":[],
            "evidenceSha256":[],"inferred":False,"protectedOriginal":True,"isOriginalObservation":False}
        self.frames[16]["rgba"]=bytes(self.held_colors[0]+self.original*2)
        self.frames[48]["rgba"]=bytes(self.held_colors[1]+self.original*2)
        provenance=[{"frame":i,"schema":"asterion.native-artwork-frame-provenance/1",
                      "completionIsCanonicalObservation":False,"registeredPaintProbes":[]} for i in range(120)]
        provenance[16]["registeredPaintProbes"]=[self.first,self.protected]
        provenance[48]["registeredPaintProbes"]=[self.second,self.rejected]
        self.native={"steps":{"animate":{"result":{"windows":[{"firstFrame":0,"frameCount":120,
            "artworkFrameProvenance":provenance}]}}}}
        self.ugoira=deepcopy(self.frames)
        self.budget=Budget(1<<20,1<<20,1<<20)

    def verify(self):
        reference=d24_registered_paint_reference(self.truth)
        return observe_d24_registered_paint(self.native,self.frames,self.ugoira,self.plate,bytearray([1,1,0]),
            "/windows",reference,self.budget,source_sha256=self.source)

    def test_exact_independent_color_provenance_membership_and_protected_negatives(self):
        report=self.verify()
        assert report["independentOriginalSha256"]==self.external
        assert report["provenanceIsCanonical"] is False
        assert [row["status"] for row in report["observed"]]==["registered","registered","unsupported","protected"]
        assert report["observed"][0]["maximumIndependentByteDifference"]==0
        assert report["observed"][0]["actualViews"]==["first","second"]
        assert self.budget.reservations==0

    def test_truth_alias_false_pixel_and_actual_codec_disagreement_are_rejected(self):
        self.first["evidenceSha256"]=[self.external]
        with self.assertRaises(OwnedFault):
            self.verify()
        self.first["evidenceSha256"]=["b"*64,"c"*64]
        self.first["values"][0]=0.95
        with self.assertRaises(OwnedFault):
            self.verify()
        self.first["values"][0]=self.held_colors[0][0]/127.5-1.
        self.ugoira[16]["rgba"]=self.plate["rgba"]
        with self.assertRaises(OwnedFault):
            self.verify()
        assert self.budget.reservations==0
