"""Future independent raster checks for ordinary D24 temporal evidence."""
import unittest

from asterion.owned.contracts import Budget, OwnedFault
from asterion.owned.wp04_d24_temporal_witness import compare_reappearing_paint, paint_projector, projector


class D24MotionMarkerTest(unittest.TestCase):
    def setUp(self):
        self.reference={"features":[{"role":"hair","nativeRole":"ink-tip",
            "fromFrame":2,"toFrame":3,"originalRegions":[[1,1,14,14],[1,1,14,14]],
            "outputRegions":[[1,1,14,14],[1,1,14,14]],"marker":[25,100,200],
            "maximumChannelError":0,"minimumAlpha":255,"minimumPixels":2,"maximumPixels":4,
            "maximumDisplacementError":1}]}
        self.budget=Budget(1<<24,1<<24,1<<24)
        self.raw=bytearray(1600*2400*4)
        self.actual={"width":1600,"height":2400,"rgba":self.raw}
        self.measure=projector(self.reference,True,self.budget)

    def stamp(self,x,y):
        index=(1600*y+x)*4
        self.raw[index:index+4]=bytes([25,100,200,255])

    def test_off_nominal_actual_marker_pixels_determine_centroid_not_signed_coordinates(self):
        self.stamp(8,5);self.stamp(9,5)
        assert self.measure(2,self.actual)=={"0/0":[17,10,2]}
        assert self.measure(0,self.actual)=={}

    def test_duplicate_visible_blob_cannot_create_a_false_temporal_marker(self):
        self.stamp(3,4);self.stamp(4,4);self.stamp(10,10)
        with self.assertRaisesRegex(OwnedFault,"multiple distinct pigment marks"):
            self.measure(2,self.actual)

    def test_a_clipped_marker_is_not_an_observed_endpoint(self):
        self.stamp(1,5);self.stamp(2,5)
        with self.assertRaisesRegex(OwnedFault,"cropped"):
            self.measure(3,self.actual)

    def test_actual_original_and_both_exports_must_agree_on_visible_ink_not_occluder(self):
        paint={"reappearingPaint":[{"id":"uncovered-ink","hiddenFrame":0,"frame":1,"originalPixel":[0,0],
            "pixelIndex":2,"minimumOriginalColorChange":25,"maximumVisibleRgbaError":1}]}
        source_projection=paint_projector(paint,True,self.budget)
        output_projection=paint_projector(paint,False,self.budget)
        hidden=[255,0,0,255]
        visible=[0,255,0,255]
        self.raw[:4]=bytes(hidden)
        original=[{"wp04ReappearingPaintRgba":source_projection(0,self.actual)}]
        self.raw[:4]=bytes(visible)
        original.append({"wp04ReappearingPaintRgba":source_projection(1,self.actual)})
        self.raw[8:12]=bytes(visible)
        apng=[{},{"wp04ReappearingPaintRgba":output_projection(1,self.actual)}]
        ugoira=[{},{"wp04ReappearingPaintRgba":output_projection(1,self.actual)}]
        evidence=compare_reappearing_paint(paint,original,apng,ugoira,self.budget)
        assert evidence[0]["independentOriginalVisibleRgba"]==visible
        assert evidence[0]["independentActualPlaybackRgba"]==visible
        assert evidence[0]["unseenMaterialRecovered"] is False
        self.raw[8:12]=bytes(hidden)
        wrong=[{},{"wp04ReappearingPaintRgba":output_projection(1,self.actual)}]
        with self.assertRaisesRegex(OwnedFault,"not the occluder"):
            compare_reappearing_paint(paint,original,apng,wrong,self.budget)
        with self.assertRaisesRegex(OwnedFault,"not the occluder"):
            compare_reappearing_paint(paint,original,wrong,wrong,self.budget)
