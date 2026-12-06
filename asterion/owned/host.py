"""Existing-host execution of explicitly granted owned File Creator tasks.

This is a runtime component, not an application/service. Filesystem, evidence,
training and publication authorities are passed by the actual authorized host;
native file inputs cannot manufacture them. Native inference/control code and
the complete provider source are pinned in the E09 owned source closure.
"""
from __future__ import annotations

from dataclasses import asdict
from pathlib import Path

from .contracts import OwnedFault, digest
from .creator import Creator, OwnedModelProvider, WorkItem, CollectionJobs
from .package import OwnedNeutralMaterializer
from .executable_providers import ExecutableNativeConstructor
from .structured import DecodePolicy
from .tokenization import ByteTokenizer


class NativeIndependentVerifier:
    def __init__(self, context, contract, *, candidate_namespace, candidate_revision, request_role="candidate", result_role="verification"):
        self.context, self.contract = context, contract
        matches=[offer for offer in context.offers if offer.contract==contract]
        if len(matches)!=1 or matches[0].owner==candidate_namespace or matches[0].revision==candidate_revision:
            raise OwnedFault("circular_evaluation", "Construction verifier must be an actual independent pinned native authority")
        self.offer=matches[0]
        self.revision=self.offer.revision
        self.request_role,self.result_role=request_role,result_role

    def verify(self, item, candidate, budget):
        # Host paths and signing controls are not passed into another file.
        native=candidate["native"]
        request={"derivative":item.derivative,"identity":item.identity,"mode":item.mode,"expectedRevision":item.expected_revision,
            "authority":item.authority,"obligations":list(item.obligations),"evidence":list(item.evidence_roots),
            "native":{key:native[key] for key in ("namespace","records","content","data","operations")},
            "modelRevision":candidate.get("owned_model_revision"),"candidateDigest":digest({"native":native["records"],"data":native["data"]})}
        result=self.context.invoke(self.contract,{self.request_role:request})[self.result_role]
        if result.get("verifier")!=self.revision or result.get("independent") is not True:
            raise OwnedFault("invalid_verifier", "Independent construction mechanism did not return its actual pinned witness")
        return result


class FileCreatorRuntime:
    """All-sixteen provider registry and concrete neutral publication pathway."""
    def __init__(self, bundle, context, *, native_library, native_session, authority, evidence_resolver,
                 corpus_resolver, candidate_root, resolver_factory, representation_producers,
                 representation_resolver, publication_resolver, association_committer, verifier_factory,
                 worker_context_factory=None):
        from ..knowledge_providers import E09KnowledgeAcquirer, KnowledgeProvider
        if bundle.model.spec.profile!="E09":
            raise OwnedFault("incompatible_provider", "Ordinary File Creator needs its acquired E09 owned intelligence")
        if authority.get("executionAuthorized") is not True or authority.get("constructionGrant") is not True:
            raise OwnedFault("permission_denied", "File Creator execution requires the separately authorized host phase")
        if bundle.manifest["state"]!="accepted" and authority.get("candidateEvaluationGrant") is not True:
            raise OwnedFault("unvalidated", "Unaccepted E09 construction requires explicit candidate-evaluation scope")
        self.bundle,self.context=bundle,context
        self.library,self.session,self.authority=native_library,native_session,dict(authority)
        self.publication_resolver,self.association_committer=publication_resolver,association_committer
        self.verifier_factory=verifier_factory
        self.worker_context_factory=worker_context_factory
        assets=bundle.manifest["owned_assets"]
        tokenizer=ByteTokenizer(assets["tokenizer"]["merges"])
        acquirer=E09KnowledgeAcquirer(bundle,tokenizer,DecodePolicy(**assets["knowledge_decode_policy"]),decode_limits=assets["knowledge_decode_limits"])
        self.providers={}
        for derivative in (f"K{i:02}" for i in range(1,8)):
            self.providers[derivative]=KnowledgeProvider(derivative,evidence_resolver,acquirer=acquirer,
                resolver=resolver_factory,representation_producers=representation_producers.get(derivative,{}),
                representation_resolver=representation_resolver)
        constructor=ExecutableNativeConstructor(resolver=resolver_factory,evidence_resolver=evidence_resolver)
        for derivative in (f"E{i:02}" for i in range(1,10)):
            self.providers[derivative]=OwnedModelProvider(derivative,corpus_resolver,Path(candidate_root)/derivative,constructor)

    def creator(self, item, *, context=None, session=None):
        context=self.context if context is None else context
        session=self.session if session is None else session
        publication=self.publication_resolver(item,self.authority)
        envelope=publication["construction"]
        if envelope["namespace"]!=item.objective["namespace"] or item.authority!=envelope["namespace"]:
            raise OwnedFault("permission_denied", "Host construction authority differs from the independent target file")
        if item.derivative.startswith("E") and self.authority.get("trainingAuthorized") is not True:
            raise OwnedFault("permission_denied", "Owned model acquisition/training requires its separate explicit phase grant")
        materializer=OwnedNeutralMaterializer(self.library,envelope,self.association_committer,
            session=session,registration=publication.get("registration"))
        verifier=self.verifier_factory(item,context)
        return Creator(self.bundle,context,self.providers,materializer,verifier)

    def construct(self, item, *, context=None, session=None):
        item=WorkItem(**item) if isinstance(item,dict) else item
        before=self.bundle.parameter_digest()
        result=self.creator(item,context=context,session=session).construct(item)
        if self.bundle.parameter_digest()!=before:
            raise OwnedFault("receiver_adaptation", "Constructing another independent file changed the E09 producer")
        return result

    def maintain_collection(self, journal, taxonomy, *, query_page, make_item, now, associate, cancelled, parallelism, lease_seconds):
        """Ordinary unattended scale path; no special corpus is selected here."""
        if taxonomy["revision"]!=self.context.pins.get(taxonomy["namespace"]):
            raise OwnedFault("stale_receipt", "Collection maintenance requires the actual pinned taxonomy")
        jobs=CollectionJobs(journal)
        jobs.enumerate(taxonomy["namespace"],taxonomy["revision"],query_page,make_item)
        if parallelism>1 and self.worker_context_factory is None:
            raise OwnedFault("unavailable_resource", "Concurrent collection work requires separately scoped native sessions and budgets")
        # Each worker receives the same immutable acquired E09 model but an
        # independent work item, authority envelope, publisher and verifier.
        runtime=self
        class Worker:
            def __init__(self):
                self.context,self.session=(runtime.context,runtime.session) if runtime.worker_context_factory is None else runtime.worker_context_factory()
                if parallelism>1 and (self.context is runtime.context or self.context.budget is runtime.context.budget or self.session is runtime.session):
                    raise OwnedFault("invalid_scope", "Concurrent workers cannot share a mutable native session or resource budget")
                if self.context.pins!=runtime.context.pins or self.context.grants!=runtime.context.grants:
                    raise OwnedFault("stale_receipt", "Worker context does not preserve the exact collection authority and source pins")
            def construct(self,item):
                return runtime.construct(item,context=self.context,session=self.session)
        return jobs.run(Worker,now,parallelism=parallelism,lease_seconds=lease_seconds,associate=associate,cancelled=cancelled)
