//! Sustained friction at a material point moving over an original Cartesian
//! support triangle. The changing barycentric coordinates locate contact;
//! they are held fixed when taking material velocity and virtual work.
use super::{bytes,expression,interval::{self,Range,State},real,size,Budget,Result,Value};
use std::{collections::BTreeMap,sync::atomic::AtomicBool};
const SCHEMA:&str="asterion.native-moving-cartesian-face-material-coulomb/1";
const TRANSPORT:&str="reopen-actual-support-material-point";
#[derive(Clone,Copy,Debug)]
pub(super) struct Chart{pub axis:usize,pub sign:f64}
impl Chart{
    fn tangent(self)->[usize;2]{[(self.axis+1)%3,(self.axis+2)%3]}
    fn scale(self,row:usize)->f64{if row==0{1.}else{self.sign}}
}
pub(super) fn chart(source:&Value)->Result<Option<Chart>>{
    let frame=&source["frame"];
    if frame["schema"]!=SCHEMA{return Ok(None);}
    let axis=size(&frame["worldNormalAxis"])?;let sign=real(&frame["worldNormalSign"])?;
    if axis>2||!matches!(sign,1.|-1.)||frame["transport"]!=TRANSPORT||
        frame["id"].as_str().is_none_or(str::is_empty)||frame["parameterEvidence"].as_array().is_none_or(|v|v.is_empty()||
            v.iter().any(|item|item.as_str().is_none_or(str::is_empty))){
        return Err("E_BINDING: identified Cartesian support transport and measured material friction".into());
    }
    Ok(Some(Chart{axis,sign}))
}
pub(super) fn uses(source:&Value)->bool{source["frame"]["schema"]==SCHEMA}
fn components(value:&Value)->Result<&[Value]>{
    Ok(value.as_array().filter(|v|v.len()==3).ok_or("E_SHAPE: actual Cartesian face source expression")?)
}
fn args<'a>(value:&'a Value,op:&str,n:usize)->Result<&'a [Value]>{
    if value["op"]!=op{return Err("E_BINDING: exact original authored point and triangle position expressions".into());}
    Ok(value["args"].as_array().filter(|v|v.len()==n).ok_or("E_BINDING: exact original Cartesian face expression shape")?)
}
#[derive(Clone,Copy)]
pub(super) struct Feature<'a>{
    chart:Chart,
    p:[&'a Value;3],
    body:[[&'a Value;3];3],
}
impl<'a> Feature<'a>{
    pub fn read(source:&'a Value)->Result<Option<Self>>{
        let Some(chart)=chart(source)?else{return Ok(None);};
        let binding=&source["geometryBinding"];
        let values=components(&binding["anchors"]["first"]["barycentric"])?;
        let mut first=[0.;3];for (v,s) in first.iter_mut().zip(values){*v=real(s)?;}
        let Some(corner)=first.iter().position(|v|*v==1.)else{return Err("E_SCOPE: exact original focal vertex required for Cartesian moving face".into());};
        if first.iter().enumerate().any(|(i,&w)|i!=corner&&w!=0.)||
            binding["normal"]!="oriented-second-face"||
            source["normalOffset"]["op"]!="constant"||real(&source["normalOffset"]["value"])?!=0.||
            real(&source["coefficient"])?<=0.||real(&source["compliance"])?!=0.{
            return Err("E_SCOPE: original rigid zero-sheet Coulomb vertex and moving finite opposing face required".into());
        }
        let basis=source["basisVectors"].as_array().filter(|v|v.len()==2).ok_or("E_BINDING: actual declared Cartesian friction chart")?;
        for (i,direction) in basis.iter().enumerate(){
            for (j,component) in components(direction)?.iter().enumerate(){
                let measure=if component["op"]=="constant"{real(&component["value"])?}else{real(component)?};
                if measure!=if j==chart.tangent()[i]{chart.scale(i)}else{0.}{
                    return Err("E_BINDING: actual signed orthonormal Cartesian tangents must match their native chart".into());
                }
            }
        }
        // Exact source geometry independently validates this original bound
        // anchor AST before this extraction is consumed by any solver.
        let mut p=[&Value::Null;3];let mut body=[[&Value::Null;3];3];
        for (axis,d) in components(&source["relativeDisplacement"])?.iter().enumerate(){
            let delta=args(d,"sub",2)?;
            p[axis]=&args(&args(&delta[0],"add",3)?[corner],"mul",2)?[1];
            for (i,row) in body.iter_mut().enumerate(){
                row[axis]=&args(&args(&delta[1],"add",3)?[i],"mul",2)?[1];
            }
        }
        Ok(Some(Self{chart,p,body}))
    }
    fn numerical_weights(self,state:expression::State<'_>,program:&Value,b:&mut Budget,c:&AtomicBool)->Result<[f64;3]>{
        let [i,j]=self.chart.tangent();
        let point=|terms:[&Value;3],b:&mut Budget|->Result<[f64;2]>{
            Ok([expression::scalar(terms[i],state,program,b,c)?,expression::scalar(terms[j],state,program,b,c)?])
        };
        let p=point(self.p,b)?;let a=point(self.body[0],b)?;let z=point(self.body[1],b)?;let w=point(self.body[2],b)?;
        let sub=|a:[f64;2],z:[f64;2]|[a[0]-z[0],a[1]-z[1]];
        let det=|a:[f64;2],z:[f64;2]|a[0]*z[1]-a[1]*z[0];
        let (u,v,p)=(sub(z,a),sub(w,a),sub(p,a));
        let area=det(u,v);
        if !area.is_finite()||area*self.chart.sign<=0.{return Err("E_UNIDENTIFIED: actual Cartesian support face orientation or metric lost".into());}
        let x=det(p,v)/area;let y=det(u,p)/area;
        let row=[1.-x-y,x,y];
        if row.iter().any(|&v|!(0.<v&&v<1.)){
            return Err("E_UNIDENTIFIED: active friction vertex does not reopen strictly on its actual finite body face".into());
        }
        Ok(row)
    }
    pub fn incremental(self,row:usize,state:expression::State<'_>,start:expression::State<'_>,with_gradient:bool,
        program:&Value,b:&mut Budget,c:&AtomicBool)->Result<(f64,Vec<(usize,f64)>)>{
        let result=b.with_live_scope(|b|{
            let weights=self.numerical_weights(state,program,b,c)?;
            let axis=self.chart.tangent()[row];let mut value=0.;let mut covector=BTreeMap::<usize,f64>::new();
            let terms=[self.p[axis],self.body[0][axis],self.body[1][axis],self.body[2][axis]];
            for (term,w) in terms.into_iter().zip([1.,-weights[0],-weights[1],-weights[2]]){
                b.charge(32,c)?;
                let direction=w*self.chart.scale(row);
                let origin=expression::scalar(term,start,program,b,c)?;
                if with_gradient{
                    let (v,g)=expression::position_gradient(term,state,0.,program,b,c)?;
                    value+=direction*(v-origin);
                    for (index,x) in g{
                        b.charge(16,c)?;if !covector.contains_key(&index){b.reserve(128)?;}
                        *covector.entry(index).or_default()+=direction*x;
                    }
                }else{value+=direction*(expression::scalar(term,state,program,b,c)?-origin);}
            }
            let result=covector.into_iter().filter(|(_,v)|*v!=0.).collect::<Vec<_>>();
            if !value.is_finite()||result.iter().any(|(_,v)|!v.is_finite()){
                return Err("E_NUMERIC: actual weighted face material increment or virtual work".into());
            }
            Ok((value,result))
        })?;
        b.reserve(bytes(result.1.capacity(),std::mem::size_of::<(usize,f64)>())?)?;
        Ok(result)
    }

    fn narrowed_weights(self,guard:[Range;3],state:&State<'_>,program:&Value,b:&mut Budget,c:&AtomicBool)
        ->Result<Option<[Range;3]>>{
        let [i,j]=self.chart.tangent();
        let plane=|terms:[&Value;3],b:&mut Budget|->Result<[Range;2]>{
            Ok([interval::evaluate(terms[i],state,program,b,c)?,interval::evaluate(terms[j],state,program,b,c)?])
        };
        let p=plane(self.p,b)?;let a=plane(self.body[0],b)?;let z=plane(self.body[1],b)?;let w=plane(self.body[2],b)?;
        let sub=|a:[Range;2],z:[Range;2]|[a[0].sub(z[0]),a[1].sub(z[1])];
        let det=|a:[Range;2],z:[Range;2]|a[0].mul(z[1]).sub(a[1].mul(z[0]));
        let (u,v,p)=(sub(z,a),sub(w,a),sub(p,a));
        let area=det(u,v);let orientation=area.mul(Range::exact(self.chart.sign));
        // A wide local independent enclosure need not disprove the more
        // correlated whole collision cell. Use the borrowed proof in that
        // case; never narrow with an undefined or backwards observation.
        if orientation.defined&&orientation.high<=0.{return Ok(None);}
        if !orientation.defined||orientation.low<=0.{return Ok(Some(guard));}
        let x=det(p,v).div(area);let y=det(u,p).div(area);
        let row=[Range::exact(1.).sub(x).sub(y),x,y];
        let covered=std::array::from_fn(|i|if row[i].defined{
            Range::interval(guard[i].low.max(row[i].low),guard[i].high.min(row[i].high))
        }else{guard[i]});
        Ok(covered.iter().all(|v|v.defined).then_some(covered))
    }

    pub fn continuous(self,weights:[Range;3],state:&State<'_>,n:usize,program:&Value,b:&mut Budget,c:&AtomicBool)
        ->Result<Option<([Range;2],[Vec<Range>;2])>>{
        let zero=Range::exact(0.);
        if weights.iter().any(|x|!x.defined||x.low<=0.||x.high>=1.){return Ok(None);}
        let Some(weights)=self.narrowed_weights(weights,state,program,b,c)?else{return Ok(None);};
        let mut slip=[zero;2];
        b.reserve(bytes(n,2*std::mem::size_of::<Range>())?)?;
        let mut columns=[vec![zero;n],vec![zero;n]];
        for row in 0..2{
            let i=self.chart.tangent()[row];
            let delta=[self.p[i],self.body[0][i],self.body[1][i],self.body[2][i]];
            let sign=Range::exact(self.chart.scale(row));
            // The true chart sums to unity. Express the interpolated body
            // velocity relative to its first corner so a common translation
            // is not multiplied by three independently widened weights.
            let relative=|[p,a,z,w]:[Range;4]|p.sub(a)
                .sub(weights[1].mul(z.sub(a))).sub(weights[2].mul(w.sub(a))).mul(sign);
            let mut rates=[zero;4];
            for (term,v) in delta.into_iter().zip(&mut rates){
                b.charge(24,c)?;
                *v=interval::evaluate_with_rate(term,state,&|_|Ok(zero),program,b,c)?.1;
            }
            slip[row]=relative(rates);
            for (j,out) in columns[row].iter_mut().enumerate(){
                let mut partials=[zero;4];
                for (term,v) in delta.into_iter().zip(&mut partials){
                    b.charge(12,c)?;
                    *v=interval::evaluate_with_coordinate_partial(term,state,j,program,b,c)?.1;
                }
                *out=relative(partials);
                if !out.defined{return Ok(None);}
            }
            if !slip[row].defined{return Ok(None);}
        }
        Ok(Some((slip,columns)))
    }
}

#[cfg(test)]
mod future_sustained_friction{
    use super::*;
    use serde_json::json;
    fn scene(tilted:bool)->(Value,Value){
        let e=|op:&str,args:Vec<Value>|json!({"op":op,"args":args});
        let c=|value:f64|json!({"op":"constant","value":value});
        let q=|i:usize|json!({"op":"coordinate","index":i});
        let axis=[[c(1.),c(0.),c(0.)],[c(0.),c(1.),c(0.)]];
        let mut vertices=Vec::new();let mut triangles=Vec::new();let mut constraints=Vec::new();let mut windows=Vec::new();
        let mut physics=serde_json::Map::new();
        let start=json!({"numerator":0,"denominator":1});let end=json!({"numerator":1,"denominator":4});
        for (slot,(origin,body,ground,rate)) in [(0.,"left","surface-A",0.125),(4.,"right","surface-B",0.0625)].into_iter().enumerate(){
            let qx=2*slot;let qz=qx+1;
            let point=[[q(qx),c(0.5),q(qz)],
                [e("add",vec![q(qx),c(0.25)]),c(0.5),e("add",vec![q(qz),c(0.25)])],
                [q(qx),c(0.75),e("add",vec![q(qz),c(0.25)])]];
            let translation=e("mul",vec![c(rate),json!({"op":"time"})]);
            let shear=e("mul",vec![c(0.125),json!({"op":"time"})]);
            let out=if tilted&&slot==1{e("mul",vec![c(0.125),json!({"op":"time"})])}else{c(0.)};
            let support=[[e("add",vec![c(origin),translation.clone()]),c(0.),c(0.)],
                [e("add",vec![c(origin+2.),translation.clone(),shear]),c(0.),c(0.)],
                [e("add",vec![c(origin),translation.clone()]),c(2.),out]];
            for (name,shape) in [(body,&point),(ground,&support)]{
                let offset=vertices.len();
                physics.insert(name.into(),json!({"domain":"surface","thickness":0.}));
                for (i,position) in shape.iter().enumerate(){
                    vertices.push(json!({"id":offset+i,"source":{"component":name,"vertex":i},"position":position}));
                }
                triangles.push(json!({"id":name,"source":{"component":name,"triangle":0},"vertices":[offset,offset+1,offset+2],"thickness":0.}));
            }
            let weights=[[1.,0.,0.],[0.5,0.25,0.25]];
            let bary=|face:&[[Value;3];3],w:[f64;3],i:usize|
                e("add",(0..3).map(|k|e("mul",vec![c(w[k]),face[k][i].clone()])).collect());
            let delta=(0..3).map(|i|
                e("sub",vec![bary(&point,weights[0],i),bary(&support,weights[1],i)])).collect::<Vec<_>>();
            let edge=|i:usize,k:usize|e("sub",vec![support[i][k].clone(),support[0][k].clone()]);
            let raw=(0..3).map(|k|{let i=(k+1)%3;let j=(k+2)%3;
                e("sub",vec![e("mul",vec![edge(1,i),edge(2,j)]),e("mul",vec![edge(1,j),edge(2,i)])])
            }).collect::<Vec<_>>();
            let length=e("sqrt",vec![e("add",raw.iter().map(|v|e("mul",vec![v.clone(),v.clone()])).collect())]);
            let normal=raw.into_iter().map(|v|e("div",vec![v,length.clone()])).collect::<Vec<_>>();
            let project=|basis:&[Value]|e("add",(0..3).map(|k|e("mul",vec![basis[k].clone(),delta[k].clone()])).collect());
            constraints.push(json!({"id":body,"kind":"nonnegative","unit":"m","compliance":0.,"residualScale":1.,"continuousTolerance":1e-8,
                "expression":e("add",vec![project(&normal),c(0.)]),
                "friction":{"coefficient":0.5,"basis":"orthonormal-material-displacement","unit":"m","compliance":0.,"residualScale":1.,"multiplierScale":1.,
                    "frame":{"schema":SCHEMA,"transport":TRANSPORT,"id":ground,"worldNormalAxis":2,"worldNormalSign":1,
                        "parameterEvidence":["actual original moving material fixture calibration"]},
                    "geometryBinding":{"frame":"world","units":"m","normal":"oriented-second-face",
                        "first":{"component":body,"triangle":0},"second":{"component":ground,"triangle":0},
                        "anchors":{"first":{"component":body,"triangle":0,"barycentric":weights[0]},
                            "second":{"component":ground,"triangle":0,"barycentric":weights[1]}}},
                    "normalOffset":c(0.),"normalVector":normal,"relativeDisplacement":delta,"basisVectors":axis,
                    "expressions":[project(&axis[0]),project(&axis[1])]}}));
            windows.push(json!({"constraint":body,"startClock":start,"endClock":end}));
        }
        let program=json!({"schema":"asterion.mechanics/1","numericPolicy":"strict-reference-v1","operation":"constrained-step",
            "maximumExpressionNodes":8192,"maximumExpressionDepth":40,"maximumIterations":32,"residualTolerance":1e-8,"warmStart":false,
            "frictionSolve":{"allowMovingCartesianFaceTransport":true,"basisTolerance":0.08,"pivotTolerance":1e-9,
                "maximumIterations":32,"multiplierTolerance":1e-9},"forceSolve":{"maximumForceIterationsPerStage":1},
            "continuous":{"maximumIntervals":64,"maximumDepth":10,"minimumParameterWidth":1e-6,"scaledTolerance":1e-8,
                "forceBalance":{"schema":"asterion.native-affine-manifold-force-balance-policy/1","maximumCoordinates":4,"maximumConstraints":2,
                    "absoluteToleranceNewtons":1e-5,"requireFiniteLoadSupportWindows":true}},
            "collision":{"maximumVertices":12,"maximumTriangles":4,"maximumPairs":6,"maximumCoverageCells":16,
                "leafTriangles":2,"maximumIntervals":64,"maximumDepth":10,"minimumParameterWidth":1e-6,
                "allowBoundSurfaceContact":true,"contactLawWindows":windows}});
        let inputs=json!({"dt":0.25,"time":0.,"damping":0.,"clock":{"start":start,"end":end,"units":"s"},
            "trajectory":{"interpolation":"linear"},"inverseMass":{"diagonal":[1.,1.,1.,1.]},"coordinateUnits":vec!["m";4],
            "forceUnits":vec!["N";4],"forces":[1.,-2.,-1.5,-3.],
            "state":{"coordinates":[0.5,0.,4.75,0.],"velocity":[0.25,0.,-0.125,0.]},
            "collisionGeometry":{"schema":"asterion.mechanical-collision-geometry/1","positionUnit":"m","frame":"world",
                "vertices":vertices,"triangles":triangles,"surfacePhysics":physics},"constraints":constraints});
        (program,inputs)
    }
    #[test]
    fn simultaneous_slip_reopens_two_actual_moving_face_points_and_independently_observes_opposed_tractions()->Result<()>{
        let cancel=AtomicBool::new(false);let mut b=Budget::new(1<<28,1<<31);
        let (mut program,inputs)=scene(false);
        let direct=super::super::execute(&program,&inputs,&mut b,&cancel)?;
        assert_eq!(direct["converged"],true);
        assert_eq!(direct["state"]["coordinates"],json!([0.5625,0.,4.71875,0.]));
        let proof=&direct["continuousVerification"]["continuousManifoldForceBalance"];
        assert_eq!(proof["solverMultipliersUsed"],false);
        assert_eq!(proof["loadedFiniteCoulombProved"],true);
        let covers=|v:&Value,target:f64|v[0].as_f64().zip(v[1].as_f64()).is_some_and(|(l,h)|l<=target&&target<=h);
        for interval in proof["intervals"].as_array().unwrap(){
            let support=interval["actualFiniteLoadSupport"].as_array().unwrap();
            assert_eq!(support.len(),2);
            for (row,(normal,friction)) in support.iter().zip([(2.,-1.),(3.,1.5)]){
                assert_eq!(row["kind"],super::super::collision::FINITE_CARTESIAN_FACE_SLIDE_KIND);
                assert!(covers(&row["normalLoadNewtons"],normal)&&covers(&row["tangentLoadNewtons"][0],friction));
                assert!(row["actualReopenedFaceMaterialWeights"].as_array().is_some_and(|row|row.len()==3));
                assert_eq!(row["frictionRegime"],"slide-on-current-original-finite-body-material-point");
            }
        }
        program["operation"]=json!("constrained-step-stage");
        let staged=super::super::execute(&program,&inputs,&mut b,&cancel)?;
        assert_eq!(staged["state"],"completed");
        assert_eq!(staged["solution"]["continuousVerification"],direct["continuousVerification"]);
        let (bad_program,bad_inputs)=scene(true);
        let bad=super::super::continuous::verify(&bad_program,&bad_inputs,&[0.5,0.,4.75,0.],&[0.25,0.,-0.125,0.],
            &[0.5625,0.,4.71875,0.],&[0.25,0.,-0.125,0.],&mut b,&cancel)?;
        assert_ne!(bad["state"],"proved");
        Ok(())
    }
}
