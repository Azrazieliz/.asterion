//! Correlated moving triangle-pair geometry. Reduce differences of the
//! original expression trees before bounding the common clock. A shared
//! translation, skin driver or other equal source term then cancels even
//! when the two triangles have different articulation or deformation.
use super::{all_defined,cross,dot,edge_crossing_from_differences,interval,plane_terms,Budget,MovingAxis,Point,Range,Result,Value};
use std::mem::size_of;
use std::sync::atomic::AtomicBool;

const VERTICES:usize=6;
type Values=[[f64;3];VERTICES];
type Differences=[[Point;VERTICES];VERTICES];
const ZERO:Point=[Range{low:0.,high:0.,defined:true};3];

pub(super) struct Source<'a>{
    constant:Values,
    terms:Vec<(&'a Value,Values,u64)>,
}

impl<'a> Source<'a>{
    pub(super) fn read(ids:[usize;VERTICES],original:&'a [Value],maximum_depth:usize,
        b:&mut Budget,c:&AtomicBool)->Result<Option<Self>>{
        let source=b.with_live_scope(|b|{
            let mut constant=[[0.;3];VERTICES];let mut terms=Vec::new();
            for (row,id) in ids.into_iter().enumerate(){
                let position=original[id]["position"].as_array().filter(|v|v.len()==3)
                    .ok_or("E_BINDING: actual 3D narrow-phase source vertex")?;
                for axis in 0..3{
                    if !plane_terms(&position[axis],1.,row,axis,0,maximum_depth,&mut constant,&mut terms,b,c)?{
                        return Ok(None);
                    }
                }
            }
            // Drop entire shared drivers before the repeated temporal pass.
            // World expressions themselves must still be defined separately.
            b.charge(super::super::bytes(terms.len(),3*VERTICES)?,c)?;
            terms.retain(|(_,entries,_)|entries.iter().skip(1).any(|p|*p!=entries[0]));
            Ok(Some(Self{constant,terms}))
        })?;
        if let Some(value)=&source{
            b.reserve(super::super::bytes(value.terms.capacity(),size_of::<(&Value,Values,u64)>())?)?;
        }
        Ok(source)
    }

    pub(super) fn enclose(&self,state:&interval::State<'_>,program:&Value,b:&mut Budget,c:&AtomicBool)->Result<Option<Cell>>{
        let difference=|a:f64,z:f64|if a==z{Range::exact(0.)}else{Range::exact(a).sub(Range::exact(z))};
        b.charge(6*5*3/2,c)?;
        let mut delta=[[ZERO;VERTICES];VERTICES];
        for i in 0..VERTICES{for j in 0..i{
            delta[i][j]=std::array::from_fn(|axis|difference(self.constant[j][axis],self.constant[i][axis]));
        }}
        for (term,coefficients,_) in &self.terms{
            let value=interval::evaluate(term,state,program,b,c)?;
            if !value.defined{return Ok(None);}
            b.charge(6*5*3/2,c)?;
            for i in 0..VERTICES{for j in 0..i{for axis in 0..3{
                let a=coefficients[i][axis];let z=coefficients[j][axis];
                if a!=z{delta[i][j][axis]=delta[i][j][axis].add(difference(z,a).mul(value));}
            }}}
        }
        for i in 0..VERTICES{
            if !all_defined(&delta[i]){return Ok(None);}
            for j in 0..i{delta[j][i]=delta[i][j].map(Range::neg);}
        }
        Ok(Some(Cell{delta}))
    }
}

pub(super) struct Cell{delta:Differences}
impl Cell{
    pub(super) fn first_triangle_area(&self)->Range{
        let normal=cross(self.delta[0][1],self.delta[0][2]);
        normal.into_iter().fold(Range::exact(0.),|sum,v|sum.add(v.square()))
    }

    /// Every feature comes from the actual moving edges; no persistent
    /// nearest pair is assumed. The signed support test covers all nine
    /// possible corner pairs simultaneously over the entire phase cell.
    pub(super) fn separate(&self,radius:f64,b:&mut Budget,c:&AtomicBool)->Result<Option<MovingAxis>>{
        let left=std::array::from_fn::<_,3,_>(|i|self.delta[i][(i+1)%3]);
        let right=std::array::from_fn::<_,3,_>(|i|self.delta[i+3][(i+1)%3+3]);
        let an=cross(left[0],left[1]);let zn=cross(right[0],right[1]);
        let mut candidates=[ZERO;17];candidates[0]=an;candidates[1]=zn;
        let mut cursor=2;
        for x in left{for y in right{candidates[cursor]=cross(x,y);cursor+=1;}}
        for edge in left{candidates[cursor]=cross(an,edge);cursor+=1;}
        for edge in right{candidates[cursor]=cross(zn,edge);cursor+=1;}
        for (index,direction) in candidates.into_iter().enumerate(){
            b.charge(243,c)?;
            if direction.iter().any(|v|!v.defined){continue;}
            let mut forward=f64::INFINITY;let mut reverse=f64::INFINITY;
            for i in 0..3{for j in 3..6{
                let projection=dot(self.delta[i][j],direction);
                if !projection.defined{forward=f64::NEG_INFINITY;reverse=f64::NEG_INFINITY;break;}
                forward=forward.min(projection.low);reverse=reverse.min(-projection.high);
            }}
            let gap=forward.max(reverse);
            if gap<=0.||!gap.is_finite(){continue;}
            // Use the physical L2 axis norm, not scaled tolerances or an
            // L1 bound that can erase legitimate oblique shell clearance.
            let norm2=direction.into_iter().fold(Range::exact(0.),|sum,v|sum.add(v.square()));
            if !norm2.defined{continue;}
            let padding=if radius==0.{Range::exact(0.)}
                else{interval::sqrt_range(norm2,b,c)?.mul(Range::exact(radius))};
            if padding.defined&&gap>padding.high{
                return Ok(Some(MovingAxis{index,direction:if forward>=reverse{direction}else{direction.map(Range::neg)},
                    signed_lower:gap,thickness_upper:padding.high}));
            }
        }
        Ok(None)
    }

    pub(super) fn crossing(&self,b:&mut Budget,c:&AtomicBool)->Result<Option<(usize,usize,[Range;4])>>{
        for (side,(edges,face)) in [(0,3),(3,0)].into_iter().enumerate(){
            let ab=self.delta[face][face+1];let ac=self.delta[face][face+2];
            for edge in 0..3{
                b.charge(384,c)?;
                let start=edges+edge;let end=edges+(edge+1)%3;
                if let Some(bounds)=edge_crossing_from_differences(self.delta[start][end],ab,ac,self.delta[face][start]){
                    return Ok(Some((side,edge,bounds)));
                }
            }
        }
        Ok(None)
    }
}

#[cfg(test)]
mod future_workflow {
    use super::*;
    use serde_json::json;

    fn assembly(crossing:bool)->(Value,Value){
        let e=|op:&str,args:Vec<Value>|json!({"op":op,"args":args});
        let c=|value:f64|json!({"op":"constant","value":value});
        let q=|i:usize|json!({"op":"coordinate","index":i});
        let left=[[0.,0.,0.],[2.,0.,0.],[0.,2.,0.]];
        let right=if crossing{[[0.5,0.5,-0.5],[0.5,0.5,0.5],[0.5,1.,0.25]]}
            else{[[0.5,0.5,0.5],[1.,0.5,0.5],[0.5,1.,0.5]]};
        let vertices=left.into_iter().chain(right).enumerate().map(|(i,p)|{
            let position=(0..3).map(|axis| {
                let shared=e("mul",vec![c([128.,64.,256.][axis]),q(0)]);
                let mut terms=vec![c(p[axis]),shared];
                if i==2&&axis==2{terms.push(q(1));}
                if i==5&&axis==0{terms.push(e("sin",vec![q(1)]));}
                e("add",terms)
            }).collect::<Vec<_>>();
            json!({"id":i,"position":position,"source":{"component":if i<3{"a"}else{"z"}}})
        }).collect::<Vec<_>>();
        let program=json!({"schema":"asterion.mechanics/1","numericPolicy":"strict-reference-v1",
            "operation":"constrained-step","maximumExpressionDepth":32,"maximumExpressionNodes":2048,
            "maximumIterations":2,"residualTolerance":1e-8,"warmStart":false,
            "forceSolve":{"maximumForceIterationsPerStage":1},
            "continuous":{"maximumIntervals":16,"maximumDepth":4,"minimumParameterWidth":0.001,"scaledTolerance":1e-8},
            "collision":{"maximumVertices":6,"maximumTriangles":2,"maximumPairs":1,"maximumCoverageCells":4,
                "leafTriangles":2,"maximumIntervals":4,"maximumDepth":1,"minimumParameterWidth":0.001}});
        let inputs=json!({"time":0.,"dt":1.,"damping":0.,"state":{"coordinates":[0.,0.],"velocity":[1.,0.03125]},
            "trajectory":{"interpolation":"linear"},"inverseMass":{"diagonal":[1.,1.]},
            "coordinateUnits":["m","m"],"forces":[0.,0.],"forceUnits":["N","N"],"constraints":[],
            "collisionGeometry":{"schema":"asterion.mechanical-collision-geometry/1","frame":"world","positionUnit":"m",
                "vertices":vertices,"surfacePhysics":{"a":{"domain":"surface"},"z":{"domain":"surface"}},
                "triangles":[{"id":"a","source":{"component":"a","triangle":0},"vertices":[0,1,2],"thickness":0.02},
                    {"id":"z","source":{"component":"z","triangle":0},"vertices":[3,4,5],"thickness":0.02}]}});
        (program,inputs)
    }

    #[test]
    fn native_staged_assembly_uses_original_relative_motion_to_keep_clearance_or_block_transverse_contact()->Result<()>{
        let cancel=AtomicBool::new(false);let mut b=Budget::new(1<<28,1<<30);
        for crossing in [false,true]{
            let (mut program,inputs)=assembly(crossing);
            let direct=super::super::super::execute(&program,&inputs,&mut b,&cancel)?;
            let geometry=&direct["continuousVerification"]["geometry"];
            assert_eq!(geometry["coverageComplete"],true);
            assert_eq!(direct["converged"],!crossing);
            assert_eq!(geometry["state"],if crossing{"violating"}else{"proved"});
            let impact=&geometry["pairs"][0]["intervals"];
            let intervals=impact.as_array().unwrap();
            assert!(intervals.iter().any(|cell|cell["sourceCorrelatedMovingNarrowPhase"]==if crossing{
                "strict-oriented-edge-face-incidence-from-original-relative-corners"
            }else{"nine-relative-corner-pair-support-bounds"}));
            assert_eq!(geometry["primitiveValidity"][0]["state"],"proved");
            assert!(geometry["primitiveValidity"][0]["intervals"].as_array().unwrap().iter()
                .any(|one|one["sourceCorrelatedMovingArea"]==true));
            // No physical reaction can be fabricated for this unsigned
            // intersection. The same retained path rejects publication.
            assert!(intervals.iter().all(|cell|cell["exactFiniteLoadSupport"].is_null()));
            program["operation"]=json!("constrained-step-stage");
            let staged=super::super::super::execute(&program,&inputs,&mut b,&cancel)?;
            assert_eq!(staged["state"],"completed");
            assert!(staged["frontier"].is_null());
            assert_eq!(staged["solution"]["converged"],!crossing);
            assert_eq!(staged["solution"]["continuousVerification"],direct["continuousVerification"]);
        }
        Ok(())
    }
}
