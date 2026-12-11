"""Authenticated, unresampled original image windows for native observation and acquisition.

The dimension probe is itself authenticated against the complete original byte
digest. Each subsequently selected window uses the same pinned resource and
checks the observed extent and digest. Only bounded native windows, not the
original compressed byte vector or decoded canvas, enter the portable program.
"""
from .contracts import OwnedFault
from .resolver_native import const, var, record, array, get, at, bind, call, compare, branch, require, function
from .production_native import integer, scoped_request, bounded_image_codec
from .construction_native import and_


def image_window_functions(plan):
    channels, height, width = plan["source_extent"]
    maximum = plan["maximum_source_pixels"]
    if (channels not in (3, 4) or any(type(n) is not int or n <= 0 for n in (height, width, maximum))
            or maximum < height * width):
        raise OwnedFault("invalid_observation_profile", "Actual bounded image source and window extent required")
    handle = var("handle")
    def query(operation, **fields):
        return {"op": "native.query", "request": scoped_request(handle, operation=const(operation),
            id=get(handle, "/object"), **fields)}
    def project(info, origin, extent):
        return query("conditionImage", codec=bounded_image_codec(get(info, "/mime")),
            mode=const("native-source-window"), origin=origin, conditioningExtent=const(extent),
            conditioningChannels=const(channels), maximumPixels=const(maximum),
            maximumSourceBytes=const(plan["maximum_source_bytes"]), window=const(None))
    info = var("info")
    mime = get(info, "/mime")
    header_codec = branch(compare("eq", mime, const("image/png")), const("png"), const("jpeg"))
    header_probe = query("conditionImage", codec=header_codec, mode=const("native-source-extent"),
        conditioningExtent=const([1, 1]), conditioningChannels=const(channels), maximumPixels=const(maximum),
        maximumSourceBytes=const(plan["maximum_source_bytes"]), window=const(None))
    probe = var("probe")
    native = get(probe, "/native")
    description = var("description")
    shape = get(description, "/pixels/shape")
    source_h, source_w = at(shape, const(2)), at(shape, const(3))
    def ceildiv(n, d):
        return integer("div", integer("add", n, const(d-1)), const(d))
    columns, rows = ceildiv(source_w, width), ceildiv(source_h, height)
    ordinal = var("ordinal")
    x = integer("mul", integer("rem", ordinal, columns), const(width))
    y = integer("mul", integer("div", ordinal, columns), const(height))
    tile = var("tile")
    valid = get(tile, "/native/conditioning/validExtent")
    # Derive edge validity independently from the authenticated source extent.
    # A returned conditioning window cannot enlarge the observed region.
    def clipped(size, start, capacity):
        remaining = integer("sub", size, start)
        return branch(compare("lt", remaining, const(capacity)), remaining, const(capacity))
    expected_valid = array(clipped(source_w, x, width), clipped(source_h, y, height))
    return {
        "image.describe": function(["handle"], bind([
            ("info", get(query("resourceInfo"), "/info")),
            # PNG and JPEG can authenticate their oriented dimensions from
            # validated headers without an extra full entropy decode. Their
            # actual selected pixels are still validated by image.window.
            ("probe", branch(compare("eq", mime, const("image/png")), header_probe,
                branch(compare("eq", mime, const("image/jpeg")), header_probe,
                    project(info, const([0, 0]), [1, 1])))),
        ], require(and_(compare("eq", get(probe, "/sourceSha256"), get(info, "/sha256")),
            compare("gt", get(native, "/width"), const(0)), compare("gt", get(native, "/height"), const(0))),
            record(metadata=info, sourceSha256=get(probe, "/sourceSha256"), native=native,
                pixels=record(shape=array(const(1), const(channels), get(native, "/height"), get(native, "/width")),
                    dtype=const("f32"))), "authenticated-original-image-extent"))),
        "image.window": function(["handle", "description", "ordinal"], bind([
            ("ordinal", require(and_(compare("ge", ordinal, const(0)),
                compare("lt", ordinal, integer("mul", columns, rows))), ordinal, "actual-image-window-ordinal")),
            ("origin", array(x, y)),
            ("tile", project(get(description, "/metadata"), var("origin"), [width, height])),
        ], require(and_(compare("eq", get(tile, "/sourceSha256"), get(description, "/sourceSha256")),
            compare("eq", get(tile, "/native/width"), source_w), compare("eq", get(tile, "/native/height"), source_h),
            compare("eq", get(tile, "/native/conditioning/origin"), var("origin")),
            compare("eq", valid, expected_valid),
            compare("eq", get(tile, "/pixels/shape"), const([1, channels, height, width]))),
            record(tensor=merge_dtype(get(tile, "/pixels")), selection=record(
                start=array(const(0), y, x), validExtent=array(const(channels), at(valid, const(1)), at(valid, const(0))),
                viewExtent=const([channels, height, width]), sourceShape=shape, paddingIsObserved=const(False),
                coordinateSystem=const("original-source-index")),
                sourceSha256=get(tile, "/sourceSha256"), native=get(tile, "/native")),
            "authenticated-original-image-window")))
    }


def merge_dtype(tensor):
    # The native image query returns signed-unit f32 samples in NCHW order.
    return record(shape=get(tensor, "/shape"), values=get(tensor, "/values"), dtype=const("f32"))
