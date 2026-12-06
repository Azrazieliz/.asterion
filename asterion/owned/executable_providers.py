"""Concrete E01–E09 neutral file construction from actual acquired mechanisms.

Each constructor creates bound native operation graphs, the prescribed fixed
interface content, actual study references and owned inference/codec entries.
It requires real acquired evidence/artifacts; it cannot populate demonstrations
with synthetic metadata or promote untrained weights into an executable.
"""
from __future__ import annotations

from copy import deepcopy
from dataclasses import asdict
import math
from pathlib import Path

from .contracts import OwnedFault
from .tokenization import ByteTokenizer
from .resolver import object_schema


TITLES = {"E01": "Anime Image Generation", "E02": "Realistic Image Generation", "E03": "3D Generation",
          "E04": "Animation", "E05": "Sound", "E06": "Voice", "E07": "Writing", "E08": "Identification", "E09": "File Creator"}
STUDY_ROLES = {
    "E01": {"anatomy", "shape", "perspective", "composition", "rendering", "correction"},
    "E02": {"anatomy", "optics", "materials", "lighting", "spatial-construction", "correction"},
    "E03": {"reconstruction", "topology", "materials", "rigging", "correction"},
    "E04": {"movement", "continuity", "contact", "camera", "correction"},
    "E05": {"musical-structure", "arrangement", "timbre", "acoustics", "production", "non-musical-sound"},
    "E06": {"articulation", "register", "prosody", "singing", "identity", "correction"},
    "E07": {"language", "narrative", "continuity", "revision"},
    "E08": {"segmentation", "recognition", "correspondence", "uncertainty", "correction"},
    "E09": {"evidence-extraction", "knowledge-construction", "cross-representation", "mechanism-construction", "revision"},
}


def spatial_schema(limits):
    number = {"type": "number", "maxDigits": 20}
    integer = {"type": "integer", "minimum": 0, "maxDigits": 20}
    label = {"type": "string", "minLength": 1, "maxLength": limits["label_bytes"]}
    array = lambda item, count, minimum=0: {"type": "array", "items": item, "minItems": minimum, "maxItems": count}
    vec = lambda n: array(number, n, n)
    material = object_schema({"id": label, "base_color": array({**number, "minimum":0, "maximum":1},4,4),
        "metallic": {**number,"minimum":0,"maximum":1}, "roughness": {**number,"minimum":0,"maximum":1},
        "native_controls": vec(6)})
    joint = object_schema({"id": label, "parent": {"oneOf":[{"type":"null"},integer]}, "translation":vec(3),
        "rotation":vec(4),"scale":array({**number,"minimum":1e-8},3,3),"axis":vec(3),"limits":vec(2)})
    component = object_schema({"id":label,"vertices":array(vec(3),limits["vertices"],3),
        "triangles":array(array(integer,3,3),limits["faces"],1),"normals":array(vec(3),limits["vertices"],3),
        "uv":array(vec(2),limits["vertices"],3),"material":integer,
        "weights":array(array({**number,"minimum":0,"maximum":1},4,4),limits["vertices"]),
        "joint_indices":array(array(integer,4,4),limits["vertices"])})
    return object_schema({"components":array(component,limits["components"],1),"materials":array(material,limits["materials"],1),
        "joints":array(joint,limits["joints"]),"inverse_bind_matrices":array(array(vec(4),4,4),limits["joints"])})


class ExecutableNativeConstructor:
    """Ordinary E09 executable provider using the actual neutral materializer.

    Resource profiles and acquired study manifests are explicit construction
    inputs. Their existence is not presumed from an architecture configuration.
    """
    def __init__(self, *, resolver, evidence_resolver):
        self.resolver = resolver
        self.evidence_resolver = evidence_resolver

    def __call__(self, item, model, context, budget):
        from ..knowledge_providers import Assembly, ordinary_contract
        from .sound import structure_schema
        from .phonology import inventory_record, frontend_schema
        from .discourse import NarrativeMemory, plan_schema
        from .identification import observation_schema
        from ..knowledge_providers import native_candidate_schema
        if item.derivative != model.spec.profile:
            raise OwnedFault("incompatible_provider", "Constructed executable topology differs from its owned derivative")
        spec = model.spec
        assembly = Assembly(item, budget, item.objective["namespace"])
        configuration = item.objective["native_product"]
        assets = item.objective["owned_assets"]
        tokenizer = ByteTokenizer(assets["tokenizer"]["merges"])
        if tokenizer.vocabulary > spec.vocabulary:
            raise OwnedFault("incompatible_tokenizer", "Constructed file's acquired vocabulary differs")
        evidence = self.evidence_resolver(item.evidence_roots, item.grant, budget)
        actual = {record["root"]: record for record in evidence}
        entries, codecs, plans, studies = [], [], [], []
        policy = item.objective["export_policy"]
        maximum_input = item.objective["maximum_input_bytes"]
        capacities = configuration["resource_profiles"]
        if not capacities:
            raise OwnedFault("unavailable_resource", "Executable has no admitted native task resource profiles")

        def contract(name, inputs, outputs):
            return ordinary_contract(item.derivative.lower(), name, inputs, outputs)

        def tensor(name, entry, shapes, *, root="", output_extent=None, outputs=()):
            value = {"operation":name,"entry":entry,"input_shapes":shapes,"root":root,"output_extent":output_extent,
                "max_input_bytes":maximum_input,"contract":contract(name,shapes,outputs)}
            entries.append(value)
            return name

        def decoder(name, schema, root, profile, context_capacity, *, dynamic_schema=None, captured=False):
            value = {"operation":name,"entry":"sequence.decode","root":root,"schema":schema,
                "policy":assets[profile["decode_policy"]],"tokenizer":tokenizer,"token_capacity":profile["token_capacity"],
                "context_capacity":context_capacity,"max_input_bytes":maximum_input,"schema_input":dynamic_schema,
                "encode_context":captured,"contract":contract(name,["captured_context"] if captured else ["context_tensor","context_mask"],
                ["complete","values","decode_policy","bounded_search"])}
            entries.append(value)
            return name

        def codec(name, format_, *, input_="media", kernel="media.encode", **settings):
            codecs.append({"operation":name,"program":{"schema":"asterion.codec/1","format":format_,"input":input_,**settings},
                "kernel":kernel,"max_input_bytes":maximum_input,
                "contract":contract(name,["bytes"] if kernel=="media.decode" else [input_,"durations"] if format_ in ("apng","ugoira","mov") else [input_],
                    ["pixels","sourceSha256","native"] if kernel=="media.decode" and format_=="image" else ["bytes","mime","sha256","format"])})
            return name

        def flow(name, profile, native_count, *, root="", source=False):
            shapes={"state":profile["latent_shape"],"time":[1],"native":[1,native_count,spec.context_width],"native_mask":[1,1,1,native_count]}
            if source:
                shapes["source"]=profile["latent_shape"]
            entries.append({"operation":name,"entry":"tensor.flow","root":root,"input_shapes":shapes,
                "steps":profile["steps"],"maximum_steps":profile["maximum_steps"],"max_input_bytes":maximum_input,
                "contract":contract(name,shapes,["state"])})
            return name

        for profile in capacities:
            label=profile["id"]
            prefix="owned/"+label+"/"
            context_capacity=profile["context_capacity"]
            context_shape=[1,context_capacity,spec.context_width]
            context_entry=prefix+"context"
            entries.append({"operation":context_entry,"entry":"sequence.encode","tokenizer":tokenizer,
                "context_capacity":context_capacity,"max_input_bytes":maximum_input,"input_name":"text","text_only":True,
                "contract":contract(context_entry,["text"],["context","mask","tokenCount"])})
            operation="produce/"+label
            native_entries={"context":context_entry}
            plan={"operation":operation,"entries":native_entries,"max_input_bytes":maximum_input,"mode":"creative",
                "export_policy":policy,"contract":contract(operation,["instruction","seed","revision"],["artifacts","objects","outputs","construction","state"])}
            controls=[]
            if item.derivative in ("E01","E02","E04","E05","E06"):
                extent=list(profile["extent"])
                dimensions=3 if item.derivative=="E04" else 1 if item.derivative in ("E05","E06") else 2
                if len(extent)!=dimensions or any(type(n) is not int or n<=0 for n in extent):
                    raise OwnedFault("invalid_resource_profile", "Owned domain extent differs from its actual topology")
                profile={**profile,"latent_shape":[1,spec.latent_channels,*[math.ceil(n/(2**len(spec.codec_widths))) for n in extent]]}
                root="audio" if item.derivative=="E05" else "waveform" if item.derivative=="E06" else ""
                native_entries["codec"]=tensor(prefix+"decode","codec.decode",{"latent":profile["latent_shape"]},root=root,output_extent=extent,outputs=["media"])
                plan.update(extent=extent,latent_shape=profile["latent_shape"],context_shape=context_shape)
                if item.derivative in ("E01","E02","E04"):
                    plan["kind"]="native-visual-flow"
                    native_entries["flow"]=flow(prefix+"flow",profile,context_capacity)
                    native_entries["flow_source"]=flow(prefix+"flow-source",profile,context_capacity,source=True)
                    native_entries["source_codec"]=tensor(prefix+"source-encode","source.animation" if item.derivative=="E04" else "codec.encode",
                        {"media":[1,spec.input_channels,*extent[-2:]]},output_extent=extent,outputs=["latent"])
                    native_entries["source_decode"]=codec(prefix+"source-image","image",kernel="media.decode")
                    native_entries["export"]=codec(prefix+"export","apng" if item.derivative=="E04" else "png",layout="NCTHW" if item.derivative=="E04" else "NCHW",sampleDomain="signed-unit",plays=0)
                    if item.derivative=="E04":
                        controls=[{"id":"duration","label":"Duration","type":"number","minimum":0.001,"units":"seconds","default":profile["duration"]}]
                        native_entries["export_ugoira"]=codec(prefix+"ugoira","ugoira",layout="NCTHW",sampleDomain="signed-unit")
                        native_entries["export_mov"]=codec(prefix+"mov","mov",layout="NCTHW",sampleDomain="signed-unit")
                elif item.derivative=="E05":
                    plan.update(kind="native-score-audio",structure_capacity=profile["token_capacity"],samples=extent[0],sample_rate=spec.sample_rate)
                    native_entries["structure"]=decoder(prefix+"structure",structure_schema(**assets["sound_structure_limits"]),"structure",profile,context_capacity)
                    native_entries["structure_context"]=tensor(prefix+"score-context","sound.context",{"tokens":[1,profile["token_capacity"]],"native":context_shape,"native_mask":[1,1,1,context_capacity]},outputs=["context","mask"])
                    native_entries["flow"]=flow(prefix+"flow",profile,context_capacity+profile["token_capacity"],root=root)
                    native_entries["export"]=codec(prefix+"wav","wav",layout="NCT",sampleDomain="signed-unit",sampleRate=spec.sample_rate,bitDepth=24)
                else:
                    capacity=profile["phone_capacity"]
                    plan.update(kind="native-phonology-voice",phone_capacity=capacity,samples=extent[0],sample_rate=spec.sample_rate)
                    inventory=inventory_record(assets["phone_inventory"],spec.vocabulary)
                    schema=frontend_schema(inventory," "*profile["maximum_transcript_characters"],capacity)
                    native_entries["phonology"]=decoder(prefix+"phonology",schema,"frontend",profile,context_capacity)
                    native_entries["performance"]=tensor(prefix+"performance","voice.performance",{"tokens":[1,capacity],"native":context_shape,"native_mask":[1,1,1,context_capacity]},outputs=["duration","hz","voiced","acoustic"])
                    native_entries["performance_context"]=tensor(prefix+"performance-context","voice.context",{
                        "duration":[1,capacity],"hz":[1,capacity],"voiced":[1,capacity],"acoustic":[1,capacity,spec.context_width],"identity":[1,capacity,spec.context_width],
                        "native":context_shape,"native_mask":[1,1,1,context_capacity],"phone_mask":[1,1,1,capacity]},outputs=["context","mask"])
                    native_entries["flow"]=flow(prefix+"flow",profile,context_capacity+capacity,root=root)
                    native_entries["export"]=codec(prefix+"wav","wav",layout="NCT",sampleDomain="signed-unit",sampleRate=spec.sample_rate,bitDepth=24)
            elif item.derivative=="E03":
                plan["kind"]="native-editable-surface"
                native_entries["structure"]=decoder(prefix+"surface",spatial_schema(profile["surface_limits"]),"native_structure",profile,context_capacity)
                native_entries["export"]=codec(prefix+"glb","glb")
            elif item.derivative=="E07":
                plan.update(kind="native-discourse-document",plan_capacity=profile["token_capacity"])
                memory=NarrativeMemory.from_record({"entities":{},"assertions":{},"events":{}})
                native_entries["plan"]=decoder(prefix+"plan",plan_schema(memory,**assets["discourse_limits"]),"planner",profile,context_capacity)
                native_entries["plan_context"]=tensor(prefix+"plan-context","sequence.context",{"tokens":[1,profile["token_capacity"]],"native":context_shape,"native_mask":[1,1,1,context_capacity]},root="planner",outputs=["context","mask"])
                native_entries["document"]=decoder(prefix+"document",object_schema({"text":{"type":"string","minLength":1,"maxLength":profile["document_bytes"]}}),"",profile,context_capacity+profile["token_capacity"])
                native_entries["export"]=codec(prefix+"text","txt",input_="text")
            elif item.derivative=="E08":
                plan["kind"]="native-perception"
                native_entries["source_decode"]=codec(prefix+"source-image","image",kernel="media.decode")
                native_entries["perception"]=tensor(prefix+"perception","perception",{"image":[1,spec.input_channels,*profile["extent"]],"native":context_shape},
                    outputs=["class_logits","mask_logits","boxes","landmarks","knownness","variance","features"])
            else:
                # The native inference code is part of the E09 file itself;
                # authorized host construction/acquisition supplies filesystem
                # and authority effects after independent provider validation.
                for derivative in (f"K{i:02}" for i in range(1,8)):
                    name=prefix+derivative+"-construction"
                    decoder(name,native_candidate_schema(derivative,**profile["candidate_limits"]),"program",profile,context_capacity,captured=True)
                    plans.append({**plan,"operation":"construct/"+derivative+"/"+label,"kind":"native-file-construction","derivative":derivative,
                        "entries":{"construction":name},"mode":"deterministic",
                        "contract":contract("construct/"+derivative,["evidence","objective","seed"],["nativeCandidate","derivative","evidence","state","sourceRevision","canonicalWrite","acquisitionPerformed"])})
                plan=None
            if plan is not None:
                plans.append(plan)
                source_required=item.derivative=="E08"
                mime=["image/png","image/jpeg","image/webp"] if item.derivative in ("E01","E02","E04","E08") else ["model/gltf-binary"] if item.derivative=="E03" else ["audio/wav","audio/flac","audio/mpeg"] if item.derivative in ("E05","E06") else ["text/plain","text/markdown","application/json"]
                production=assembly.object("production/"+label,"owned:production-interface",{
                    "title":TITLES[item.derivative],"description":configuration["purpose"],"resourceProfile":profile,
                    "actions":{"produce":{"operation":operation,"mode":"creative"}},"actionLabels":{"produce":configuration["action_label"]},
                    "inputSlots":[{"id":"source","label":"Source evidence" if source_required else "Source or reference","acceptedMimeTypes":mime,
                        "extensions":[],"required":source_required,"multiple":False,"maxBytes":profile["maximum_source_bytes"],"nativeRoles":["source"]}],
                    "parameterControls":controls,"nativeStateRetained":True},role="executable.production")
        if item.derivative=="E09":
            assembly.object("production/creator","owned:production-interface",{"title":TITLES[item.derivative],"description":configuration["purpose"],
                "actions":{plan["derivative"]:{"operation":plan["operation"],"mode":"deterministic"} for plan in plans},
                "inputSlots":[{"id":"evidence","label":"Authorized source evidence","acceptedMimeTypes":["image/png","audio/wav","video/mp4","model/gltf-binary","text/plain","application/json"],
                    "extensions":[],"required":False,"multiple":True,"maxBytes":configuration["maximum_evidence_bytes"],"nativeRoles":["evidence"]}],
                "providerEffects":"host-authorized-acquisition-construction-and-publication"},role="executable.production")
        roles=set()
        for study in configuration["studies"]:
            source=actual.get(study["evidence"])
            if source is None or not source.get("native"):
                raise OwnedFault("unavailable_evidence", "Executable study is not materialized authorized native evidence")
            payload=deepcopy(source["native"]["study"])
            mapping={}
            for label,artifact in source["native"]["artifacts"].items():
                if artifact.get("path"):
                    path=Path(artifact["path"]).resolve()
                    authorized=[row for row in evidence if Path(row["path"]).resolve()==path and row["sha256"]==artifact.get("sha256") and row["bytes"]==artifact.get("bytes")]
                    if not authorized:
                        raise OwnedFault("permission_denied", "An Intelligence study artifact path is not a granted source capability")
                mapping[label]=assembly.asset("study/"+study["id"]+"/"+label,artifact)
            for pair in payload.get("comparisons",()):
                for key in ("reference","generated","before","after"):
                    if key in pair:
                        pair[key]["object"]=mapping[pair[key]["object"]]
            for demo in payload.get("demonstrations",()):
                demo["object"]=mapping[demo["object"]]
            studies.append({"id":assembly.identity("study/"+study["id"]),"payload":payload,"operations":study["operations"]})
            roles.update(study["competencies"])
        if STUDY_ROLES[item.derivative]-roles:
            raise OwnedFault("unacquired_studies", "Required actual Intelligence studies are absent", missing=sorted(STUDY_ROLES[item.derivative]-roles))
        assembly.object("evolution/current","owned:evolution-evidence",{"title":"Acquired revision","status":"trained-candidate",
            "evidence":list(item.evidence_roots),"acquisitionComponents":assets.get("acquisition_components",[]),
            "independentAcceptance":"pending","sourceRevision":item.expected_revision,
            "improvements":[],"regressions":[],"boundaries":configuration["declared_boundaries"]},role="executable.evolution")
        assembly.data={"domain":item.derivative,"architecture":spec.record(),"resourceProfiles":capacities,
                       "nativeStructures":configuration["native_structures"],"acquisitionState":"trained_candidate"}
        resolver_native={"namespace":assembly.namespace,"records":assembly.records,"content":assembly.content,
                         "data":assembly.data,"operations":assembly.operations}
        resolver=self.resolver(item,resolver_native,context) if callable(self.resolver) else deepcopy(self.resolver)
        if not resolver:
            raise OwnedFault("unacquired", "Executable lacks its actual human request resolver")
        catalog=resolver.setdefault("catalog",{})
        catalog.update(namespace=assembly.namespace,records={kind:[{"id":identity,"label":record["payload"].get("title",record["type"])} for identity,record in table.items()] for kind,table in assembly.records.items()})
        result={"namespace":assembly.namespace,"records":assembly.records,"content":assembly.content,"data":assembly.data,"operations":assembly.operations,
            "chunks":assembly.chunks,"ownedRoots":sorted(assembly.owned_roots),"exports":assembly.exports,"dependencies":assembly.dependencies,
            "native_entries":entries,"native_codecs":codecs,"production_plans":plans,"studies":studies,"resolver":resolver,
            "profile_export":{"contract":contract("profile",[],["native"]),"policy":policy},"identities":assembly.identities,
            "uncertainty":[{"scope":"empirical product quality","status":"unverified"}]}
        return result
