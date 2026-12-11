//! Candidate-conditioned likelihoods for one jointly observed canonical cue group.
//! This is an independently assessed numerical fit, not a recognition decision.
use crate::{owned_inference::Budget,Result};
use serde_json::{json,Value};
use std::{collections::{BTreeMap,BTreeSet},sync::atomic::AtomicBool};

const POLICY:&str="asterion.pregraph-group-likelihood-policy/1";
const CASE:&str="asterion.d14-pregraph-candidate-case/1";
const PHASES:[&str;3]=["fit","selection","evaluation"];

fn text(v:&Value)->Result<&str>{
    v.as_str().filter(|s|!s.is_empty()&&s.len()<=256).ok_or_else(||"E_TYPE: bounded evidence identity".into())
}
fn sha(v:&Value)->Result<&str>{
    let s=text(v)?;
    if s.len()==64&&s.bytes().all(|c|c.is_ascii_digit()||matches!(c,b'a'..=b'f')){Ok(s)}
    else{Err("E_INTEGRITY: exact SHA-256 pin required".into())}
}
fn n(v:&Value)->Result<usize>{Ok(usize::try_from(v.as_u64().ok_or("E_TYPE: exact positive bound")?)?)}
fn unit(v:&Value)->Result<f64>{
    v.as_f64().filter(|p|0.<*p&&*p<1.).ok_or_else(||"E_TYPE: probability bound must be inside (0,1)".into())
}
fn pin(value:&Value,mechanism:bool)->Result<&str>{
    let owner=text(&value["namespace"])?;
    sha(&value["revision"])?;
    if mechanism{text(&value["mechanism"])?;}
    if value.as_object().is_none_or(|o|o.len()!=(if mechanism{3}else{2})){
        return Err("E_TYPE: exact recognition evidence revision scope".into());
    }
    Ok(owner)
}
fn rate(cells:&[[usize;2];3],total:&[[usize;2];3],phase:usize,class:usize)->f64{
    cells[phase][class]as f64/total[phase][class]as f64
}

pub(super) fn fit(rows:&Value,policy:&Value,b:&mut Budget,c:&AtomicBool)->Result<Value>{
    if policy["schema"]!=POLICY{return Err("E_TYPE: exact grouped candidate likelihood policy".into())}
    let producer=pin(&policy["producer"],true)?;
    let taxonomy=pin(&policy["taxonomy"],false)?;
    let reviewer=pin(&policy["reviewer"],false)?;
    if producer==taxonomy||producer==reviewer||taxonomy==reviewer{
        return Err("E_AUTHORITY: producer, K07 and independent reviewer must be distinct".into());
    }
    let maximum_rows=n(&policy["maximumCases"])?;
    let maximum_patterns=n(&policy["maximumPatterns"])?;
    let minimum=[n(&policy["minimumClassWorks"]["fit"])?,n(&policy["minimumClassWorks"]["selection"])?,
        n(&policy["minimumClassWorks"]["evaluation"])?];
    let alpha=unit(&policy["simultaneousErrorProbability"])?;
    let tolerance=unit(&policy["maximumConditionalError"])?;
    let families=policy["orderedFamilies"].as_array().filter(|v|!v.is_empty()).ok_or("E_SCOPE: ordered calibrated subject families")?;
    let inputs=rows.as_array().filter(|v|!v.is_empty()&&v.len()<=maximum_rows).ok_or("E_EVIDENCE: bounded signed cases")?;
    if maximum_patterns==0||maximum_patterns>maximum_rows||minimum.iter().any(|&v|v==0||v>maximum_rows)||
       families.len()>n(&policy["maximumFamilies"])?{
        return Err("E_RANGE: bounded categorical group and independent class support".into());
    }
    b.reserve(u64::try_from(families.len())?.checked_mul(512).ok_or("E_LIMIT: family index memory")?)?;
    let mut scoped=BTreeMap::new();
    for (index,family) in families.iter().enumerate(){
        b.charge(1,c)?;
        if scoped.insert(text(&family["family"])?,(index,sha(&family["calibration"])?)).is_some(){
            return Err("E_SCOPE: duplicate group family".into());
        }
    }

    let mut work=BTreeSet::new();
    let mut originals=BTreeSet::new();
    let mut adjudications=BTreeSet::new();
    let mut apertures=BTreeSet::new();
    let mut records=BTreeSet::new();
    let mut evidence_groups=BTreeSet::new();
    let mut patterns=BTreeMap::<Vec<bool>,[[usize;2];3]>::new();
    let mut totals=[[0usize;2];3];
    for input in inputs{
        b.charge(8,c)?;
        let case=&input["case"];
        let partition=text(&input["partition"])?;
        let phase=PHASES.iter().position(|name|*name==partition).ok_or("E_EVIDENCE: frozen disjoint fitting partitions")?;
        if case["schema"]!=CASE||case["bound"]!=true||case["cueGroupsAdditive"]!=false||
            case["posteriorAsserted"]!=false||case["exclusionAuthority"]!=false||
            case["producer"]!=policy["producer"]||case["taxonomy"]!=policy["taxonomy"]||
            input["reviewer"]!=policy["reviewer"]{
            return Err("E_EVIDENCE: actual pinned same-aperture candidate observation required".into());
        }
        let ch=text(&case["candidate"])?;
        if !ch.strip_prefix("CH").is_some_and(|s|!s.is_empty()&&s.len()<=18&&s.bytes().all(|b|b.is_ascii_digit())){
            return Err("E_IDENTITY: candidate-conditioned fitted cases require canonical identities".into());
        }
        let label=if case["label"].as_bool().ok_or("E_EVIDENCE: blind independent identity outcome")?{1}else{0};
        b.reserve(1024)?;
        if !work.insert(sha(&case["work"])?)||!originals.insert(sha(&case["originalSha256"])?)||
           !adjudications.insert(sha(&case["reviewEvidence"])?)||!apertures.insert(sha(&case["jointSubjectAperture"])?)||
           !records.insert(sha(&input["signedRecordDigest"])?){
            return Err("E_EVIDENCE: reused original, work, subject aperture or independent adjudication".into());
        }
        let cues=case["orderedJointPattern"].as_array().ok_or("E_EVIDENCE: actual canonical cue group")?;
        let groups=case["sourceEvidenceGroups"].as_object().ok_or("E_EVIDENCE: exact cue lineage groups")?;
        if cues.len()!=groups.len()||cues.is_empty()||cues.len()>n(&policy["maximumFamilies"])?{
            return Err("E_SCOPE: bounded grouped cue lineage and roster".into());
        }
        let case_bytes=u64::try_from(cues.len())?.checked_mul(512).ok_or("E_LIMIT: grouped case working set")?;
        b.reserve(case_bytes)?;
        let mut complete=Vec::new();
        let mut local_families=BTreeSet::new();
        let mut local_groups=BTreeSet::new();
        for cue in cues{
            b.charge(1,c)?;
            let family=text(&cue["family"])?;
            if !local_families.insert(family){return Err("E_EVIDENCE: repeated family in one subject group".into())}
            local_groups.insert(text(groups.get(family).ok_or("E_EVIDENCE: unbound family lineage")?)?);
            if let Some(&(index,calibration))=scoped.get(family){
                if index!=complete.len()||sha(&cue["calibration"])?!=calibration{
                    return Err("E_SCOPE: selected families or cue calibration differs from exact K07 order".into());
                }
                complete.push(match text(&cue["comparison"])?{
                    "supported-alternative"=>true,
                    "unresolved-disagreement"=>false,
                    _=>return Err("E_EVIDENCE: unsupported observations do not constitute contradictions".into()),
                });
            }
        }
        for group in local_groups{
            b.charge(1,c)?;b.reserve(256)?;
            if !evidence_groups.insert(group){return Err("E_EVIDENCE: shared cue lineage between supposedly independent works".into())}
        }
        if complete.len()!=families.len(){
            return Err("E_EVIDENCE: absent or occluded cues are not complete observations in this fitted scope".into());
        }
        if !patterns.contains_key(&complete){
            if patterns.len()==maximum_patterns{return Err("E_RESOURCE_EXHAUSTED: grouped contingency roster".into())}
            b.reserve(u64::try_from(complete.len())?.checked_add(512).ok_or("E_LIMIT: contingency cell")?)?;
        }
        patterns.entry(complete).or_default()[phase][label]+=1;
        b.release(case_bytes);
        totals[phase][label]+=1;
    }
    if totals.iter().zip(minimum).any(|(actual,minimum)|actual.iter().any(|n|*n<minimum)){
        return Ok(json!({"state":"unresolved","reason":"independent-positive-negative-source-works-insufficient",
            "canonicalWrite":false}));
    }
    // A union bound over the declared maximum of joint patterns, both classes
    // and both held-out phases. Each probability uses its own class denominator.
    let radius=|phase:usize,label:usize|{
        ( (8.*maximum_patterns as f64/alpha).ln()/(2.*totals[phase][label]as f64)).sqrt()
    };
    let supported=|counts:&[[usize;2];3],phase:usize,label:usize|{
        let p=rate(counts,&totals,0,label);
        let held=rate(counts,&totals,phase,label);
        let error=(p-held).abs()+radius(phase,label);
        (p, error)
    };
    let mut accepted=Vec::new();
    for(pattern,counts)in patterns{
        b.charge(16,c)?;
        // Freeze cells by independent selection. Final evaluation cannot choose
        // a different set of cells or salvage a failed selected region.
        if !(0..2).all(|label|{
            let (p,e)=supported(&counts,1,label);
            p>e&&e<=tolerance
        }){
            continue;
        }
        let (negative,negative_error)=supported(&counts,2,0);
        let (positive,positive_error)=supported(&counts,2,1);
        if !(negative>negative_error&&positive>positive_error&&negative_error<=tolerance&&positive_error<=tolerance){
            return Ok(json!({"state":"unresolved","reason":"frozen-joint-pattern-failed-independent-evaluation",
                "canonicalWrite":false}));
        }
        b.reserve(u64::try_from(pattern.len())?.checked_mul(16).and_then(|n|n.checked_add(1024)).ok_or("E_LIMIT: fitted likelihood row")?)?;
        accepted.push(json!({"orderedPattern":pattern,"pGivenIndependentMatch":positive,
            "pGivenIndependentNonmatch":negative,"matchErrorUpperBound":positive_error,"nonmatchErrorUpperBound":negative_error,
            "logLikelihoodRatio":positive.ln()-negative.ln(),
            "logRatioLowerBound":(positive-positive_error).ln()-(negative+negative_error).min(1.).ln(),
            "logRatioUpperBound":(positive+positive_error).min(1.).ln()-(negative-negative_error).ln()}));
    }
    if accepted.is_empty(){return Ok(json!({"state":"unresolved","reason":"no-joint-pattern-passed-independent-selection",
        "canonicalWrite":false}));}
    let provenance_bytes=u64::try_from(inputs.len())?.checked_mul(2048).ok_or("E_LIMIT: grouped provenance serialization")?;
    b.charge(provenance_bytes,c)?;
    b.reserve(provenance_bytes)?;
    let evidence=crate::operative::digest("pregraph-group-admitted-work-reviews",&json!({
        "work":work,"originals":originals,"adjudications":adjudications,"apertures":apertures,"signedRecords":records}))?;
    b.release(provenance_bytes);
    let model=json!({"schema":"asterion.pregraph-group-likelihood-fit/1","policy":policy,"patterns":accepted,
        "workCounts":totals,"classOrder":["independent-nonmatch","independent-match"],"evidenceDigest":evidence,
        "posteriorAsserted":false,"canonicalWrite":false,"operatingSupport":"exact-complete-group-and-reviewed-cohort-only"});
    let (_,bytes)=crate::native_program::canonical_extent(&model,b.max_bytes.saturating_sub(b.live_bytes),0)?;
    let digest_work=bytes.checked_mul(2).ok_or("E_LIMIT: fitted likelihood digest work")?;
    let digest_memory=digest_work.checked_add(8192).ok_or("E_LIMIT: fitted likelihood digest memory")?;
    b.charge(digest_work,c)?;
    b.reserve(digest_memory)?;
    let revision=crate::operative::digest("pregraph-group-likelihood-fit",&model)?;
    b.release(digest_memory);
    Ok(json!({"state":"fitted","revision":revision,"calibration":model,"canonicalWrite":false,"promoted":false}))
}

pub(super) fn predict(observed:&Value,fitted:&Value,b:&mut Budget,c:&AtomicBool)->Result<Value>{
    let model=&fitted["calibration"];
    let revision=sha(&fitted["revision"])?;
    let policy=&model["policy"];
    let unavailable=|reason:&str| Ok(json!({"state":"unavailable","reason":reason,"fitRevision":revision,
        "logLikelihoodRatio":Value::Null,"logRatioLowerBound":Value::Null,"logRatioUpperBound":Value::Null,
        "canonicalWrite":false,"exclusionAuthority":false,"posteriorAsserted":false,"identityAsserted":false}));
    let (_,bytes)=crate::native_program::canonical_extent(model,b.max_bytes.saturating_sub(b.live_bytes),0)?;
    let digest_work=bytes.checked_mul(2).ok_or("E_LIMIT: grouped likelihood pin work")?;
    let digest_memory=digest_work.checked_add(8192).ok_or("E_LIMIT: grouped likelihood pin memory")?;
    b.charge(digest_work,c)?;
    b.reserve(digest_memory)?;
    if fitted["state"]!="fitted"||fitted["promoted"]!=false||
        model["schema"]!="asterion.pregraph-group-likelihood-fit/1"||model["policy"]["schema"]!=POLICY||
        model["posteriorAsserted"]!=false||model["canonicalWrite"]!=false||
        model["operatingSupport"]!="exact-complete-group-and-reviewed-cohort-only"||
        crate::operative::digest("pregraph-group-likelihood-fit",model)?!=revision{
        return Err("E_INTEGRITY: exact approved independently evaluated grouped likelihood required".into());
    }
    b.release(digest_memory);
    if observed["producer"]!=policy["producer"]||observed["taxonomy"]!=policy["taxonomy"]{
        return unavailable("observation-outside-exact-e08-k07-scope");
    }
    let families=policy["orderedFamilies"].as_array().filter(|v|!v.is_empty()).ok_or("E_SCOPE: exact fitted families")?;
    let Some(cues)=observed["orderedJointPattern"].as_array().filter(|v|v.len()==families.len())else{
        return unavailable("incomplete-supported-cue-group")
    };
    let count=u64::try_from(cues.len())?;
    b.charge(count,c)?;
    b.reserve(count.checked_mul(32).ok_or("E_LIMIT: grouped likelihood query")?)?;
    let mut pattern=Vec::with_capacity(cues.len());
    for (cue,family) in cues.iter().zip(families){
        if cue["family"]!=family["family"]||cue["calibration"]!=family["calibration"]{
            return unavailable("observation-outside-exact-cue-calibration-scope");
        }
        pattern.push(match cue["comparison"].as_str(){
            Some("supported-alternative")=>true,Some("unresolved-disagreement")=>false,
            _=>return unavailable("unsupported-cue-is-not-a-contradiction"),
        });
    }
    let expected=json!(pattern);
    let cells=model["patterns"].as_array().filter(|v|!v.is_empty()&&v.len()<=n(&policy["maximumPatterns"]).unwrap_or(0))
        .ok_or("E_INTEGRITY: exact fitted group support")?;
    b.charge(u64::try_from(cells.len())?.checked_mul(count+1).ok_or("E_LIMIT: joint pattern lookup")?,c)?;
    let mut matches=cells.iter().filter(|c|c["orderedPattern"]==expected);
    let Some(row)=matches.next()else{return unavailable("outside-independently-evaluated-group-patterns")};
    if matches.next().is_some(){return Err("E_INTEGRITY: duplicate fitted group pattern".into())}
    let number=|key:&str|row[key].as_f64().filter(|v|v.is_finite()).ok_or("E_INTEGRITY: invalid fitted ratio bound");
    let estimate=number("logLikelihoodRatio")?;
    let lower=number("logRatioLowerBound")?;
    let upper=number("logRatioUpperBound")?;
    if !(lower<=estimate&&estimate<=upper){return Err("E_INTEGRITY: unordered fitted ratio interval".into())}
    Ok(json!({"state":"scored-within-exact-group-scope","reason":Value::Null,"fitRevision":revision,
        "logLikelihoodRatio":estimate,"logRatioLowerBound":lower,"logRatioUpperBound":upper,
        "canonicalWrite":false,"exclusionAuthority":false,"posteriorAsserted":false,"identityAsserted":false}))
}

#[cfg(test)]
mod authored_regression {
    use super::*;

    #[test]
    fn exact_group_fit_is_conditional_not_a_pairwise_posterior_and_rejects_repeated_work(){
        let producer=json!({"namespace":"e08","revision":"a".repeat(64),"mechanism":"identify/task/source"});
        let taxonomy=json!({"namespace":"k07","revision":"b".repeat(64)});
        let reviewer=json!({"namespace":"review","revision":"c".repeat(64)});
        let calibration="d".repeat(64);
        let policy=json!({"schema":POLICY,"producer":producer,"taxonomy":taxonomy,"reviewer":reviewer,
            "orderedFamilies":[{"family":"HC","calibration":calibration},{"family":"EC","calibration":calibration}],
            "maximumCases":1536,"maximumPatterns":2,"maximumFamilies":2,"minimumClassWorks":{
                "fit":256,"selection":256,"evaluation":256},"simultaneousErrorProbability":0.05,"maximumConditionalError":0.2});
        let mut rows=Vec::new();
        for phase in PHASES{
            for label in [false,true]{
                for i in 0..256{
                    let id=(rows.len()+1)*10;
                    let code=|field|format!("{:064x}",id+field);
                    let supported=if label{i<192}else{i<64};
                    let comparison=if supported{"supported-alternative"}else{"unresolved-disagreement"};
                    rows.push(json!({"partition":phase,"reviewer":reviewer,"signedRecordDigest":code(0),
                        "case":{"schema":CASE,"bound":true,"cueGroupsAdditive":false,"posteriorAsserted":false,"exclusionAuthority":false,
                        "producer":producer,"taxonomy":taxonomy,"candidate":"CH000001","label":label,
                        "work":code(1),"originalSha256":code(2),"reviewEvidence":code(3),"jointSubjectAperture":code(4),
                        "sourceEvidenceGroups":{"HC":code(5),"EC":code(5)},
                        "orderedJointPattern":[{"family":"HC","comparison":comparison,"calibration":calibration},
                                               {"family":"EC","comparison":comparison,"calibration":calibration}]}}));
                }
            }
        }
        let cancel=AtomicBool::new(false);
        let mut budget=Budget::new(1<<27,20_000_000);
        let fitted=fit(&json!(&rows),&policy,&mut budget,&cancel).unwrap();
        assert_eq!(fitted["state"],"fitted");
        let p=&fitted["calibration"]["patterns"][1];
        assert_eq!(p["orderedPattern"],json!([true,true]));
        assert_eq!(p["pGivenIndependentMatch"],0.75);
        assert_eq!(p["pGivenIndependentNonmatch"],0.25);
        assert_eq!(fitted["calibration"]["posteriorAsserted"],false);
        let mut probe=json!({"producer":producer,"taxonomy":taxonomy,"orderedJointPattern":[
            {"family":"HC","comparison":"supported-alternative","calibration":calibration},
            {"family":"EC","comparison":"supported-alternative","calibration":calibration}]});
        let scored=predict(&probe,&fitted,&mut budget,&cancel).unwrap();
        assert_eq!(scored["state"],"scored-within-exact-group-scope");
        assert_eq!(scored["identityAsserted"],false);
        assert!(scored["logRatioLowerBound"].as_f64().unwrap()>0.);
        probe["orderedJointPattern"]=json!([]);
        assert_eq!(predict(&probe,&fitted,&mut budget,&cancel).unwrap()["logLikelihoodRatio"],Value::Null);
        let previous=rows[0]["case"]["work"].clone();
        rows[1]["case"]["work"]=previous;
        let mut retry=Budget::new(1<<27,20_000_000);
        assert!(fit(&json!(&rows),&policy,&mut retry,&cancel).unwrap_err().to_string().contains("reused original"));
    }
}
