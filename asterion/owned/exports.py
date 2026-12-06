"""Conventional independent media/asset/document encoders.

These encode actual supplied native state. Encoding success is not a quality or
identity acceptance receipt. Callers must run independent readers in the later
authorized validation phase before accepted publication.
"""
from __future__ import annotations

from fractions import Fraction
from hashlib import sha256
from pathlib import Path
import io
import json
import math
import os
import struct
import tempfile
import wave
import zipfile
import zlib
from xml.sax.saxutils import escape

from .contracts import OwnedFault, canonical


def publish_bytes(path, data, media_type, **metadata):
    path = Path(path)
    path.parent.mkdir(parents=True, exist_ok=True)
    if path.exists():
        raise OwnedFault("output_collision", "Export destination already exists")
    descriptor, temporary = tempfile.mkstemp(prefix=".export-", dir=path.parent)
    try:
        with os.fdopen(descriptor, "wb") as stream:
            stream.write(data)
            stream.flush()
            os.fsync(stream.fileno())
        # Hard-link publication is atomic and refuses overwrite races.
        os.link(temporary, path)
        return {"path": str(path), "sha256": sha256(data).hexdigest(), "bytes": len(data),
                "media_type": media_type, "independent_validation": "pending", **metadata}
    finally:
        if os.path.exists(temporary):
            os.unlink(temporary)


def chunk(kind, payload):
    return struct.pack(">I", len(payload)) + kind + payload + struct.pack(">I", zlib.crc32(kind + payload) & 0xFFFFFFFF)


def rgba_bytes(pixels):
    import numpy as np
    array = np.asarray(pixels)
    if array.ndim != 3 or array.shape[2] not in (3, 4) or array.dtype != np.uint8:
        raise OwnedFault("invalid_image", "Export expects exact H×W RGB/RGBA uint8 pixels")
    if min(array.shape[:2]) <= 0:
        raise OwnedFault("invalid_image", "Image extent is empty")
    return array, b"".join(b"\x00" + row.tobytes() for row in array)


def png_bytes(pixels):
    array, scanlines = rgba_bytes(pixels)
    height, width, channels = array.shape
    header = struct.pack(">IIBBBBB", width, height, 8, 6 if channels == 4 else 2, 0, 0, 0)
    return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", header) + chunk(b"sRGB", b"\x00") + chunk(b"IDAT", zlib.compress(scanlines)) + chunk(b"IEND", b"")


def image(path, pixels, *, format="png"):
    if format.lower() == "png":
        return publish_bytes(path, png_bytes(pixels), "image/png", shape=list(pixels.shape))
    # Pillow is a generic codec, not an intelligence or a mandatory PNG dependency.
    try:
        from PIL import Image
    except ImportError as error:
        raise OwnedFault("unavailable_codec", "Requested image codec requires Pillow") from error
    rgba_bytes(pixels)
    stream = io.BytesIO()
    Image.fromarray(pixels).save(stream, format=format.upper())
    return publish_bytes(path, stream.getvalue(), "image/" + format.lower())


def apng(path, frames, durations, *, loops=0):
    if len(frames) == 0 or len(frames) != len(durations):
        raise OwnedFault("invalid_animation", "Every actual frame needs an exact duration")
    height, width, channels = frames[0].shape
    output = bytearray(b"\x89PNG\r\n\x1a\n")
    output += chunk(b"IHDR", struct.pack(">IIBBBBB", width, height, 8, 6 if channels == 4 else 2, 0, 0, 0))
    output += chunk(b"sRGB", b"\x00")
    output += chunk(b"acTL", struct.pack(">II", len(frames), loops))
    sequence = 0
    total = Fraction(0)
    for i, (frame, duration) in enumerate(zip(frames, durations)):
        array, scanlines = rgba_bytes(frame)
        if array.shape != frames[0].shape:
            raise OwnedFault("invalid_animation", "APNG frames must share the declared canvas")
        duration = Fraction(duration)
        if duration <= 0 or duration.numerator > 65535 or duration.denominator > 65535:
            raise OwnedFault("unsupported_timing", "Frame duration is not exactly representable in APNG")
        total += duration
        output += chunk(b"fcTL", struct.pack(">IIIIIHHBB", sequence, width, height, 0, 0, duration.numerator, duration.denominator, 0, 0))
        sequence += 1
        compressed = zlib.compress(scanlines)
        if i == 0:
            output += chunk(b"IDAT", compressed)
        else:
            output += chunk(b"fdAT", struct.pack(">I", sequence) + compressed)
            sequence += 1
    output += chunk(b"IEND", b"")
    return publish_bytes(path, output, "image/apng", frames=len(frames), duration=[total.numerator, total.denominator])


def ugoira(path, frames, durations):
    if len(frames) == 0 or len(frames) != len(durations):
        raise OwnedFault("invalid_animation", "Frame archive needs ordered durations")
    data = io.BytesIO()
    timing = []
    with zipfile.ZipFile(data, "w", compression=zipfile.ZIP_DEFLATED) as archive:
        for i, (frame, duration) in enumerate(zip(frames, durations)):
            milliseconds = Fraction(duration) * 1000
            if milliseconds.denominator != 1 or milliseconds <= 0:
                raise OwnedFault("unsupported_timing", "Ugoira duration requires exact integer milliseconds")
            filename = f"{i:08d}.png"
            archive.writestr(zipfile.ZipInfo(filename, (1980, 1, 1, 0, 0, 0)), png_bytes(frame))
            timing.append({"file": filename, "delay": milliseconds.numerator})
        archive.writestr(zipfile.ZipInfo("animation.json", (1980, 1, 1, 0, 0, 0)), canonical({"frames": timing, "mime_type": "image/png"}))
    return publish_bytes(path, data.getvalue(), "application/zip", frames=timing)


def video(path, frames, durations, *, codec="libx264", pixel_format="yuv420p", container_format="mp4"):
    try:
        import av
    except ImportError as error:
        raise OwnedFault("unavailable_codec", "Video encoding requires the generic PyAV codec runtime") from error
    if len(frames) == 0 or len(frames) != len(durations):
        raise OwnedFault("invalid_animation", "Video frames/timing differ")
    rational = [Fraction(d) for d in durations]
    ticks = math.lcm(*(d.denominator for d in rational))
    if ticks > 2**31 - 1 or any(d <= 0 for d in rational):
        raise OwnedFault("unsupported_timing", "Exact video clock cannot represent requested schedule")
    data = io.BytesIO()
    if container_format not in ("mp4", "webm", "mov"):
        raise OwnedFault("unsupported_codec", "Video container was not explicitly admitted")
    with av.open(data, mode="w", format=container_format) as container:
        stream = container.add_stream(codec)
        stream.width, stream.height = frames[0].shape[1], frames[0].shape[0]
        stream.pix_fmt, stream.time_base = pixel_format, Fraction(1, ticks)
        timestamp = 0
        sample_durations = {}
        def mux(packet):
            if packet.pts is None or packet.time_base is None:
                raise OwnedFault("invalid_codec_output", "Video encoder omitted exact sample timing")
            time = Fraction(packet.pts) * packet.time_base
            duration = sample_durations.get(time)
            if duration is None or (duration / packet.time_base).denominator != 1:
                raise OwnedFault("invalid_codec_output", "Encoder changed the admitted presentation schedule")
            packet.duration = int(duration / packet.time_base)
            container.mux(packet)
        for pixels, duration in zip(frames, rational):
            frame = av.VideoFrame.from_ndarray(pixels, format="rgba" if pixels.shape[2] == 4 else "rgb24")
            frame.pts, frame.time_base = timestamp, Fraction(1, ticks)
            sample_durations[Fraction(timestamp, ticks)] = duration
            frame.duration = int(duration * ticks)
            timestamp += int(duration * ticks)
            for packet in stream.encode(frame):
                mux(packet)
        for packet in stream.encode():
            mux(packet)
    return publish_bytes(path, data.getvalue(), {"mp4": "video/mp4", "webm": "video/webm", "mov": "video/quicktime"}[container_format], duration=[timestamp, ticks], codec=codec)


def audio(path, samples, sample_rate, *, format="wav", bits=24):
    import numpy as np
    samples = np.asarray(samples)
    if samples.ndim == 1:
        samples = samples[:, None]
    if samples.ndim != 2 or not np.isfinite(samples).all() or sample_rate <= 0 or abs(samples).max(initial=0) > 1:
        raise OwnedFault("invalid_audio", "Audio must be finite frame×channel PCM within the declared ceiling")
    if format != "wav":
        try:
            import soundfile
        except ImportError as error:
            raise OwnedFault("unavailable_codec", "Requested audio codec requires libsndfile") from error
        stream = io.BytesIO()
        soundfile.write(stream, samples, sample_rate, format=format.upper(), subtype="PCM_24" if format == "flac" else None)
        return publish_bytes(path, stream.getvalue(), "audio/" + format, samples=len(samples), sample_rate=sample_rate)
    if bits not in (16, 24, 32):
        raise OwnedFault("unsupported_codec", "WAV PCM depth")
    peak = 2 ** (bits - 1)
    quantized = np.clip(np.rint(samples * peak), -peak, peak - 1).astype("<i4")
    if bits == 24:
        packed = quantized.view(np.uint8).reshape(-1, 4)[:, :3].tobytes()
    else:
        packed = quantized.astype("<i2" if bits == 16 else "<i4").tobytes()
    stream = io.BytesIO()
    with wave.open(stream, "wb") as writer:
        writer.setnchannels(samples.shape[1])
        writer.setsampwidth(bits // 8)
        writer.setframerate(sample_rate)
        writer.writeframes(packed)
    return publish_bytes(path, stream.getvalue(), "audio/wav", samples=len(samples), sample_rate=sample_rate, channels=samples.shape[1])


def stems(directory, components, sample_rate, *, format="wav"):
    if not components:
        raise OwnedFault("invalid_audio", "No component audio was supplied")
    lengths = {len(value) for value in components.values()}
    if len(lengths) != 1:
        raise OwnedFault("invalid_audio", "Stems do not share the exact time origin and length")
    exports = {}
    for index, (identity, samples) in enumerate(sorted(components.items())):
        exports[identity] = audio(Path(directory) / f"stem-{index:04d}.{format}", samples, sample_rate, format=format)
    return exports


def glb(path, asset):
    """Export explicit editable components/materials/UVs/rig/weights to glTF 2."""
    import numpy as np
    binary = bytearray()
    document = {"asset": {"version": "2.0", "generator": "Asterion owned native export"},
                "scene": 0, "scenes": [{"nodes": []}], "nodes": [], "meshes": [], "materials": [],
                "accessors": [], "bufferViews": [], "buffers": []}
    def accessor(values, dtype, kind, component, *, bounds=False):
        array = np.asarray(values, dtype=dtype)
        if array.dtype.kind == "f" and not np.isfinite(array).all():
            raise OwnedFault("invalid_asset", "Nonfinite asset buffer")
        binary.extend(b"\x00" * ((-len(binary)) % 4))
        offset = len(binary)
        raw = array.tobytes()
        binary.extend(raw)
        view = len(document["bufferViews"])
        document["bufferViews"].append({"buffer": 0, "byteOffset": offset, "byteLength": len(raw)})
        record = {"bufferView": view, "componentType": component, "count": len(array), "type": kind}
        if bounds:
            record.update({"min": array.min(axis=0).tolist(), "max": array.max(axis=0).tolist()})
        document["accessors"].append(record)
        return len(document["accessors"]) - 1
    materials = asset.get("materials", [])
    for material in materials:
        item = {"name": material["id"], "pbrMetallicRoughness": {
            "baseColorFactor": material["base_color"], "metallicFactor": material.get("metallic", 0),
            "roughnessFactor": material.get("roughness", 0.5)}}
        if "texture_rgba" in material:
            texture = png_bytes(material["texture_rgba"])
            binary.extend(b"\x00" * ((-len(binary)) % 4))
            view = len(document["bufferViews"])
            document["bufferViews"].append({"buffer": 0, "byteOffset": len(binary), "byteLength": len(texture)})
            binary.extend(texture)
            images = document.setdefault("images", [])
            textures = document.setdefault("textures", [])
            images.append({"bufferView": view, "mimeType": "image/png"})
            textures.append({"source": len(images) - 1})
            item["pbrMetallicRoughness"]["baseColorTexture"] = {"index": len(textures) - 1}
        document["materials"].append(item)
    joints = asset.get("joints", [])
    for joint in joints:
        node = {"name": joint["id"], "translation": joint["translation"], "rotation": joint.get("rotation", [0, 0, 0, 1])}
        if "scale" in joint:
            node["scale"] = joint["scale"]
        document["nodes"].append(node)
    for index, joint in enumerate(joints):
        parent = joint.get("parent")
        if parent is None:
            document["scenes"][0]["nodes"].append(index)
        elif type(parent) is int and 0 <= parent < index:
            document["nodes"][parent].setdefault("children", []).append(index)
        else:
            raise OwnedFault("invalid_asset", "Rig hierarchy must be acyclic and ordered")
    if joints:
        inverse = asset.get("inverse_bind_matrices")
        if inverse is None or len(inverse) != len(joints):
            raise OwnedFault("invalid_asset", "Actual inverse bind matrices are required")
        matrices = np.asarray(inverse, dtype="<f4").reshape(len(joints), 4, 4).transpose(0, 2, 1).reshape(len(joints), 16)
        document["skins"] = [{"joints": list(range(len(joints))), "inverseBindMatrices": accessor(matrices, "<f4", "MAT4", 5126)}]
    for component in asset["components"]:
        vertices = np.asarray(component["vertices"], dtype="<f4")
        triangles = np.asarray(component["triangles"], dtype="<u4")
        if vertices.ndim != 2 or vertices.shape[1] != 3 or not len(vertices) or triangles.ndim != 2 or triangles.shape[1] != 3 or triangles.max(initial=0) >= len(vertices):
            raise OwnedFault("invalid_asset", "Explicit mesh topology is invalid")
        attributes = {"POSITION": accessor(vertices, "<f4", "VEC3", 5126, bounds=True)}
        for key, semantic, kind in (("normals", "NORMAL", "VEC3"), ("uv", "TEXCOORD_0", "VEC2")):
            if key in component:
                if len(component[key]) != len(vertices):
                    raise OwnedFault("invalid_asset", "Vertex attribute extent mismatch")
                attributes[semantic] = accessor(component[key], "<f4", kind, 5126)
        if "weights" in component:
            weights = np.asarray(component["weights"], dtype="<f4")
            indices = np.asarray(component["joint_indices"], dtype="<u2")
            if weights.shape != (len(vertices), 4) or indices.shape != weights.shape or not joints or (weights < 0).any() or not np.allclose(weights.sum(1), 1, atol=1e-6) or indices.max(initial=0) >= len(joints):
                raise OwnedFault("invalid_asset", "Rig weights are not usable")
            attributes["WEIGHTS_0"] = accessor(weights, "<f4", "VEC4", 5126)
            attributes["JOINTS_0"] = accessor(indices, "<u2", "VEC4", 5123)
        primitive = {"attributes": attributes, "indices": accessor(triangles.flatten(), "<u4", "SCALAR", 5125), "mode": 4}
        if "material" in component:
            if not 0 <= component["material"] < len(materials):
                raise OwnedFault("invalid_asset", "Unknown component material")
            primitive["material"] = component["material"]
        document["meshes"].append({"name": component["id"], "primitives": [primitive], "extras": {"semantic_id": component["id"]}})
        node = {"mesh": len(document["meshes"]) - 1, "name": component["id"]}
        if "weights" in component:
            node["skin"] = 0
        document["nodes"].append(node)
        document["scenes"][0]["nodes"].append(len(document["nodes"]) - 1)
    document["buffers"] = [{"byteLength": len(binary)}]
    encoded = canonical(document)
    encoded += b" " * ((-len(encoded)) % 4)
    binary += b"\x00" * ((-len(binary)) % 4)
    total = 12 + 8 + len(encoded) + 8 + len(binary)
    output = struct.pack("<III", 0x46546C67, 2, total) + struct.pack("<II", len(encoded), 0x4E4F534A) + encoded + struct.pack("<II", len(binary), 0x004E4942) + binary
    return publish_bytes(path, output, "model/gltf-binary", components=len(asset["components"]), joints=len(joints))


def text_document(path, paragraphs, *, format="txt", title=""):
    if any(not isinstance(p, str) for p in paragraphs):
        raise OwnedFault("invalid_document", "Document contains non-text paragraphs")
    if format in ("txt", "md"):
        text = "\n\n".join(paragraphs)
        return publish_bytes(path, text.encode("utf-8"), "text/plain" if format == "txt" else "text/markdown")
    if format != "docx":
        raise OwnedFault("unsupported_codec", "Document export profile")
    body = "".join('<w:p><w:r><w:t xml:space="preserve">' + escape(p) + '</w:t></w:r></w:p>' for p in paragraphs)
    document = '<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body>' + body + '<w:sectPr/></w:body></w:document>'
    output = io.BytesIO()
    with zipfile.ZipFile(output, "w", zipfile.ZIP_DEFLATED) as archive:
        archive.writestr(zipfile.ZipInfo("[Content_Types].xml", (1980, 1, 1, 0, 0, 0)), '<?xml version="1.0"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/></Types>')
        archive.writestr(zipfile.ZipInfo("_rels/.rels", (1980, 1, 1, 0, 0, 0)), '<?xml version="1.0"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>')
        archive.writestr(zipfile.ZipInfo("word/document.xml", (1980, 1, 1, 0, 0, 0)), document)
    return publish_bytes(path, output.getvalue(), "application/vnd.openxmlformats-officedocument.wordprocessingml.document")
