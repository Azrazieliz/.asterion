"""E06's owned Voice topology and measured-observation V2 page contract.

The template is a build asset, not a model or independent grant. A trusted
host still supplies actual construction observations, the approved phone
inventory and schedule. The Android writer never needs Python at runtime.
"""
from __future__ import annotations

from copy import deepcopy
from hashlib import sha256
import math
import re

from . import portable
from .bootstrap_media import Join, boundary, media_shapes, parameters
from .contracts import Architecture, OwnedFault, canonical, digest
from .graph_contract import GraphArchitecture

_LIMITS = dict(maximum_nodes=4096, maximum_parameters=4096,
               maximum_tensor_elements=1 << 20, maximum_total_elements=4 << 20)
_SEQUENCES = {'phonology': 'frontend', 'singing-score': 'voice_score',
              'singing-alignment': 'singing_alignment', 'vocal-identity-construction': 'identity_structure'}
_OBSERVED = {'acoustic-alignment', 'speech-transcription', 'waveform-codec'}


def _require(ok, message):
    if not ok:
        raise OwnedFault('invalid_voice_bootstrap', message)


def _shapes(spec):
    """VoiceModel uses phone and acoustic context, not E05's graph adapter."""
    roots = (*_SEQUENCES.values(), 'transcription', 'linguistic')
    table = media_shapes(spec, roots=roots, stem='waveform.', dimensions=1)
    table = {k: v for k, v in table.items() if not k.startswith('construction.')}
    del table['linguistic.logits.weight']  # performance projects hidden states

    def affine(name, out, incoming, *kernel):
        table[name + '.weight'] = dict(shape=[out, incoming, *kernel], dtype='f32le')
        table[name + '.bias'] = dict(shape=[out], dtype='f32le')

    incoming = spec.input_channels
    for i, size in enumerate(spec.codec_widths):
        affine(f'alignment_features.{2*i}', size, incoming, 9)
        incoming = size
    affine('alignment_logits', spec.vocabulary, incoming)
    affine('transcription_context', spec.context_width, incoming)
    for name, count in [('duration', 1), ('pitch', 2), ('note_pitch_delta', 1), ('effort', 1),
                        ('register', spec.region_classes), ('acoustic', spec.context_width)]:
        affine(name, count, spec.width)
    for name, count in [('performance', 3), ('timeline', 2), ('expression', spec.region_classes + 1),
                        ('identity', spec.context_width)]:
        affine(name + '_controls', spec.context_width, count)
    return table


def _validate_profile(spec, profile):
    cap = _LIMITS['maximum_tensor_elements']
    _require(type(spec) is Architecture and spec.profile == 'E06' and spec.context_width % 2 == 0
             and spec.depth <= 64 and len(spec.codec_widths) <= 16 and spec.vocabulary >= 264
             and max(spec.width, spec.context_width, spec.codec_widths[-1]) * spec.vocabulary <= cap
             and spec.region_classes >= 2 and max(spec.window, spec.sample_rate) <= cap
             and all(n * n <= cap for n in spec.codec_widths), 'Bounded Voice architecture required')
    _require(type(profile) is dict and type(profile.get('extent')) in (list, tuple)
             and len(profile['extent']) == 1 and type(profile.get('id')) is str
             and re.fullmatch('[A-Za-z0-9._-]{1,128}', profile['id']), 'Expected an exact E06 profile')
    dims = [profile['extent'][0], *(profile.get(k) for k in ('phone_capacity', 'token_capacity',
            'context_capacity', 'maximum_source_bytes', 'steps', 'maximum_steps'))]
    _require(all(type(n) is int and 0 < n <= cap for n in dims), 'Invalid Voice resource policy')
    samples, phones, tokens, context, maximum, steps, limit = dims
    features = (samples - 1) // (4 ** len(spec.codec_widths)) + 1
    _require(steps <= limit and maximum >= 44 and 4 * samples * spec.input_channels <= cap
             and max(tokens, features) * spec.vocabulary <= cap and context * spec.context_width <= cap
             and phones * max(spec.region_classes, spec.context_width) <= cap,
             'Voice clocks or observations exceed signed topology grants')


def _curriculum(spec, profile, manifest):
    """Compose the same acoustic, speech, performance and waveform producers
    used in executable_providers. No imported model or external AI service.
    """
    t, p = profile['token_capacity'], profile['phone_capacity']
    count, samples = profile['context_capacity'], profile['extent'][0]
    depth, ctx = len(spec.codec_widths), spec.context_width
    frames = (samples - 1) // (4 ** depth) + 1
    latent = [1, spec.latent_channels, (samples - 1) // (2 ** depth) + 1]
    shapes = dict(brief_tokens=[1, count], tokens=[1, t], phones=[1, p],
                  media=[1, spec.input_channels, samples], speech_mask=[1, 1, 1, frames],
                  identity=[1, p, ctx], start=[1, p], end=[1, p], state=latent, time=[1], source=latent)
    programs, components, stages = {}, [], []

    def begin(*names):
        return Join(manifest['parameters'], {k: shapes[k] for k in names})

    def apply(b, entry, root='', output_extent=None, **inputs):
        selected = portable.lower(manifest, entry, {k: list(b.shapes[v]) for k, v in inputs.items()},
                                  root=root, output_extent=output_extent)
        return b.apply(selected, **inputs)

    def brief(b):
        intent = apply(b, 'intent', tokens='brief_tokens')['context']
        mask = b.reshape(b.binary('not_equal', 'brief_tokens', scalar=0), [1, 1, 1, count])
        return dict(native=intent, native_mask=mask)

    def finish(b, component, objective, outputs, losses, root='', media=''):
        entry = {'voice-alignment': 'voice.alignment', 'voice-performance': 'voice.performance',
                 'flow': 'media.velocity', 'speech-transcription': 'sequence'}.get(objective, objective)
        programs[component] = dict(b.finish(outputs), entry=entry, owned_architecture=digest(spec.record()))
        components.append(dict(component=component, objective=objective, sequence_root=root, media_root=media))
        stages.append(dict(entry=component, corpus=component, weight=1,
                           inputs={k: k for k in b.inputs}, objectives=losses))

    def loss(kind, output, target, **kw):
        return dict(kind=kind, output=output, target=target, weight=1, **kw)

    def classes(output='logits', target='targets'):
        return loss('cross_entropy', output, target, class_axis=2, ignore_index=-100)

    for name, root in _SEQUENCES.items():
        b = begin('brief_tokens', 'tokens')
        out = apply(b, 'sequence', root=root, tokens='tokens', **brief(b))
        finish(b, name, 'sequence', out, [classes()], root=root)

    b = begin('tokens', 'media', 'speech_mask')
    memory = apply(b, 'voice.transcription.context', media='media')['context']
    out = apply(b, 'sequence', root='transcription', tokens='tokens', native=memory, native_mask='speech_mask')
    finish(b, 'speech-transcription', 'speech-transcription', out, [classes()], root='transcription')

    b = begin('media')
    out = apply(b, 'voice.alignment', media='media')
    finish(b, 'acoustic-alignment', 'voice-alignment', out, [loss('ctc', 'logits', 'ctcLabels')])

    # Expose *logits* to the fused BCE adjoint, not the sigmoid probabilities
    # returned by voice.performance. Learn log F0 before the output safety
    # clamp, so a newly initialized head below log(30) can still learn.
    b = begin('brief_tokens', 'phones')
    b.inputs['phones']['conversion'] = dict(to='f32', rounding='exact',
        purpose='lossless-integer-index', **{'from': ['int32']})
    native = brief(b)
    hidden = portable.sequence_hidden(b, 'phones', native['native'], spec, 'linguistic',
                                      causal=False, native_mask=native['native_mask'])
    pitch = b.linear(hidden, 'pitch')

    def row(edge):
        return b.reshape(edge, [1, p])

    duration = b.binary('add', b.unary('softplus', b.linear(hidden, 'duration')), scalar=1)
    outputs = dict(acoustic=b.linear(hidden, 'acoustic'), duration=row(b.unary('log', duration)),
                   hz=row(b.slice(pitch, [0, 0, 0], [1, p, 1])),
                   voiced_logits=row(b.slice(pitch, [0, 0, 1], [1, p, 1])),
                   effort_logits=row(b.linear(hidden, 'effort')), register_logits=b.linear(hidden, 'register'),
                   note_delta=row(b.binary('mul', b.unary('tanh', b.linear(hidden, 'note_pitch_delta')),
                                           scalar=math.log(2) / 12)))
    finish(b, 'performance', 'voice-performance', outputs, [
        loss('mse', 'acoustic', 'acoustic', validity='acoustic_valid'),
        loss('l1', 'duration', 'log_duration', validity='phone_valid'),
        loss('l1', 'hz', 'log_hz', validity='voiced'),
        loss('binary_cross_entropy', 'voiced_logits', 'voiced', validity='phone_valid'),
        loss('binary_cross_entropy', 'effort_logits', 'effort', validity='phone_valid'),
        classes('register_logits', 'register'),
        loss('l1', 'note_delta', 'observed_log_note_ratio', validity='note_valid')])

    b = begin('media')
    encoded = apply(b, 'codec.encode', root='waveform', media='media')['latent']
    restored = apply(b, 'codec.decode', root='waveform', latent=encoded, output_extent=profile['extent'])
    finish(b, 'waveform-codec', 'codec', dict(reconstruction=restored['media']),
           [loss('l1', 'reconstruction', 'media')], media='waveform')

    # Source, state, time and target_velocity are the detached conditioning
    # and flow coordinates, *not* a target waveform fed to its own predictor.
    b = begin('brief_tokens', 'phones', 'identity', 'start', 'end', 'state', 'time', 'source')
    native = brief(b)
    performance = apply(b, 'voice.performance', tokens='phones', **native)
    mask = b.reshape(b.binary('not_equal', 'phones', scalar=0), [1, 1, 1, p])
    conditioned = apply(b, 'voice.context', identity='identity', start='start', end='end',
                        phone_mask=mask, **native, **performance)
    out = apply(b, 'media.velocity', root='waveform', state='state', time='time', source='source',
                native=conditioned['context'], native_mask=conditioned['mask'])
    finish(b, 'waveform-flow', 'flow', out, [loss('mse', 'velocity', 'target_velocity')], media='waveform')
    return programs, components, stages


def voice_template(spec, resource_profile):
    """No original bytes, annotations, approval binding, schedule, or weights."""
    _validate_profile(spec, resource_profile)
    manifest = dict(architecture=spec.record(), parameters=_shapes(spec))
    programs, components, stages = _curriculum(spec, resource_profile, manifest)
    params = parameters(manifest['parameters'])
    source = dict(author='asterion-developed', purpose='initial-owned-acquisition',
                  ownedArchitecture=spec.record(), acquisitionComponents=components,
                  voiceProfile=deepcopy(resource_profile), parameterNames={k: k.removeprefix('parameter/') for k in params})
    topology = GraphArchitecture('E06', programs, params, {k: boundary('E06', k, g) for k, g in programs.items()},
                                 source, _LIMITS)
    return dict(architecture=topology.record(), stages=stages)


def voice_proposal(spec, resource_profile, owned_assets, *, approval_binding, steps, seed,
                   checkpoint_every, learning_rate, weight_decay=.01, gradient_clip=1.,
                   maximum_sample_bytes=1 << 20):
    """Bind the host-selected observations to the unsealed acquisition plan."""
    _require(type(approval_binding) is str and re.fullmatch('[a-f0-9]{64}', approval_binding)
             and approval_binding != '0' * 64, 'An independent enrollment binding is required')
    _require(type(steps) is int and 9 <= steps <= 10_000_000 and type(seed) is int and 0 <= seed < 2**64
             and type(checkpoint_every) is int and 1 <= checkpoint_every <= 64
             and type(maximum_sample_bytes) is int and 1 <= maximum_sample_bytes <= 1 << 20,
             'All nine Voice roles must be visited within signed V2 grants')
    _require(all(type(v) in (float, int) and math.isfinite(v) for v in (learning_rate, gradient_clip, weight_decay))
             and 1e-10 <= learning_rate <= 1 and 0 <= weight_decay <= 1 and learning_rate * weight_decay < 1
             and 1e-9 <= gradient_clip <= 1e4, 'Invalid Voice optimizer')
    template = voice_template(spec, resource_profile)
    _require(type(owned_assets) is dict and owned_assets.get('tokenizer') == {'merges': []}
             and type(owned_assets.get('phone_inventory')) is list and owned_assets['phone_inventory'],
             'The observed literal bootstrap requires a byte-complete tokenizer and phoneme inventory')
    seen = set()
    for phone in owned_assets['phone_inventory']:
        _require(type(phone) is dict and type(phone.get('id')) is int
                 and 0 < phone['id'] < spec.vocabulary and phone['id'] not in seen
                 and all(type(phone.get(k)) is str and phone[k].strip() for k in ('symbol', 'language'))
                 and type(phone.get('features')) in (list, dict) and phone['features'],
                 'Expected distinct, nonblank articulated phones')
        seen.add(phone['id'])
    arch = template['architecture']
    for graph in arch['programs'].values():
        _require(sum(math.prod(r['shape']) * 4 for r in graph['inputs'].values()) <= maximum_sample_bytes,
                 'Voice inputs exceed the maximum numerical sample extent')
    arch['source'].update(ownedAssets=deepcopy(owned_assets), approvalBinding=approval_binding)
    policy = dict(steps=steps, seed=seed, checkpoint_every=checkpoint_every, learning_rate=learning_rate,
                  weight_decay=weight_decay, gradient_clip=gradient_clip, maximum_sample_bytes=maximum_sample_bytes,
                  device='cpu', stages=template['stages'])
    proposal = dict(architecture=arch, acquisition=policy)
    _require(len(canonical(proposal)) < 1 << 20, 'The signed Voice request exceeds its grant')
    return proposal


def verify_voice_proposal(proposal, *, approval_binding):
    """Reconstruct the exact topology, losses, optimizer and source binding."""
    try:
        source, policy = proposal['architecture']['source'], proposal['acquisition']
        spec = Architecture.from_record(source['ownedArchitecture'])
        options = {k: policy[k] for k in ('steps', 'seed', 'checkpoint_every', 'learning_rate', 'weight_decay',
                                          'gradient_clip', 'maximum_sample_bytes')}
        actual = voice_proposal(spec, source['voiceProfile'], source['ownedAssets'],
                                approval_binding=approval_binding, **options)
        _require(canonical(actual) == canonical(proposal), 'Substituted Voice topology or enrollment')
    except (ValueError, KeyError, TypeError, OverflowError) as error:
        raise OwnedFault('invalid_voice_bootstrap', 'Incomplete signed Voice selection') from error


def voice_recording_page(proposal, component, original, annotation=None, *, approval_binding):
    """V2 journal projection, with literal bytes retained inside the signed sample.

    These are *already enrolled* construction bytes, not a grant. For codec
    only the WAVE is needed. The other roles also retain one paired UTF-8
    annotation, independently hash-pinned by the host. Native replay derives
    all PCM, actual clocks, acoustic masks, CTC rows and teacher-forcing tokens.
    """
    verify_voice_proposal(proposal, approval_binding=approval_binding)
    profile = proposal['architecture']['source']['voiceProfile']
    _require(component in _OBSERVED and type(original) is bytes and 0 < len(original) <= profile['maximum_source_bytes'],
             'Original recording or acoustic role is unavailable')
    index = next(i for i, s in enumerate(proposal['acquisition']['stages']) if s['corpus'] == component)
    evidence = [sha256(original).hexdigest()]
    observation = dict(waveHex=original.hex())
    if component == 'waveform-codec':
        _require(annotation is None, 'Codec has no text supervision')
    else:
        _require(type(annotation) is bytes and 0 < len(annotation) <= 65536, 'Missing bounded annotation')
        try:
            observation['annotationUtf8'] = annotation.decode('utf-8')
        except UnicodeDecodeError as error:
            raise OwnedFault('invalid_voice_bootstrap', 'Invalid annotation encoding') from error
        evidence.append(sha256(annotation).hexdigest())
    return dict(stage=f'stage-{index}', evidence=evidence, voice=observation)
