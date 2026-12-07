//! Deterministic conventional WordprocessingML from actual authored text and
//! native document blocks. No installed office application, network service,
//! external model, generated template content or host filesystem is required.
//! Container/paragraph structure follows the existing conventional exporter
//! and https://learn.microsoft.com/en-us/office/open-xml/word/structure-of-a-wordprocessingml-document .
use super::*;

const NS:&str="http://schemas.openxmlformats.org/wordprocessingml/2006/main";
struct Paragraph<'a>{text:&'a str,style:String}
fn bound(program:&Value,key:&str)->Result<u64>{program[key].as_u64().filter(|n|*n>0).ok_or_else(||format!("E_TYPE: explicit document {key}").into())}
fn xml_extent(text:&str,b:&mut Budget,c:&AtomicBool)->Result<u64>{
    b.charge(text.len()as u64,c)?;let mut total=0u64;
    for ch in text.chars(){let bytes=match ch{
        '&'=>5,'<'=>4,'>'=>4,'\r'=>5,'\t'=>44,'\n'=>43,
        '\u{20}'..='\u{D7FF}'|'\u{E000}'..='\u{FFFD}'|'\u{10000}'..='\u{10FFFF}'=>ch.len_utf8()as u64,
        _=>return Err("E_ENCODING: authored text contains a scalar not representable in XML 1.0".into()),
    };total=total.checked_add(bytes).ok_or("E_LIMIT: document XML extent")?;}Ok(total)
}
fn text(out:&mut String,value:&str){
    for ch in value.chars(){match ch{
        '&'=>out.push_str("&amp;"),'<'=>out.push_str("&lt;"),'>'=>out.push_str("&gt;"),'\r'=>out.push_str("&#13;"),
        '\t'=>out.push_str("</w:t><w:tab/><w:t xml:space=\"preserve\">"),
        '\n'=>out.push_str("</w:t><w:br/><w:t xml:space=\"preserve\">"),_=>out.push(ch),
    }}
}
fn paragraphs<'a>(input:&'a Value,program:&Value,b:&mut Budget,c:&AtomicBool)->Result<(Vec<Paragraph<'a>>,u64)>{
    let maximum=bound(program,"maximumTextBytes")?;let maximum_blocks=bound(program,"maximumParagraphs")?;
    let mut paragraphs=Vec::new();let mut input_bytes=0u64;let mut expanded=0u64;
    let mut push=|value:&'a str,style:&str,b:&mut Budget|->Result<()>{
        input_bytes=input_bytes.checked_add(value.len()as u64).ok_or("E_LIMIT: authored document extent")?;
        if input_bytes>maximum||paragraphs.len()as u64>=maximum_blocks{return Err("E_BUDGET: owned document content extent".into());}
        expanded=expanded.checked_add(xml_extent(value,b,c)?).and_then(|n|n.checked_add(160))
            .ok_or("E_LIMIT: authored paragraph markup")?;
        // Account the actual small per-block descriptor before retaining it.
        b.reserve(128)?;paragraphs.push(Paragraph{text:value,style:style.into()});Ok(())
    };
    if let Some(value)=input.as_str(){
        if value.len()as u64>maximum{return Err("E_BUDGET: authored Unicode document extent".into());}
        for paragraph in value.split('\n'){push(paragraph,"Normal",b)?;}
    }else{
        if input["schema"]!="asterion.document/1"{return Err("E_TYPE: actual authored text or native document blocks".into());}
        let blocks=input["blocks"].as_array().filter(|v|!v.is_empty()).ok_or("E_TYPE: actual native document blocks")?;
        for block in blocks{
            let value=block["text"].as_str().ok_or("E_TYPE: authored native block text")?;
            let style=match block["kind"].as_str(){
                Some("paragraph")=>"Normal".to_owned(),Some("quote")=>"Quote".to_owned(),Some("code")=>"Code".to_owned(),
                Some("heading")=>{let level=block["level"].as_u64().filter(|n|(1..=9).contains(n)).ok_or("E_TYPE: authored heading level")?;format!("Heading{level}")},
                _=>return Err("E_UNSUPPORTED: declared native document block kind".into()),
            };push(value,&style,b)?;
        }
    }
    Ok((paragraphs,expanded))
}
fn styles()->String{
    let mut value=format!("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?><w:styles xmlns:w=\"{NS}\"><w:style w:type=\"paragraph\" w:default=\"1\" w:styleId=\"Normal\"><w:name w:val=\"Normal\"/></w:style><w:style w:type=\"paragraph\" w:styleId=\"Quote\"><w:name w:val=\"Quote\"/><w:basedOn w:val=\"Normal\"/><w:pPr><w:ind w:left=\"720\"/></w:pPr></w:style><w:style w:type=\"paragraph\" w:styleId=\"Code\"><w:name w:val=\"Code\"/><w:basedOn w:val=\"Normal\"/><w:rPr><w:rFonts w:ascii=\"monospace\" w:hAnsi=\"monospace\"/></w:rPr></w:style>");
    for level in 1..=9{value.push_str(&format!("<w:style w:type=\"paragraph\" w:styleId=\"Heading{level}\"><w:name w:val=\"heading {level}\"/><w:basedOn w:val=\"Normal\"/><w:next w:val=\"Normal\"/><w:qFormat/><w:pPr><w:keepNext/><w:outlineLvl w:val=\"{}\"/></w:pPr><w:rPr><w:b/></w:rPr></w:style>",level-1));}
    value.push_str("</w:styles>");value
}
pub(super) fn encode(program:&Value,input:&Value,b:&mut Budget,c:&AtomicBool)->Result<Vec<u8>>{
    let start=b.live_bytes;
    let result=(||->Result<Vec<u8>>{
        let(paragraphs,expanded)=paragraphs(input,program,b,c)?;
        let xml_limit=expanded.checked_add(16384).ok_or("E_LIMIT: document package extent")?;
        let maximum=bound(program,"maximumOutputBytes")?;
        if xml_limit>maximum{return Err("E_BUDGET: conventional document package exceeds the owned output profile".into());}
        // One XML buffer, one package buffer and conservative Vec growth. The
        // enclosing kernel separately accounts the actual returned byte value.
        b.reserve(xml_limit.checked_mul(4).ok_or("E_LIMIT: document serialization workspace")?)?;
        let mut document=String::with_capacity(usize::try_from(xml_limit)?);
        document.push_str(&format!("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?><w:document xmlns:w=\"{NS}\"><w:body>"));
        for paragraph in &paragraphs{
            b.charge(paragraph.text.len()as u64+1,c)?;
            document.push_str("<w:p><w:pPr><w:pStyle w:val=\"");document.push_str(&paragraph.style);
            document.push_str("\"/></w:pPr><w:r><w:t xml:space=\"preserve\">");text(&mut document,paragraph.text);document.push_str("</w:t></w:r></w:p>");
        }
        document.push_str("<w:sectPr/></w:body></w:document>");
        let content_types="<?xml version=\"1.0\" encoding=\"UTF-8\"?><Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"xml\" ContentType=\"application/xml\"/><Override PartName=\"/word/document.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml\"/><Override PartName=\"/word/styles.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml\"/></Types>";
        let relationships="<?xml version=\"1.0\" encoding=\"UTF-8\"?><Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument\" Target=\"word/document.xml\"/></Relationships>";
        let style_relationship="<?xml version=\"1.0\" encoding=\"UTF-8\"?><Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles\" Target=\"styles.xml\"/></Relationships>";
        let styles=styles();
        let mut archive=zip::ZipWriter::new(Cursor::new(Vec::with_capacity(usize::try_from(xml_limit)?)));
        let options=zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored)
            .last_modified_time(zip::DateTime::default()).unix_permissions(0o644);
        for(name,body)in [("[Content_Types].xml",content_types),("_rels/.rels",relationships),("word/document.xml",document.as_str()),
            ("word/_rels/document.xml.rels",style_relationship),("word/styles.xml",styles.as_str())]{
            // Stored ZIP CRC and copies are bounded actual codec work.
            b.charge((body.len()as u64).checked_mul(12).ok_or("E_LIMIT: document package work")?,c)?;
            archive.start_file(name,options)?;archive.write_all(body.as_bytes())?;
        }
        let bytes=archive.finish()?.into_inner();
        if bytes.len()as u64>xml_limit||bytes.len()as u64>maximum{return Err("E_BUDGET: actual conventional document output extent".into());}Ok(bytes)
    })();b.release(b.live_bytes.saturating_sub(start));result
}

#[cfg(test)]
mod tests{
    use super::*;
    use std::io::Read;
    fn profile()->Value{json!({"maximumTextBytes":1<<20,"maximumParagraphs":65536,"maximumOutputBytes":4<<20})}
    fn xml(bytes:&[u8],name:&str)->Result<String>{let mut archive=zip::ZipArchive::new(Cursor::new(bytes))?;let mut text=String::new();archive.by_name(name)?.read_to_string(&mut text)?;Ok(text)}
    #[test]fn deterministic_real_document_package_preserves_unicode_whitespace_and_escape_boundaries()->Result<()>{
        let cancel=AtomicBool::new(false);let input=json!("日本語 & <voice>\n\n  \tα\rβ 🐉");let mut b=Budget::new(32<<20,100_000_000);
        let first=encode(&profile(),&input,&mut b,&cancel)?;let second=encode(&profile(),&input,&mut b,&cancel)?;assert_eq!(first,second);
        let document=xml(&first,"word/document.xml")?;assert!(document.contains("日本語 &amp; &lt;voice&gt;"));assert!(document.contains("<w:tab/>"));assert!(document.contains("α&#13;β 🐉"));assert_eq!(document.matches("<w:p>").count(),3);
        assert!(xml(&first,"[Content_Types].xml")?.contains("word/styles.xml"));assert_eq!(b.live_bytes,0);Ok(())
    }
    #[test]fn actual_heading_and_body_blocks_remain_editable_document_structure()->Result<()>{
        let input=json!({"schema":"asterion.document/1","blocks":[{"kind":"heading","level":2,"text":"Actual scene"},{"kind":"paragraph","text":"Authored\ncontent"}]});
        let cancel=AtomicBool::new(false);let mut b=Budget::new(32<<20,100_000_000);let bytes=encode(&profile(),&input,&mut b,&cancel)?;
        let document=xml(&bytes,"word/document.xml")?;assert!(document.contains("w:val=\"Heading2\""));assert!(document.contains("<w:br/>"));assert!(xml(&bytes,"word/styles.xml")?.contains("<w:outlineLvl w:val=\"1\"/>"));Ok(())
    }
    #[test]fn cancellation_unrepresentable_scalars_and_bounds_prevent_output()->Result<()>{
        let cancel=AtomicBool::new(false);let mut b=Budget::new(32<<20,100_000_000);
        assert!(encode(&profile(),&json!("illegal\u{1}"),&mut b,&cancel).is_err());assert_eq!(b.live_bytes,0);
        let mut p=profile();p["maximumParagraphs"]=json!(1);assert!(encode(&p,&json!("a\nb"),&mut b,&cancel).is_err());assert_eq!(b.live_bytes,0);
        let stop=AtomicBool::new(true);assert!(encode(&profile(),&json!("actual text"),&mut b,&stop).is_err());Ok(())
    }
}
