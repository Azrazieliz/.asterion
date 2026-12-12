"""Build-time lowering of one selected E05 profile into the native V2 curriculum.

No signing key, document path, model, sample or quality decision is created
here. The caller supplies the approved selection digest and original assets.
The ordinary constructor still requires its E07 resolver, studies, policies,
actual optimization receipts and an independent readback before admission.
"""
from __future__ import annotations

from copy import deepcopy
import math
import re

from . import portable
from .contracts import Architecture, OwnedFault, canonical, digest
from .graph_contract import GraphArchitecture, validate_graph
from .resolver_native import native_role
from .tokenization import ByteTokenizer

_LIMITS = dict(maximum_nodes=4096, maximum_parameters=4096, maximum_tensor_elements=1 << 20,
               maximum_total_elements=4 << 20)


def _require(ok, message):
    if not ok:
        raise OwnedFault("invalid_sound_bootstrap", message)


def _shapes(spec):
    """Symbolic shapes of *reachable* networks.SoundModel slots only.

    No torch allocation/initializer. The generic NativeSequence.state_projection
    modules are not used in either Sound decoder: the scorer owns score_context.
    Reconcile the complete table against the production lowerings below.
    """
    table = {}
    width, ctx, vocab = spec.width, spec.context_width, spec.vocabulary

    def weight(name, *shape, bias=False):
        table[name + '.weight'] = dict(shape=list(shape), dtype='f32le')
        if bias:
            table[name + '.bias'] = dict(shape=[shape[0]], dtype='f32le')

    def attention(name, size, memory):
        for part in ('q', 'k', 'v', 'out'):
            weight(name + '.' + part, size, memory if part in ('k', 'v') else size)

    def ff(name, size):
        hidden = (int(size * 8 / 3) + 63) // 64 * 64
        weight(name + '.up', hidden, size)
        weight(name + '.gate', hidden, size)
        weight(name + '.down', size, hidden)

    for root in ('structure', 'long_form'):
        weight(root + '.tokens', vocab, width)
        for i in range(spec.depth):
            base = f'{root}.blocks.{i}'
            for k in range(3):
                weight(f'{base}.norms.{k}', width)
            attention(base + '.self_attention', width, width)
            attention(base + '.native_attention', width, ctx)
            ff(base + '.ff', width)
        weight(root + '.norm', width)
        weight(root + '.logits', vocab, width)
    weight('score_context', ctx, width, bias=True)
    weight('intent.tokens', vocab, ctx)
    weight('construction.tokens', vocab, ctx)
    weight('construction.numeric.0', ctx, 16, bias=True)
    weight('construction.numeric.2', ctx, ctx, bias=True)
    for i in range(2):
        attention(f'construction.lexical.{i}', ctx, ctx)
        weight(f'construction.lexical_norm.{i}', ctx)
        ff(f'construction.lexical_ff.{i}', ctx)
    for i in range(4):
        attention(f'intent.attention.{i}', ctx, ctx)
        weight(f'intent.norms.{i}', ctx)
        ff(f'intent.ff.{i}', ctx)
        attention(f'construction.graph.{i}', ctx, ctx)
        weight(f'construction.norm.{i}', ctx)
        weight(f'construction.edge.{i}', ctx, ctx)
        ff(f'construction.ff.{i}', ctx)

    def residual(base, channels):
        for name in ('norm1', 'norm2'):
            weight(base + '.' + name, channels, bias=True)
        for name in ('first', 'second'):
            weight(base + '.' + name, channels, channels, 3, bias=True)

    widths = (spec.input_channels, *spec.codec_widths)
    latent = spec.latent_channels
    weight('audio.codec.encoder.' + str(2 * len(spec.codec_widths)), latent, widths[-1], 1, bias=True)
    weight('audio.codec.decoder.0', widths[-1], latent, 1, bias=True)
    for i, current in enumerate(spec.codec_widths):
        weight(f'audio.codec.encoder.{2*i}', current, widths[i], 4, bias=True)
        residual(f'audio.codec.encoder.{2*i+1}', current)
        reverse = 2 * (len(spec.codec_widths) - i)
        residual(f'audio.codec.decoder.{reverse-1}', current)
        # ConvTranspose1d weights are [input, output, kernel], unlike Conv1d.
        weight(f'audio.codec.decoder.{reverse}', current, widths[i], 4)
        table[f'audio.codec.decoder.{reverse}.bias'] = dict(shape=[widths[i]], dtype='f32le')
    weight('audio.input', width, latent, 3, bias=True)
    weight('audio.source', width, latent, 1, bias=True)
    weight('audio.time.0', 4 * width, width, bias=True)
    weight('audio.time.2', width, 4 * width, bias=True)
    for i in range(spec.depth):
        base = f'audio.blocks.{i}'
        for k in range(4):
            weight(f'{base}.norms.{k}', width)
        attention(base + '.local', width, width)
        attention(base + '.global_attention', width, width)
        attention(base + '.native', width, ctx)
        ff(base + '.ff', width)
        weight(base + '.modulation', 4 * width, width, bias=True)
    weight('audio.output_norm', width)
    weight('audio.output', latent, width, 3, bias=True)
    return table


def _input_shapes(spec, profile):
    samples, = profile['extent']
    factor = 2 ** len(spec.codec_widths)
    count, tokens = profile['context_capacity'], profile['token_capacity']
    nodes, labels = (profile['construction'][name] for name in ('nodes', 'label_tokens'))
    native = count + nodes
    latent = [1, spec.latent_channels, (samples + factor - 1) // factor]
    return {'brief_tokens': [1, count], 'score_tokens': [1, tokens],
            'tokens': [1, tokens], 'form': [1, profile['long_form']['formTokenCapacity']],
            'labels': [1, nodes, labels], 'fields': [1, nodes, 16], 'adjacency': [1, nodes, nodes],
            'valid': [1, nodes], 'media': [1, spec.input_channels, samples], 'state': latent,
            'time': [1], 'native': [1, native, spec.context_width], 'native_mask': [1, 1, 1, native]}


def _product(spec, profile):
    """Exactly the tensor-bearing inner graphs used by ExecutableNativeConstructor.

    The two sequence.tokenize operations have no learned slots. Do not insert
    invented schemas, decoders, artist studies or evidence for their wrappers.
    """
    source = {'architecture': spec.record(), 'parameters': _shapes(spec)}
    shapes = _input_shapes(spec, profile)
    context = {k: shapes[k] for k in ('native', 'native_mask')}
    score = {**context, 'tokens': shapes['tokens']}
    inputs = {'state': shapes['state'], 'time': [1],
              'native': [1, shapes['native'][1] + shapes['tokens'][1], spec.context_width],
              'native_mask': [1, 1, 1, shapes['native'][1] + shapes['tokens'][1]]}
    programs = {
        'context': portable.lower(source, 'intent', {'tokens': shapes['brief_tokens']}),
        'native-construction': portable.lower(source, 'native.construction',
            {k: shapes[k] for k in ('labels', 'fields', 'adjacency', 'valid')}),
        'structure': portable.lower(source, 'sequence', score, root='structure'),
        'long-form': portable.lower(source, 'sequence', {**context, 'tokens': shapes['form']}, root='long_form'),
        'score-context': portable.lower(source, 'sound.context', score),
        'source-audio-context': portable.lower(source, 'codec.encode', {'media': shapes['media']}, root='audio'),
        'decode': portable.lower(source, 'codec.decode', {'latent': shapes['state']}, root='audio',
                                 output_extent=profile['extent']),
        'flow': portable.lower(source, 'media.velocity', inputs, root='audio'),
        'flow-continuation': portable.lower(source, 'media.velocity',
            {**inputs, 'source': shapes['state']}, root='audio'),
    }
    for program in programs.values():
        validate_graph(program, **_LIMITS)
    used = {slot['owned_name'] for g in programs.values() for slot in g['parameters'].values()}
    _require(used == set(source['parameters']), 'The primary E05 constructor and acquired slots diverged')
    return source, programs


class _Join(portable.ProgramBuilder):
    """Compose actual portable programs by alpha-renaming temporary edges only."""
    def apply(self, graph, **edges):
        _require(set(edges) == set(graph['inputs']), 'Incomplete E05 portable graph binding')
        for name, descriptor in graph['inputs'].items():
            target = edges[name]
            _require(list(self.shapes[target]) == descriptor['shape'], 'Mismatched E05 producer shape')
            if target in self.inputs:
                self.inputs[target] = deepcopy(descriptor)
        for key, slot in graph['parameters'].items():
            _require(self.parameter(slot['owned_name']) == key and self.parameters[key] == slot,
                     'Acquisition key changed between Sound programs')
            edges[key] = key
        for row in graph['nodes']:
            edges[row['id']] = self.node(row['op'], [edges[k] for k in row['inputs']], row['shape'], **row['attrs'])
        return {k: edges[v] for k, v in graph['outputs'].items()}


def _curriculum(spec, profile, source, heads):
    shapes = _input_shapes(spec, profile)
    count = profile['context_capacity']
    length = profile['long_form']['prefixSamples']
    channels = spec.input_channels
    programs, components, stages = {}, [], []

    def begin(*names):
        return _Join(source['parameters'], {name: shapes[name] for name in names})

    def finish(component, b, objective, outputs, losses, root='', **options):
        graph = b.finish(outputs)
        graph.update(entry={'flow': 'media.velocity', 'sequence': 'sequence', 'codec': 'codec'}[objective],
                     owned_architecture=digest(source['architecture']))
        programs[component] = graph
        stages.append(dict(entry=component, corpus=component, weight=1,
                           inputs={k: k for k in b.inputs}, objectives=losses))
        components.append(dict(component=component, objective=objective, sequence_root=root,
                               media_root='' if root else 'audio', **options))

    def brief(b, typed=False):
        context = b.apply(heads['context'], tokens='brief_tokens')['context']
        mask = b.reshape(b.binary('not_equal', 'brief_tokens', scalar=0), [1, 1, 1, count])
        if not typed:
            # Absent construction has zero influence, as in construction.context.
            return b.pad(context, shapes['native']), b.pad(mask, shapes['native_mask'])
        fields = b.apply(heads['native-construction'], labels='labels', fields='fields',
                         adjacency='adjacency', valid='valid')
        return b.concatenate([context, fields['context']], 1), b.concatenate([mask, fields['mask']], 3)

    for component, root, entry in [('sound-structure', 'structure', 'structure'),
                                   ('long-form-sound', 'long_form', 'long-form')]:
        b = begin('brief_tokens', 'tokens' if entry == 'structure' else 'form')
        context, mask = brief(b)
        out = b.apply(heads[entry], tokens='tokens' if entry == 'structure' else 'form',
                      native=context, native_mask=mask)
        finish(component, b, 'sequence', out, [dict(kind='cross_entropy', output='logits',
               target='targets', class_axis=2, ignore_index=-100, weight=1)], root)

    b = begin('media')
    latent = b.apply(heads['source-audio-context'], media='media')['latent']
    decoded = b.apply(heads['decode'], latent=latent)['media']
    finish('audio-codec', b, 'codec', dict(reconstruction=decoded),
           [dict(kind='l1', output='reconstruction', target='media', weight=1)])

    for component in ('audio-flow', 'audio-continuation', 'native-conditioning'):
        typed = component == 'native-conditioning'
        continuation = component == 'audio-continuation'
        required = ['labels', 'fields', 'adjacency', 'valid'] if typed else ['media'] if continuation else []
        b = begin('brief_tokens', 'state', 'time', 'score_tokens', *required)
        context, mask = brief(b, typed)
        score = b.apply(heads['score-context'], tokens='score_tokens', native=context, native_mask=mask)
        args = dict(state='state', time='time', native=score['context'], native_mask=score['mask'])
        options = dict(requires_native_construction=True) if typed else {}
        if continuation:
            # No suffix, even if a caller supplies a full observation. No
            # independent source field can introduce a mismatched prefix.
            prefix = b.slice('media', [0, 0, 0], [1, channels, length])
            source_edge = b.pad(prefix, shapes['media'])
            args['source'] = b.apply(heads['source-audio-context'], media=source_edge)['latent']
            options['audio_prefix_samples'] = length
        outputs = b.apply(heads['flow-continuation' if continuation else 'flow'], **args)
        losses = [dict(kind='mse', output='velocity', target='target_velocity', weight=1)]
        if continuation:
            remaining = b.binary('add', b.binary('mul', 'time', scalar=-1), scalar=1)
            endpoint = b.binary('add', 'state', b.binary('mul', remaining, outputs['velocity']))
            wave = b.apply(heads['decode'], latent=endpoint)['media']
            outputs['retained_prefix'] = b.slice(wave, [0, 0, 0], [1, channels, length])
            before, after = [b.slice(wave, [0, 0, start], [1, channels, 3]) for start in (length - 2, length - 1)]
            outputs['splice_delta'] = b.binary('sub', after, before)
            losses.extend([dict(kind='l1', output='retained_prefix', target='prefix', weight=1),
                           dict(kind='l1', output='splice_delta', target='boundary_delta', weight=0.1)])
        finish(component, b, 'flow', outputs, losses, **options)
    return programs, components, stages


def _profile(spec, profile):
    _require(type(spec) is Architecture and spec.profile == 'E05' and spec.context_width % 2 == 0,
             'Expected a paired E05 Sound architecture')
    cap = _LIMITS['maximum_tensor_elements']
    _require(spec.depth <= 100 and len(spec.codec_widths) <= 24 and spec.window <= cap and
             spec.vocabulary * max(spec.width, spec.context_width) <= cap and
             spec.width ** 2 * 4 <= cap and all(n ** 2 * 3 <= cap for n in spec.codec_widths),
             'Sound topology exceeds the native V2 resource grant')
    _require(isinstance(profile, dict) and isinstance(profile.get('construction'), dict)
             and isinstance(profile.get('long_form'), dict) and isinstance(profile.get('id'), str)
             and re.fullmatch(r'[A-Za-z0-9._-]{1,128}', profile['id'])
             and isinstance(profile.get('extent'), (list, tuple)) and len(profile['extent']) == 1,
             'Supply a selected complete window and long-form Sound resource profile')
    construction, long_form = profile['construction'], profile['long_form']
    samples, = profile['extent']
    prefix = long_form.get('prefixSamples')
    dimensions = (samples, profile.get('context_capacity'), profile.get('token_capacity'),
                  construction.get('nodes'), construction.get('label_tokens'),
                  long_form.get('formTokenCapacity'), prefix, profile.get('steps'), profile.get('maximum_steps'))
    _require(all(type(n) is int and 0 < n <= cap for n in dimensions) and 2 <= prefix <= samples - max(prefix, 4)
             and profile['steps'] <= profile['maximum_steps'], 'Invalid Sound clock or positive resource bounds')
    shapes = _input_shapes(spec, profile)
    _require(all(math.prod(s) <= cap for s in shapes.values()) and max(spec.window, shapes['state'][2]) * 2 <= cap
             and max(profile['token_capacity'], long_form['formTokenCapacity']) * spec.vocabulary <= cap,
             'The selected Sound profile cannot be represented within the signed tensor grant')


def _parameters(table):
    parameters = {}
    for key, descriptor in table.items():
        shape = descriptor['shape']
        if len(shape) == 1:
            init = dict(kind='constant', value=0 if key.endswith('.bias') else 1)
        else:
            init = dict(kind='normal', mean=0, standard_deviation=math.prod(shape[1:]) ** -0.5)
        parameters['parameter/' + key] = {**descriptor, 'trainable': True, 'initializer': init}
    return parameters


def _boundary(name, graph):
    def role(key):
        return native_role('asterion:E05/' + key, 'native:tensor')
    return dict(id=f'asterion.E05.{name}/1', version=1, owner_revision='self',
                inputs={k: role(k) for k in graph['inputs']}, outputs={k: role(k) for k in graph['outputs']},
                effects=[], preconditions=[], postconditions=[], numeric_policy='strict-reference-v1',
                fidelity={}, reference_checks=[], applicability='initial-owned-acquisition')


def sound_proposal(spec, resource_profile, owned_assets, *, approval_binding, steps, seed,
                   checkpoint_every, learning_rate, weight_decay=0.01, gradient_clip=1.0,
                   maximum_sample_bytes=1 << 20):
    """Return the signed-request *proposal* only, not a grant or package.

    Source-bound score/brief tokens and typed native fields come from the
    separately granted bank. Flow stages consume detached ``state``, ``time``
    and ``target_velocity`` from flow_training_coordinates, not raw samples
    pretending to be latent targets. Acquisition can still be denied by the
    host; graph completeness alone is not evidence of any acquisition.
    """
    _profile(spec, resource_profile)
    _require(type(approval_binding) is str and re.fullmatch('[a-f0-9]{64}', approval_binding)
             and approval_binding != '0' * 64, 'Expected a bound independent selection digest')
    _require(type(steps) is int and 6 <= steps <= 10_000_000 and type(seed) is int and 0 <= seed < 2**64
             and type(checkpoint_every) is int and 1 <= checkpoint_every <= 64
             and type(maximum_sample_bytes) is int and 1 <= maximum_sample_bytes <= 1 << 20,
             'The signed schedule must cover every E05 stage within the native grant')
    _require(all(type(x) in (float, int) and math.isfinite(x) for x in (learning_rate, gradient_clip, weight_decay))
             and 1e-10 <= learning_rate <= 1 and 0 <= weight_decay <= 1 and learning_rate * weight_decay < 1
             and 1e-9 <= gradient_clip <= 1e4, 'Invalid native optimizer bounds')
    _require(type(owned_assets) is dict and type(owned_assets.get('tokenizer')) is dict
             and type(owned_assets['tokenizer'].get('merges')) in (list, tuple),
             'E05 requires the selected literal tokenizer, not an invented vocabulary')
    merges = owned_assets['tokenizer']['merges']
    _require(len(merges) + 264 <= spec.vocabulary, 'The registered tokenizer exceeds its learned embedding')
    # Bound cumulative pieces before instantiating the ordinary BPE table.
    sizes = {k: 1 for k in range(8, 264)}
    total = 256
    for i, pair in enumerate(merges):
        _require(type(pair) in (list, tuple) and len(pair) == 2 and all(type(k) is int and k in sizes for k in pair),
                 'Invalid exact tokenizer references')
        sizes[264 + i] = sizes[pair[0]] + sizes[pair[1]]
        total += sizes[264 + i]
        _require(total <= 1 << 20, 'Tokenizer exceeds the bounded bootstrap envelope')
    ByteTokenizer(merges)
    source, heads = _product(spec, resource_profile)
    programs, components, stages = _curriculum(spec, resource_profile, source, heads)
    for graph in programs.values():
        _require(sum(math.prod(row['shape']) * 4 for row in graph['inputs'].values()) <= maximum_sample_bytes,
                 'An E05 source cannot fit even its input fields under this grant')
    parameters = _parameters(source['parameters'])
    lineage = dict(author='asterion-developed', purpose='initial-owned-acquisition', approvalBinding=approval_binding,
                   ownedArchitecture=spec.record(), ownedAssets=deepcopy(owned_assets),
                   acquisitionComponents=components, soundProfile=deepcopy(resource_profile),
                   parameterNames={key: key.removeprefix('parameter/') for key in parameters})
    architecture = GraphArchitecture('E05', programs, parameters, {k: _boundary(k, g) for k, g in programs.items()},
                                     lineage, _LIMITS)
    plan = dict(steps=steps, seed=seed, checkpoint_every=checkpoint_every, learning_rate=learning_rate,
                weight_decay=weight_decay, gradient_clip=gradient_clip, maximum_sample_bytes=maximum_sample_bytes,
                device='cpu', stages=stages)
    proposal = dict(architecture=architecture.record(), acquisition=plan)
    _require(len(canonical(proposal)) < 1 << 20, 'The E05 proposal exceeds the signed request ceiling')
    return proposal


def verify_sound_proposal(proposal, *, approval_binding):
    """Re-lower the signed selection, not just its role names or parameter set.

    Return exact symbolic tensor entries named as in the ordinary constructor;
    their descriptors have shapes only. The build host must still authenticate
    the request, compare its full selection and verify acquired bytes separately.
    """
    try:
        source = proposal['architecture']['source']
        spec = Architecture.from_record(source['ownedArchitecture'])
        profile = source['soundProfile']
        plan = proposal['acquisition']
        parameters = {k: plan[k] for k in ('steps', 'seed', 'checkpoint_every', 'learning_rate',
                                          'weight_decay', 'gradient_clip', 'maximum_sample_bytes')}
        rebuilt = sound_proposal(spec, profile, source['ownedAssets'], approval_binding=approval_binding, **parameters)
        _require(canonical(rebuilt) == canonical(proposal), 'The E05 recipient, programs or acquisition recipe changed')
        _, programs = _product(spec, profile)
        return {f"owned/{profile['id']}/{entry}": graph for entry, graph in programs.items()}
    except (ValueError, KeyError, TypeError, OverflowError) as error:
        raise OwnedFault('invalid_sound_bootstrap', 'Incomplete signed Sound selection') from error
