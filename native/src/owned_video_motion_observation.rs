//! Compact K06 region readback from actual decoded presentation pixels.
//! No complete frame tensor enters the interpreted Motion program.
use super::{amount,held,required,sha256,vector,Time};
use crate::{owned_inference::Budget,Result};
use image::RgbaImage;
use serde_json::{json,Value};
use std::ops::Range;
use std::sync::atomic::AtomicBool;

#[derive(Clone,Copy)]
enum Quantity { Position, Opacity, Color }

struct Sample {
    frame: usize,
    row: usize,
    ordinal: usize,
    pixels: Vec<(u32,u32)>,
    measured: Option<([f64;3],usize,bool)>,
}
struct Region {
    quantity: Quantity,
    minimum_alpha: f64,
    count: usize,
}

pub(super) struct Observation {
    samples: Vec<Sample>,
    rows: Vec<Region>,
    next: usize,
    extent: Option<(u32,u32)>,
}

impl Observation {
    pub(super) fn admit(policy:&Value,inputs:&Value,b:&mut Budget,c:&AtomicBool)->Result<Self>{
        let maximum=required(policy,"maximumObservations")?;
        let max_pixels=required(policy,"maximumPixelsPerObservation")?;
        let rows=inputs["regions"].as_array().filter(|v|!v.is_empty()&&v.len()<=maximum)
            .ok_or("E_TYPE: actual bounded original Motion regions")?;
        let mut counts=0usize;
        for row in rows{
            b.charge(1,c)?;
            let n=row["samples"].as_array().filter(|v|!v.is_empty()).ok_or("E_TYPE: actual Motion samples")?.len();
            counts=counts.checked_add(n).filter(|n|*n<=maximum).ok_or("E_LIMIT: actual Motion source sample extent")?;
        }
        let mut samples=vector::<Sample>(counts,b)?;
        let mut regions=vector::<Region>(rows.len(),b)?;
        for (row_index,row) in rows.iter().enumerate(){
            let quantity=match row["quantity"].as_str(){
                Some("position")=>Quantity::Position,Some("opacity")=>Quantity::Opacity,Some("color")=>Quantity::Color,
                _=>return Err("E_TYPE: actual requested Motion observed quantity".into()),
            };
            let minimum_alpha=row["minimumObservedAlphaMass"].as_f64().filter(|n|n.is_finite()&&*n>=0.)
                .ok_or("E_TYPE: nonnegative observed Motion alpha threshold")?;
            let rows=row["samples"].as_array().ok_or("E_TYPE: actual Motion sample records")?;
            for (ordinal,sample) in rows.iter().enumerate(){
                b.charge(1,c)?;
                let frame=usize::try_from(sample["frame"].as_u64().ok_or("E_TYPE: actual displayed frame ordinal")?)?;
                let points=sample["pixels"].as_array().filter(|v|!v.is_empty()&&v.len()<=max_pixels)
                    .ok_or("E_LIMIT: actual Motion sample coordinates")?;
                let mut pixels=vector(points.len(),b)?;
                for point in points{
                    b.charge(1,c)?;
                    let (x,y)=point.as_array().filter(|v|v.len()==2).and_then(|v|Some((v[0].as_u64()?,v[1].as_u64()?)))
                        .ok_or("E_TYPE: actual source pixel coordinate pair")?;
                    pixels.push((u32::try_from(x)?,u32::try_from(y)?));
                }
                b.charge(u64::try_from(pixels.len())?.saturating_mul(64),c)?;
                pixels.sort_unstable();
                if pixels.windows(2).any(|p|p[0]==p[1]){return Err("E_TYPE: duplicate Motion sample coordinate".into());}
                samples.push(Sample{frame,row:row_index,ordinal,pixels,measured:None});
            }
            regions.push(Region{quantity,minimum_alpha,count:rows.len()});
        }
        b.charge(u64::try_from(samples.len())?.saturating_mul(64),c)?;
        samples.sort_unstable_by_key(|sample|(sample.frame,sample.row,sample.ordinal));
        Ok(Self{samples,rows:regions,next:0,extent:None})
    }

    pub(super) fn range(&self)->Result<Range<usize>>{
        let first=self.samples.first().ok_or("E_TYPE: empty Motion raster observation")?;
        let last=self.samples.last().ok_or("E_TYPE: empty Motion raster observation")?;
        Ok(first.frame..last.frame.checked_add(1).ok_or("E_LIMIT: actual requested frame window")?)
    }
    pub(super) fn wants(&self,frame:usize)->bool{
        self.samples.get(self.next).is_some_and(|sample|sample.frame==frame)
    }
    pub(super) fn visit(&mut self,frame:usize,canvas:&RgbaImage,b:&mut Budget,c:&AtomicBool)->Result<()>{
        if self.samples.get(self.next).is_some_and(|sample|sample.frame<frame){
            return Err("E_CLOCK: a requested actual Motion source frame was not displayed".into());
        }
        while self.wants(frame){
            let sample=&mut self.samples[self.next];
            let extent=canvas.dimensions();
            if self.extent.is_some_and(|prior|prior!=extent){return Err("E_CAPABILITY: changing Motion raster coordinate domain".into());}
            self.extent=Some(extent);
            let region=&self.rows[sample.row];
            let mut weight=0f64;let mut values=[0f64;3];
            for &(x,y) in &sample.pixels{
                b.charge(12,c)?;
                if x>=extent.0||y>=extent.1{return Err("E_RANGE: actual Motion sample outside original presentation raster".into());}
                let pixel=canvas.get_pixel(x,y).0;
                let alpha=f64::from(pixel[3]);
                weight+=alpha;
                match region.quantity{
                    Quantity::Position=>{values[0]+=alpha*f64::from(x);values[1]+=alpha*f64::from(y);}
                    Quantity::Color=>{for i in 0..3{values[i]+=alpha*f64::from(pixel[i]);}}
                    Quantity::Opacity=>{},
                }
            }
            let visible=weight>region.minimum_alpha*255.;
            let dimensions=match region.quantity{
                Quantity::Position=>{if visible{values[0]/=weight;values[1]/=weight;}else{values=[0.;3];}2}
                Quantity::Opacity=>{values[0]=weight/(sample.pixels.len()as f64*255.);1}
                Quantity::Color=>{if visible{for value in &mut values{*value/=weight*255.;}}else{values=[0.;3];}3}
            };
            let reservation=held(&sample.pixels)?;
            sample.pixels=Vec::new();b.release(reservation);
            sample.measured=Some((values,dimensions,visible));self.next+=1;
        }
        Ok(())
    }

    pub(super) fn finish(self,clocks:Vec<(Time,Option<Time>)>,metadata:Value,bytes:&[u8],
        b:&mut Budget,c:&AtomicBool)->Result<Value>{
        if self.next!=self.samples.len(){return Err("E_CLOCK: incomplete original Motion sample frame coverage".into());}
        let (width,height)=self.extent.ok_or("E_CLOCK: no actual original Motion pixels were selected")?;
        let zero=matches!(metadata["container"].as_str(),Some("apng"|"ugoira"|"gif"));
        // Certify the full displayed clock without allocating or returning a full
        // per-frame record tree. Exact selected times survive, not a guessed FPS.
        for (index,(start,declared)) in clocks.iter().copied().enumerate(){
            b.charge(1,c)?;
            let duration=clocks.get(index+1).map(|p|p.0.sub(start)).transpose()?.or(declared)
                .ok_or("E_CLOCK: missing actual final Motion duration")?;
            if duration.n<0||duration.n==0&&!zero{return Err("E_CLOCK: nonordered actual Motion display clock".into());}
        }
        let extent=amount(self.samples.len(),2048)?.checked_add(amount(self.rows.len(),512)?)
            .and_then(|v|v.checked_add(4096)).ok_or("E_LIMIT: retained compact Motion observation")?;
        b.reserve(u64::try_from(extent)?)?;
        let mut rows:Vec<Vec<Value>>=self.rows.iter().map(|row|vec![Value::Null;row.count]).collect();
        for sample in self.samples{
            b.charge(8,c)?;
            let (values,n,visible)=sample.measured.ok_or("E_INTEGRITY: missing actual region readback")?;
            let time=clocks.get(sample.frame).ok_or("E_CLOCK: selected original frame ordinal")?.0.value()?;
            rows[sample.row][sample.ordinal]=json!({"time":time,"value":&values[..n],"visible":vec![visible;n],
                "sourceFrame":sample.frame,"semanticSelection":"owned-region-membership;actual-original-pixel-measurement"});
        }
        Ok(json!({"rows":rows,"width":width,"height":height,"sourceSha256":sha256(bytes,b,c)?,
            "originalFrameCount":clocks.len(),"completeOriginalClockObserved":true,"originalSourcePreserved":true}))
    }
}

#[cfg(test)]
mod future_observation_fixtures{
    use super::*;
    use crate::owned_video::decode;

    #[test]
    fn actual_gif_presentation_is_measured_in_two_regions_without_retaining_raster_tensor(){
        let cancel=AtomicBool::new(false);
        // Actual 1×1 two-frame GIF with different source palette indices
        // and delays. Matching fixture stores no renderer output or claim.
        let mut bytes=b"GIF89a".to_vec();
        bytes.extend([1,0,1,0,0x80,0,0,255,0,0,0,255,0]);
        for (delay,data) in [(7u8,0x44u8),(11,0x4c)]{
            bytes.extend([0x21,0xf9,4,0,delay,0,0,0,
                          0x2c,0,0,0,0,1,0,1,0,0,2,2,data,1,0]);
        }
        bytes.push(0x3b);
        let mut limits=Budget::new(1<<20,1<<22);
        let program=json!({"maximumFrames":4,"maximumPixels":4,"maximumFramePixels":1,
            "maximumMetadataBytes":65536,"maximumEncodedFrameBytes":64,
            "motionObservation":{"maximumObservations":4,"maximumPixelsPerObservation":2}});
        let selection=json!({"regions":[
            {"quantity":"color","minimumObservedAlphaMass":0.0,"samples":[{"frame":1,"pixels":[[0,0]]}]},
            {"quantity":"opacity","minimumObservedAlphaMass":0.0,"samples":[{"frame":0,"pixels":[[0,0]]}]}
        ]});
        let actual=decode(&program,&selection,&bytes,&mut limits,&cancel).unwrap();
        assert_eq!(actual["rows"][0][0]["time"],json!({"numerator":7,"denominator":100}));
        assert_eq!(actual["rows"][0][0]["value"],json!([0.0,1.0,0.0]));
        assert_eq!(actual["rows"][1][0]["value"],json!([1.0]));
        assert_eq!(actual["originalFrameCount"],2);
        assert!(actual.get("frames").is_none());
        let mut wrong=selection;
        wrong["regions"][1]["samples"][0]["frame"]=json!(2);
        let mut other=Budget::new(1<<20,1<<22);
        assert!(decode(&program,&wrong,&bytes,&mut other,&cancel).is_err());
    }
}
