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
