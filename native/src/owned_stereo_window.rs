//! Metered subchart of one rectified, parallel pinhole pair. The two
//! crops have the same origin. Pixel coordinates and camera centre stay
//! in the original chart, even when depth is recovered out of order.
use super::*;

pub(crate) fn rectified(q:&Value,left:RgbaImage,right:RgbaImage,b:&mut Budget,c:&AtomicBool)->Result<Value>{
    let [f,baseline,cx,cy,near,far,edge]=finite_row::<7>(&q["camera"])?;
    if f<=0.||baseline<=0.||near<=0.||near>=far||edge<=0.||f*baseline/near>384.||
        f*baseline*(1./near-1./far)<4.||[f,baseline,cx,cy,near,far,edge].iter().any(|v|v.abs()>1e7){
        return Err("E_EVIDENCE: rectified calibration or usable disparity interval".into())
    }
    let columns=cap(q,"columns")?;
    let rows=cap(q,"rows")?;
    let step=cap(q,"spacing")?;
    if !(2..=33).contains(&columns)||!(2..=17).contains(&rows)||!(2..=32).contains(&step){
        return Err("E_RANGE: bounded rectified subchart".into())
    }
    let coordinate=|key:&str|->Result<usize>{Ok(usize::try_from(q[key].as_u64().filter(|n|*n<=65536).ok_or("E_RANGE: stereo coordinate")?)?)};
    let (u,v)=(coordinate("u")?,coordinate("v")?);
    let (x,y)=(coordinate("x")?,coordinate("y")?);
    let (w,h)=(coordinate("fullWidth")?,coordinate("fullHeight")?);
    let (rw,rh)=(left.width() as usize,left.height() as usize);
    let margin=(f*baseline/near).ceil() as usize+6;
    if left.dimensions()!=right.dimensions()||u+rw>w||v+rh>h||x<u+5||y<v+5||
        x+(columns-1)*step+5>=u+rw||y+(rows-1)*step+5>=v+rh||
        (u>0&&x<u+margin)||(u+rw<w&&x+(columns-1)*step+margin>=u+rw)||
        !(0. ..w as f64).contains(&cx)||!(0. ..h as f64).contains(&cy){
        return Err("E_FRAME: raster does not cover reciprocal search".into())
    }
    let camera=|offset:f64|Camera::new(&json!([[f,0.,cx-u as f64,-f*offset],[0.,f,cy-v as f64,0.],[0.,0.,1.,0.]]));
    let a=View{image:&left,camera:camera(0.)?};
    let z=View{image:&right,camera:camera(baseline)?};
    let range=[near,far];
    let precision=(f*baseline*(1./near-1./far)).ceil() as usize;
    let p=Numerics{width:precision+1,radius:3,texture:0.0001,correlation:0.82,margin:0.035,
        reciprocal_pixels:0.8,reciprocal_metres:edge/2.,edge,depth_ratio:1.15,alpha:255,
        slope_samples:1,slope_limit:0.,refinement:0};
    b.reserve((columns*rows*4096+p.width*8) as u64)?;
    let mut scores=vec![0.;p.width];
    let mut observed=Vec::with_capacity(rows*columns);
    let mut points=Vec::with_capacity(rows*columns);
    for j in 0..rows{for i in 0..columns{
        let px=x+i*step;
        let py=y+j*step;
        let xy=[(px-u)as f64,(py-v)as f64];
        let hit=observe_pair(a,z,0,xy,range,range,p,&mut scores,b,c)?.map(|pair|{
            let depth=pair.match_[0].depth;
            let position=a.camera.unproject(xy[0],xy[1],depth);
            let mut support=[None;MAX_STEREO_VIEWS];
            support[0]=Some(pair);
            Sample{position,metric_depth:depth,uv:[(px as f64+0.5)/w as f64,(py as f64+0.5)/h as f64],
                correlation:pair.match_[0].correlation.min(pair.match_[1].correlation),
                left_pixel:[(px-u)as i32,(py-v)as i32],support,span_metres:0.}
        });
        // Y up and -Z forward form a proper rotation from camera to glTF.
        points.push(hit.map(|s|[s.position[0],-s.position[1],-s.position[2],s.uv[0],s.uv[1],s.correlation]));
        observed.push(hit);
    }}
    let mut faces=Vec::new();
    for row in 0..rows-1{for col in 0..columns-1{
        let i=row*columns+col;
        let [a0,b0,c0,d0]=[i,i+1,i+columns,i+columns+1];
        let mut proposed=[None;4];
        for (slot,face) in [[a0,b0,c0],[b0,d0,c0],[a0,b0,d0],[a0,d0,c0]].into_iter().enumerate(){
            proposed[slot]=triangle_contact(face,&observed,a,z,&[],p,1,true,b,c)?;
        }
        let rank=|set:&[Option<SurfaceCandidate>]|{
            set.iter().flatten().fold((0usize,0f64,0f64),|(n,q,e),t|(n+1,q+t.confidence,e+t.extent))
        };
        let l=rank(&proposed[..2]);let r=rank(&proposed[2..]);
        let order=l.0.cmp(&r.0).then(l.1.total_cmp(&r.1)).then(r.2.total_cmp(&l.2));
        for candidate in (if order.is_lt(){&proposed[2..]}else{&proposed[..2]}).iter().flatten(){
            faces.push(candidate.face);
        }
    }}
    Ok(json!({"points":points,"faces":faces,"depthHypotheses":p.width,
        "independentAcceptance":false,"hiddenGeometryConstructed":false}))
}
