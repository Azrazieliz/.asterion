"""G11 Writer production in a fresh ordinary session after Creator closes.

The independently held-out brief goes only to the actual published Writer.
This route establishes exact transport, owned dispatch and text/codec agreement;
literary, factual and causal acceptance still requires its separate evaluator.
"""
from __future__ import annotations

from dataclasses import replace
from hashlib import sha256
import os
from pathlib import Path
import stat
from tempfile import TemporaryDirectory
import time

from .contracts import OwnedFault, digest
from .conformance import decode_document, reserved


KIND = "g11CleanWriting"
OUTPUT = "g11-independent-clean-writing"


def _fail(message):
    raise OwnedFault("invalid_g11_clean_writing", message)


def validate_step(step, capture, producer):
    fields = {"id", "file", "kind", "created", "writing"}
    if (not isinstance(step,dict) or set(step)!=fields or step["kind"]!=KIND
            or step["file"]!=producer or step["created"]!={"observedStep":capture,"pointer":""}):
        _fail("Clean Writer trial selects exactly its independently captured Creator output")
    writing = step["writing"]
    if not isinstance(writing,dict) or set(writing)!={"operation","inputs","seed"}:
        _fail("Clean Writer invokes an exact ordinary held-out production export")
    operation, inputs = writing["operation"], writing["inputs"]
    if (not isinstance(operation,str) or not operation.startswith("produce/") or operation.count("/")!=1
            or operation=="produce/" or len(operation)>256 or not isinstance(inputs,dict)
            or not isinstance(inputs.get("instruction"), str) or not inputs["instruction"].strip()
            or "revision" in inputs or "namespace" in inputs or "seed" in inputs
            or inputs.get("realizationMode","learned")!="learned" or inputs.get("documentAction","create")!="create"
            or inputs.get("outputFormat","txt")!="txt" or any(inputs.get(field) is not None for field in
                ("originalText","documentSource","memoryHandle","factualSources","documentPlan","writingPlanChoice"))):
        _fail("Clean Writer must use its ordinary learned standalone creation path and plaintext codec")
    return writing


def _copy_verified(artifact, source_path, destination, maximum, runner, deadline):
    if type(artifact.size) is not int or not 0 < artifact.size <= maximum:
        _fail("The exact created Writer exceeds the separately granted ordinary package extent")
    descriptor = os.open(source_path, os.O_RDONLY | getattr(os,"O_NOFOLLOW",0))
    with os.fdopen(descriptor,"rb") as source, destination.open("xb") as target, reserved(runner.budget, 128 << 10):
        before = os.fstat(source.fileno())
        if not stat.S_ISREG(before.st_mode) or before.st_size != artifact.size:
            _fail("The exact captured Writer is no longer an admitted ordinary file")
        fingerprint = sha256()
        count = 0
        while block := source.read(min(65536, artifact.size - count + 1)):
            if time.monotonic() >= deadline:
                _fail("The clean Writer admission exceeded the frozen wall grant")
            runner.budget.charge(work=len(block), output=len(block))
            count += len(block)
            if count > artifact.size:
                _fail("The exact captured Writer changed extent during isolation")
            target.write(block)
            fingerprint.update(block)
        after = os.fstat(source.fileno())
        identity = lambda st: (st.st_dev,st.st_ino,st.st_size,st.st_mtime_ns,st.st_ctime_ns)
        if count!=artifact.size or fingerprint.hexdigest()!=artifact.sha256 or identity(before)!=identity(after):
            _fail("The ordinary Writer copy differs from the independently retained package bytes")


def _request(writing, revision):
    return {"method":"nativeInvoke","operation":writing["operation"],"revision":revision,"seed":writing["seed"],
        "inputs":{**writing["inputs"],"revision":revision,"seed":writing["seed"],"outputFormat":"txt",
            "realizationMode":"learned","documentAction":"create"}}


def _observe_text(native, maximum, budget):
    value = native.get("result")
    if not isinstance(value,dict) or value.get("state")!="unaccepted-candidate":
        _fail("No actual ordinary E07 discourse construction was returned")
    assets, objects, outputs = (value.get(name) for name in ("artifacts","objects","outputs"))
    if (not isinstance(assets,list) or len(assets)!=1 or not isinstance(objects,list) or len(objects)!=2
            or not isinstance(outputs,list) or len(outputs)!=1 or not all(isinstance(row,dict) for row in [*objects,*assets])):
        _fail("Ordinary E07 must expose its exact text artifact and separate native result and construction")
    art = assets[0]
    output = next((row for row in objects if row.get("id")==outputs[0] and row.get("type")=="media:text"), None)
    construction = next((row for row in objects if row.get("id")==value.get("construction")
                         and row.get("type")=="owned:E07-construction"), None)
    if output is None or construction is None or not isinstance(output.get("payload"),dict) or not isinstance(construction.get("payload"),dict):
        _fail("Ordinary E07 omitted its typed native discourse objects")
    text, body = output["payload"], construction["payload"]
    encoded = art.get("bytes", {})
    octets = encoded.get("nativeBytes") if isinstance(encoded,dict) else None
    if (art.get("mime")!="text/plain" or art.get("construction")!=construction["id"]
            or text.get("construction")!=construction["id"] or text.get("resource")!=art.get("id")
            or not isinstance(octets,list) or not 0<len(octets)<=maximum
            or not isinstance(body.get("causalTrace"),dict) or not isinstance(body.get("plan"),dict)
            or not isinstance(body.get("tokens"),list) or not body["tokens"]):
        _fail("Ordinary E07 must expose the actual conventional text and operative learned discourse state")
    budget.charge(work=len(octets))
    if any(type(octet) is not int or not 0<=octet<=255 for octet in octets):
        _fail("Ordinary E07 returned a malformed conventional text byte stream")
    with reserved(budget,len(octets)*8+4096):
        raw=bytes(octets)
        fingerprint=sha256(raw).hexdigest()
        decoded=decode_document(raw,"text/plain",budget,maximum_decoded_bytes=maximum)
        literal=decoded.get("text")
        if (not isinstance(literal,str) or not literal.strip() or fingerprint!=art.get("sha256")
                or literal!=text.get("text") or literal!=body.get("text")):
            _fail("Independently decoded text bytes differ from the actual native document and discourse construction")
        return {"text":literal,"textSha256":fingerprint,"textBytes":len(raw),
            "documentId":output["id"],"constructionId":construction["id"],
            "eventPlan":body["plan"],"causalTrace":body["causalTrace"],
            "qualityEstablished":False}


def execute(runner, role, step, results, artifacts, deadline):
    from .native_experiments import ExperimentFile, NativeExperimentSession
    capture = step.get("created", {}).get("observedStep")
    writing = validate_step(step,capture,role)
    row = results.get(capture,{})
    observed, record = row.get("result",{}), row.get("observation",{})
    creator = runner.files[role]
    profile, namespace, revision = (observed.get(key) for key in ("profile","namespace","revision"))
    if (runner.primary!=role or creator.profile!="E09" or profile!="E07" or not namespace or not revision
            or namespace==creator.namespace or runner.capture_root is None or runner._closed
            or record.get("operation")!="independent_created_package" or record.get("file")!=role):
        _fail("An actual separate Writer package must be independently captured before clean use")
    target=creator.created_package_targets.get(record.get("targetGrant"))
    artifacts_for_source=[art for art in artifacts.values() if
        (art.namespace,art.revision,art.sha256,art.size)==(namespace,revision,observed.get("sha256"),observed.get("size"))]
    if (target is None or target.namespace!=namespace or target.profile!="E07" or len(artifacts_for_source)!=1
            or any(art.resource is not None for art in artifacts.values())):
        _fail("Clean Writer requires one physical output and no still-live producer resources")
    physical=artifacts_for_source[0]
    source=target.validate(creator.writable_root)
    if physical.path!=str(source):
        _fail("Clean Writer copy is not the independent physical observation destination")
    trust=creator.options.get("trustedKeys", {})
    if not isinstance(trust,dict) or not trust.get(namespace):
        _fail("Clean Writer has no independently allocated target public trust")
    options={"trustedKeys":{namespace:trust[namespace]},"revokedKeys":creator.options.get("revokedKeys",()),
             "minimumEpochs":{namespace:creator.options.get("minimumEpochs",{}).get(namespace,0)}}
    with TemporaryDirectory(prefix="asterion-g11-writer-",dir=runner.capture_root) as private:
        path=Path(private)/"observed.asterion"
        _copy_verified(physical,source,path,min(target.maximum_bytes,runner.grant.read_bytes),runner,deadline)
        for opened in tuple(runner.sessions):
            runner._close_file(opened)
        if runner.sessions:
            _fail("Clean Writer must not retain an open Creator or any other producer session")
        left=int(deadline-time.monotonic())
        if left <= 0:
            _fail("No frozen wall allowance remains for ordinary Writer operation")
        grant=replace(runner.grant,wall_seconds=min(left,runner.grant.wall_seconds),maximum_steps=1)
        file=ExperimentFile(path,namespace,revision,"E07",options)
        with NativeExperimentSession(runner.library,{"writer":file},primary="writer",grant=grant,budget=runner.budget,
                phase_grants=runner.phase_grants) as child:
            recipe={"schema":"asterion.native-experiment/1","steps":[{"id":"write","file":"writer","request":_request(writing,revision)}]}
            with child.run(recipe) as trial:
                dispatched=trial.native_state["steps"]["write"]
                observation=dispatched["observation"]
                if (observation.get("actualNativeDispatch") is not True or observation.get("nativeOperation")!=writing["operation"]
                        or observation.get("sourceNamespace")!=namespace or observation.get("sourceRevision")!=revision):
                    _fail("Clean Writer produced no actual ordinary dispatch from the exact published file")
                text=_observe_text(dispatched["result"],grant.output_bytes,runner.budget)
                result={"namespace":namespace,"revision":revision,"profile":"E07","sourceSha256":physical.sha256,
                    "creatorActive":False,"ordinaryReadOnlyOpening":True,"textObservation":text}
                proof={"operation":KIND,"source":capture,"requestDigest":observation["requestDigest"],
                    "resultDigest":observation["resultDigest"],"actualNativeDispatch":True,
                    "nativeReceipt":observation["nativeReceipt"],"nativeBudget":observation["nativeBudget"],
                    "wallNanoseconds":observation["wallNanoseconds"]}
                return result,proof


def observe_retained(outcome, route, budget):
    row=outcome.native_state.get("steps",{}).get(route["clean"],{})
    created=outcome.native_state.get("steps",{}).get(route["capture"],{}).get("result",{})
    result,proof=row.get("result",{}),row.get("observation",{})
    text=result.get("textObservation",{})
    if (result.get("namespace")!=route["namespace"] or result.get("revision")!=created.get("revision")
            or result.get("profile")!="E07" or result.get("sourceSha256")!=created.get("sha256")
            or result.get("creatorActive") is not False or result.get("ordinaryReadOnlyOpening") is not True
            or proof.get("operation")!=KIND or proof.get("source")!=route["capture"]
            or proof.get("actualNativeDispatch") is not True
            or proof.get("requestDigest")!=digest(_request(route["writing"],result["revision"]))
            or text.get("qualityEstablished") is not False):
        _fail("Retained clean Writer output differs from its actual captured file and held-out operation")
    literal=text.get("text")
    if not isinstance(literal,str) or not literal.strip() or not isinstance(text.get("eventPlan"),dict) or not isinstance(text.get("causalTrace"),dict):
        _fail("Retained Writer result has no actual independently observed text and causal state")
    with reserved(budget,len(literal)*4+1024):
        raw=literal.encode("utf-8")
        budget.charge(work=len(raw))
        if text.get("textBytes")!=len(raw) or text.get("textSha256")!=sha256(raw).hexdigest():
            _fail("Retained Writer presentation does not match the independently observed bytes")
    return {**result,"dispatch":proof}
