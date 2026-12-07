//! Independent host-governed qualification of a numerical lowering. These
//! receipts authorize skipping repeated oracle computation only in their exact
//! signed device, mechanism, topology, precision and input-domain scope.
use crate::{native_session::verify_statement,neutral::identity::{TrustedKeys,NamespaceId},operative,owned_inference::Tensor,Result};
use serde_json::{json,Value};
use std::{collections::BTreeSet,str::FromStr,time::Instant};

#[derive(Default)]
pub(crate) struct Qualifications {bodies:Vec<Value>,binding:Value,now:u64,started:Option<Instant>}
impl Qualifications {
    pub(crate) fn bind(&mut self,configuration:&Value,trust:&TrustedKeys,binding:Value,now:u64)->Result<()> {
        self.bodies.clear();self.binding=binding;self.now=now;self.started=Some(Instant::now());
        if configuration.is_null(){return Ok(());}
        let authorities=configuration["authorities"].as_array().ok_or("E_AUTHORITY: independent numerical evaluator allowlist")?.iter()
            .map(|v|v.as_str().ok_or("E_AUTHORITY: numerical evaluator identity")).collect::<std::result::Result<BTreeSet<_>,_>>()?;
        for envelope in configuration["receipts"].as_array().ok_or("E_AUTHORITY: actual numerical qualification receipts")?{
            let body=&envelope["body"];let issuer=operative::field(body,"issuer")?;
            if !authorities.contains(issuer)||issuer==self.binding["namespace"].as_str().unwrap_or(""){
                return Err("E_AUTHORITY: an owned mechanism cannot qualify its own approximate backend".into());
            }
            verify_statement(trust,issuer,"accelerator-qualification",body,&envelope["proof"])?;
            let namespace=NamespaceId::from_str(issuer)?;
            if body["authorityEpoch"].as_u64().is_none_or(|epoch|epoch<trust.minimum_epoch.get(&namespace).copied().unwrap_or(0)){
                return Err("E_AUTHORITY: numerical qualification authority epoch was revoked".into());
            }
            if body["schema"]!="asterion.accelerator-qualification/1"||body["subject"]!=self.binding||
                body["validFrom"].as_u64().is_none_or(|time|time>now)||body["validUntil"].as_u64().is_none_or(|time|time<=now){continue;}
            if body["independentEvidence"].as_array().is_none_or(|rows|rows.is_empty())||body["verification"].as_str()!=Some("held-out-native-reference-and-domain-invariants"){
                return Err("E_EVIDENCE: numerical qualification needs independent evaluation lineage and native invariants".into());}
            self.bodies.push(body.clone());
        }Ok(())
    }
    pub(crate) fn permits(&self,op:&str,phase:&str,attrs:&Value,args:&[&Tensor],out:&[f32],shape:&[usize],device:&Value,
        tolerance:[f64;2],boundaries:&Value,parameter_scope:&str,originals_f64:&[(usize,&[f64])])->Option<Value>{
        // Exact logical use cannot be authorized by statistical calibration.
        if tolerance==[0.0,0.0]||out.iter().any(|v|!v.is_finite()){return None;}
        let topology=json!({"name":op,"phase":phase,"attributes":attrs,"inputShapes":args.iter().map(|t|t.shape.clone()).collect::<Vec<_>>(),"outputShape":shape});
        let digest=operative::digest("native-operator-specialization",&json!({"subject":self.binding,"operator":topology,"device":device,"parameterScope":parameter_scope})).ok()?;
        let current=self.now.saturating_add(self.started.map(|time|time.elapsed().as_secs()).unwrap_or(0));
        for body in &self.bodies{
            if body["validUntil"].as_u64().is_none_or(|time|time<=current){continue;}
            if body["operator"]!=topology||body["device"]!=*device||body["specializationDigest"]!=digest||body["parameterScope"]!=parameter_scope||body["exactBoundaryGuards"]!=*boundaries{continue;}
            let a=body["absoluteTolerance"].as_f64()?;let r=body["relativeTolerance"].as_f64()?;
            if !a.is_finite()||!r.is_finite()||a<0.0||r<0.0||a>tolerance[0]||r>tolerance[1]{continue;}
            let domains=body["inputDomains"].as_array()?;if domains.len()!=args.len(){continue;}
            let within=args.iter().zip(domains).enumerate().all(|(index,(tensor,domain))|{
                let(Some(low),Some(high))=(domain["minimum"].as_f64(),domain["maximum"].as_f64())else{return false};
                if !low.is_finite()||!high.is_finite()||low>high{return false;}
                if let Some((_,values))=originals_f64.iter().find(|(original_index,_)|*original_index==index){return values.len()==tensor.values.len()&&values.iter().all(|v|v.is_finite()&&*v>=low&&*v<=high);}
                tensor.values.iter().all(|v|v.is_finite()&&(*v as f64)>=low&&(*v as f64)<=high)
            });if !within{continue;}
            // Every protected exact decision boundary is from the owned policy
            // and repeated in the independently signed qualification. An empty
            // list is a concrete policy declaration, not a missing field.
            let guards=boundaries.as_array()?;let mut clear=true;
            for guard in guards{let threshold=guard["threshold"].as_f64()?;let margin=guard["referenceMargin"].as_f64()?;
                if !threshold.is_finite()||!margin.is_finite()||margin<0.0{return None;}
                let values=if guard["tensor"]=="output"{out}else{let index=usize::try_from(guard["input"].as_u64()?).ok()?;args.get(index)?.values.as_slice()};
                if values.iter().any(|v|(*v as f64-threshold).abs()<=margin+a+r*(*v as f64).abs()){clear=false;break;}
                for(index,original)in originals_f64{if guard["input"].as_u64()==Some(*index as u64)&&original.iter().any(|v|(*v-threshold).abs()<=margin+a+r*v.abs()){clear=false;break;}}}
            if clear{return Some(json!({"issuer":body["issuer"],"specializationDigest":digest,"independentEvidence":body["independentEvidence"],"exactBoundaryReference":false}));}
        }None
    }
}
