"""Future independent raster checks for ordinary D24 temporal evidence."""
import unittest

from asterion.owned.contracts import Budget, OwnedFault
from asterion.owned.wp04_d24_temporal_witness import projector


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
