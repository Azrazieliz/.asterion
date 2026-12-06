//! Actual conventional video decoding for file-owned media/perception programs.
//!
//! The decoder owns no learned interpretation. It preserves presentation clocks,
//! actual source packets and resource boundaries. PNG-in-MOV and VP8 IVF/WebM
//! reuse the admitted generic image/VP8 libraries; other codecs fail explicitly.
use crate::{Result,owned_inference::Budget};
use image::RgbaImage;
use serde_json::{json,Value};
use sha2::{Digest,Sha256};
use std::{io::{Cursor,Read},sync::atomic::AtomicBool};

#[derive(Clone,Copy,Debug)]
struct Time {n:i128,d:u128}
fn gcd(mut a:u128,mut b:u128)->u128{while b!=0{let r=a%b;a=b;b=r;}a}
impl Time{
    fn new(n:i128,d:u128)->Result<Self>{if d==0{return Err("E_CLOCK: zero native video denominator".into());}let g=gcd(n.unsigned_abs(),d);Ok(Self{n:n/i128::try_from(g)?,d:d/g})}
    fn add(self,other:Self)->Result<Self>{let g=gcd(self.d,other.d);let a=other.d/g;let b=self.d/g;Self::new(self.n.checked_mul(i128::try_from(a)?).and_then(|v|other.n.checked_mul(i128::try_from(b).ok()?).and_then(|u|v.checked_add(u))).ok_or("E_LIMIT: exact video clock")?,self.d.checked_mul(a).ok_or("E_LIMIT: exact video clock")?)}
    fn sub(self,other:Self)->Result<Self>{self.add(Self{n:other.n.checked_neg().ok_or("E_LIMIT: video clock")?,d:other.d})}
    fn value(self)->Result<Value>{Ok(json!({"numerator":i64::try_from(self.n)?,"denominator":u64::try_from(self.d)?}))}
}
fn float_time(value:f64)->Result<Time>{
    if !value.is_finite()||value<0.0{return Err("E_CLOCK: native container duration".into());}if value==0.0{return Time::new(0,1);}
    let bits=value.to_bits();let exponent=((bits>>52)&0x7ff)as i32;let mantissa=(bits&((1u64<<52)-1))|if exponent==0{0}else{1u64<<52};let power=if exponent==0{-1074}else{exponent-1023-52};
    if power>=0{let factor=1i128.checked_shl(u32::try_from(power)?).filter(|n|*n>0).ok_or("E_RANGE: exact container duration")?;Time::new(i128::from(mantissa).checked_mul(factor).ok_or("E_RANGE: exact container duration")?,1)}else{Time::new(i128::from(mantissa),1u128.checked_shl(power.unsigned_abs()).ok_or("E_RANGE: exact container duration")?)}
}
#[derive(Clone)]
struct Packet{start:usize,size:usize,time:Time,duration:Option<Time>}
fn required(v:&Value,key:&str)->Result<usize>{Ok(usize::try_from(v[key].as_u64().filter(|n|*n>0).ok_or_else(||format!("E_TYPE: explicit video {key}"))?)?)}
fn be32(bytes:&[u8],offset:usize)->Result<u32>{Ok(u32::from_be_bytes(bytes.get(offset..offset.checked_add(4).ok_or("E_LIMIT: byte offset")?).ok_or("E_TRUNCATED: video integer")?.try_into()?))}
fn be64(bytes:&[u8],offset:usize)->Result<u64>{Ok(u64::from_be_bytes(bytes.get(offset..offset.checked_add(8).ok_or("E_LIMIT: byte offset")?).ok_or("E_TRUNCATED: video integer")?.try_into()?))}
fn span<'a>(bytes:&'a[u8],start:usize,size:usize)->Result<&'a[u8]>{bytes.get(start..start.checked_add(size).ok_or("E_LIMIT: video span")?).ok_or_else(||"E_TRUNCATED: actual video packet".into())}
fn amount(count:usize,each:usize)->Result<usize>{count.checked_mul(each).ok_or_else(||"E_LIMIT: actual video allocation extent".into())}
fn offset(start:usize,index:usize,stride:usize)->Result<usize>{start.checked_add(amount(index,stride)?).ok_or_else(||"E_LIMIT: actual video table offset".into())}
fn reserve_items<T>(items:&mut Vec<T>,additional:usize,b:&mut Budget)->Result<()>{
    let needed=items.len().checked_add(additional).ok_or("E_LIMIT: actual video vector extent")?;
    if needed>items.capacity(){let before=amount(items.capacity(),std::mem::size_of::<T>())?;let allocation=amount(needed,std::mem::size_of::<T>())?;
        b.reserve(u64::try_from(allocation)?)?;if let Err(error)=items.try_reserve_exact(needed-items.len()){b.release(u64::try_from(allocation)?);return Err(error.into());}
        b.release(u64::try_from(before)?);
    }Ok(())
}
fn vector<T>(count:usize,b:&mut Budget)->Result<Vec<T>>{let mut result=Vec::new();reserve_items(&mut result,count,b)?;Ok(result)}
fn held<T>(items:&Vec<T>)->Result<u64>{Ok(u64::try_from(amount(items.capacity(),std::mem::size_of::<T>())?)?)}
fn bounded_vint(bytes:&[u8],start:usize,end:usize,id:bool)->Result<(u64,usize,bool)>{
    if start>=end||end>bytes.len(){return Err("E_TRUNCATED: bounded EBML integer".into());}
    let result=vint(&bytes[..end],start,id)?;
    if start.checked_add(result.1).is_none_or(|value|value>end){return Err("E_TRUNCATED: bounded EBML integer width".into());}Ok(result)
}

#[derive(Clone,Copy)]
struct Atom{kind:[u8;4],start:usize,end:usize}
fn atoms(bytes:&[u8],start:usize,end:usize,b:&mut Budget,c:&AtomicBool)->Result<Vec<Atom>>{
    if start>end||end>bytes.len(){return Err("E_TRUNCATED: actual atom parent extent".into());}
    let mut at=start;let mut result=Vec::new();
    while at<end{b.charge(1,c)?;if end-at<8{return Err("E_TRUNCATED: atom header within parent".into());}let size=be32(bytes,at)?;let kind=span(bytes,at+4,4)?.try_into()?;
        let(header,length)=if size==1{if end-at<16{return Err("E_TRUNCATED: extended atom header".into());}(16,usize::try_from(be64(bytes,at+8)?)?)}else if size==0{(8,end-at)}else{(8,size as usize)};
        if length<header||at.checked_add(length).is_none_or(|value|value>end){return Err("E_TRUNCATED: video container atom".into());}
        reserve_items(&mut result,1,b)?;result.push(Atom{kind,start:at+header,end:at+length});at+=length;
    }Ok(result)
}
fn child(bytes:&[u8],parent:Atom,kind:&[u8;4],b:&mut Budget,c:&AtomicBool)->Result<Atom>{
    let children=atoms(bytes,parent.start,parent.end,b,c)?;let mut selected=None;
    for value in &children{if &value.kind==kind{if selected.is_some(){return Err(format!("E_TYPE: unique actual video atom {:?}",kind).into());}selected=Some(*value);}}
    let retained=held(&children)?;drop(children);b.release(retained);selected.ok_or_else(||format!("E_TYPE: unique actual video atom {:?}",kind).into())
}
fn full(bytes:&[u8],atom:Atom)->Result<&[u8]>{span(bytes,atom.start,atom.end-atom.start)}

fn movie_packets(bytes:&[u8],inputs:&Value,maximum:usize,b:&mut Budget,c:&AtomicBool)->Result<(Vec<Packet>,Value)>{
    b.reserve(8192)?;
    let top=atoms(bytes,0,bytes.len(),b,c)?;let moov=top.iter().find(|value|&value.kind==b"moov").copied().ok_or("E_TYPE: actual movie metadata")?;
    if top.iter().any(|value|&value.kind==b"moof"){return Err("E_CAPABILITY: fragmented movie sample indexing is not available in this decoder".into());}
    let mut tracks=Vec::new();
    for track in atoms(bytes,moov.start,moov.end,b,c)?.into_iter().filter(|value|&value.kind==b"trak"){
        let mdia=child(bytes,track,b"mdia",b,c)?;let h=full(bytes,child(bytes,mdia,b"hdlr",b,c)?)?;
        if h.get(8..12)!=Some(b"vide"){continue;}
        let tk=full(bytes,child(bytes,track,b"tkhd",b,c)?)?;let id=be32(tk,if tk.first()==Some(&1){20}else{12})?;
        reserve_items(&mut tracks,1,b)?;tracks.push((id,track,mdia));
    }
    let chosen=if let Some(id)=inputs.get("track").filter(|value|!value.is_null()){let id=u32::try_from(id.as_u64().ok_or("E_TYPE: video track")?)?;tracks.into_iter().find(|value|value.0==id).ok_or("E_NOT_FOUND: actual video track")?}
        else{if tracks.len()!=1{return Err("E_AMBIGUOUS: select the actual movie video track".into());}tracks.remove(0)};
    let(id,track,mdia)=chosen;
    let track_header=full(bytes,child(bytes,track,b"tkhd",b,c)?)?;let track_matrix=match track_header.first(){Some(0)=>40,Some(1)=>52,_=>return Err("E_TYPE: movie track-header version".into())};
    let identity=[0x0001_0000u32,0,0,0,0x0001_0000,0,0,0,0x4000_0000];let mut actual_track_matrix=[0u32;9];
    for(index,value)in actual_track_matrix.iter_mut().enumerate(){*value=be32(track_header,offset(track_matrix,index,4)?)?;}
    let track_width=be32(track_header,offset(track_matrix,9,4)?)?;let track_height=be32(track_header,offset(track_matrix,10,4)?)?;
    let movie_header=full(bytes,child(bytes,moov,b"mvhd",b,c)?)?;let matrix_offset=match movie_header.first(){Some(0)=>36,Some(1)=>48,_=>return Err("E_TYPE: movie-header version".into())};
    let mut actual_movie_matrix=[0u32;9];for(index,value)in actual_movie_matrix.iter_mut().enumerate(){*value=be32(movie_header,offset(matrix_offset,index,4)?)?;}
    if actual_track_matrix!=identity||actual_movie_matrix!=identity{return Err("E_CAPABILITY: authored movie presentation matrix needs its actual geometric transform".into());}
    if atoms(bytes,track.start,track.end,b,c)?.iter().any(|value|&value.kind==b"edts"){return Err("E_CAPABILITY: an authored movie edit list needs its exact timeline decoder".into());}
    let header=full(bytes,child(bytes,mdia,b"mdhd",b,c)?)?;let version=*header.first().ok_or("E_TRUNCATED: media clock")?;
    let(scale,duration)=match version{0=>(be32(header,12)?,u64::from(be32(header,16)?)),1=>(be32(header,20)?,be64(header,24)?),_=>return Err("E_TYPE: movie media clock version".into())};
    if scale==0{return Err("E_CLOCK: actual movie time scale".into());}
    let table=child(bytes,child(bytes,mdia,b"minf",b,c)?,b"stbl",b,c)?;
    let description=full(bytes,child(bytes,table,b"stsd",b,c)?)?;
    if be32(description,4)?!=1||description.get(12..16)!=Some(b"png "){return Err("E_CAPABILITY: movie track needs its actual owned codec; this path decodes PNG samples".into());}
    let description_size=usize::try_from(be32(description,8)?)?;
    if description_size<86||description_size.checked_add(8)!=Some(description.len()){return Err("E_TYPE: actual movie visual sample description extent".into());}
    let sample_width=u16::from_be_bytes(span(description,40,2)?.try_into()?);let sample_height=u16::from_be_bytes(span(description,42,2)?.try_into()?);
    if sample_width==0||sample_height==0||track_width!=u32::from(sample_width)<<16||track_height!=u32::from(sample_height)<<16{return Err("E_CAPABILITY: movie display scaling requires its exact source transform".into());}
    let mut pixel_aspect=None;
    for extension in atoms(description,94,description.len(),b,c)?{match &extension.kind{
        b"pasp"=>{let value=full(description,extension)?;let horizontal=be32(value,0)?;let vertical=be32(value,4)?;
            if value.len()!=8||horizontal==0||horizontal!=vertical||pixel_aspect.is_some(){return Err("E_CAPABILITY: non-square or conflicting movie pixel aspect".into());}pixel_aspect=Some([horizontal,vertical]);},
        b"clap"|b"colr"|b"fiel"=>return Err("E_CAPABILITY: authored clean aperture, color override or field presentation needs its exact decoder".into()),
        b"btrt"=>{},
        _=>return Err("E_CAPABILITY: unrecognized movie visual sample extension".into()),
    }}
    let sizes=full(bytes,child(bytes,table,b"stsz",b,c)?)?;let uniform=be32(sizes,4)? as usize;let count=be32(sizes,8)? as usize;
    if count==0||count>maximum{return Err("E_BUDGET: complete movie frame count".into());}
    let mut actual_sizes=vector(count,b)?;for index in 0..count{b.charge(1,c)?;actual_sizes.push(if uniform!=0{uniform}else{be32(sizes,offset(12,index,4)?)? as usize});}let sizes=actual_sizes;
    let children=atoms(bytes,table.start,table.end,b,c)?;let offsets=children.iter().find(|value|&value.kind==b"co64"||&value.kind==b"stco").copied().ok_or("E_TYPE: actual movie chunk positions")?;
    let raw=full(bytes,offsets)?;let chunk_count=be32(raw,4)? as usize;
    if chunk_count==0||chunk_count>count{return Err("E_TYPE: actual movie chunk count".into());}
    let mut positions=vector(chunk_count,b)?;for index in 0..chunk_count{b.charge(1,c)?;positions.push(if &offsets.kind==b"co64"{usize::try_from(be64(raw,offset(8,index,8)?)?)?}else{be32(raw,offset(8,index,4)?)? as usize});}
    let stsc=full(bytes,child(bytes,table,b"stsc",b,c)?)?;let runs=be32(stsc,4)? as usize;
    if runs==0||runs>chunk_count{return Err("E_TYPE: actual movie sample/chunk runs".into());}
    let mut mappings=vector(runs,b)?;for index in 0..runs{b.charge(1,c)?;let first=be32(stsc,offset(8,index,12)?)? as usize;let samples=be32(stsc,offset(12,index,12)?)? as usize;let description=be32(stsc,offset(16,index,12)?)?;
        if samples==0||description!=1||first==0||first>chunk_count||mappings.last().is_some_and(|(previous,_)|*previous>=first){return Err("E_TYPE: movie sample/chunk mapping".into());}mappings.push((first,samples));}
    if mappings[0].0!=1{return Err("E_TYPE: movie initial chunk mapping".into());}
    let stts=full(bytes,child(bytes,table,b"stts",b,c)?)?;let clock_runs=be32(stts,4)? as usize;if clock_runs>count{return Err("E_TYPE: movie duration run count".into());}let mut durations=vector(count,b)?;
    for index in 0..clock_runs{b.charge(1,c)?;let samples=be32(stts,offset(8,index,8)?)? as usize;let delta=be32(stts,offset(12,index,8)?)?;
        if delta==0||durations.len().checked_add(samples).is_none_or(|n|n>count){return Err("E_CLOCK: actual movie sample durations".into());}durations.extend(std::iter::repeat_n(delta,samples));}
    if durations.len()!=count{return Err("E_CLOCK: movie duration table coverage".into());}
    let mut presentation=vector(count,b)?;presentation.resize(count,0i64);
    if let Some(atom)=children.iter().find(|value|&value.kind==b"ctts"){
        let raw=full(bytes,*atom)?;let version=*raw.first().ok_or("E_TRUNCATED: composition header")?;if version>1{return Err("E_CLOCK: movie composition clock version".into());}let runs=be32(raw,4)? as usize;let mut at=0usize;
        if runs>count{return Err("E_TYPE: movie composition run count".into());}
        for index in 0..runs{b.charge(1,c)?;let samples=be32(raw,offset(8,index,8)?)? as usize;let raw_offset=be32(raw,offset(12,index,8)?)?;let displacement=if version==0{i64::from(raw_offset)}else{i64::from(raw_offset as i32)};
            let end=at.checked_add(samples).filter(|n|*n<=count).ok_or("E_CLOCK: composition table extent")?;presentation[at..end].fill(displacement);at=end;}
        if at!=count{return Err("E_CLOCK: composition table coverage".into());}
    }
    let mut packets=vector(count,b)?;let(mut sample,mut mapping,mut clock)=(0usize,0usize,0u64);
    for (index,position)in positions.iter().enumerate(){while mapping+1<mappings.len()&&mappings[mapping+1].0<=index+1{mapping+=1;}let mut at=*position;
        for _ in 0..mappings[mapping].1{b.charge(1,c)?;if sample>=count{return Err("E_TYPE: excess movie samples".into());}let size=sizes[sample];span(bytes,at,size)?;
            if !top.iter().any(|atom|&atom.kind==b"mdat"&&at>=atom.start&&at.checked_add(size).is_some_and(|end|end<=atom.end)){return Err("E_SCOPE: movie sample leaves actual media data".into());}
            packets.push(Packet{start:at,size,time:Time::new(i128::from(clock)+i128::from(presentation[sample]),u128::from(scale))?,duration:Some(Time::new(i128::from(durations[sample]),u128::from(scale))?)});
            at=at.checked_add(size).ok_or("E_LIMIT: movie offset")?;clock=clock.checked_add(u64::from(durations[sample])).ok_or("E_LIMIT: movie clock")?;sample+=1;}}
    if sample!=count||clock!=duration{return Err("E_CLOCK: complete actual movie sample coverage differs from its declared duration".into());}
    // Every denominator here divides this actual u32 media time scale. Restore
    // integer presentation ticks for ordering; reduced numerators alone do
    // not preserve rational order.
    b.charge(u64::try_from(count)?.checked_mul(u64::from(usize::BITS-count.max(1).leading_zeros())).ok_or("E_LIMIT: movie presentation sorting work")?,c)?;
    packets.sort_unstable_by_key(|packet|packet.time.n*(u128::from(scale)/packet.time.d)as i128);
    Ok((packets,json!({"container":"quicktime","codec":"png","track":id,"timeScale":scale,"declaredDurationTicks":duration,
        "sampleExtent":[sample_width,sample_height],"trackDisplayExtent16_16":[track_width,track_height],"trackMatrixFixed":actual_track_matrix,"movieMatrixFixed":actual_movie_matrix,
        "pixelAspect":pixel_aspect,"presentationTransforms":"validated-identity","pixelSpace":"presented-square-pixel-raster"})))
}

fn vint(bytes:&[u8],start:usize,id:bool)->Result<(u64,usize,bool)>{
    let first=*bytes.get(start).ok_or("E_TRUNCATED: EBML integer")?;let length=first.leading_zeros()as usize+1;
    if length>8||id&&length>4{return Err("E_TYPE: EBML integer width".into());}let raw=span(bytes,start,length)?;
    let mut value=if id{u64::from(first)}else{u64::from(first&((1u8<<(8-length))-1))};for byte in &raw[1..]{value=(value<<8)|u64::from(*byte);}
    let unknown=!id&&value==((1u64<<(7*length))-1);Ok((value,length,unknown))
}
#[derive(Clone,Copy)]
struct Element{id:u64,start:usize,end:usize,unknown:bool}
fn element(bytes:&[u8],at:usize,end:usize)->Result<Element>{let(id,il,_)=vint(bytes,at,true)?;let(size,sl,unknown)=vint(bytes,at+il,false)?;let start=at.checked_add(il+sl).ok_or("E_LIMIT: EBML header")?;
    let stop=if unknown{end}else{start.checked_add(usize::try_from(size)?).filter(|v|*v<=end).ok_or("E_TRUNCATED: EBML extent")?};Ok(Element{id,start,end:stop,unknown})}
fn ebml_children(bytes:&[u8],parent:Element,b:&mut Budget,c:&AtomicBool)->Result<Vec<Element>>{let mut result=Vec::new();let mut at=parent.start;
    while at<parent.end{b.charge(1,c)?;let item=element(bytes,at,parent.end)?;if item.unknown{return Err("E_CAPABILITY: unexpected unknown-sized nested EBML element".into());}b.reserve(std::mem::size_of::<Element>()as u64)?;result.push(item);at=item.end;}Ok(result)}
fn uint(bytes:&[u8],item:Element)->Result<u64>{let raw=span(bytes,item.start,item.end-item.start)?;if raw.is_empty()||raw.len()>8{return Err("E_TYPE: native EBML unsigned integer".into());}Ok(raw.iter().fold(0u64,|value,byte|(value<<8)|u64::from(*byte)))}
fn block(bytes:&[u8],item:Element,cluster:u64,scale:u64,track:u64,duration:Option<Time>,duration_is_block:bool,maximum:usize)->Result<Vec<Packet>>{
    let(raw_track,length,_)=vint(bytes,item.start,false)?;if raw_track!=track{return Ok(Vec::new());}
    let header=span(bytes,item.start+length,3)?;let relative=i16::from_be_bytes(header[..2].try_into()?);let clock=i128::from(cluster)+i128::from(relative);
    let time=Time::new(clock.checked_mul(i128::from(scale)).ok_or("E_LIMIT: WebM clock")?,1_000_000_000)?;
    let lace=(header[2]>>1)&3;let mut at=item.start+length+3;
    let mut sizes=Vec::new();
    if lace==0{sizes.push(item.end-at);}else{let count=usize::from(*bytes.get(at).ok_or("E_TRUNCATED: WebM lacing")?)+1;at+=1;if count>maximum{return Err("E_BUDGET: WebM lace extent".into());}
        match lace{
            1=>{for _ in 0..count-1{let mut size=0usize;loop{let byte=*bytes.get(at).filter(|_|at<item.end).ok_or("E_TRUNCATED: Xiph lace")?;at+=1;size=size.checked_add(byte as usize).ok_or("E_LIMIT: lace extent")?;if byte!=255{break;}}sizes.push(size);}},
            2=>{let remaining=item.end-at;if remaining%count!=0{return Err("E_TYPE: fixed WebM lace extent".into());}sizes.resize(count,remaining/count);},
            3=>{let(first,length,unknown)=vint(bytes,at,false)?;if unknown{return Err("E_TYPE: WebM lace size".into());}at+=length;sizes.push(usize::try_from(first)?);
                for _ in 1..count-1{let(value,length,unknown)=vint(bytes,at,false)?;if unknown{return Err("E_TYPE: WebM signed lace".into());}at+=length;let bias=(1i128<<(7*length-1))-1;let size=i128::try_from(*sizes.last().ok_or("E_TYPE: WebM lace predecessor")?)?+i128::from(value)-bias;sizes.push(usize::try_from(size)?);}},_=>unreachable!(),}
        if lace!=2{let used=sizes.iter().try_fold(0usize,|sum,value|sum.checked_add(*value).ok_or("E_LIMIT: lace sum"))?;sizes.push((item.end-at).checked_sub(used).ok_or("E_TRUNCATED: final lace size")?);}
    }
    let count=sizes.len();let duration=if count>1{let duration=duration.ok_or("E_CLOCK: laced video needs its actual block/default duration")?;
        Some(if duration_is_block{Time::new(duration.n,duration.d.checked_mul(count as u128).ok_or("E_LIMIT: lace clock")?)?}else{duration})}else{duration};
    let mut packets=Vec::new();let mut position=time;
    for size in sizes{if size==0{return Err("E_TYPE: empty VP8 video packet".into());}span(bytes,at,size)?;packets.push(Packet{start:at,size,time:position,duration});at+=size;if let Some(delta)=duration{position=position.add(delta)?;}}
    if at!=item.end{return Err("E_TYPE: complete WebM lace coverage".into());}Ok(packets)
}

fn webm_packets(bytes:&[u8],inputs:&Value,maximum:usize,b:&mut Budget,c:&AtomicBool)->Result<(Vec<Packet>,Value)>{
    let first=element(bytes,0,bytes.len())?;if first.id!=0x1a45dfa3||first.unknown{return Err("E_TYPE: actual WebM EBML header".into());}
    let header=ebml_children(bytes,first,b,c)?;let document_type=header.iter().find(|value|value.id==0x4282).copied().ok_or("E_TYPE: actual EBML document type")?;
    let document_type=span(bytes,document_type.start,document_type.end-document_type.start)?;if document_type!=b"webm"&&document_type!=b"matroska"{return Err("E_TYPE: actual Matroska/WebM document type".into());}
    let segment=element(bytes,first.end,bytes.len())?;if segment.id!=0x18538067{return Err("E_TYPE: actual WebM segment".into());}
    let mut top=Vec::new();let mut at=segment.start;
    while at<segment.end{b.charge(1,c)?;let mut item=element(bytes,at,segment.end)?;
        if item.unknown{if item.id!=0x1f43b675{return Err("E_CAPABILITY: unknown-sized non-cluster WebM element".into());}let mut child=item.start;
            while child<segment.end{b.charge(1,c)?;let selected=element(bytes,child,segment.end)?;if matches!(selected.id,0x1f43b675|0x1549a966|0x1654ae6b|0x1c53bb6b|0x114d9b74|0x1254c367|0x1941a469|0x1043a770){break;}if selected.unknown{return Err("E_TYPE: unknown-sized WebM cluster child".into());}child=selected.end;}item.end=child;}
        b.reserve(std::mem::size_of::<Element>()as u64)?;top.push(item);at=item.end;}
    let info=top.iter().find(|value|value.id==0x1549a966).copied().ok_or("E_CLOCK: actual WebM segment information")?;
    let info=ebml_children(bytes,info,b,c)?;let scale=info.iter().find(|value|value.id==0x2ad7b1).map(|value|uint(bytes,*value)).transpose()?.unwrap_or(1_000_000);
    if scale==0{return Err("E_CLOCK: zero WebM time scale".into());}
    let declared_end=info.iter().find(|value|value.id==0x4489).map(|value|->Result<Time>{let raw=span(bytes,value.start,value.end-value.start)?;let duration=match raw.len(){4=>f32::from_be_bytes(raw.try_into()?)as f64,8=>f64::from_be_bytes(raw.try_into()?),_=>return Err("E_TYPE: actual WebM duration float".into())};
        let exact=float_time(duration)?;Time::new(exact.n.checked_mul(i128::from(scale)).ok_or("E_LIMIT: exact WebM duration")?,exact.d.checked_mul(1_000_000_000).ok_or("E_LIMIT: exact WebM duration")?)}).transpose()?;
    let tracks=top.iter().find(|value|value.id==0x1654ae6b).copied().ok_or("E_TYPE: actual WebM tracks")?;let mut video=Vec::new();
    for track in ebml_children(bytes,tracks,b,c)?.into_iter().filter(|value|value.id==0xae){let fields=ebml_children(bytes,track,b,c)?;
        let kind=fields.iter().find(|value|value.id==0x83).map(|value|uint(bytes,*value)).transpose()?.ok_or("E_TYPE: WebM track type")?;if kind!=1{continue;}
        let number=fields.iter().find(|value|value.id==0xd7).map(|value|uint(bytes,*value)).transpose()?.ok_or("E_TYPE: WebM track number")?;
        let codec=fields.iter().find(|value|value.id==0x86).ok_or("E_TYPE: WebM codec identity")?;let codec=span(bytes,codec.start,codec.end-codec.start)?;
        let default=fields.iter().find(|value|value.id==0x23e383).map(|value|uint(bytes,*value)).transpose()?;
        if fields.iter().any(|value|matches!(value.id,0x6d80|0x23314f)){return Err("E_CAPABILITY: compressed/encrypted or scaled track needs its actual WebM transform".into());}
        if let Some(video)=fields.iter().find(|value|value.id==0xe0){for field in ebml_children(bytes,*video,b,c)?{
            if field.id==0x53c0&&uint(bytes,field)?!=0{return Err("E_CAPABILITY: WebM alpha plane needs its actual alpha decoder".into());}
            if field.id==0x55b0{for color in ebml_children(bytes,field,b,c)?{let value=uint(bytes,color)?;
                if color.id==0x55b1&&!matches!(value,2|5|6)||color.id==0x55b9&&!matches!(value,0|1)||color.id==0x55b2&&value!=8{return Err("E_CAPABILITY: declared WebM colorimetry differs from the admitted VP8 conversion".into());}}}
        }}
        video.push((number,codec.to_vec(),default));}
    let(number,codec,default)=if let Some(id)=inputs.get("track").filter(|value|!value.is_null()){let id=id.as_u64().ok_or("E_TYPE: WebM selected track")?;video.into_iter().find(|value|value.0==id).ok_or("E_NOT_FOUND: actual WebM selected track")?}
        else{if video.len()!=1{return Err("E_AMBIGUOUS: select actual WebM video track".into());}video.remove(0)};
    if codec!=b"V_VP8"{return Err("E_CAPABILITY: actual WebM codec is not the admitted VP8 decoder".into());}
    let mut packets=Vec::new();
    for cluster in top.into_iter().filter(|value|value.id==0x1f43b675){let children=ebml_children(bytes,cluster,b,c)?;let clock=children.iter().find(|value|value.id==0xe7).map(|value|uint(bytes,*value)).transpose()?.ok_or("E_CLOCK: WebM cluster timestamp")?;
        for item in children{let selected=if item.id==0xa3{Some((item,None))}else if item.id==0xa0{let group=ebml_children(bytes,item,b,c)?;let selected=group.iter().find(|value|value.id==0xa1).copied().ok_or("E_TYPE: WebM BlockGroup data")?;
            let duration=group.iter().find(|value|value.id==0x9b).map(|value|uint(bytes,*value)).transpose()?.map(|ticks|Time::new(i128::from(ticks)*i128::from(scale),1_000_000_000)).transpose()?;Some((selected,duration))}else{None};
            if let Some((selected,duration))=selected{let default=default.map(|value|Time::new(i128::from(value),1_000_000_000)).transpose()?;
                let new=block(bytes,selected,clock,scale,number,duration.or(default),duration.is_some(),maximum.saturating_sub(packets.len()))?;
                if packets.len().checked_add(new.len()).is_none_or(|n|n>maximum){return Err("E_BUDGET: complete WebM frame extent".into());}packets.extend(new);}}
    }
    if packets.is_empty(){return Err("E_TYPE: WebM has no actual selected video packets".into());}
    if let Some(last)=packets.last_mut(){if last.duration.is_none(){if let Some(end)=declared_end{last.duration=Some(end.sub(last.time)?);}}}
    Ok((packets,json!({"container":std::str::from_utf8(document_type)?,"codec":"vp8","track":number,"timestampScaleNanoseconds":scale,"defaultDurationNanoseconds":default,
        "declaredEnd":declared_end.map(|value|value.value()).transpose()?})))
}

fn ivf_packets(bytes:&[u8],maximum:usize)->Result<(Vec<Packet>,Value)>{
    if span(bytes,0,4)?!=b"DKIF"||span(bytes,8,4)?!=b"VP80"{return Err("E_CAPABILITY: actual IVF VP8 header".into());}
    let header=u16::from_le_bytes(span(bytes,6,2)?.try_into()?)as usize;if header<32{return Err("E_TYPE: IVF header extent".into());}
    let rate=u32::from_le_bytes(span(bytes,16,4)?.try_into()?);let scale=u32::from_le_bytes(span(bytes,20,4)?.try_into()?);let declared=u32::from_le_bytes(span(bytes,24,4)?.try_into()?)as usize;
    if rate==0||scale==0||declared==0||declared>maximum{return Err("E_CLOCK: IVF declared clock/frame extent".into());}
    let mut at=header;let mut packets=Vec::new();while at<bytes.len(){let size=u32::from_le_bytes(span(bytes,at,4)?.try_into()?)as usize;let tick=u64::from_le_bytes(span(bytes,at+4,8)?.try_into()?);at+=12;span(bytes,at,size)?;
        if packets.len()>=maximum{return Err("E_BUDGET: complete IVF frame extent".into());}
        packets.push(Packet{start:at,size,time:Time::new(i128::from(tick)*i128::from(scale),u128::from(rate))?,duration:Some(Time::new(i128::from(scale),u128::from(rate))?)});at+=size;}
    if packets.len()!=declared{return Err("E_TRUNCATED: actual IVF frame count differs".into());}
    Ok((packets,json!({"container":"ivf","codec":"vp8","rate":rate,"scale":scale})))
}

fn checksum(kind:&[u8;4],data:&[u8])->u32{let mut crc=0xffff_ffffu32;for byte in kind.iter().chain(data){crc^=u32::from(*byte);for _ in 0..8{crc=(crc>>1)^(0xedb8_8320u32.wrapping_mul(crc&1));}}!crc}
fn png_chunk(out:&mut Vec<u8>,kind:&[u8;4],data:&[u8])->Result<()>{out.extend_from_slice(&u32::try_from(data.len())?.to_be_bytes());out.extend_from_slice(kind);out.extend_from_slice(data);out.extend_from_slice(&checksum(kind,data).to_be_bytes());Ok(())}
#[derive(Clone,Copy)]
struct Control{width:u32,height:u32,x:u32,y:u32,delay:Time,dispose:u8,blend:u8}
fn apng(bytes:&[u8],program:&Value,b:&mut Budget,c:&AtomicBool)->Result<(Vec<RgbaImage>,Vec<(Time,Option<Time>)>,Value,usize)>{
    let maximum=required(program,"maximumFrames")?;let maximum_pixels=required(program,"maximumPixels")?;let maximum_frame=required(program,"maximumFramePixels")?;
    let mut at=8usize;let mut header=None;let mut canvas=None::<RgbaImage>;let mut global=Vec::<([u8;4],Vec<u8>)>::new();let mut frames=Vec::new();let mut controls=Vec::new();let mut current=None::<Control>;let mut data=Vec::<&[u8]>::new();
    let(mut expected_sequence,mut declared,mut plays,mut ended)=(0u32,None::<usize>,0u32,false);let mut idat=false;
    let mut finish=|control:Control,data:&mut Vec<&[u8]>,canvas:&mut RgbaImage,header:&[u8],global:&Vec<([u8;4],Vec<u8>)>,frames:&mut Vec<RgbaImage>,controls:&mut Vec<Control>,b:&mut Budget|->Result<()>{
        if data.is_empty()||frames.len()>=maximum{return Err("E_TYPE: actual APNG frame data/count".into());}let pixels=usize::try_from(u64::from(canvas.width())*u64::from(canvas.height()))?;
        if (frames.len()+1).checked_mul(pixels).is_none_or(|value|value>maximum_pixels){return Err("E_BUDGET: complete APNG canvas pixels".into());}
        if control.width==0||control.height==0||control.x.checked_add(control.width).is_none_or(|n|n>canvas.width())||control.y.checked_add(control.height).is_none_or(|n|n>canvas.height())||control.dispose>2||control.blend>1{return Err("E_TYPE: actual APNG frame rectangle/control".into());}
        let frame_pixels=usize::try_from(u64::from(control.width)*u64::from(control.height))?;let compressed=data.iter().try_fold(57usize,|sum,value|sum.checked_add(value.len()+12).ok_or("E_LIMIT: APNG frame encoding"))?;
        let ancillary=global.iter().try_fold(0usize,|sum,(_,value)|sum.checked_add(value.len()+12).ok_or("E_LIMIT: APNG global encoding"))?;
        let scratch=compressed.checked_add(ancillary).and_then(|n|n.checked_add(frame_pixels*16)).and_then(|n|n.checked_add(if control.dispose==2{pixels*4}else{0})).ok_or("E_LIMIT: actual APNG decoding storage")?;b.reserve(u64::try_from(scratch)?)?;
        let mut encoded=b"\x89PNG\r\n\x1a\n".to_vec();let mut ihdr=header.to_vec();ihdr[..4].copy_from_slice(&control.width.to_be_bytes());ihdr[4..8].copy_from_slice(&control.height.to_be_bytes());png_chunk(&mut encoded,b"IHDR",&ihdr)?;
        for(kind,value)in global{png_chunk(&mut encoded,kind,value)?;}for value in data.iter(){png_chunk(&mut encoded,b"IDAT",value)?;}png_chunk(&mut encoded,b"IEND",&[])?;
        let mut reader=image::ImageReader::with_format(Cursor::new(&encoded),image::ImageFormat::Png);let mut limits=image::Limits::default();limits.max_alloc=Some(u64::try_from(frame_pixels)?*16);reader.limits(limits);let image=reader.decode()?.into_rgba8();
        let previous=if control.dispose==2{Some(canvas.clone())}else{None};
        for y in 0..control.height{b.charge(u64::from(control.width)*16,c)?;for x in 0..control.width{let source=image.get_pixel(x,y).0;let target=canvas.get_pixel_mut(control.x+x,control.y+y);
            if control.blend==0{target.0=source;}else{let sa=u32::from(source[3]);let da=u32::from(target[3]);let alpha=sa*255+da*(255-sa);
                for channel in 0..3{target[channel]=if alpha==0{0}else{((u32::from(source[channel])*sa*255+u32::from(target[channel])*da*(255-sa)+alpha/2)/alpha)as u8};}target[3]=((alpha+127)/255)as u8;}}}
        b.reserve(u64::try_from(pixels)?*4)?;frames.push(canvas.clone());controls.push(control);
        if control.dispose==1{for y in 0..control.height{for x in 0..control.width{canvas.put_pixel(control.x+x,control.y+y,image::Rgba([0,0,0,0]));}}}
        else if let Some(previous)=previous{*canvas=previous;}
        drop(image);drop(encoded);data.clear();b.release(u64::try_from(scratch)?);Ok(())
    };
    while at<bytes.len(){b.charge(1,c)?;let length=be32(bytes,at)?as usize;let kind:[u8;4]=span(bytes,at+4,4)?.try_into()?;let body=span(bytes,at+8,length)?;let crc=be32(bytes,at+8+length)?;
        if checksum(&kind,body)!=crc{return Err("E_INTEGRITY: actual PNG/APNG chunk checksum".into());}b.charge(u64::try_from(length)?.checked_mul(8).ok_or("E_LIMIT: PNG checksum work")?,c)?;at=at.checked_add(length+12).ok_or("E_LIMIT: PNG source offset")?;
        match &kind{
            b"IHDR"=>{if header.is_some()||body.len()!=13{return Err("E_TYPE: actual PNG header".into());}let width=be32(body,0)?;let height=be32(body,4)?;let pixels=usize::try_from(u64::from(width)*u64::from(height))?;
                if pixels==0||pixels>maximum_frame{return Err("E_BUDGET: actual APNG canvas extent".into());}b.reserve(u64::try_from(pixels)?*4)?;canvas=Some(RgbaImage::new(width,height));header=Some(body.to_vec());},
            b"acTL"=>{if declared.is_some()||idat||body.len()!=8{return Err("E_TYPE: actual APNG animation control".into());}let count=be32(body,0)?as usize;if count==0||count>maximum{return Err("E_BUDGET: actual APNG declared frames".into());}declared=Some(count);plays=be32(body,4)?;},
            b"fcTL"=>{if declared.is_none()||body.len()!=26||be32(body,0)?!=expected_sequence{return Err("E_TYPE: actual APNG frame sequence".into());}expected_sequence=expected_sequence.checked_add(1).ok_or("E_LIMIT: APNG sequence")?;
                if let Some(control)=current{finish(control,&mut data,canvas.as_mut().ok_or("E_TYPE: APNG canvas")?,header.as_deref().ok_or("E_TYPE: APNG header")?,&global,&mut frames,&mut controls,b)?;}
                let numerator=u16::from_be_bytes(body[20..22].try_into()?);let denominator=u16::from_be_bytes(body[22..24].try_into()?);
                current=Some(Control{width:be32(body,4)?,height:be32(body,8)?,x:be32(body,12)?,y:be32(body,16)?,delay:Time::new(i128::from(numerator),u128::from(if denominator==0{100}else{denominator}))?,dispose:body[24],blend:body[25]});},
            b"IDAT"=>{idat=true;if current.is_some(){data.push(body);}},
            b"fdAT"=>{if current.is_none()||body.len()<4||be32(body,0)?!=expected_sequence{return Err("E_TYPE: actual APNG data sequence".into());}expected_sequence=expected_sequence.checked_add(1).ok_or("E_LIMIT: APNG sequence")?;data.push(&body[4..]);},
            b"IEND"=>{if !body.is_empty(){return Err("E_TYPE: PNG terminal chunk".into());}if let Some(control)=current{finish(control,&mut data,canvas.as_mut().ok_or("E_TYPE: APNG canvas")?,header.as_deref().ok_or("E_TYPE: APNG header")?,&global,&mut frames,&mut controls,b)?;}ended=true;break;},
            _=>{if !idat&&kind[0]&32!=0||&kind==b"PLTE"{b.reserve(u64::try_from(body.len())?)?;global.push((kind,body.to_vec()));}else if kind[0]&32==0{return Err("E_CAPABILITY: unknown critical PNG chunk".into());}}
        }
    }
    if !ended||at!=bytes.len()||declared!=Some(frames.len()){return Err("E_TRUNCATED: complete APNG frame schedule".into());}
    let canvas=canvas.ok_or("E_TYPE: APNG canvas")?;let total=usize::try_from(u64::from(canvas.width())*u64::from(canvas.height()))?.checked_mul(frames.len()).ok_or("E_LIMIT: APNG total pixels")?;
    let amount=u64::from(canvas.width())*u64::from(canvas.height())*4;drop(canvas);b.release(amount);let mut time=Time::new(0,1)?;let mut clocks=Vec::new();for control in controls{clocks.push((time,Some(control.delay)));time=time.add(control.delay)?;}
    Ok((frames,clocks,json!({"container":"apng","codec":"png","plays":plays,"zeroDelayMeaning":"source-declared-as-fast-as-possible"}),total))
}

fn ugoira(bytes:&[u8],inputs:&Value,program:&Value,b:&mut Budget,c:&AtomicBool)->Result<(Vec<RgbaImage>,Vec<(Time,Option<Time>)>,Value,usize)>{
    let maximum=required(program,"maximumFrames")?;let maximum_frame=required(program,"maximumFramePixels")?;let maximum_pixels=required(program,"maximumPixels")?;
    let metadata_limit=required(program,"maximumMetadataBytes")?;let encoded_limit=required(program,"maximumEncodedFrameBytes")?;
    let mut archive=zip::ZipArchive::new(Cursor::new(bytes))?;if archive.len()>maximum.checked_add(1).ok_or("E_LIMIT: Ugoira entries")?{return Err("E_BUDGET: actual Ugoira archive entries".into());}
    let schedule=if let Some(schedule)=inputs.get("schedule").filter(|value|!value.is_null()){schedule.clone()}else{
        let mut source=archive.by_name("animation.json")?;if source.size()>metadata_limit as u64{return Err("E_BUDGET: actual Ugoira timing metadata".into());}b.reserve(source.size().checked_mul(64).ok_or("E_LIMIT: Ugoira metadata")?)?;let mut raw=Vec::new();source.by_ref().take(metadata_limit as u64+1).read_to_end(&mut raw)?;if raw.len()>metadata_limit{return Err("E_BUDGET: Ugoira timing metadata".into());}serde_json::from_slice::<Value>(&raw)?};
    let rows=schedule["frames"].as_array().filter(|rows|!rows.is_empty()&&rows.len()<=maximum).ok_or("E_TYPE: actual Ugoira frame schedule")?;
    let(mut frames,mut clocks,mut total,mut time)=(Vec::<RgbaImage>::new(),Vec::new(),0usize,Time::new(0,1)?);let mut seen=std::collections::BTreeSet::new();
    for row in rows{b.charge(1,c)?;let name=row["file"].as_str().ok_or("E_TYPE: Ugoira frame member")?;if !seen.insert(name)||name.contains('/')||name.contains('\\'){return Err("E_SCOPE: distinct direct Ugoira frame members".into());}
        let delay=row["delay"].as_u64().ok_or("E_CLOCK: exact Ugoira millisecond delay")?;let duration=Time::new(i128::from(delay),1000)?;let mut source=archive.by_name(name)?;let extent=usize::try_from(source.size())?;if extent==0||extent>encoded_limit{return Err("E_BUDGET: encoded Ugoira frame".into());}
        b.reserve(u64::try_from(extent)?)?;let mut raw=Vec::with_capacity(extent);source.by_ref().take(extent as u64+1).read_to_end(&mut raw)?;if raw.len()!=extent{return Err("E_TRUNCATED: actual Ugoira frame member".into());}let format=image::guess_format(&raw)?;
        if !matches!(format,image::ImageFormat::Png|image::ImageFormat::Jpeg|image::ImageFormat::WebP){return Err("E_CAPABILITY: actual Ugoira image codec".into());}
        let(width,height)=image::ImageReader::with_format(Cursor::new(&raw),format).into_dimensions()?;let pixels=usize::try_from(u64::from(width)*u64::from(height))?;
        if pixels==0||pixels>maximum_frame||total.checked_add(pixels).is_none_or(|n|n>maximum_pixels){return Err("E_BUDGET: actual Ugoira decoded pixels".into());}b.reserve(u64::try_from(pixels)?*16)?;
        let mut reader=image::ImageReader::with_format(Cursor::new(&raw),format);let mut limits=image::Limits::default();limits.max_alloc=Some(pixels as u64*16);reader.limits(limits);let image=reader.decode()?.into_rgba8();
        if frames.first().is_some_and(|first|first.dimensions()!=image.dimensions()){return Err("E_CAPABILITY: changing Ugoira extent needs independent native segments".into());}
        frames.push(image);clocks.push((time,Some(duration)));time=time.add(duration)?;total+=pixels;drop(raw);b.release(u64::try_from(extent)?+u64::try_from(pixels)?*12);
    }Ok((frames,clocks,json!({"container":"ugoira","codec":"independent-images","schedule":schedule,"zeroDelayMeaning":"source-declared-as-fast-as-possible"}),total))
}

fn finish(images:Vec<RgbaImage>,clocks:Vec<(Time,Option<Time>)>,metadata:Value,total:usize,bytes:&[u8],b:&mut Budget,c:&AtomicBool)->Result<Value>{
    if images.is_empty()||images.len()!=clocks.len(){return Err("E_MEDIA: actual source has no complete displayed frame clock".into());}
    let zero_allowed=metadata["container"]=="apng"||metadata["container"]=="ugoira";let vp8=metadata["codec"]=="vp8";
    let mut durations=Vec::new();let mut positions=Vec::new();let mut declared=Vec::new();
    for(index,(time,duration))in clocks.iter().copied().enumerate(){let actual=if index+1<clocks.len(){let next=clocks[index+1].0.sub(time)?;if next.n<0||next.n==0&&!zero_allowed{return Err("E_CLOCK: source presentation order".into());}next}else{duration.ok_or("E_CLOCK: final source frame has no actual declared duration")?};
        if actual.n<0||actual.n==0&&!zero_allowed{return Err("E_CLOCK: source frame duration".into());}positions.push(time.value()?);durations.push(actual.value()?);declared.push(duration.map(|value|value.value()).transpose()?);}
    let(width,height)=images[0].dimensions();let frame_count=images.len();let count=total.checked_mul(4).ok_or("E_LIMIT: native video tensor extent")?;
    b.reserve(u64::try_from(count)?.checked_mul(64).ok_or("E_LIMIT: native video tensor projection")?)?;b.charge(u64::try_from(count)?,c)?;
    let mut values=Vec::with_capacity(count);for channel in 0..4{for image in &images{for pixel in image.pixels(){values.push(f32::from(pixel[channel])/127.5-1.0);}}}
    drop(images);b.release(u64::try_from(total)?*4);
    Ok(json!({"frames":{"shape":[1,4,frame_count,height,width],"values":values,"dtype":"f32"},"positions":positions,"durations":durations,
        "sourceSha256":format!("{:x}",Sha256::digest(bytes)),"native":{"source":metadata,"width":width,"height":height,"frameCount":frame_count,"declaredDurations":declared,
            "pixelRepresentation":"straight-alpha-rgba8","conversion":if vp8{"codec-yuv420-bt601-limited-to-rgba8"}else{"independent-decoded-rgba8"},
            "originalResourcePreserved":true,"canonicalRepresentationReplaced":false}}))
}

pub fn decode(program:&Value,inputs:&Value,bytes:&[u8],b:&mut Budget,c:&AtomicBool)->Result<Value>{
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n"){let(images,clocks,metadata,total)=apng(bytes,program,b,c)?;return finish(images,clocks,metadata,total,bytes,b,c);}
    if bytes.starts_with(b"PK\x03\x04"){let(images,clocks,metadata,total)=ugoira(bytes,inputs,program,b,c)?;return finish(images,clocks,metadata,total,bytes,b,c);}
    let maximum=required(program,"maximumFrames")?;let maximum_pixels=required(program,"maximumPixels")?;let maximum_frame=required(program,"maximumFramePixels")?;
    let(packets,metadata)=if bytes.starts_with(b"DKIF"){ivf_packets(bytes,maximum)?}else if bytes.starts_with(&[0x1a,0x45,0xdf,0xa3]){webm_packets(bytes,inputs,maximum,b,c)?}else{movie_packets(bytes,inputs,maximum,b,c)?};
    let vp8=metadata["codec"]=="vp8";let mut decoder=vp8_decoder::Decoder::new();decoder.set_max_pixels(maximum_frame.try_into()?);
    let mut images=Vec::<RgbaImage>::new();let mut clocks=Vec::new();let(mut total,mut decoder_pixels)=(0usize,0usize);
    for packet in &packets{let raw=span(bytes,packet.start,packet.size)?;b.charge(u64::try_from(raw.len())?,c)?;
        let image=if vp8{
            if raw.first().is_some_and(|value|value&1==0){if raw.len()<10||raw[3..6]!=[0x9d,1,0x2a]{return Err("E_MEDIA: actual VP8 keyframe header".into());}
                let width=u16::from_le_bytes(raw[6..8].try_into()?)&0x3fff;let height=u16::from_le_bytes(raw[8..10].try_into()?)&0x3fff;let pixels=usize::from(width).checked_mul(usize::from(height)).filter(|n|*n>0&&*n<=maximum_frame).ok_or("E_BUDGET: VP8 keyframe extent")?;
                if pixels!=decoder_pixels{b.reserve(u64::try_from(pixels)?.checked_mul(32).and_then(|n|n.checked_add(65536)).ok_or("E_LIMIT: VP8 reference buffers")?)?;if decoder_pixels!=0{b.release(u64::try_from(decoder_pixels)?*32+65536);}decoder_pixels=pixels;}}
            if decoder_pixels==0{return Err("E_MEDIA: VP8 source has no actual initial keyframe".into());}
            b.charge(u64::try_from(decoder_pixels)?.checked_mul(512).ok_or("E_LIMIT: VP8 work")?,c)?;
            let Some(pic)=decoder.decode(raw).map_err(|error|format!("E_MEDIA: actual VP8 decoding {error:?}"))? else{continue};
            let count=usize::try_from(u64::from(pic.width)*u64::from(pic.height))?;b.reserve(u64::try_from(count)?*4)?;let mut rgba=vec![0u8;count*4];
            for(index,pixel)in rgba.chunks_exact_mut(4).enumerate(){let row=index/pic.width as usize;let column=index%pic.width as usize;let y=298*(i32::from(pic.y[row*pic.y_stride+column])-16);let chroma=row/2*pic.uv_stride+column/2;let u=i32::from(pic.u[chroma])-128;let v=i32::from(pic.v[chroma])-128;
                for(channel,value)in[y+409*v,y-100*u-208*v,y+516*u].iter().enumerate(){pixel[channel]=((value+128)/256).clamp(0,255)as u8;}pixel[3]=255;}
            RgbaImage::from_raw(pic.width,pic.height,rgba).ok_or("E_MEDIA: VP8 actual picture extent")?
        }else{
            let reader=image::ImageReader::with_format(Cursor::new(raw),image::ImageFormat::Png);let(width,height)=reader.into_dimensions()?;let count=usize::try_from(u64::from(width)*u64::from(height))?;
            if count==0||count>maximum_frame{return Err("E_BUDGET: actual movie sample pixels".into());}b.reserve(u64::try_from(count)?.checked_mul(16).ok_or("E_LIMIT: actual PNG decode extent")?)?;
            let mut reader=image::ImageReader::with_format(Cursor::new(raw),image::ImageFormat::Png);let mut limits=image::Limits::default();limits.max_alloc=Some(u64::try_from(count)?*16);reader.limits(limits);let image=reader.decode()?.into_rgba8();b.release(u64::try_from(count)?*12);image
        };
        let count=usize::try_from(u64::from(image.width())*u64::from(image.height()))?;total=total.checked_add(count).filter(|n|*n<=maximum_pixels).ok_or("E_BUDGET: complete source video pixels")?;
        if images.first().is_some_and(|first|first.dimensions()!=image.dimensions()){return Err("E_CAPABILITY: changing video extent requires independent native segments".into());}
        images.push(image);clocks.push((packet.time,packet.duration));
    }
    drop(decoder);if decoder_pixels!=0{b.release(u64::try_from(decoder_pixels)?*32+65536);}if images.is_empty(){return Err("E_MEDIA: actual source has no displayed video frames".into());}
    finish(images,clocks,metadata,total,bytes,b,c)
}
