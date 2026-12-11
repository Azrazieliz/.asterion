"""Future unit fixtures for the native high-resolution default policy."""
from asterion.owned.visual_tiling_native import preferred_canvas_extent


def limits(pixels, tiles):
    return {"maximumPixels": pixels, "maximumTiles": tiles, "overlapPixels": 32, "cacheBlocks": 4,
            "compressionLevel": 3, "bitDepth": 8, "maximumOverlapRms": 0.02, "maximumOverlapAbsolute": 0.1}


def test_default_is_native_high_resolution_not_the_internal_tile_extent():
    assert preferred_canvas_extent(limits(4096**2, 128), (256, 512), 8) == (1024, 2048)


def test_declared_tile_and_pixel_capacity_bound_the_preferred_canvas():
    assert preferred_canvas_extent(limits(4096**2, 16), (256, 512), 8) == (928, 1856)
    assert preferred_canvas_extent(limits(128**2, 16), (256, 512), 8) == (90, 180)


def test_large_admitted_native_default_is_not_reduced_to_2048():
    assert preferred_canvas_extent(limits(4096**2, 128), (3072, 3072), 8) == (3072, 3072)
