//! Bounded grammar walk for independently authenticated native raw FLAC.
//! It never owns a decoded sample array or an encoded packet. A caller may
//! read a returned exact span into the pinned decoder only after this proof.
use super::{ImageByteSource,Profile,owned_inference,read_exact};
use crate::Result;
use std::sync::atomic::AtomicBool;

type Budget=owned_inference::Budget;
const QUANTUM:usize=4096;

pub(super) struct Frames{
    pub(super) stream_info:[u8;34],
    cursor:usize,length:usize,min_block:usize,max_block:usize,
    rate:u32,channel_count:usize,precision:usize,samples:Option<u64>,
    next_sample:u64,next_ordinal:u64,strategy:Option<bool>,fixed_size:Option<usize>,
    packet_limit:usize,total_limit:u64,
}
pub(super) struct Span{pub(super) offset:usize,pub(super) bytes:usize,pub(super) sample:u64,pub(super) frames:usize}

impl Frames{
    pub(super) fn open(source:&mut impl ImageByteSource,profile:Profile,b:&mut Budget,c:&AtomicBool)->Result<Self>{
        b.charge(4,c)?;
        if &read_exact::<4>(source,0)?!=b"fLaC"{return Err("E_MEDIA: exact native raw FLAC signature".into());}
        let length=source.len();let mut cursor=4usize;let mut info=None;
        loop{
            b.charge(4,c)?;
            let h=read_exact::<4>(source,cursor)?;
            let kind=h[0]&127;
            let size=(usize::from(h[1])<<16)|(usize::from(h[2])<<8)|usize::from(h[3]);
            let begin=cursor.checked_add(4).ok_or("E_LIMIT: raw FLAC metadata position")?;
            cursor=begin.checked_add(size).filter(|n|*n<=length&&*n<=profile.metadata)
                .ok_or("E_BUDGET: raw FLAC authenticated metadata extent")?;
            if kind==127{return Err("E_MEDIA: reserved raw FLAC metadata type".into());}
            if kind==0{
                if info.is_some()||begin!=8||size!=34{return Err("E_MEDIA: raw FLAC requires unique first STREAMINFO".into());}
                b.charge(34,c)?;info=Some(read_exact::<34>(source,begin)?);
            }else if info.is_none(){return Err("E_MEDIA: raw FLAC metadata precedes STREAMINFO".into());}
            if h[0]&128!=0{break;}
        }
        let stream_info=info.ok_or("E_MEDIA: raw FLAC STREAMINFO")?;
        let min_block=usize::from(u16::from_be_bytes(stream_info[..2].try_into()?));
        let max_block=usize::from(u16::from_be_bytes(stream_info[2..4].try_into()?));
        let packed=u64::from_be_bytes(stream_info[10..18].try_into()?);
        let rate=u32::try_from(packed>>44)?;
        let channel_count=usize::try_from((packed>>41)&7)?+1;
        let precision=usize::try_from((packed>>36)&31)?+1;
        let samples=match packed&0x000f_ffff_ffffu64{0=>None,n=>Some(n)};
        let total_limit=u64::try_from(profile.frames)?;
        if min_block<16||max_block<min_block||max_block>profile.packet_frames||
            rate==0||rate>655_350||channel_count>profile.channels||!(4..=32).contains(&precision)||
            samples.is_some_and(|n|n>total_limit)||profile.packet_bytes<8{
            return Err("E_BUDGET: exact raw FLAC decoder profile".into());
        }
        Ok(Self{stream_info,cursor,length,min_block,max_block,rate,channel_count,precision,samples,
            next_sample:0,next_ordinal:0,strategy:None,fixed_size:None,packet_limit:profile.packet_bytes,total_limit})
    }
    pub(super) fn clock(&self)->(u32,Option<u64>){(self.rate,self.samples)}
    pub(super) fn next(&mut self,source:&mut impl ImageByteSource,b:&mut Budget,c:&AtomicBool)->Result<Option<Span>>{
        if source.len()!=self.length{return Err("E_INTEGRITY: raw FLAC resource extent changed".into());}
        if self.cursor==self.length{
            if self.next_sample==0||self.samples.is_some_and(|n|n!=self.next_sample){
                return Err("E_INTEGRITY: complete raw FLAC source sample clock".into());
            }
            return Ok(None);
        }
        let start=self.cursor;
        let limit=start.saturating_add(self.packet_limit).min(self.length);
        let (end,variable,frames)=b.with_live_scope(|b|{
            b.reserve(u64::try_from(QUANTUM)?+512)?;
            let mut reader=Walker{source,b,c,pos:start,limit,buf:[0;QUANTUM],buf_start:start,buf_len:0,
                curr:0,waiting:0,crc8:0,crc16:0};
            let sync=reader.take(16)?;
            if sync&0xfffe!=0xfff8{return Err("E_MEDIA: raw FLAC exact frame sync/reserved bit".into());}
            let variable=sync&1!=0;
            if self.strategy.is_some_and(|prior|prior!=variable){
                return Err("E_CLOCK: raw FLAC blocking strategy changed".into());
            }
            let description=reader.take(16)?;
            if description&1!=0{return Err("E_MEDIA: raw FLAC reserved frame descriptor bit".into());}
            let seq=sequence(&mut reader)?;
            let exact_seq=if variable{self.next_sample}else{self.next_ordinal};
            let max_seq=if variable{0x000f_ffff_ffff}else{0x7fff_ffff};
            if seq!=exact_seq||seq>max_seq{
                return Err("E_CLOCK: raw FLAC frame/sample ordinal".into());
            }
            let frames=match description>>12{
                1=>192, n@2..=5=>576usize<<(n-2),6=>usize::try_from(reader.take(8)?)?+1,
                7=>usize::try_from(reader.take(16)?)?+1,n@8..=15=>256usize<<(n-8),
                _=>return Err("E_MEDIA: reserved raw FLAC block size".into())
            };
            let rate=match (description>>8)&15{
                0=>self.rate,1=>88200,2=>176400,3=>192000,4=>8000,5=>16000,6=>22050,
                7=>24000,8=>32000,9=>44100,10=>48000,11=>96000,
                12=>u32::try_from(reader.take(8)?)?*1000,13=>u32::try_from(reader.take(16)?)?,
                14=>u32::try_from(reader.take(16)?)?*10,_=>return Err("E_MEDIA: reserved raw FLAC sample rate".into())
            };
            let bits=match (description>>1)&7{
                0=>self.precision,1=>8,2=>12,4=>16,5=>20,6=>24,
                _=>return Err("E_CAPABILITY: raw FLAC sample precision unsupported by pinned decoder".into())
            };
            let assignment=(description>>4)&15;
            let channels=match assignment{0..=7=>usize::try_from(assignment)?+1,8..=10=>2,
                _=>return Err("E_MEDIA: reserved raw FLAC channel assignment".into())};
            if frames>self.max_block||rate!=self.rate||bits!=self.precision||channels!=self.channel_count{
                return Err("E_INTEGRITY: raw FLAC frame conflicts with admitted stream geometry".into());
            }
            // The pinned implementation decorrelates in i32; 32-bit
            // stereo can need a 33-bit side sample and wider mid/side
            // intermediates. Leave that independent decoder obligation
            // open rather than invoking a narrowing or overflowing path.
            if bits==32&&assignment>=8{
                return Err("E_CAPABILITY: exact raw FLAC 32-bit stereo decorrelation is not admitted".into());
            }
            let crc=reader.crc8;
            if reader.take(8)?!=u64::from(crc){return Err("E_INTEGRITY: raw FLAC frame header CRC".into());}
            for channel in 0..channels{
                let side=(assignment==8||assignment==10)&&channel==1||assignment==9&&channel==0;
                subframe(&mut reader,frames,bits+usize::from(side))?;
            }
            let padding=reader.waiting;
            if reader.take(usize::from(padding))?!=0{return Err("E_INTEGRITY: raw FLAC frame padding".into());}
            let crc=reader.crc16;
            if reader.take(16)?!=u64::from(crc){return Err("E_INTEGRITY: raw FLAC frame footer CRC".into());}
            Ok((reader.pos,variable,frames))
        })?;
        let last=end==self.length;
        if !last&&frames<self.min_block{return Err("E_CLOCK: short nonfinal raw FLAC frame".into());}
        if !variable{
            let fixed=self.fixed_size.unwrap_or(frames);
            if frames>fixed||!last&&frames!=fixed{return Err("E_CLOCK: raw FLAC fixed-block sequence".into());}
            self.fixed_size=Some(fixed);
        }
        let sample=self.next_sample;
        self.next_sample=sample.checked_add(u64::try_from(frames)?).filter(|n|*n<=self.total_limit&&self.samples.is_none_or(|total|*n<=total))
            .ok_or("E_BUDGET: raw FLAC full decoded sample clock")?;
        self.next_ordinal=self.next_ordinal.checked_add(1).ok_or("E_LIMIT: raw FLAC frame ordinal")?;
        self.cursor=end;self.strategy=Some(variable);
        Ok(Some(Span{offset:start,bytes:end-start,sample,frames}))
    }
}

struct Walker<'s,'b,'c,S>{
    source:&'s mut S,b:&'b mut Budget,c:&'c AtomicBool,
    pos:usize,limit:usize,buf:[u8;QUANTUM],buf_start:usize,buf_len:usize,
    curr:u8,waiting:u8,crc8:u8,crc16:u16,
}
impl<S:ImageByteSource> Walker<'_, '_, '_, S>{
    fn byte(&mut self)->Result<u8>{
        if self.pos>=self.limit{
            let error=if self.limit<self.source.len(){"E_BUDGET: raw FLAC encoded frame extent"}
                else{"E_TRUNCATED: raw FLAC encoded frame"};
            return Err(error.into());
        }
        if self.pos-self.buf_start>=self.buf_len{
            self.buf_start=self.pos;self.buf_len=(self.limit-self.pos).min(QUANTUM);
            self.source.read_at(self.pos,&mut self.buf[..self.buf_len])?;
        }
        self.b.charge(17,self.c)?;
        let byte=self.buf[self.pos-self.buf_start];self.pos+=1;
        self.crc8^=byte;self.crc16^=u16::from(byte)<<8;
        for _ in 0..8{
            self.crc8=(self.crc8<<1)^if self.crc8&128!=0{0x07}else{0};
            self.crc16=(self.crc16<<1)^if self.crc16&32768!=0{0x8005}else{0};
        }
        Ok(byte)
    }
    fn take(&mut self,mut count:usize)->Result<u64>{
        if count>64{return Err("E_LIMIT: raw FLAC fixed bit field".into());}
        let mut value=0u64;while count!=0{
            if self.waiting==0{self.curr=self.byte()?;self.waiting=8;}
            let used=count.min(usize::from(self.waiting));
            self.waiting-=u8::try_from(used)?;
            let mask=(1u64<<used)-1;
            value=(value<<used)|(u64::from(self.curr>>self.waiting)&mask);count-=used;
        }
        Ok(value)
    }
    fn skip(&mut self,mut bits:usize)->Result<()>{
        while bits!=0{let block=bits.min(64);self.take(block)?;bits-=block;}Ok(())
    }
    fn unary(&mut self,max:u64)->Result<u64>{
        let mut count=0u64;while self.take(1)?==0{
            count=count.checked_add(1).filter(|n|*n<=max).ok_or("E_LIMIT: raw FLAC unary code")?;
        }Ok(count)
    }
}
fn sequence(r:&mut Walker<'_, '_, '_,impl ImageByteSource>)->Result<u64>{
    let first=u8::try_from(r.take(8)?)?;let n=first.leading_ones();
    if n==0{return Ok(u64::from(first));}
    if !(2..=7).contains(&n){return Err("E_MEDIA: raw FLAC UTF-8 coded ordinal".into());}
    let mut value=u64::from(first&((1u8<<(7-n))-1));
    for _ in 1..n{let next=r.take(8)?;if next&192!=128{return Err("E_MEDIA: raw FLAC ordinal continuation".into());}
        value=(value<<6)|(next&63);}
    let minimum=[0,0,1<<7,1<<11,1<<16,1<<21,1<<26,1<<31][n as usize];
    if value<minimum{return Err("E_MEDIA: raw FLAC ordinal is not shortest form".into());}Ok(value)
}
fn subframe(r:&mut Walker<'_, '_, '_,impl ImageByteSource>,frames:usize,width:usize)->Result<()>{
    if r.take(1)?!=0{return Err("E_MEDIA: raw FLAC subframe padding".into());}
    let ty=r.take(6)?;
    let wasted=if r.take(1)?!=0{usize::try_from(r.unary(u64::try_from(width.saturating_sub(2))?)?)?+1}else{0};
    let width=width.checked_sub(wasted).filter(|n|(1..=32).contains(n))
        .ok_or("E_CAPABILITY: raw FLAC signed subframe precision")?;
    let mul=|a:usize,z:usize|a.checked_mul(z).ok_or("E_LIMIT: raw FLAC subframe extent");
    let order=match ty{
        0=>return r.skip(width),1=>return r.skip(mul(frames,width)?),
        n@8..=12=>usize::try_from(n-8)?,
        n@32..=63=>usize::try_from(n-31)?,
        _=>return Err("E_MEDIA: reserved raw FLAC subframe type".into())
    };
    if order>frames{return Err("E_MEDIA: raw FLAC predictor exceeds actual block sample count".into());}
    r.skip(mul(order,width)?)?;
    if ty>=32{
        let coeff=usize::try_from(r.take(4)?)?+1;
        if coeff==16{return Err("E_MEDIA: raw FLAC LPC coefficient precision".into());}
        if r.take(5)?&16!=0{return Err("E_CAPABILITY: pinned FLAC decoder does not admit negative LPC shift".into());}
        r.skip(mul(coeff,order)?)?;
    }
    let rice=match r.take(2)?{0=>4,1=>5,_=>return Err("E_MEDIA: reserved raw FLAC residual mode".into())};
    let partitions=1usize<<r.take(4)?;
    let count=frames/partitions;
    if count==0||count*partitions!=frames||order>count{return Err("E_MEDIA: raw FLAC residual partitions".into());}
    for i in 0..partitions{
        let n=if i==0{count-order}else{count};let k=r.take(rice)?;
        if k==(1u64<<rice)-1{
            let escape=usize::try_from(r.take(5)?)?;r.skip(mul(n,escape)?)?;
        }else{
            for _ in 0..n{r.unary(u64::from(u32::MAX)>>k)?;r.skip(usize::try_from(k)?)?;}
        }
    }
    Ok(())
}
