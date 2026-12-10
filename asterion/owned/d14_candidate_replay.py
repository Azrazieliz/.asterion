"""Actual K07 indexed/sequential replay against E08's original candidate pages."""
from __future__ import annotations

import re

from .contracts import OwnedFault,digest
from .conformance import reserved
from .wp03_visual_trials import eq,exact_measure,ref,step,truth_check


PREFIX="d14-candidate-evidence"
ID=re.compile(r"CH[0-9]{1,18}")


def fail(message):
    raise OwnedFault("incomplete_d14_candidate_replay",message)


def candidate_plan(policy):
    bounds={"pageSize":1024,"pageCount":1024,"evidencePageCount":4096,"maximumEvidencePageBytes":32<<20}
    if (not isinstance(policy,dict) or set(policy)!=set(bounds)
            or any(type(policy[k]) is not int or not 1<=policy[k]<=cap for k,cap in bounds.items())):
        fail("Freeze actual canonical paging and retained E08 compact evidence limits")
    return policy


def candidate_truth(truth,policy,budget=None):
    if (not isinstance(truth,dict) or set(truth)!={"canonicalRoster","frontiers"}
            or not isinstance(truth["frontiers"],dict) or set(truth["frontiers"])!={"A","B"}):
        fail("D14 needs the separately known canonical roster and worked eligible sets")
    roster=truth["canonicalRoster"]
    if (not isinstance(roster,list) or not 7<=len(roster)<=policy["pageSize"]*policy["pageCount"]):
        fail("D14 exact canonical roster does not fit its independent paging grant")
    if budget is not None:
        budget.charge(work=len(roster)*8+16)
    if not all(isinstance(value,str) and ID.fullmatch(value) for value in roster):
        fail("Canonical order comparison uses actual enrolled CH identities")
    ordinals=[int(value[2:]) for value in roster]
    if any(a>=b for a,b in zip(ordinals,ordinals[1:])):
        fail("D14 canonical roster must preserve the independent numerical CH sequence")
    # B's seventh hypothesis is open set, not a CH assignment. This
    # instrument checks the six actual canonical candidates only.
    for label,count in (("A",3),("B",6)):
        admissible=truth["frontiers"][label]
        if (not isinstance(admissible,list) or len(admissible)!=count
                or any(not isinstance(value,str) or value not in roster for value in admissible)
                or len(set(admissible))!=count or [identity for identity in roster if identity in admissible]!=admissible):
            fail("D14 requires the worked three/six independently justified canonical candidates in canonical order")
    return truth


def extend_candidate_recipe(experiment,readers,binding):
    policy=candidate_plan(binding["candidateReplay"])
    complete=next(row for row in experiment["steps"] if row["id"]=="complete")
    complete["artifactSets"]=[{"prefix":PREFIX,"pointer":"/artifacts","mediaType":"application/json",
                              "minimumCount":policy["evidencePageCount"],"maximumCount":policy["evidencePageCount"]}]
    for index in range(policy["evidencePageCount"]):
        readers[f"{PREFIX}-{index}"]={"mediaTypes":["application/json"],"maximumBytes":policy["maximumEvidencePageBytes"]}
    taxonomy=binding["taxonomy"]
    experiment["immutableReceivers"].append("taxonomy")
    for index in range(policy["pageCount"]):
        page=f"canonical-page-{index}"
        previous=None if index==0 else ref(f"canonical-page-{index-1}","/result/next_cursor")
        experiment["steps"].append(step(page,"taxonomy","nativeInvoke",operation="taxonomy.page",
            inputs={"revision":taxonomy["revision"],"limit":policy["pageSize"],"cursor":previous}))
        for raw_subject in range(2):
            stem=f"/records/0/payload/regionSubjects/{raw_subject}"
            for mode in ("indexed","sequential"):
                experiment["steps"].append(step(f"candidate-{mode}-{index}-{raw_subject}","taxonomy",
                    "nativeQuery",operation="candidatePostings",mode=mode,revision=taxonomy["revision"],
                    candidates=ref(page,"/result/entries"),subject=ref("construction",stem+"/identity"),
                    observations=ref("construction",stem+"/observations")))


def candidate_instruments(*,export_policy,max_input_bytes,maximum_elements,output):
    args={"export_policy":export_policy,"max_input_bytes":max_input_bytes,"maximum_elements":maximum_elements}
    root="/conventional/"+output+"/candidateReplay"
    return {
        "canonical_order":exact_measure("D14/actual_canonical_page_order","",[
            truth_check(root+"/observedCatalog","/D14/annotation/candidateReplay/canonicalRoster"),
            eq(root+"/allE08FallbackPagesCanonical",True)],**args),
        "indexed_exhaustive_equivalence":exact_measure("D14/actual_indexed_exhaustive_frontiers","",[
            eq(root+"/exhaustiveAndIndexedAgree",True),eq(root+"/observedE08PriorityPosting",True),
            truth_check(root+"/A","/D14/annotation/candidateReplay/frontiers/A"),
            truth_check(root+"/B","/D14/annotation/candidateReplay/frontiers/B")],**args),
    }


def _rows(values):
    if not isinstance(values,list) or any(not isinstance(row,dict) or not isinstance(row.get("identity"),str) for row in values):
        fail("D14 native page omitted actual candidate identities")
    return [row["identity"] for row in values]


def _projection(value,rows,revision):
    order=_rows(rows)
    frontier=value.get("frontier")
    eliminated=_rows(value.get("eliminated"))
    if not isinstance(frontier,list) or any(not isinstance(identity,str) for identity in frontier):
        fail("D14 native projection did not return an actual candidate frontier")
    accepted,all_projected=set(frontier),set(frontier+eliminated)
    if (value.get("revision")!=revision or value.get("canonicalAuthority")!="pinned-signed-K07"
            or value.get("unknownKnowledgeDoesNotEliminate") is not True or value.get("graphComparisonRequired") is not True
            or value.get("candidateOrder")!=order or len(all_projected)!=len(order)
            or len(frontier)+len(eliminated)!=len(order)
            or all_projected!=set(order) or [identity for identity in order if identity in accepted]!=frontier):
        fail("D14 actual K07 projections must preserve exact candidates and scoped exclusion")
    return frontier


def _e08_pages(native,records,binding,output,member,catalog,budget):
    producer=binding["producer"]
    subject=member["identity"]
    decisions=[row for row in output["interpretations"][0]["identifications"] if row.get("subject")==subject]
    if len(decisions)!=1 or decisions[0].get("pageScanComplete") is not True or decisions[0].get("continuation") is not None:
        fail("D14 actual E08 subject must finish both the index and canonical fallback, never infer from a partial page")
    decision=decisions[0]
    catalog_positions={identity:i for i,identity in enumerate(catalog)}
    roster=set(catalog)
    resources={}
    complete=native["steps"]["complete"]["result"]["artifacts"]
    artifacts=[row for row in complete if row.get("mime")=="application/json"]
    if len(artifacts)!=binding["candidateReplay"]["evidencePageCount"]:
        fail("D14 retained evidence collection does not cover its frozen actual pages")
    for index,handle in enumerate(artifacts):
        budget.charge(work=1)
        record=records[f"{PREFIX}-{index}"]
        resource=handle.get("resource")
        if ((record.get("namespace"),record.get("revision"))!=(producer["namespace"],producer["revision"])
                or record["decoded"].get("decoder")!="independent-strict-json/1"
                or not isinstance(resource,str) or resource in resources):
            fail("D14 evidence pages require actual uniquely retained and independently decoded native bytes")
        resources[resource]=(record["sha256"],record["decoded"]["value"])
    fallback=[]
    candidates=[]
    raw_candidates=[]
    observed_priority=False
    pages=decision.get("candidatePages")
    if not isinstance(pages,list) or not pages:
        fail("D14 native E08 must retain real candidate comparison pages")
    start=0
    scope=pages[0].get("scope")
    for ordinal,page in enumerate(pages):
        budget.charge(work=1)
        observed_hash,value=resources.get(page.get("resource"),(None,None))
        if (value is None or observed_hash!=page.get("sha256")
                or value.get("schema")!="asterion.recognition-evidence-page/1"
                or value.get("kind")!="candidate-comparisons" or value.get("source")!=output["source"]
                or value.get("scope")!=scope or page.get("scope")!=scope or value.get("selection")!=page.get("selection")):
            fail("D14 candidate proof cannot substitute another raw page, subject, or canonical revision")
        selection=value["selection"]
        content=value["content"]
        actual=_rows(content.get("candidates"))
        if (selection!={"reading":0,"subject":subject,"ordinal":ordinal,"count":len(actual),"start":start}
                or content.get("taxonomy")!=binding["taxonomy"]
                or (ordinal==len(pages)-1 and (content.get("pageScanComplete") is not True or content.get("cursor") is not None))
                or (ordinal<len(pages)-1 and content.get("pageScanComplete") is True)):
            fail("D14 native E08 page ordering, source or terminal cursor differed from the retained scan")
        start+=len(actual)
        candidates.extend(actual)
        raw_candidates.extend(content["candidates"])
        for trace in content.get("trace",()):
            ids=_rows(trace.get("page"))
            budget.charge(work=len(ids)*2+1)
            if trace.get("scanOrder")=="positive-K01-postings":
                if observed_priority or fallback or not ids or not set(ids)<=roster or not trace.get("priorityTerm"):
                    fail("D14 positive evidence prioritized a foreign/duplicate scope or lacked actual support")
                observed_priority=True
            elif trace.get("scanOrder")=="complete-catalog-fallback":
                if any(identity not in catalog_positions for identity in ids):
                    fail("D14 E08 canonical fallback introduced an unpinned identity")
                fallback.extend(ids)
            else:
                fail("D14 cannot substitute an unrecognized candidate traversal")
    if fallback!=catalog or len(candidates)!=len(set(candidates)) or decision.get("candidateCount")!=len(candidates):
        fail("D14 E08 fallback omitted/reordered canonical rows or compared duplicate candidates")
    return set(candidates),observed_priority,decision,raw_candidates


def observe_candidates(native,records,binding,annotation,output,members,matched,budget):
    policy=candidate_plan(binding["candidateReplay"])
    taxonomy=binding["taxonomy"]
    result=native["steps"]
    if native["files"].get("taxonomy")!={"namespace":taxonomy["namespace"],"revision":taxonomy["revision"],"profile":"K07"}:
        fail("D14 exhaustive comparator must independently open the same actual signed K07")
    catalog=[]
    eligible=[[],[]]
    used_cursors=set()
    with reserved(budget,4096+(policy["pageSize"]*policy["pageCount"]+policy["evidencePageCount"])*384):
        for index in range(policy["pageCount"]):
            observed=result[f"canonical-page-{index}"]
            page=observed["result"]
            inner=page.get("result",{})
            cursor=inner.get("next_cursor")
            rows=inner.get("entries")
            if (page.get("namespace")!=taxonomy["namespace"] or page.get("revision")!=taxonomy["revision"]
                    or observed["observation"].get("nativeOperation")!="taxonomy.page"
                    or inner.get("revision")!=taxonomy["revision"] or inner.get("canonical_order") is not True
                    or (cursor is None)!=(index==policy["pageCount"]-1)
                    or cursor is not None and (not isinstance(cursor,dict) or set(cursor)!={"revision","query","after"}
                        or cursor["revision"]!=taxonomy["revision"] or not isinstance(cursor["after"],str)
                        or not ID.fullmatch(cursor["after"]))):
                fail("D14 direct native K07 enumeration must finish its actual stable canonical cursor")
            if cursor is not None:
                cursor_digest=digest(cursor)
                if cursor_digest in used_cursors:
                    fail("D14 direct native K07 enumeration repeated a canonical cursor")
                used_cursors.add(cursor_digest)
            catalog.extend(_rows(rows))
            for subject in range(2):
                projections=[]
                for mode in ("indexed","sequential"):
                    actual=result[f"candidate-{mode}-{index}-{subject}"]
                    payload=actual["result"]
                    if actual["observation"].get("operation")!="nativeQuery":
                        fail("D14 must execute the actual native candidate postings route both ways")
                    projections.append(_projection(payload,rows,taxonomy["revision"]))
                left=result[f"candidate-indexed-{index}-{subject}"]["result"]
                right=result[f"candidate-sequential-{index}-{subject}"]["result"]
                if projections[0]!=projections[1] or left.get("eliminated")!=right.get("eliminated") or left.get("families")!=right.get("families"):
                    fail("D14 actual indexed and independent sequential projections disagree on frontier, exclusions or audit")
                eligible[subject].extend(projections[1])
        if len(set(catalog))!=len(catalog):
            fail("D14 authoritative canonical enumeration produced duplicate identities")
        raw=output["regionSubjects"]
        if len(raw)!=2 or len({row.get("identity") for row in raw})!=2:
            fail("D14 actual direct replay does not have the same two independent subject observations")
        projected={"observedCatalog":catalog,"allE08FallbackPagesCanonical":True,
                   "exhaustiveAndIndexedAgree":True,"observedE08PriorityPosting":False}
        for label,(member_index,_) in matched.items():
            member=members[member_index]
            position=next((i for i,row in enumerate(raw) if row==member),None)
            if position is None:
                fail("D14 native grouped subject address differs from the native candidate replay input")
            candidates,priority,decision,rows=_e08_pages(native,records,binding,output,member,catalog,budget)
            if candidates!=set(eligible[position]):
                fail("D14 actual E08 priority/fallback survivors differ from the independent exhaustive native projection")
            projected[label]=eligible[position]
            projected["observedE08PriorityPosting"]|=priority
            if "abstention" in annotation:
                from .d14_abstention import observe_abstention
                projected.setdefault("abstention",{})[label]=observe_abstention(
                    output,member,decision,rows,annotation["abstention"],budget)
        return projected
