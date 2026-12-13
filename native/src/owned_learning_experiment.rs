//! Signed, per-checkpoint matched interventions. Every arm borrows the same
//! immutable pre-update generation. Only the chosen update reaches lineage.
//! These are construction observations. No sealed evaluator data is consumed.
use super::*;

impl Parameters<'_> {
    #[allow(clippy::too_many_arguments)]
    pub(in super::super) fn investigate(&self,graph:&Value,stage:&Value,sample:&Value,step:u64,ordinal:u64,
        active:&BTreeSet<String>,catalog:&Rows,source:&dyn ParameterSource,parse:&Parse<'_>,
        controls:[f64;6],guard:Option<(&Value,&Value,&Value,u64)>,b:&mut Budget,c:&AtomicBool)
        ->Result<(f64,Value)>{
        // Re-run the exact streamed forward/objective path with updates off.
        // Copies contain only authenticated descriptors. Scratch collection
        // protects the source even when it was created earlier in this slice.
        let arm=|factor:f64,b:&mut Budget|->Result<(f64,Option<f64>)>{
            b.with_live_scope(|b|{
                b.reserve(self.held)?;
                b.charge(self.held.div_ceil(16)+1,c)?;
                let mut trial=Parameters{store:self.store,rows:self.rows.clone(),held:self.held,protected:Some(&self.rows),transfer:self.transfer};
                let mut lineage=LineageBatch::default();
                let mut changed=BTreeSet::new();
                let mut policy=controls;
                if factor>0.0{
                    policy[0]*=factor;
                    trial.step(graph,stage,sample,step,ordinal,active,catalog,source,parse,policy,
                        &mut changed,&mut lineage,b,c)?;
                }
                let none=BTreeSet::new();
                let mut observe=|g:&Value,s:&Value,x:&Value,i:u64|->Result<f64>{
                    let observed=trial.step(g,s,x,step,i,&none,catalog,source,parse,policy,
                        &mut changed,&mut lineage,b,c)?;
                    Ok(observed["loss"].as_f64().filter(|v|v.is_finite()).ok_or("E_NUMERIC: matched loss")?)
                };
                let fit=observe(graph,stage,sample,ordinal)?;
                let other=guard.map(|(g,s,x,i)|observe(g,s,x,i)).transpose()?;
                Ok((fit,other))
            })
        };
        let control=arm(0.0,b)?;
        let declared=arm(1.0,b)?;
        let reduced=if controls[0]>=2e-10{Some(arm(0.5,b)?)}else{None};
        let tolerance=|x:f64|1e-7*(1.0+x.abs());
        // Require strict fit gain over both controls, plus no observable
        // deterioration on the second role when one is present.
        let prefer=reduced.is_some_and(|(fit,other)|{
            fit+tolerance(control.0)<control.0.min(declared.0)&&
            match (control.1,declared.1,other){
                (Some(a),Some(z),Some(v))=>v<=a.min(z)+tolerance(a),
                (None,None,None)=>true,
                _=>false
            }
        });
        let factor=if prefer{0.5}else{1.0};
        let receipt=json!({"schema":"asterion.matched-optimizer-observation/1",
            "step":step+1,"stage":stage["name"],"sample":ordinal,
            "guard":guard.map(|(_,s,_,i)|json!({"stage":s["name"],"sample":i})),
            "noUpdate":control,"declared":declared,"halfRate":reduced,
            "declaredRate":controls[0],"selectedFactor":factor,
            "outcome":if prefer{"smaller-step-supported"}else{"inconclusive-retain-policy"},
            "independentQualification":false,"causalClaim":false});
        self.prune(&Records::new(),&Records::new(),&Records::new(),b,c)?;
        Ok((factor,receipt))
    }
}
