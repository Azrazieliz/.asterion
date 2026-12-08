"""Future fixtures for the actual portable E04 inverse-source raster path."""
import unittest

from asterion.knowledge_providers import Call, I, Program, R
from asterion.knowledge_style import style_math
from asterion.owned.artwork_motion_native import _appearance_functions, _raster_functions
from test_knowledge_portable import PortableKnowledgeTests


class PlanarOcclusionFootprint(unittest.TestCase):
    _seed=PortableKnowledgeTests._seed
    _public=PortableKnowledgeTests._public
    setUp=PortableKnowledgeTests.setUp
    invoke=PortableKnowledgeTests.invoke
    write_fixture=PortableKnowledgeTests.write_fixture

    def test_original_footprint_has_its_own_occlusion_authority(self):
        functions=style_math()
        define=lambda name, args, body: functions.update({"artwork."+name:{"parameters":args,"body":body}})
        call=lambda name,*args:Call("artwork."+name,*args)
        _appearance_functions(functions,define,call)
        _raster_functions(functions,define,call,{"extent":[1,3,4],"artwork_profile":{"channels":4}},{"minimumArea":0.01})
        unused={"cells","render-frame","render-window","render-terminal","render"}
        functions={name:fn for name,fn in functions.items() if not any(name=="artwork."+key for key in unused)}
        program=Program(R(sample=call("sample-pixel",I("/cells"),I("/originalCells"),I("/source"),I("/completion"),
            I("/sampleIndex"),I("/pixel"))),functions)
        def cell(region,layer,points,original=None):
            return {"region":region,"role":region,"layer":layer,"points":points,"original":points if original is None else original,
                    "flow":[0.,0.],"pigment":[],"opacity":1.}
        ribbon=cell("ribbon",0,[[0.,0.],[3.,0.],[0.,2.]])
        hair=cell("hair",1,[[0.75,-0.25],[1.5,-0.25],[0.75,1.]])
        moving=cell("ribbon",0,[[0.,0.],[3.,0.],[0.,2.]],[[0.5,0.],[3.,0.],[0.,2.]])
        def channels(row):
            return [c for plane in zip(*row,strict=True) for c in plane]
        background=[1.,-1.,-1.,1.]
        occluder=[-1.,1.,-1.,1.]
        recovered=[-1.,-1.,1.,1.]
        raster=[background,occluder]+[background]*10
        request={"cells":[moving],"originalCells":[ribbon,hair],
                 "source":{"pixels":{"shape":[1,4,3,4],"values":channels(raster)},"locality":{"editable":[True]*12}},
                 "completion":{"shape":[1,4,1,3,4],"values":channels([recovered]*12)},"sampleIndex":0,"pixel":0}
        def inspect():
            return self.invoke(program,request,["sample"])["sample"]
        actual=inspect()
        assert actual["sourceCoordinate"]==[0.5,0.]
        assert actual["values"]==recovered
        assert actual["inferred"] and actual["inferredReason"]=="occlusion-crosses-source-filter-footprint"

        request["source"]["locality"]["editable"][0]=False
        protected=inspect()
        assert protected["values"]==background
        assert protected["protectedConflict"] and not protected["inferred"]

        request["source"]["locality"]["editable"][0]=True
        request["originalCells"]=[ribbon]
        # The hidden RGB of a genuinely transparent same-region sample may
        # not turn into a green fringe in the inverse sample.
        raster[1]=[-1.,1.,-1.,-1.]
        request["source"]["pixels"]["values"]=channels(raster)
        request["completion"]["values"]=channels([[1.,-1.,-1.,-1.]]*12)
        observed=inspect()
        assert observed["inferredReason"]=="underlying-layer-not-observed"
        assert observed["values"][0]>0.99 and observed["values"][1]<-0.99
