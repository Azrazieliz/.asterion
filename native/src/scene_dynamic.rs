//! glTF-owned articulation, morphs and animation evaluation. The bind state is
//! immutable; time selection produces disposable geometry for the exact frame.
use super::*;

#[derive(Clone,Default)]
pub(super) struct Deformation{
    influences:Vec<(Vec<[u16;4]>,Vec<[f32;4]>)>,
    morphs:Vec<(Option<Vec<V3>>,Option<Vec<V3>>,Option<Vec<V3>>)>,
}
impl Deformation{
    pub fn bytes(&self)->usize{
        self.influences.iter().map(|(j,w)|j.len()*8+w.len()*16).sum::<usize>()+
            self.morphs.iter().map(|(p,n,t)|p.as_ref().map_or(0,|v|v.len()*12)+n.as_ref().map_or(0,|v|v.len()*12)+t.as_ref().map_or(0,|v|v.len()*12)).sum::<usize>()
    }
}
pub(super) fn deformation(p:&gltf::Primitive,blob:&[u8],count:usize,limit:usize,c:&AtomicBool)->Result<Deformation>{
    let mut result=Deformation::default();let reader=p.reader(|buffer|if buffer.index()==0{Some(blob)}else{None});
    let mut sets=BTreeSet::new();let mut bytes=0usize;
    for (semantic,a) in p.attributes(){if let gltf::Semantic::Joints(set)|gltf::Semantic::Weights(set)=semantic{
        if set>15||a.count()!=count{return Err("E_LIMIT: skin influence sets or extent".into());}sets.insert(set);
    }}
    for set in sets{
        check(c)?;bytes=bytes.checked_add(count.checked_mul(24).ok_or("E_LIMIT: skin bytes")?).filter(|n|*n<=limit).ok_or("E_LIMIT: skin bytes")?;
        let joints=reader.read_joints(set).ok_or("E_INTEGRITY: missing joint influence set")?.into_u16().collect::<Vec<_>>();
        let weights=reader.read_weights(set).ok_or("E_INTEGRITY: missing joint weight set")?.into_f32().collect::<Vec<_>>();
        if joints.len()!=count||weights.len()!=count||weights.iter().flatten().any(|w|!w.is_finite()||*w<0.){return Err("E_INTEGRITY: skin influence values".into());}
        result.influences.push((joints,weights));
    }
    if !result.influences.is_empty(){for i in 0..count{if i%4096==0{check(c)?;}
        let sum=result.influences.iter().flat_map(|(_,w)|w[i]).sum::<f32>();
        if !sum.is_finite()||(sum-1.).abs()>0.01{return Err("E_INTEGRITY: skin weights do not sum to one".into());}
    }}
    if p.morph_targets().len()>256{return Err("E_LIMIT: morph targets".into());}
    for target in p.morph_targets(){
        for accessor in [target.positions(),target.normals(),target.tangents()].into_iter().flatten(){
            if accessor.count()!=count{return Err("E_INTEGRITY: morph target extent".into());}
            bytes=bytes.checked_add(count.checked_mul(12).ok_or("E_LIMIT: morph bytes")?).filter(|n|*n<=limit).ok_or("E_LIMIT: morph bytes")?;
        }
    }
    for (p,n,t) in reader.read_morph_targets(){
        check(c)?;let p=p.map(|v|v.collect::<Vec<_>>());let n=n.map(|v|v.collect::<Vec<_>>());let t=t.map(|v|v.collect::<Vec<_>>());
        for values in [&p,&n,&t].into_iter().flatten(){if values.len()!=count||values.iter().flatten().any(|n|!n.is_finite()){return Err("E_INTEGRITY: morph target values".into());}}
        result.morphs.push((p,n,t));
    }Ok(result)
}

#[derive(Clone)]
struct Node{
    matrix:Option<M4>,translation:V3,rotation:[f32;4],scale:V3,weights:Vec<f32>,skin:Option<usize>,parent:Option<usize>,
}
#[derive(Clone)]
struct Skin{joints:Vec<usize>,inverse:Vec<M4>}
#[derive(Clone,Copy,PartialEq,Eq)]
enum Property{Translation,Rotation,Scale,Weights}
#[derive(Clone,Copy,PartialEq,Eq)]
enum Interpolation{Step,Linear,Cubic}
#[derive(Clone)]
struct Channel{node:usize,property:Property,interpolation:Interpolation,times:Vec<f32>,values:Vec<f32>,components:usize}
#[derive(Clone)]
struct Animation{name:String,channels:Vec<Channel>,start:f32,end:f32}
pub(super) struct Rig{nodes:Vec<Node>,order:Vec<usize>,skins:Vec<Skin>,animations:Vec<Animation>,bytes:usize}
impl Rig{
    pub fn load(doc:&gltf::Document,blob:&[u8],budget:&RenderBudget,limit:usize,c:&AtomicBool)->Result<Self>{
        if doc.nodes().count()>budget.nodes{return Err("E_LIMIT: rig nodes".into());}
        let mut nodes=Vec::new();let mut bytes=0usize;
        for node in doc.nodes(){
            check(c)?;let transform=node.transform();let (translation,rotation,scale)=transform.clone().decomposed();
            let matrix=match transform{gltf::scene::Transform::Matrix{matrix}=>Some(matrix),_=>None};
            if translation.iter().chain(rotation.iter()).chain(scale.iter()).any(|n|!n.is_finite())||matrix.as_ref().is_some_and(|m|m.iter().flatten().any(|n|!n.is_finite())){
                return Err("E_INTEGRITY: native rig node transform".into());
            }
            let morph_count=node.mesh().and_then(|m|m.primitives().next()).map_or(0,|p|p.morph_targets().len());
            let weights=node.weights().or_else(||node.mesh().and_then(|m|m.weights())).map(<[f32]>::to_vec).unwrap_or_else(||vec![0.;morph_count]);
            if weights.len()!=morph_count||weights.iter().any(|n|!n.is_finite()){return Err("E_INTEGRITY: native morph weights".into());}
            nodes.push(Node{matrix,translation,rotation,scale,weights,skin:node.skin().map(|s|s.index()),parent:None});
            bytes=bytes.checked_add(160+morph_count*4).filter(|n|*n<=limit).ok_or("E_LIMIT: rig memory")?;
        }
        for node in doc.nodes(){for child in node.children(){
            let entry=nodes.get_mut(child.index()).ok_or("E_INTEGRITY: rig child")?;
            if entry.parent.replace(node.index()).is_some(){return Err("E_INTEGRITY: multiply parented rig node".into());}
        }}
        let mut order=Vec::with_capacity(nodes.len());let mut pending=BTreeSet::new();
        for (i,node) in nodes.iter().enumerate(){if node.parent.is_none(){pending.insert(i);}}
        let mut children=vec![Vec::new();nodes.len()];for(i,node)in nodes.iter().enumerate(){if let Some(p)=node.parent{children[p].push(i);}}
        while let Some(node)=pending.pop_first(){order.push(node);for child in &children[node]{pending.insert(*child);}}
        if order.len()!=nodes.len(){return Err("E_INTEGRITY: cyclic rig hierarchy".into());}
        let mut skins=Vec::new();
        for skin in doc.skins(){
            check(c)?;let joints=skin.joints().map(|n|n.index()).collect::<Vec<_>>();
            if joints.is_empty()||joints.len()>budget.nodes||joints.iter().copied().collect::<BTreeSet<_>>().len()!=joints.len(){return Err("E_LIMIT: rig joint set".into());}
            bytes=bytes.checked_add(joints.len()*72).filter(|n|*n<=limit).ok_or("E_LIMIT: inverse bind matrices")?;
            let inverse=skin.reader(|buffer|if buffer.index()==0{Some(blob)}else{None}).read_inverse_bind_matrices().map(|i|i.collect::<Vec<_>>()).unwrap_or_else(||vec![IDENTITY;joints.len()]);
            if inverse.len()!=joints.len()||inverse.iter().flatten().flatten().any(|n|!n.is_finite()){return Err("E_INTEGRITY: inverse bind matrix extent or value".into());}
            skins.push(Skin{joints,inverse});
        }
        if doc.animations().len()>1024{return Err("E_LIMIT: animation clips".into());}
        let mut animations=Vec::new();
        for animation in doc.animations(){
            let mut channels=Vec::new();let mut start=f32::INFINITY;let mut end=0f32;let mut bindings=BTreeSet::new();
            for channel in animation.channels(){
                check(c)?;if channels.len()>=65536{return Err("E_LIMIT: animation channel count".into());}
                let target=channel.target();let node=target.node().index();let property=match target.property(){
                    gltf::animation::Property::Translation=>Property::Translation,gltf::animation::Property::Rotation=>Property::Rotation,
                    gltf::animation::Property::Scale=>Property::Scale,gltf::animation::Property::MorphTargetWeights=>Property::Weights,
                };
                if !bindings.insert((node,property as u8)){return Err("E_CONFLICT: repeated animation property channel".into());}
                if nodes[node].matrix.is_some()&&property!=Property::Weights{return Err("E_INTEGRITY: animated TRS targets a matrix node".into());}
                let interpolation=match channel.sampler().interpolation(){gltf::animation::Interpolation::Step=>Interpolation::Step,
                    gltf::animation::Interpolation::Linear=>Interpolation::Linear,gltf::animation::Interpolation::CubicSpline=>Interpolation::Cubic};
                let components=match property{Property::Rotation=>4,Property::Weights=>nodes[node].weights.len(),_=>3};
                if components==0||components>256{return Err("E_INTEGRITY: animation component count".into());}
                let count=channel.sampler().input().count();let multiplicity=if interpolation==Interpolation::Cubic{3}else{1};
                let scalars=count.checked_mul(components).and_then(|n|n.checked_mul(multiplicity)).ok_or("E_LIMIT: animation sampler extent")?;
                bytes=bytes.checked_add(count.checked_add(scalars).and_then(|n|n.checked_mul(4)).ok_or("E_LIMIT: animation bytes")?).filter(|n|*n<=limit).ok_or("E_LIMIT: animation bytes")?;
                if count==0||count>10_000_000{return Err("E_LIMIT: animation timestamps".into());}
                let reader=channel.reader(|buffer|if buffer.index()==0{Some(blob)}else{None});
                let times=reader.read_inputs().ok_or("E_INTEGRITY: animation time sampler")?.collect::<Vec<_>>();
                if times.len()!=count||times.iter().any(|t|!t.is_finite()||*t<0.)||times.windows(2).any(|w|w[0]>=w[1]){return Err("E_INTEGRITY: strictly ordered animation time".into());}
                let values=match reader.read_outputs().ok_or("E_INTEGRITY: animation output sampler")?{
                    gltf::animation::util::ReadOutputs::Translations(v) if property==Property::Translation=>v.flatten().collect::<Vec<_>>(),
                    gltf::animation::util::ReadOutputs::Scales(v) if property==Property::Scale=>v.flatten().collect::<Vec<_>>(),
                    gltf::animation::util::ReadOutputs::Rotations(v) if property==Property::Rotation=>v.into_f32().flatten().collect::<Vec<_>>(),
                    gltf::animation::util::ReadOutputs::MorphTargetWeights(v) if property==Property::Weights=>v.into_f32().collect::<Vec<_>>(),
                    _=>return Err("E_INTEGRITY: animation output type".into()),
                };
                if values.len()!=scalars||values.iter().any(|v|!v.is_finite()){return Err("E_INTEGRITY: animation sample extent or value".into());}
                start=start.min(times[0]);end=end.max(times[count-1]);channels.push(Channel{node,property,interpolation,times,values,components});
            }
            if channels.is_empty(){return Err("E_INTEGRITY: empty native animation".into());}
            animations.push(Animation{name:animation.name().unwrap_or("Animation").into(),channels,start,end});
        }
        Ok(Self{nodes,order,skins,animations,bytes})
    }
    pub fn describe(&self)->Value{json!({"nodes":self.nodes.len(),"skins":self.skins.len(),"decodedBytes":self.bytes,
        "clips":self.animations.iter().enumerate().map(|(i,a)|json!({"index":i,"name":a.name,"start":a.start,"end":a.end,"channels":a.channels.len()})).collect::<Vec<_>>(),
        "interpolation":["STEP","LINEAR","CUBICSPLINE"],"rotation":"quaternion spherical interpolation; normalized cubic output",
        "deformation":"authored morph deltas followed by normalized linear blend skinning","canonicalState":"original bind buffers and transforms retained"})}
    fn pose(&self,view:&NativeView,c:&AtomicBool)->Result<(Vec<Node>,Vec<M4>)>{
        let mut nodes=self.nodes.clone();
        if let Some(index)=view.animation{
            let animation=self.animations.get(index).ok_or("E_RANGE: native animation index")?;
            let time=if view.loop_animation&&animation.end>animation.start{animation.start+(view.time-animation.start).rem_euclid(animation.end-animation.start)}else{view.time.clamp(animation.start,animation.end)};
            for channel in &animation.channels{
                check(c)?;let value=sample(channel,time)?;let node=&mut nodes[channel.node];
                match channel.property{Property::Translation=>node.translation=value.try_into().map_err(|_|"E_SHAPE: translation")?,
                    Property::Rotation=>node.rotation=quaternion(value.try_into().map_err(|_|"E_SHAPE: rotation")?)?,
                    Property::Scale=>node.scale=value.try_into().map_err(|_|"E_SHAPE: scale")?,Property::Weights=>node.weights=value,}
            }
        }
        let mut world=vec![IDENTITY;nodes.len()];
        for &i in &self.order{check(c)?;let node=&nodes[i];let local=match node.matrix{Some(m)=>m,None=>trs(node.translation,quaternion(node.rotation)?,node.scale)};
            world[i]=node.parent.map_or(local,|parent|matmul(world[parent],local));
            if world[i].iter().flatten().any(|n|!n.is_finite()){return Err("E_MATERIALIZATION: animated transform overflow".into());}
        }Ok((nodes,world))
    }
}
fn quaternion(q:[f32;4])->Result<[f32;4]>{
    let length=q.iter().map(|v|v*v).sum::<f32>().sqrt();if !length.is_finite()||length<1e-12{return Err("E_INTEGRITY: degenerate rotation quaternion".into());}Ok(q.map(|v|v/length))
}
fn trs(t:V3,q:[f32;4],s:V3)->M4{
    let[x,y,z,w]=q;let mut result=IDENTITY;
    result[0]=[(1.-2.*(y*y+z*z))*s[0],2.*(x*y+z*w)*s[0],2.*(x*z-y*w)*s[0],0.];
    result[1]=[2.*(x*y-z*w)*s[1],(1.-2.*(x*x+z*z))*s[1],2.*(y*z+x*w)*s[1],0.];
    result[2]=[2.*(x*z+y*w)*s[2],2.*(y*z-x*w)*s[2],(1.-2.*(x*x+y*y))*s[2],0.];result[3]=[t[0],t[1],t[2],1.];result
}
fn sample(channel:&Channel,time:f32)->Result<Vec<f32>>{
    let n=channel.times.len();let lower=channel.times.partition_point(|t|*t<=time).saturating_sub(1).min(n-1);let upper=(lower+1).min(n-1);
    let span=channel.times[upper]-channel.times[lower];let u=if span>0.{((time-channel.times[lower])/span).clamp(0.,1.)}else{0.};
    let components=channel.components;let stride=components*if channel.interpolation==Interpolation::Cubic{3}else{1};
    let center=if channel.interpolation==Interpolation::Cubic{components}else{0};
    let a=&channel.values[lower*stride+center..lower*stride+center+components];
    let b=&channel.values[upper*stride+center..upper*stride+center+components];
    if lower==upper||channel.interpolation==Interpolation::Step{return Ok(a.to_vec());}
    if channel.interpolation==Interpolation::Cubic{
        let out=&channel.values[lower*stride+2*components..lower*stride+3*components];let incoming=&channel.values[upper*stride..upper*stride+components];
        let u2=u*u;let u3=u2*u;
        let values=(0..components).map(|k|(2.*u3-3.*u2+1.)*a[k]+(u3-2.*u2+u)*span*out[k]+(-2.*u3+3.*u2)*b[k]+(u3-u2)*span*incoming[k]).collect::<Vec<_>>();
        if values.iter().any(|v|!v.is_finite()){return Err("E_MATERIALIZATION: cubic animation overflow".into());}return Ok(values);
    }
    if channel.property==Property::Rotation{
        let a=quaternion(a.try_into().map_err(|_|"E_SHAPE: quaternion sample")?)?;let mut b=quaternion(b.try_into().map_err(|_|"E_SHAPE: quaternion sample")?)?;
        let mut cosine=(0..4).map(|k|a[k]*b[k]).sum::<f32>();if cosine<0.{b=b.map(|v|-v);cosine=-cosine;}
        if cosine>0.9995{return Ok(quaternion(std::array::from_fn(|k|a[k]+u*(b[k]-a[k])))?.to_vec());}
        let angle=cosine.clamp(-1.,1.).acos();let sine=angle.sin();let left=((1.-u)*angle).sin()/sine;let right=(u*angle).sin()/sine;
        return Ok(quaternion(std::array::from_fn(|k|a[k]*left+b[k]*right))?.to_vec());
    }
    Ok((0..components).map(|k|a[k]*(1.-u)+b[k]*u).collect())
}

pub(super) fn evaluate(asset:&Asset,view:&NativeView,budget:&RenderBudget,c:&AtomicBool)->Result<Asset>{
    let Some(rig)=&asset.rig else{return Ok(asset.clone())};let(nodes,world)=rig.pose(view,c)?;
    let mut result=asset.clone();result.rig=None;let mut bytes=rig.bytes+
        asset.description["decodedGeometryBytes"].as_u64().unwrap_or(0) as usize+asset.description["decodedImageBytes"].as_u64().unwrap_or(0) as usize;
    let mut bounds=[[f32::INFINITY;3],[f32::NEG_INFINITY;3]];
    for instance in &mut result.instances{
        check(c)?;let node=&nodes[instance.node];let source=&instance.geometry;
        let has_deformation=node.skin.is_some()||!source.deformation.morphs.is_empty();
        if !has_deformation{instance.world=world[instance.node];instance.normal=normal_matrix(instance.world)?;}
        else{
            bytes=bytes.checked_add(source.positions.len()*(12+source.normals.as_ref().map_or(0,|_|12)+source.tangents.as_ref().map_or(0,|_|16)+source.colors.as_ref().map_or(0,|_|16)+source.uvs.len()*8)+source.triangles.len()*12+source.deformation.bytes())
                .filter(|n|*n<=budget.decoded_bytes).ok_or("E_LIMIT: posed geometry memory")?;
            let mut geometry=(**source).clone();
            if geometry.deformation.morphs.len()!=node.weights.len(){return Err("E_INTEGRITY: mesh and morph weight count".into());}
            let skin=node.skin.map(|i|rig.skins.get(i).ok_or("E_INTEGRITY: skin index")).transpose()?;
            let matrices=skin.map(|skin|skin.joints.iter().zip(&skin.inverse).map(|(node,inverse)|matmul(world[*node],*inverse)).collect::<Vec<_>>());
            if skin.is_some()&&geometry.deformation.influences.is_empty(){return Err("E_INTEGRITY: skinned surface without influences".into());}
            for i in 0..geometry.positions.len(){
                if i%1024==0{check(c)?;}let mut p=geometry.positions[i];let mut normal=geometry.normals.as_ref().map(|v|v[i]);let mut tangent=geometry.tangents.as_ref().map(|v|[v[i][0],v[i][1],v[i][2]]);
                for ((position_delta,normal_delta,tangent_delta),weight) in geometry.deformation.morphs.iter().zip(&node.weights){
                    if let Some(delta)=position_delta{p=add(p,mul(delta[i],*weight));}
                    if let (Some(n),Some(delta))=(&mut normal,normal_delta){*n=add(*n,mul(delta[i],*weight));}
                    if let (Some(t),Some(delta))=(&mut tangent,tangent_delta){*t=add(*t,mul(delta[i],*weight));}
                }
                let matrix=if let Some(matrices)=&matrices{
                    let mut sum=[[0.;4];4];let mut total=0.;
                    for(joints,weights)in &geometry.deformation.influences{for k in 0..4{let weight=weights[i][k];if weight==0.{continue;}
                        let matrix=matrices.get(joints[i][k] as usize).ok_or("E_INTEGRITY: joint palette index")?;
                        for column in 0..4{for row in 0..4{sum[column][row]+=matrix[column][row]*weight;}}total+=weight;
                    }}if total<=0.||!total.is_finite(){return Err("E_INTEGRITY: zero skin weight".into());}
                    for column in &mut sum{for entry in column{*entry/=total;}}sum
                }else{world[instance.node]};
                geometry.positions[i]=position(matrix,p);
                if let Some(n)=normal{geometry.normals.as_mut().ok_or("E_INTEGRITY: normal target")?[i]=transformed_normal(normal_matrix(matrix)?,n);}
                if let Some(t)=tangent{let t=norm(direction(matrix,t));let target=&mut geometry.tangents.as_mut().ok_or("E_INTEGRITY: tangent target")?[i];target[..3].copy_from_slice(&t);}
            }
            geometry.deformation=Deformation::default();instance.geometry=Arc::new(geometry);instance.world=IDENTITY;instance.normal=normal_matrix(IDENTITY)?;
        }
        for (i,p) in instance.geometry.positions.iter().enumerate(){if i%4096==0{check(c)?;}let p=position(instance.world,*p);
            if p.iter().any(|n|!n.is_finite()){return Err("E_MATERIALIZATION: posed vertex overflow".into());}
            for k in 0..3{bounds[0][k]=bounds[0][k].min(p[k]);bounds[1][k]=bounds[1][k].max(p[k]);}
        }
    }
    // Keep the inspection camera in the original coordinate frame. Recentring
    // on every evaluated bound would make a translated subject appear still.
    result.description["evaluatedBounds"]=json!(bounds);result.description["evaluatedTime"]=json!(view.time);result.description["evaluatedAnimation"]=json!(view.animation);Ok(result)
}
