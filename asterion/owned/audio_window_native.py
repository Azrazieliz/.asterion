"""Native acquisition of actual bounded PCM windows over the original resource.

The complete original and decoded audio clock are authenticated without retaining
the full compressed bytes or full PCM tensor. Windows preserve the source clock,
channel order and actual samples; unobserved padding is explicitly excluded.
"""
from .contracts import OwnedFault
from .resolver_native import const, var, record, array, get, at, bind, call, compare, require, function
from .production_native import integer, scoped_request
from .construction_native import and_


def audio_window_functions(plan):
    channels, frames = plan["source_extent"]
    limits = plan["audio_source_limits"]
    if (any(type(n) is not int or n <= 0 for n in (channels, frames))
            or any(type(limits.get(key)) is not int or limits[key] <= 0 for key in ("maximumFrames","maximumChannels","maximumPacketFrames"))
            or channels > limits["maximumChannels"] or frames > limits["maximumFrames"]):
        raise OwnedFault("invalid_observation_profile", "Actual bounded audio profile and source-window extent required")
    handle = var("handle")
    def query(operation, **fields):
        return {"op":"native.query","request":scoped_request(handle, operation=const(operation), id=get(handle,"/object"), **fields)}
    def project(mode, track, **fields):
        return query("conditionAudio",mode=const(mode),track=track,maximumSourceBytes=const(plan["maximum_source_bytes"]),
            **{name:const(value) for name,value in limits.items()},**fields)
    info, probe = var("info"), var("probe")
    desc, ordinal = var("description"), var("ordinal")
    shape = get(desc,"/audio/shape")
    def ceildiv(n,d):
        return integer("div",integer("add",n,const(d-1)),const(d))
    channel_windows = ceildiv(at(shape,const(1)),channels)
    frame_windows = ceildiv(at(shape,const(2)),frames)
    origin = array(integer("mul",integer("div",ordinal,frame_windows),const(channels)),
                   integer("mul",integer("rem",ordinal,frame_windows),const(frames)))
    tile = var("tile")
    native = get(tile,"/native")
    valid = get(native,"/conditioning/validExtent")
    return {
        "audio.describe":function(["handle","track"],bind([
            ("info",get(query("resourceInfo"),"/info")),("probe",project("describe",var("track"))),
        ],require(and_(compare("eq",get(probe,"/sourceSha256"),get(info,"/sha256")),
            compare("gt",get(probe,"/sampleRate"),const(0)),
            compare("gt",at(get(probe,"/audio/shape"),const(1)),const(0)),
            compare("gt",at(get(probe,"/audio/shape"),const(2)),const(0))),
            record(metadata=info,sourceSha256=get(probe,"/sourceSha256"),native=get(probe,"/native"),
                audio=get(probe,"/audio"),sampleRate=get(probe,"/sampleRate")),"authenticated-original-audio-clock"))),
        "audio.window":function(["handle","description","ordinal"],bind([
            ("ordinal",require(and_(compare("ge",ordinal,const(0)),compare("lt",ordinal,integer("mul",channel_windows,frame_windows))),
                ordinal,"actual-audio-window-ordinal")),
            ("origin",origin),("tile",project("window",get(desc,"/native/track"),origin=var("origin"),conditioningExtent=const([channels,frames]))),
        ],require(and_(compare("eq",get(tile,"/sourceSha256"),get(desc,"/sourceSha256")),
            compare("eq",get(tile,"/sampleRate"),get(desc,"/sampleRate")),
            compare("eq",get(native,"/sourceShape"),shape),
            compare("eq",get(native,"/packetClockDigest"),get(desc,"/native/packetClockDigest")),
            compare("eq",get(native,"/conditioning/origin"),var("origin")),
            compare("eq",get(tile,"/audio/shape"),const([1,channels,frames]))),
            record(tensor=record(shape=get(tile,"/audio/shape"),values=get(tile,"/audio/values"),dtype=const("f32")),
                selection=record(start=var("origin"),validExtent=valid,viewExtent=const([channels,frames]),sourceShape=shape,
                    paddingIsObserved=const(False),coordinateSystem=const("original-decoded-sample-index")),
                sourceSha256=get(tile,"/sourceSha256"),native=native),"authenticated-original-audio-window"))),
    }
