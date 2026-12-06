"""Asterion-developed neural architectures using generic PyTorch operations.

No pretrained model, external model registry, or hosted inference is used.
Constructors initialize trainable candidate parameters; they are not acquired
competence. Production must load an owned, acquired bundle through bundle.py.
"""
from __future__ import annotations

import math
import torch
from torch import nn
from torch.nn import functional as F
from .contracts import Architecture, OwnedFault


def positions(length, width, device, dtype, offset=0):
    coordinate = torch.arange(offset, offset + length, device=device, dtype=torch.float32)
    scale = torch.exp(-math.log(10000.0) * torch.arange(0, width, 2, device=device) / width)
    phase = coordinate[:, None] * scale[None, :]
    return torch.stack((torch.sin(phase), torch.cos(phase)), dim=-1).flatten(-2)[:, :width].to(dtype)


class Attention(nn.Module):
    def __init__(self, width, heads, context_width=None):
        super().__init__()
        self.width, self.heads = width, heads
        self.q = nn.Linear(width, width, bias=False)
        self.k = nn.Linear(context_width or width, width, bias=False)
        self.v = nn.Linear(context_width or width, width, bias=False)
        self.out = nn.Linear(width, width, bias=False)

    def forward(self, query, context=None, mask=None, causal=False):
        context = query if context is None else context
        b, n, _ = query.shape
        m = context.shape[1]
        q = self.q(query).reshape(b, n, self.heads, self.width // self.heads).transpose(1, 2)
        k = self.k(context).reshape(b, m, self.heads, self.width // self.heads).transpose(1, 2)
        v = self.v(context).reshape(b, m, self.heads, self.width // self.heads).transpose(1, 2)
        value = F.scaled_dot_product_attention(q, k, v, attn_mask=mask, dropout_p=0.0, is_causal=causal)
        return self.out(value.transpose(1, 2).reshape(b, n, self.width))


class GatedFeedForward(nn.Module):
    def __init__(self, width):
        super().__init__()
        hidden = (int(width * 8 / 3) + 63) // 64 * 64
        self.up = nn.Linear(width, hidden, bias=False)
        self.gate = nn.Linear(width, hidden, bias=False)
        self.down = nn.Linear(hidden, width, bias=False)

    def forward(self, x):
        return self.down(self.up(x) * F.silu(self.gate(x)))


class SequenceBlock(nn.Module):
    def __init__(self, spec):
        super().__init__()
        self.norms = nn.ModuleList(nn.RMSNorm(spec.width, eps=1e-6) for _ in range(3))
        self.self_attention = Attention(spec.width, spec.heads)
        self.native_attention = Attention(spec.width, spec.heads, spec.context_width)
        self.ff = GatedFeedForward(spec.width)

    def forward(self, x, native, native_mask=None, causal=True, self_mask=None):
        x = x + self.self_attention(self.norms[0](x), causal=causal, mask=self_mask)
        x = x + self.native_attention(self.norms[1](x), native, mask=native_mask)
        return x + self.ff(self.norms[2](x))


class NativeSequence(nn.Module):
    """Domain-owned variable-length sequence generator with exact native retrieval.

    The caller retains full documents/events and supplies the selected native
    memory. This representation never replaces native source authority.
    """
    def __init__(self, spec):
        super().__init__()
        self.spec = spec
        self.tokens = nn.Embedding(spec.vocabulary, spec.width)
        self.blocks = nn.ModuleList(SequenceBlock(spec) for _ in range(spec.depth))
        self.norm = nn.RMSNorm(spec.width, eps=1e-6)
        self.logits = nn.Linear(spec.width, spec.vocabulary, bias=False)
        self.state_projection = nn.Linear(spec.width, spec.context_width, bias=False)

    def hidden(self, tokens, native, *, offset=0, causal=True, native_mask=None):
        x = self.tokens(tokens)
        x = x + positions(x.shape[1], x.shape[-1], x.device, x.dtype, offset)[None]
        for block in self.blocks:
            x = block(x, native, native_mask, causal, None if causal else (tokens != 0)[:, None, None, :])
        return self.norm(x)

    def forward(self, tokens, native, *, offset=0, native_mask=None):
        return self.logits(self.hidden(tokens, native, offset=offset, native_mask=native_mask))


class IntentEncoder(nn.Module):
    """Owned user-intent encoder; it is not an inter-file communication channel."""
    def __init__(self, spec):
        super().__init__()
        self.tokens = nn.Embedding(spec.vocabulary, spec.context_width)
        heads = math.gcd(spec.context_width, 8)
        self.attention = nn.ModuleList(Attention(spec.context_width, heads) for _ in range(4))
        self.norms = nn.ModuleList(nn.RMSNorm(spec.context_width, eps=1e-6) for _ in range(4))
        self.ff = nn.ModuleList(GatedFeedForward(spec.context_width) for _ in range(4))

    def forward(self, tokens):
        x = self.tokens(tokens)
        x = x + positions(x.shape[1], x.shape[-1], x.device, x.dtype)[None]
        valid = tokens != 0
        for attention, norm, ff in zip(self.attention, self.norms, self.ff):
            x = x + attention(norm(x), mask=valid[:, None, None, :])
            x = x + ff(norm(x))
        return x * valid[..., None]


class ResidualConv(nn.Module):
    def __init__(self, dimensions, channels):
        super().__init__()
        conv = (nn.Conv1d, nn.Conv2d, nn.Conv3d)[dimensions - 1]
        groups = math.gcd(channels, 32)
        self.norm1, self.norm2 = nn.GroupNorm(groups, channels), nn.GroupNorm(groups, channels)
        self.first = conv(channels, channels, 3, padding=1)
        self.second = conv(channels, channels, 3, padding=1)

    def forward(self, x):
        return x + self.second(F.silu(self.norm2(self.first(F.silu(self.norm1(x))))))


class MediaCodec(nn.Module):
    """Independently owned differentiable media codec for one domain/medium."""
    def __init__(self, dimensions, channels, widths, latent_channels):
        super().__init__()
        self.dimensions = dimensions
        conv = (nn.Conv1d, nn.Conv2d, nn.Conv3d)[dimensions - 1]
        deconv = (nn.ConvTranspose1d, nn.ConvTranspose2d, nn.ConvTranspose3d)[dimensions - 1]
        encoder, decoder = [], []
        incoming = channels
        for width in widths:
            encoder += [conv(incoming, width, 4, stride=2, padding=1), ResidualConv(dimensions, width)]
            incoming = width
        encoder.append(conv(incoming, latent_channels, 1))
        decoder.append(conv(latent_channels, incoming, 1))
        for width in reversed(widths[:-1]):
            decoder += [ResidualConv(dimensions, incoming), deconv(incoming, width, 4, stride=2, padding=1)]
            incoming = width
        decoder += [ResidualConv(dimensions, incoming), deconv(incoming, channels, 4, stride=2, padding=1)]
        self.encoder, self.decoder = nn.Sequential(*encoder), nn.Sequential(*decoder)
        self.factor = 2 ** len(widths)

    def encode(self, media):
        padding = []
        for size in reversed(media.shape[2:]):
            padding += [0, (-size) % self.factor]
        return self.encoder(F.pad(media, padding))

    def decode(self, latent, extent=None):
        output = self.decoder(latent)
        if extent is not None:
            output = output[(slice(None), slice(None), *(slice(0, n) for n in extent))]
        return output

    def forward(self, media):
        return self.decode(self.encode(media), media.shape[2:])


class GlobalLocalBlock(nn.Module):
    """Local media attention plus full-context pooled global communication."""
    def __init__(self, spec):
        super().__init__()
        self.window, self.slots = spec.window, spec.memory_slots
        self.norms = nn.ModuleList(nn.RMSNorm(spec.width, eps=1e-6) for _ in range(4))
        self.local = Attention(spec.width, spec.heads)
        self.global_attention = Attention(spec.width, spec.heads)
        self.native = Attention(spec.width, spec.heads, spec.context_width)
        self.ff = GatedFeedForward(spec.width)
        self.modulation = nn.Linear(spec.width, spec.width * 4)

    def forward(self, x, time, context, context_mask=None):
        b, n, d = x.shape
        modulation = self.modulation(F.silu(time)).chunk(4, -1)
        local = self.norms[0](x) * (1 + modulation[0][:, None]) + modulation[1][:, None]
        padding = (-n) % self.window
        local = F.pad(local, (0, 0, 0, padding))
        # Padded keys are masked explicitly; they cannot influence real tokens.
        valid = torch.arange(n + padding, device=x.device) < n
        valid = valid.reshape(-1, self.window).repeat(b, 1)[:, None, None, :]
        local = self.local(local.reshape(-1, self.window, d), mask=valid)
        x = x + local.reshape(b, n + padding, d)[:, :n]
        summary = F.adaptive_avg_pool1d(self.norms[1](x).transpose(1, 2), min(n, self.slots)).transpose(1, 2)
        x = x + self.global_attention(self.norms[1](x), summary)
        x = x + self.native(self.norms[2](x), context, context_mask)
        return x + self.ff(self.norms[3](x) * (1 + modulation[2][:, None]) + modulation[3][:, None])


class MediaFlow(nn.Module):
    """Global/fine native media generation; flow matching is trained in latent state."""
    def __init__(self, spec, *, dimensions=None, channels=None):
        super().__init__()
        self.spec, self.dimensions = spec, dimensions or spec.dimensions
        self.channels = channels or spec.input_channels
        conv = (nn.Conv1d, nn.Conv2d, nn.Conv3d)[self.dimensions - 1]
        self.codec = MediaCodec(self.dimensions, self.channels, spec.codec_widths, spec.latent_channels)
        self.input = conv(spec.latent_channels, spec.width, 3, padding=1)
        self.source = conv(spec.latent_channels, spec.width, 1)
        self.time = nn.Sequential(nn.Linear(spec.width, spec.width * 4), nn.SiLU(), nn.Linear(spec.width * 4, spec.width))
        self.blocks = nn.ModuleList(GlobalLocalBlock(spec) for _ in range(spec.depth))
        self.output_norm = nn.RMSNorm(spec.width, eps=1e-6)
        self.output = conv(spec.width, spec.latent_channels, 3, padding=1)

    def forward(self, state, time, native, *, source=None, native_mask=None):
        x = self.input(state)
        if source is not None:
            if source.shape != state.shape:
                raise OwnedFault("invalid_input", "Source and flow state dimensions differ")
            x = x + self.source(source)
        shape = x.shape
        x = x.flatten(2).transpose(1, 2)
        # Axis-specific encodings preserve temporal/spatial order and aspect.
        encoding = torch.zeros_like(x[0])
        grid = torch.meshgrid(*(torch.arange(s, device=x.device) for s in shape[2:]), indexing="ij")
        for axis, coordinate in enumerate(grid):
            basis = positions(shape[axis + 2], shape[1], x.device, x.dtype)
            encoding = encoding + basis[coordinate.flatten()] / math.sqrt(self.dimensions)
        x = x + encoding[None]
        frequencies = torch.exp(-math.log(10000.0) * torch.arange(0, self.spec.width, 2, device=x.device) / self.spec.width)
        phase = time[:, None] * frequencies[None] * 1000.0
        time_features = self.time(torch.stack((torch.sin(phase), torch.cos(phase)), -1).flatten(-2).to(x.dtype))
        for block in self.blocks:
            x = block(x, time_features, native, native_mask)
        x = self.output_norm(x).transpose(1, 2).reshape(shape)
        return self.output(x)


class SoundModel(nn.Module):
    def __init__(self, spec):
        super().__init__()
        self.spec = spec
        self.structure = NativeSequence(spec)
        self.audio = MediaFlow(spec, dimensions=1, channels=spec.input_channels)
        self.score_context = nn.Linear(spec.width, spec.context_width)

    def forward(self, state, time, native, score_tokens, *, source=None):
        structure = self.structure.hidden(score_tokens, native)
        return self.audio(state, time, torch.cat((native, self.score_context(structure)), 1), source=source)


class VoiceModel(nn.Module):
    def __init__(self, spec):
        super().__init__()
        self.spec = spec
        self.frontend = NativeSequence(spec)
        self.linguistic = NativeSequence(spec)
        align = []
        incoming = spec.input_channels
        for width in spec.codec_widths:
            align.extend((nn.Conv1d(incoming, width, 9, stride=4, padding=4), nn.SiLU()))
            incoming = width
        self.alignment_features = nn.Sequential(*align)
        self.alignment_logits = nn.Linear(incoming, spec.vocabulary)
        self.duration = nn.Linear(spec.width, 1)
        self.pitch = nn.Linear(spec.width, 2)
        self.acoustic = nn.Linear(spec.width, spec.context_width)
        self.performance_controls = nn.Linear(3, spec.context_width)
        self.identity_controls = nn.Linear(spec.context_width, spec.context_width)
        self.waveform = MediaFlow(spec, dimensions=1, channels=spec.input_channels)

    def alignment(self, waveform):
        return self.alignment_logits(self.alignment_features(waveform).transpose(1, 2))

    def performance(self, phones, native, *, note_hz=None, note_frames=None):
        hidden = self.linguistic.hidden(phones, native, causal=False)
        duration = F.softplus(self.duration(hidden).squeeze(-1)) + 1
        pitch = self.pitch(hidden)
        hz = torch.exp(pitch[..., 0].clamp(math.log(30.0), math.log(4000.0)))
        voiced = torch.sigmoid(pitch[..., 1])
        if note_hz is not None:
            hz = note_hz * torch.exp(torch.tanh(pitch[..., 0]) * (math.log(2) / 12))
        if note_frames is not None:
            duration = note_frames
        return {"duration": duration, "hz": hz, "voiced": voiced, "acoustic": self.acoustic(hidden)}

    def forward(self, state, time, native, phones, identity, *, source=None, performance=None):
        performance = self.performance(phones, native) if performance is None else performance
        controls = torch.stack((performance["duration"].log(), performance["hz"].clamp_min(1).log(), performance["voiced"]), -1)
        context = performance["acoustic"] + self.identity_controls(identity) + self.performance_controls(controls)
        return self.waveform(state, time, torch.cat((native, context), 1), source=source)


class WritingModel(NativeSequence):
    """Independent discourse planning, document realization and entailment heads."""
    def __init__(self, spec):
        super().__init__(spec)
        self.planner = NativeSequence(spec)
        self.entailment = NativeSequence(spec)
        self.statement_truth = nn.Linear(spec.width, 3)

    def judge(self, statement_tokens, native):
        state = self.entailment.hidden(statement_tokens, native, causal=False)
        valid = statement_tokens != 0
        pooled = (state * valid[..., None]).sum(1) / valid.sum(1, keepdim=True).clamp_min(1)
        return self.statement_truth(pooled)


class GeometryModel(nn.Module):
    """Learned open-ended mesh/part programs with coordinate and pointer heads."""
    def __init__(self, spec):
        super().__init__()
        self.spec = spec
        self.program = NativeSequence(spec)
        self.native_structure = NativeSequence(spec)
        self.coordinates = nn.Linear(spec.width, 3)
        self.normals = nn.Linear(spec.width, 3)
        self.uv = nn.Linear(spec.width, 2)
        self.material = nn.Linear(spec.width, 12)
        self.material_context = nn.Linear(12, spec.context_width)
        self.pointer_query = nn.Linear(spec.width, spec.width * 3, bias=False)
        self.vertex_encoding = nn.Sequential(nn.Linear(3, spec.width), nn.SiLU(), nn.Linear(spec.width, spec.width))
        self.joint = nn.Linear(spec.width, 16)
        self.joint_parent = nn.Linear(spec.width, spec.width, bias=False)
        self.skin_query = nn.Linear(spec.width, spec.width, bias=False)
        self.surface_texture = MediaFlow(spec, dimensions=2, channels=4)

    def forward(self, tokens, native, vertices=None, joints=None):
        state = self.program.hidden(tokens, native)
        result = {"logits": self.program.logits(state), "coordinates": self.coordinates(state),
                  "normals": F.normalize(self.normals(state), dim=-1), "uv": self.uv(state),
                  "material": self.material(state), "joint": self.joint(state)}
        if vertices is not None:
            query = self.pointer_query(state).reshape(*state.shape[:-1], 3, self.spec.width)
            result["vertex_pointer"] = torch.einsum("blqd,bvd->blqv", query, self.vertex_encoding(vertices)) / math.sqrt(self.spec.width)
        if joints is not None:
            encoded_joints = self.vertex_encoding(joints)
            result["skin_weights"] = torch.softmax(self.skin_query(state) @ encoded_joints.transpose(-1, -2), -1)
            result["joint_parent_pointer"] = self.joint_parent(state) @ encoded_joints.transpose(-1, -2) / math.sqrt(self.spec.width)
        return result


class PerceptionModel(nn.Module):
    """Owned multiscale instance/part observation model with mask-gated evidence."""
    def __init__(self, spec):
        super().__init__()
        self.spec = spec
        stages, projections, incoming = [], [], spec.input_channels
        for width in spec.codec_widths:
            stages.append(nn.Sequential(nn.Conv2d(incoming, width, 3, stride=2, padding=1), ResidualConv(2, width)))
            projections.append(nn.Conv2d(width, spec.width, 1))
            incoming = width
        self.stages, self.projections = nn.ModuleList(stages), nn.ModuleList(projections)
        self.queries = nn.Parameter(torch.empty(spec.instances, spec.width))
        nn.init.normal_(self.queries, std=spec.width ** -0.5)
        self.blocks = nn.ModuleList(SequenceBlock(spec) for _ in range(spec.depth))
        self.region_context = nn.Linear(spec.width, spec.context_width)
        self.classification = nn.Linear(spec.width, spec.region_classes + 1)
        self.mask_embedding = nn.Linear(spec.width, spec.width)
        self.box = nn.Linear(spec.width, 4)
        self.landmarks = nn.Linear(spec.width, spec.landmarks * 3)
        self.knownness = nn.Linear(spec.width, 1)
        self.variance = nn.Linear(spec.width, 4)
        self.knowledge = NativeSequence(spec)
        self.evidence_context = nn.Linear(spec.width, spec.context_width)

    def native_evidence_context(self, observations, native):
        return torch.cat((native, self.evidence_context(observations["features"])), 1)

    def forward(self, image, native):
        levels, state = [], image
        for stage, project in zip(self.stages, self.projections):
            state = stage(state)
            levels.append(project(state))
        pixels = levels[0]
        for level in levels[1:]:
            pixels = pixels + F.interpolate(level, size=pixels.shape[-2:], mode="bilinear", align_corners=False)
        queries = self.queries[None].expand(image.shape[0], -1, -1)
        masks = None
        for i, block in enumerate(self.blocks):
            level = levels[i % len(levels)]
            context = self.region_context(level.flatten(2).transpose(1, 2))
            # Predicted subject masks gate which pixels are evidence for each query.
            mask = None
            if masks is not None:
                allowed = F.interpolate(masks, size=level.shape[-2:], mode="bilinear", align_corners=False).flatten(2) >= 0
                empty = ~allowed.any(-1, keepdim=True)
                allowed = allowed | empty
                prefix = torch.ones(image.shape[0], queries.shape[1], native.shape[1], device=image.device, dtype=torch.bool)
                mask = torch.cat((prefix, allowed), -1)[:, None]
            queries = block(queries, torch.cat((native, context), 1), mask, causal=False)
            masks = torch.einsum("bqd,bdhw->bqhw", self.mask_embedding(queries), pixels)
        return {"class_logits": self.classification(queries), "mask_logits": masks,
                "boxes": torch.sigmoid(self.box(queries)),
                "landmarks": self.landmarks(queries).reshape(image.shape[0], -1, self.spec.landmarks, 3),
                "knownness": self.knownness(queries).squeeze(-1),
                "variance": F.softplus(self.variance(queries)), "features": queries}


class CreatorModel(nn.Module):
    """Owned proposal/reasoning model for typed mechanisms, not a schema filler.

    Provider execution, parameter acquisition and independent admission live in
    creator.py. A predicted program never bypasses their type/effect/proof gates.
    """
    def __init__(self, spec):
        super().__init__()
        self.spec = spec
        self.program = NativeSequence(spec)
        self.obligation = nn.Linear(spec.width, spec.context_width)
        self.family = nn.Linear(spec.width, 16)
        self.cost = nn.Linear(spec.width, 3)
        self.parameter = nn.Linear(spec.width, 8)

    def forward(self, terms, evidence):
        state = self.program.hidden(terms, evidence)
        return {"logits": self.program.logits(state), "obligations": self.obligation(state),
                "family": self.family(state), "resource_prediction": F.softplus(self.cost(state)),
                "parameters": self.parameter(state)}


def create_model(spec: Architecture):
    if spec.profile in ("E01", "E02", "E04"):
        model = MediaFlow(spec)
    else:
        classes = {"E03": GeometryModel, "E05": SoundModel, "E06": VoiceModel,
                   "E07": WritingModel, "E08": PerceptionModel, "E09": CreatorModel}
        model = classes[spec.profile](spec)
    model.intent = IntentEncoder(spec)
    return model
