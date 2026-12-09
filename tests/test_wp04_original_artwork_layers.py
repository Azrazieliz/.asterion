"""Future real original pixel → editable E04 layout and live-role binding fixtures."""
from hashlib import sha256
from pathlib import Path
import struct
from tempfile import TemporaryDirectory
import unittest
import zlib

from asterion.knowledge_providers import Call, I, Program, R
from asterion.knowledge_style import style_math
from asterion.owned.animation_original_layers import observed_artwork_layouts, observed_layer_functions
from asterion.owned.contracts import Budget, OwnedFault
from test_knowledge_portable import PortableKnowledgeTests


class OriginalArtworkLayers(unittest.TestCase):
    _seed=PortableKnowledgeTests._seed
    _public=PortableKnowledgeTests._public
    setUp=PortableKnowledgeTests.setUp
    invoke=PortableKnowledgeTests.invoke
    write_fixture=PortableKnowledgeTests.write_fixture

    def test_disjoint_original_alpha_drives_editable_geometry_and_actual_motion_roles(self):
        def png(rows):
            def chunk(name,body):
                return struct.pack(">I",len(body))+name+body+struct.pack(">I",zlib.crc32(name+body))
            lines=b"".join(b"\0"+bytes(v for color in row for v in color) for row in rows)
            return (b"\x89PNG\r\n\x1a\n"+chunk(b"IHDR",struct.pack(">IIBBBBB",len(rows[0]),len(rows),8,6,0,0,0))+
                    chunk(b"IDAT",zlib.compress(lines))+chunk(b"IEND",b""))
        w,h=8,5
        active=[[(30+17*x,90+9*y,150-x,255) for x in range(w)] for y in range(h)]
        values={}
        prepared={}
        revision="actual-owner-revision"
        scope={"schema":"asterion.native-registered-original-layer-acquisition/1","revision":revision,
            "evidence":["layout","composite","hair-view","ribbon-view","markers"],
            "layouts":["layout"],"maximumOriginalBytes":4096,"maximumPixels":w*h}
        limits={"regions":4,"points":96,"triangles":128,"total_points":192,"label_bytes":128}
        def feature(id,x,y):
            samples=[active[j][i][c]/127.5-1. for c in range(3) for j in range(y-1,y+2) for i in range(x-1,x+2)]
            return {"role":id,"feature":id,"firstFramePixel":[x,y],"patchRadius":1,"maximumStepPixels":3,
                "maximumSecondDifferencePixels":2,"minimumMeanSquaredContrast":0.001,"maximumMeanSquaredPatchError":0.01,
                "minimumDistinctMatchSeparation":0.01,"minimumAlpha":1.,
                "independentCalibration":{"evidenceRoot":"markers","revision":revision,"mediaSha256":"a"*64,"partition":"protected-independent"},
                "observedOriginalPatch":{"shape":[3,3,3],"samples":samples}}
        with TemporaryDirectory() as root:
            def capture(name,rows):
                contents=png(rows)
                path=Path(root)/(name+".png")
                path.write_bytes(contents)
                digest=sha256(contents).hexdigest()
                values[name]={"root":name,"mime":"image/png","sha256":digest,"bytes":len(contents),
                              "source":{"revision":revision},"path":str(path)}
                return {"evidenceRoot":name,"mediaSha256":digest,"revision":revision}
            def original_json(name,sha,native):
                values[name]={"root":name,"mime":"application/asterion-native+json","sha256":sha,
                              "source":{"revision":revision},"native":native}
            first=[feature("hair-root",1,1),feature("hair-tip",2,3)]
            second=[feature("ribbon-root",5,1),feature("ribbon-tip",6,3)]
            composite=capture("composite",active)
            for name in ("hair","ribbon"):
                prepared[name]=[[active[y][x] if (x<4)==(name=="hair") else (0,0,0,0) for x in range(w)] for y in range(h)]
            hair=capture("hair-view",prepared["hair"])
            ribbon=capture("ribbon-view",prepared["ribbon"])
            original_json("markers","a"*64,{"rasterFeatureCalibration":{"schema":"asterion.native-raster-feature-calibration/1",
                "derivative":"E04","partition":"protected-independent","features":[
                    {k:v for k,v in row.items() if k!="independentCalibration"} for row in first+second]}})
            configuration={"schema":"asterion.native-observed-original-artwork-layers/1","derivative":"E04",
                "partition":"protected-independent","observationKind":"separate-original-rgba-compositing-layers",
                "extent":[w,h],"compositeOriginal":composite,"layers":[
                    {"id":"actual-hair","role":"hair","layer":1,"original":hair,"articulationFeatures":first},
                    {"id":"actual-ribbon","role":"ribbon","layer":2,"original":ribbon,"articulationFeatures":second}]}
            original_json("layout","b"*64,{"originalArtworkLayerLayout":configuration})
            budget=Budget(1<<24,1<<22,1<<20)
            derived=observed_artwork_layouts(scope,values,(2,h,w),4,limits,budget)
            (row,)=derived
            assert row["artworkSha256"]==composite["mediaSha256"]
            planes=row["observedRenderPlanes"]
            assert [plane["sourceSha256"] for plane in planes]==[hair["mediaSha256"],ribbon["mediaSha256"]]
            assert all(plane["borrowVerifiedDisjointComposite"] and "rgbaHex" not in plane for plane in planes)
            hair_region,ribbon_region=row["artwork"]["regions"]
            assert hair_region["points"][hair_region["anchors"][0]]["position"]==[1.,1.]
            assert ribbon_region["points"][ribbon_region["anchors"][0]]["position"]==[5.,1.]
            assert max(point["position"][0] for point in hair_region["points"])==3.5
            assert min(point["position"][0] for point in ribbon_region["points"])==3.5
            assert row["artwork"]["correspondences"]==[]
            funcs={**style_math(),**observed_layer_functions(derived)}
            program=Program(R(result=Call("artwork.observed-original-layout",I("/source"),I("/sources"))),funcs)
            def motion(role):
                return {"observation":{"result":{"fields":[{"id":"offset-"+role,"effect":"displacement","units":"px",
                    "nativeDriver":{"target":role,"frame":"measured-motion","retarget":{"dimension":2,"valueKind":"offset",
                        "scaleBehavior":"invariant","admittedScale":[0.5,3.]}}}]}},
                    "prototypes":[{"driver":"offset-"+role,"record":{"id":"real-motion-prototype","payload":{
                       "role":role,"frame":"measured-motion","units":"px","points":[[0.,0.],[0.,2.]]}}}]}
            request={"source":{"sourceSha256":composite["mediaSha256"]},"sources":[motion("hair"),motion("ribbon")]}
            outcome=self.invoke(program,request,["result"])["result"]
            maps=outcome["correspondences"]
            assert [r["bindings"][0]["region"] for r in maps]==["actual-hair","actual-ribbon"]
            assert maps[0]["bindings"][0]["sourceRecord"]==""
            assert len(maps[0]["bindings"][0]["receiverLengthAnchors"])==2
            request["source"]["sourceSha256"]="c"*64
            assert self.invoke(program,request,["result"])["result"] is None
            request["source"]["sourceSha256"]=composite["mediaSha256"]
            request["sources"][0]["observation"]["result"]["fields"][0]["effect"]="force"
            assert self.invoke(program,request,["result"])["result"] is None

            # Paint an overlapping owner location, leaving its exact color
            # plausible. Cutout support, not RGB coincidence, determines ownership.
            prepared["ribbon"][0][3]=active[0][3]
            configuration["layers"][1]["original"]=capture("ribbon-view",prepared["ribbon"])
            before=budget.reservations
            with self.assertRaises(OwnedFault):
                observed_artwork_layouts(scope,values,(2,h,w),4,limits,budget)
            assert budget.reservations==before

    def test_round_even_layer_acquisition_reopens_every_real_png_and_spends_only_its_grant(self):
        def png(rgba):
            def chunk(name,body):
                return struct.pack(">I",len(body))+name+body+struct.pack(">I",zlib.crc32(name+body))
            return (b"\x89PNG\r\n\x1a\n"+chunk(b"IHDR",struct.pack(">IIBBBBB",1,1,8,6,0,0,0))+
                    chunk(b"IDAT",zlib.compress(b"\0"+bytes(rgba)))+chunk(b"IEND",b""))
        evidence={};revision="real-independent-layer-calibration"
        limits={"regions":4,"points":96,"triangles":128,"total_points":192,"label_bytes":128}
        scope={"schema":"asterion.native-registered-original-layer-acquisition/1","revision":revision,
            "evidence":["layout","composite","first","second"],"layouts":["layout"],"maximumOriginalBytes":4096,
            "maximumPixels":1,"maximumRetainedPlaneBytes":8}
        with TemporaryDirectory() as root:
            def capture(role,values):
                raw=png(values);signature=sha256(raw).hexdigest();path=Path(root)/(role+".png")
                path.write_bytes(raw)
                evidence[role]={"root":role,"sha256":signature,"source":{"revision":revision},"path":str(path),
                    "bytes":len(raw),"mime":"image/png"}
                return {"evidenceRoot":role,"mediaSha256":signature,"revision":revision}
            # For these original alpha bytes, two channels have exact ties
            # 127.5 and 128.5 (not merely near ties in binary floating point).
            # Both independently derived color values must round to 128.
            first=capture("first",(0,1,2,2));second=capture("second",(254,255,0,2))
            observed=capture("composite",(128,128,1,4))
            layout={"schema":"asterion.native-observed-original-artwork-layers/2","derivative":"E04",
                "partition":"protected-independent","observationKind":"separate-original-rgba-compositing-layers",
                "blend":"rgba8-srgb-straight-over-round-even","extent":[1,1],"compositeOriginal":observed,"layers":[
                    {"id":"top","role":"top","layer":2,"original":second,"articulationFeatures":[]},
                    {"id":"under","role":"under","layer":1,"original":first,"articulationFeatures":[]}]}
            evidence["layout"]={"root":"layout","sha256":"a"*64,"source":{"revision":revision},
                "mime":"application/asterion-native+json","native":{"originalArtworkLayerLayout":layout}}
            budget=Budget(1<<24,1<<22,1<<20)
            (row,)=observed_artwork_layouts(scope,evidence,(1,1,1),4,limits,budget)
            assert [r["rgbaHex"] for r in row["observedRenderPlanes"]]==["00010202","feff0002"]
            assert [r["sourceSha256"] for r in row["observedRenderPlanes"]]==[first["mediaSha256"],second["mediaSha256"]]
            before=budget.reservations
            layout["compositeOriginal"]=capture("composite",(127,129,1,4))
            with self.assertRaises(OwnedFault):
                observed_artwork_layouts(scope,evidence,(1,1,1),4,limits,budget)
            assert budget.reservations==before
            layout["compositeOriginal"]=capture("composite",(128,128,1,4))
            scope["maximumRetainedPlaneBytes"]=7
            with self.assertRaises(OwnedFault):
                observed_artwork_layouts(scope,evidence,(1,1,1),4,limits,budget)
            assert budget.reservations==before
