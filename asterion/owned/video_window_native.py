"""Authenticated original video description and selected native windows.

No observation/preparation program materializes the complete original bytes
or complete decoded video tensor. The native source query preserves actual
presentation frames, rational clock, source hash and explicit padding.
"""
from .contracts import OwnedFault
from .resolver_native import const, var, record, array, get, at, bind, call, compare, branch, require, function
from .production_native import integer, scoped_request, length
from .construction_native import and_


def video_window_functions(plan):
    extent = plan["source_extent"]
    limits = plan["video_source_limits"]
    names = ("maximumFrames", "maximumPixels", "maximumFramePixels", "maximumMetadataBytes", "maximumEncodedFrameBytes")
    if (len(extent) != 4 or any(type(n) is not int or n <= 0 for n in extent)
            or extent[0] != 4 or any(type(limits.get(name)) is not int or limits[name] <= 0 for name in names)
            or extent[1] > limits["maximumFrames"] or extent[2]*extent[3] > limits["maximumFramePixels"]):
        raise OwnedFault("invalid_observation_profile", "Actual bounded video profile and RGBA/frame/spatial window extent required")
    handle = var("handle")
    def query(operation, **fields):
        return {"op":"native.query","request":scoped_request(handle, operation=const(operation), id=get(handle,"/object"), **fields)}
    def project(mode, track, schedule, **fields):
        return query("conditionVideo", mode=const(mode), track=track, schedule=schedule,
            maximumSourceBytes=const(plan["maximum_source_bytes"]), **{name:const(limits[name]) for name in names}, **fields)
    def product(values):
        result = const(1)
        for value in values: result = integer("mul",result,value)
        return result
    info, probe = var("info"), var("probe")
    desc, ordinal = var("description"), var("ordinal")
    shape = get(desc,"/frames/shape")
    axes = [at(shape,const(i+1)) for i in range(4)]
    counts = [integer("div",integer("add",axis,const(size-1)),const(size)) for axis,size in zip(axes,extent)]
    origin = array(*(integer("mul",integer("rem",integer("div",ordinal,product(counts[i+1:])),counts[i]),const(extent[i])) for i in range(4)))
    tile = var("tile")
    native = get(tile,"/native")
    valid = get(native,"/conditioning/validExtent")
    expected = []
    for axis, capacity in enumerate(extent):
        remaining = integer("sub", axes[axis], at(var("origin"), const(axis)))
        expected.append(branch(compare("lt", remaining, const(capacity)), remaining, const(capacity)))
    return {
        "video.describe":function(["handle","track","schedule"],bind([
            ("info",get(query("resourceInfo"),"/info")),("probe",project("describe",var("track"),var("schedule"))),
        ],require(and_(compare("eq",get(probe,"/sourceSha256"),get(info,"/sha256")),
            compare("eq",get(probe,"/frames/shape"),get(probe,"/native/sourceShape")),
            compare("eq",length(get(probe,"/frames/shape")),const(5)),
            compare("eq",length(get(probe,"/positions")),at(get(probe,"/frames/shape"),const(2))),
            compare("eq",length(get(probe,"/durations")),at(get(probe,"/frames/shape"),const(2)))),
            record(metadata=info,sourceSha256=get(probe,"/sourceSha256"),native=get(probe,"/native"),
                frames=get(probe,"/frames"),positions=get(probe,"/positions"),durations=get(probe,"/durations")),
            "authenticated-original-video-clock"))),
        "video.window":function(["handle","description","ordinal"],bind([
            ("ordinal",require(and_(compare("ge",ordinal,const(0)),compare("lt",ordinal,product(counts))),
                ordinal,"actual-video-window-ordinal")),
            ("origin",origin),("tile",project("window",get(desc,"/native/source/track",None),
                get(desc,"/native/source/schedule",None),origin=var("origin"),conditioningExtent=const(list(extent)))),
        ],require(and_(compare("eq",get(tile,"/sourceSha256"),get(desc,"/sourceSha256")),
            compare("eq",get(native,"/sourceShape"),shape),
            compare("eq",get(native,"/frameClockDigest"),get(desc,"/native/frameClockDigest")),
            compare("eq",get(native,"/source"),get(desc,"/native/source")),
            compare("eq",get(native,"/conditioning/origin"),var("origin")),
            compare("eq",valid,array(*expected)),
            compare("eq",get(tile,"/frames/shape"),const([1,*extent]))),
            record(tensor=get(tile,"/frames"),selection=record(start=var("origin"),
                validExtent=get(native,"/conditioning/validExtent"),viewExtent=const(list(extent)),sourceShape=shape,
                paddingIsObserved=const(False),coordinateSystem=const("original-presented-frame-rgba-index")),
                sourceSha256=get(tile,"/sourceSha256"),native=native),"authenticated-original-video-window"))),
    }
