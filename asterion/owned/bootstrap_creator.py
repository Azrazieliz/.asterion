"""E09 initial acquisition on the owned program and observation decoders.

These unsigned graphs do not authorize any originals, construct a Knowledge
instance, or attest to Motion. The existing independent witness and ordered
first-edition gates remain downstream of checkpoint generation.
"""
from __future__ import annotations

from copy import deepcopy
import math
import re

from . import portable
from .bootstrap_media import Join, boundary, media_shapes, parameters
from .contracts import Architecture, OwnedFault, canonical, digest
from .graph_contract import GraphArchitecture, validate_graph
from .tokenization import ByteTokenizer

_LIMITS = dict(maximum_nodes=4096, maximum_parameters=4096,
               maximum_tensor_elements=1 << 20, maximum_total_elements=4 << 20)
_MEDIA = {'image': 2, 'audio': 1, 'video': 3}
_TYPED = ('labels', 'fields', 'adjacency', 'valid')
_ROLES = ('native-construction', 'operator-induction', 'source-image', 'source-audio',
          'source-video', 'source-geometry', 'source-text', 'architecture-synthesis')


def _require(ok, message):
    if not ok:
        raise OwnedFault('invalid_creator_bootstrap', message)


def _selection(spec, profile):
    """Project only the dimensions needed by actual E09 weighted paths."""
    cap = _LIMITS['maximum_tensor_elements']
    _require(type(spec) is Architecture and spec.profile == 'E09' and spec.input_channels == 4 and
             not spec.context_width % 2 and spec.vocabulary >= 264 and spec.depth <= 100 and
             len(spec.codec_widths) <= 16 and all(n <= cap for n in
             (spec.memory_slots, spec.window, spec.sample_rate, spec.region_classes, spec.latent_channels,
              spec.landmarks, spec.instances, spec.source_audio_channels)) and
             spec.vocabulary * max(spec.width, spec.context_width) <= cap and
             max(spec.width, spec.context_width)**2 * 4 <= cap and
             all(n**2 * 27 <= cap for n in spec.codec_widths),
             'Expected a bounded E09 topology with RGBA observations and paired positional channels')
    _require(type(profile) is dict and isinstance(profile.get('id'), str) and
             re.fullmatch(r'[A-Za-z0-9._-]{1,128}', profile['id']) and
             type(profile.get('observation_profiles')) is dict,
             'Expected an E09 resource profile')
    selected = profile['observation_profiles']
    _require(set(selected) == {*_MEDIA, 'geometry', 'text'} and
             all(type(p) is dict for p in selected.values()) and
             type(selected['geometry'].get('construction_profile')) is dict,
             'File Creator requires five distinct observation routes')
    context, tokens = profile.get('context_capacity'), profile.get('token_capacity')
    nodes, labels = (selected['geometry']['construction_profile'].get(k) for k in ('nodes', 'label_tokens'))
    _require(all(type(x) is int and 0 < x <= cap for x in (context, tokens, nodes, labels)) and
             context >= 3 and tokens * spec.vocabulary <= cap and nodes * labels * spec.context_width <= cap and
             (context + nodes) * spec.context_width <= cap and nodes**2 <= cap,
             'E09 sequence or construction extent exceeds native bounds')
    routes = dict(text={}, geometry=dict(construction_profile=dict(nodes=nodes, label_tokens=labels)))
    stride = 2 ** len(spec.codec_widths)
    counts = dict(text=0, geometry=nodes)
    for modality, rank in _MEDIA.items():
        extent = selected[modality].get('source_extent')
        channels = spec.source_audio_channels if modality == 'audio' else spec.input_channels
        _require(isinstance(extent, (list, tuple)) and len(extent) == rank + 1 and
                 all(type(x) is int and 0 < x <= cap for x in extent) and extent[0] == channels and
                 math.prod(extent) <= cap and channels * spec.codec_widths[0] * 3**rank <= cap,
                 'Expected matched raw source channels, rank and extent')
        counts[modality] = math.prod((n + stride - 1) // stride for n in extent[1:])
        _require((context + counts[modality]) * spec.context_width <= cap,
                 'Source positions exceed native conditioning capacity')
        routes[modality] = dict(source_extent=list(extent))
    return dict(id=profile['id'], context_capacity=context, token_capacity=tokens,
                observation_profiles=routes), counts


def _product(spec, profile):
    selected, counts = _selection(spec, profile)
    slots = media_shapes(spec, roots=('program', 'observation'))

    def layer(name, size, *tail):
        slots[name + '.weight'] = dict(shape=[size, *tail], dtype='f32le')
        slots[name + '.bias'] = dict(shape=[size], dtype='f32le')

    for head, output in (('obligation', spec.context_width), ('family', 16), ('cost', 3), ('parameter', 8)):
        layer(head, output, spec.width)
    routes = selected['observation_profiles']
    for modality, rank in _MEDIA.items():
        incoming = routes[modality]['source_extent'][0]
        for i, current in enumerate(spec.codec_widths):
            stage = f'{modality}_source.stages.{i}'
            layer(stage + '.0', current, incoming, *([3] * rank))
            for norm in ('norm1', 'norm2'):
                layer(stage + '.1.' + norm, current)
            for conv in ('first', 'second'):
                layer(stage + '.1.' + conv, current, current, *([3] * rank))
            incoming = current
        layer(modality + '_source.project', spec.context_width, incoming, *([1] * rank))
    source = dict(architecture=spec.record(), parameters=slots)
    context, tokens = selected['context_capacity'], selected['token_capacity']
    shape = routes['geometry']['construction_profile']
    nodes = shape['nodes']
    typed = dict(labels=[1, nodes, shape['label_tokens']], fields=[1, nodes, 16],
                 adjacency=[1, nodes, nodes], valid=[1, nodes])
    heads = {'context': portable.lower(source, 'intent', {'tokens': [1, context]}),
             'observed-geometry-fields': portable.lower(source, 'native.construction', typed)}
    for modality in _MEDIA:
        heads[modality + '-source-features'] = portable.lower(source, 'creator.source.' + modality,
            {'media': [1, *routes[modality]['source_extent']]})
    for role in _ROLES:
        modality = role.removeprefix('source-') if role.startswith('source-') else None
        count = context + counts.get(modality, 0)
        entry = 'creator' if role == 'operator-induction' else 'sequence'
        root = 'observation' if modality else 'program'
        key = modality + '-source-interpretation' if modality else role
        heads[key] = portable.lower(source, entry, dict(tokens=[1, tokens], native=[1, count, spec.context_width],
                                    native_mask=[1, 1, 1, count]), root=root)
    for graph in heads.values():
        validate_graph(graph, **_LIMITS)
    _require({d['owned_name'] for g in heads.values() for d in g['parameters'].values()} == set(slots),
             'The selected E09 slots and production programs disagree')
    return source, heads, selected, typed


def creator_template(spec, resource_profile):
    """Build eight supervised graphs sharing one canonical trainable slot table."""
    source, heads, selected, typed = _product(spec, resource_profile)
    components, stages, graphs = [], [], {}
    context = selected['context_capacity']
    for role in _ROLES:
        modality = role.removeprefix('source-') if role.startswith('source-') else None
        induction = role == 'operator-induction'
        objective = 'creator' if induction else 'sequence'
        brief = {'source-text': 'source_text', 'architecture-synthesis': 'architecture_brief'}.get(role, 'brief_tokens')
        terms = 'terms' if induction else 'tokens'
        inputs = {brief: [1, context], terms: [1, selected['token_capacity']]}
        if modality in _MEDIA:
            inputs['media'] = [1, *selected['observation_profiles'][modality]['source_extent']]
        elif modality == 'geometry':
            inputs.update(typed)
        b = Join(source['parameters'], inputs)
        direction = b.apply(heads['context'], tokens=brief)['context']
        mask = b.reshape(b.binary('not_equal', brief, scalar=0), [1, 1, 1, context])
        if modality in _MEDIA:
            # Preserve every position in the actual source encoder, including
            # the final partial stride. No external latent/summary is accepted.
            features = b.apply(heads[modality + '-source-features'], media='media')['context']
            extent = b.shapes[features][1]
            direction = b.concatenate([direction, features], 1)
            mask = b.concatenate([mask, b.constant([1, 1, 1, extent], [1] * extent)], 3)
        elif modality == 'geometry':
            scene = b.apply(heads['observed-geometry-fields'], **{k: k for k in _TYPED})
            direction = b.concatenate([direction, scene['context']], 1)
            mask = b.concatenate([mask, scene['mask']], 3)
        key = modality + '-source-interpretation' if modality else role
        outputs = b.apply(heads[key], tokens=terms, native=direction, native_mask=mask)
        graph = b.finish(outputs)
        graph.update(entry=objective, owned_architecture=digest(source['architecture']))
        graphs[role] = graph
        losses = [dict(kind='cross_entropy', output='logits', target='targets', class_axis=2, ignore_index=-100, weight=1)]
        if induction:
            losses.append(dict(kind='cross_entropy', output='family', target='family', class_axis=2,
                               ignore_index=-100, weight=1))
            for port in ('obligations', 'resource_prediction', 'parameters'):
                losses.append(dict(kind='mse', output=port, target=port, weight=1))
        stages.append(dict(entry=role, corpus=role, inputs={k: k for k in graph['inputs']}, weight=1, objectives=losses))
        components.append(dict(component=role, objective=objective, media_root='',
                               sequence_root='' if induction else 'observation' if modality else 'program',
                               **({'observation_modality': modality} if modality else {}),
                               **({'requires_native_construction': True} if modality == 'geometry' else {})))

    table = parameters(source['parameters'])
    lineage = dict(author='asterion-developed', purpose='initial-owned-acquisition', creatorProfile=selected,
                   ownedArchitecture=spec.record(), acquisitionComponents=components,
                   parameterNames={k: k.removeprefix('parameter/') for k in table})
    arch = GraphArchitecture('E09', graphs, table, {k: boundary('E09', k, g) for k, g in graphs.items()},
                             lineage, _LIMITS)
    result = dict(architecture=arch.record(), stages=stages)
    _require(len(canonical(result)) < 1 << 20, 'The E09 topology cannot fit its signed request')
    return result


def creator_proposal(spec, resource_profile, owned_assets, *, approval_binding, steps, seed,
                       checkpoint_every, learning_rate, weight_decay=.01, gradient_clip=1.,
                       maximum_sample_bytes=1 << 20):
    """Bind the schedule and tokenizer; grants and originals stay independent.

    Each source-text V2 sample retains its exact UTF-8 literal in creatorText,
    with its SHA-256 first in evidence. Supply only tokens and targets in the
    numeric fields. The private reader derives source_text at fit and reopen.
    """
    _require(type(approval_binding) is str and re.fullmatch('[a-f0-9]{64}', approval_binding)
             and approval_binding != '0' * 64, 'Independent approval binding required')
    _require(type(steps) is int and len(_ROLES) <= steps <= 10_000_000 and type(seed) is int and 0 <= seed < 2**64
             and type(checkpoint_every) is int and 1 <= checkpoint_every <= 64
             and type(maximum_sample_bytes) is int and 1 <= maximum_sample_bytes <= 1 << 20,
             'Every E09 role must be visited within its actual acquisition grant')
    _require(all(type(x) in (float, int) and math.isfinite(x) for x in (learning_rate, gradient_clip, weight_decay))
             and 1e-10 <= learning_rate <= 1 and 0 <= weight_decay <= 1 and learning_rate * weight_decay < 1
             and 1e-9 <= gradient_clip <= 1e4, 'Unsupported native E09 optimizer')
    template = creator_template(spec, resource_profile)
    _require(type(owned_assets) is dict and type(owned_assets.get('tokenizer')) is dict and
             isinstance(owned_assets['tokenizer'].get('merges'), (list, tuple)),
             'E09 requires the actual acquired literal tokenizer selection')
    merges = owned_assets['tokenizer']['merges']
    _require(len(merges) + 264 <= spec.vocabulary, 'Tokenizer exceeds learned embedding')
    pieces = {i: 1 for i in range(8, 264)}
    total = 256
    for i, pair in enumerate(merges):
        _require(isinstance(pair, (list, tuple)) and len(pair) == 2 and
                 all(type(k) is int and k in pieces for k in pair), 'Invalid ordered tokenizer references')
        pieces[264 + i] = pieces[pair[0]] + pieces[pair[1]]
        total += pieces[264 + i]
        _require(total <= 65536, 'Tokenizer exceeds the native expansion bound')
    ByteTokenizer(merges)
    arch = template['architecture']
    arch['source'].update(approvalBinding=approval_binding, ownedAssets=dict(tokenizer=dict(merges=deepcopy(merges))))
    for stage in template['stages']:
        graph = arch['programs'][stage['entry']]
        sizes = {k: math.prod(d['shape']) for k, d in graph['inputs'].items()}
        shapes = {n['id']: n['shape'] for n in graph['nodes']}
        for loss in stage['objectives']:
            shape = shapes[graph['outputs'][loss['output']]]
            n = math.prod(shape[:-1] if loss['kind'] == 'cross_entropy' else shape)
            sizes[loss['target']] = n
            if 'validity' in loss:
                sizes[loss['validity']] = n
        _require(sum(sizes.values()) * 4 <= maximum_sample_bytes, 'Creator fields exceed the signed sample grant')
    plan = dict(steps=steps, seed=seed, checkpoint_every=checkpoint_every, learning_rate=learning_rate,
                weight_decay=weight_decay, gradient_clip=gradient_clip, maximum_sample_bytes=maximum_sample_bytes,
                device='cpu', stages=template['stages'])
    proposal = dict(architecture=arch, acquisition=plan)
    _require(len(canonical(proposal)) < 1 << 20, 'The E09 proposal exceeds the signed request ceiling')
    return proposal


def verify_creator_proposal(proposal, *, approval_binding):
    """Rebuild the selected Creator programs and compare every acquisition edge."""
    try:
        source = proposal['architecture']['source']
        spec = Architecture.from_record(source['ownedArchitecture'])
        profile = source['creatorProfile']
        plan = proposal['acquisition']
        args = {k: plan[k] for k in ('steps', 'seed', 'checkpoint_every', 'learning_rate',
                                     'weight_decay', 'gradient_clip', 'maximum_sample_bytes')}
        expected = creator_proposal(spec, profile, source['ownedAssets'], approval_binding=approval_binding, **args)
        _require(canonical(expected) == canonical(proposal), 'Creator selection, evidence roles or schedule changed')
        _, heads, _, _ = _product(spec, profile)
        return {f"owned/{profile['id']}/{entry}": graph for entry, graph in heads.items()}
    except (ValueError, KeyError, TypeError, OverflowError) as error:
        raise OwnedFault('invalid_creator_bootstrap', 'Incomplete signed creator selection') from error
