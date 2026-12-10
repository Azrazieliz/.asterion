"""Durable publication through the existing native host, with explicit owners.

No transport, account, directory, trust root or signing capability is inferred.
Participants are actual independently configured native publication journals.
The host may supply already-authorized remote transports with the same request
boundary; an unavailable participant remains pending and is never simulated.
"""
from __future__ import annotations

from copy import deepcopy
from .store import Fault, require


class NativeParticipant:
    def __init__(self, library, authorized_envelope):
        self.library = library
        self.options = deepcopy(authorized_envelope)
        self.identity = self.options.get("participant")
        require(isinstance(self.identity, str) and self.identity, "E_TYPE", "Participant identity is required")
        require(self.options.get("transactionGrant") is True, "E_PERMISSION", "Publication participant needs its host grant")

    def request(self, operation, **arguments):
        return self.library.transaction({**self.options, **arguments, "operation": operation})

    def proposal_digest(self, proposal):
        return self.request("proposalDigest", proposal=proposal)["proposalDigest"]

    def authorize(self, proposal, *, owner, signing_key_file):
        """Append a real owner signature to the exact full proposed revision set."""
        result = deepcopy(proposal)
        proof = self.request("signProposal", namespace=owner,
                             signingKeyFile=str(signing_key_file), proposal=result)["proof"]
        grants = result.setdefault("authority", {}).setdefault("grants", [])
        existing = next((grant for grant in grants if grant["namespace"] == owner), None)
        if existing is not None:
            require(existing["proof"] == proof, "E_CONFLICT", "An owner grant changed for the same proposal")
        else:
            grants.append({"namespace": owner, "proof": proof})
            grants.sort(key=lambda grant: grant["namespace"])
        return result

    def prepare(self, proposal):
        return self.request("prepare", proposal=proposal)["proposalDigest"]

    def attest_staged_decision(self, transaction, *, owner, signing_key_file):
        """Seal exact staged acceptance using a separately granted participant key."""
        return self.request("attestDecisionAcceptance", transaction=transaction,
                            namespace=owner, signingKeyFile=str(signing_key_file))

    def apply_decision(self, receipt):
        prepared = self.request("prepared", transaction=receipt["transaction"])
        if not prepared["prepared"]:
            require(receipt["decision"] == "abort", "E_INTEGRITY", "A committed participant has no durable prepare")
            return {"status": "not_prepared", "decision": "abort"}
        require(prepared["proposalDigest"] == receipt["proposal_digest"], "E_INTEGRITY", "Decision targets a different proposal")
        return self.request("decide", receipt=receipt)


class NativeCoordinator:
    """Signed two-phase publication; retries replay the durable common decision."""
    def __init__(self, journal: NativeParticipant, *, namespace, signing_key_file):
        self.journal = journal
        self.namespace = namespace
        self.signing_key_file = str(signing_key_file)

    def _sign(self, operation, **body):
        return self.journal.request(operation, namespace=self.namespace,
                                    signingKeyFile=self.signing_key_file, **body)["proof"]

    def coherent_current(self, transaction, participants):
        """Resolve one actual signed joint decision before reading current pins.

        The native boundary verifies all configured stores, immutable proposals,
        authority, candidate closures and delivery/currentness. A prepared or
        unreachable store raises E_PENDING; this method never labels a partial
        set of local CURRENT files as a coherent product view. Historical opens
        use explicit file/revision pins independently of this operation.
        """
        bindings = {}
        for identity, participant in sorted(dict(participants).items()):
            require(participant.identity == identity, "E_AUTHORITY", "Current-reader participant identity differs")
            options = getattr(participant, "options", None)
            require(isinstance(options, dict) and isinstance(options.get("files"), dict)
                    and isinstance(options.get("journal"), str),
                    "E_PENDING", "Current-reader source journal and files are not locally bound")
            bindings[identity] = {"journal": options["journal"], "files": deepcopy(options["files"])}
        require(bindings, "E_DEPENDENCY", "A joint current read requires its real participants")
        return self.journal.request("coherentState", transaction=transaction,
                                    coordinatorJournal=self.journal.options["journal"],
                                    participants=bindings)

    def _current_assessment(self, transaction, decision, participants, pending):
        # Finished delivery says an outcome was applied, not that those same
        # revisions are still selected. Resolve actual signed participants
        # and witnesses separately, without undoing any successful delivery.
        if decision != "commit":
            return {"status": "not_applicable", "claimsCurrent": False}
        if pending:
            return {"status": "reconciliation_pending", "claimsCurrent": False, "code": "E_PENDING"}
        try:
            current = self.coherent_current(transaction, participants)
        except Fault as error:
            status = {"E_UNAVAILABLE": "source_unavailable", "E_AUTHORITY": "authority_unverified",
                      "E_PERMISSION": "authority_unverified", "E_CONFLICT": "reconciliation_conflict",
                      "E_INTEGRITY": "invalid", "E_STALE": "stale"}.get(error.code, "reconciliation_pending")
            return {"status": status, "claimsCurrent": False, "code": error.code}
        except OSError:
            return {"status": "source_unavailable", "claimsCurrent": False, "code": "E_UNAVAILABLE"}
        if (not isinstance(current,dict) or current.get("status") != "coherent_current"
                or current.get("transaction") != transaction or current.get("claimsCurrent") is not True
                or not isinstance(current.get("heads"),dict) or not current["heads"]
                or not isinstance(current.get("commonDecisionDigest"),str) or not current["commonDecisionDigest"]):
            return {"status": "invalid", "claimsCurrent": False, "code": "E_INTEGRITY"}
        return {"status": "current_verified", "claimsCurrent": True,
                "heads": current["heads"], "commonDecisionDigest": current["commonDecisionDigest"]}

    def publish(self, proposals, participants):
        participants = dict(participants)
        require(set(proposals) == set(participants) and proposals,
                "E_DEPENDENCY", "Every proposed store requires its actual participant")
        require(all(participants[key].identity == key for key in participants),
                "E_AUTHORITY", "Participant identities differ from the signed proposal map")
        transaction_ids = {proposal["id"] for proposal in proposals.values()}
        require(len(transaction_ids) == 1, "E_TYPE", "Joint publication has one transaction identity")
        transaction = next(iter(transaction_ids))
        for proposal in proposals.values():
            require(proposal.get("coordinator") == self.namespace,
                    "E_AUTHORITY", "Each owner must authorize this coordinator")
        proposal_digests = {key: participants[key].proposal_digest(proposals[key]) for key in sorted(participants)}
        prior = self.journal.request("coordinatorDecision", transaction=transaction)
        failures = []
        if prior["found"]:
            record = prior["record"]
            require(record["body"]["proposals"] == proposal_digests and record["coordinator"] == self.namespace,
                    "E_CONFLICT", "A durable transaction identity cannot be reused")
        else:
            votes = {}
            decision = "commit"
            for key in sorted(participants):
                try:
                    vote = participants[key].prepare(proposals[key])
                    require(vote == proposal_digests[key], "E_INTEGRITY", "Prepared vote changed proposal")
                    votes[key] = vote
                except (Fault, OSError) as error:
                    # A lost acknowledgement can conceal a durable prepare.
                    # ABORT is sent to every named participant and retained
                    # for later recovery, including unreachable participants.
                    decision = "abort"
                    failures.append({"participant": key, "stage": "prepare", "error": str(error)})
                    break
            body = {"transaction": transaction, "decision": decision,
                    "proposals": proposal_digests, "votes": votes}
            record = {"coordinator": self.namespace, "body": body,
                      "proof": self._sign("signCoordinator", body=body)}
            self.journal.request("recordCoordinator", record=record)
        results, pending = {}, []
        for key in sorted(participants):
            receipt = {"transaction": transaction, "proposal_digest": proposal_digests[key],
                       "coordinator": self.namespace, "decision": record["body"]["decision"],
                       "participants": proposal_digests, "signature": None}
            receipt["signature"] = self._sign("signDecision", receipt=receipt)
            try:
                results[key] = participants[key].apply_decision(receipt)
            except (Fault, OSError) as error:
                pending.append({"participant": key, "stage": "decision_delivery", "error": str(error)})
        decision = record["body"]["decision"]
        assessment = self._current_assessment(transaction, decision, participants, pending)
        return {"transaction": transaction, "decision": decision,
                "durableDecision": record, "participants": results, "pending": pending,
                "prepareFailures": failures, "complete": not pending,
                "currentCoherent": assessment["claimsCurrent"], "currentConsistency": assessment}

    def recover(self, transaction, participants):
        """Roll forward a durable decision without repeating a training or edit."""
        prior = self.journal.request("coordinatorDecision", transaction=transaction)
        require(prior["found"], "E_PENDING", "Coordinator has no durable decision; prepared owners remain reserved")
        record = prior["record"]
        require(record["coordinator"] == self.namespace, "E_AUTHORITY", "Recovery coordinator differs")
        proposals = record["body"]["proposals"]
        results, pending = {}, []
        for key, proposal_digest in sorted(proposals.items()):
            if key not in participants:
                pending.append({"participant": key, "reason": "source_unavailable"})
                continue
            receipt = {"transaction": transaction, "proposal_digest": proposal_digest,
                       "coordinator": self.namespace, "decision": record["body"]["decision"],
                       "participants": proposals, "signature": None}
            receipt["signature"] = self._sign("signDecision", receipt=receipt)
            try:
                results[key] = participants[key].apply_decision(receipt)
            except (Fault, OSError) as error:
                pending.append({"participant": key, "reason": str(error)})
        decision = record["body"]["decision"]
        assessment = self._current_assessment(transaction, decision, participants, pending)
        return {"transaction": transaction, "decision": decision,
                "participants": results, "pending": pending, "complete": not pending,
                "currentCoherent": assessment["claimsCurrent"], "currentConsistency": assessment}
