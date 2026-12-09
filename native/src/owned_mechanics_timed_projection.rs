//! Exact signed-window admission for endpoint XPBD. The caller must supply
//! one actual retained solver clock cell; it must not straddle a handoff.
use super::{BTreeMap,Value,Budget,Result,AtomicBool};

pub(super) fn roster<'a>(program:&'a Value,inputs:&Value,b:&mut Budget,c:&AtomicBool)
    ->Result<Option<BTreeMap<&'a str,bool>>>{
    let policy=&program["continuous"]["forceBalance"];
    if policy["requireFiniteLoadSupportWindows"]!=true{return Ok(None);}
    if policy["schema"]!="asterion.native-affine-manifold-force-balance-policy/1"{
        return Err("E_SCOPE: timed projection needs the independent native finite manifold observer".into());
    }
    let collision=&program["collision"];
    let rows=collision["contactLawWindows"].as_array().filter(|v|!v.is_empty())
        .ok_or("E_SCOPE: timed finite projection requires source-owned contact-law windows")?;
    if rows.iter().any(|row|row.get("startClock").is_none()||row.get("endClock").is_none()){
        return Err("E_CLOCK: generated finite contact steps need exact absolute signed clocks, never phase-relative windows".into());
    }
    let resolved=super::super::collision::contact_windows(collision,inputs,b,c)?;
    let mut roster=BTreeMap::new();
    for (id,phase) in resolved{
        b.charge(16,c)?;b.reserve(128)?;
        let admitted=match phase{
            None=>false,
            Some(range) if range==[0.,1.]=>true,
            Some(_)=>return Err("E_CLOCK: split this XPBD step at the exact authorized finite contact handoff before solving".into()),
        };
        roster.insert(id,admitted);
    }
    Ok(Some(roster))
}
