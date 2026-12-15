//! CPU windows for matrix rows held in authenticated spans. One lane is
//! one complete scalar reduction. No partial sum leaves f64, and a row
//! stripe never crosses a batch, a destination block or a span boundary.
use super::*;

// Cancellation polling interval only. Longer rows are visited in full.
const POLL:usize=8192;

fn append(p:&mut Pages<'_>,operand:usize,start:usize,len:usize,dst:&mut Vec<f64>,
          b:&mut Budget,c:&AtomicBool)->Result<()>{
    let mut done=0;
    while done<len{
        b.charge(0,c)?;
        let span=p.window(operand,start+done,b,c)?;
        let take=(len-done).min(span.len()).min(POLL);
        dst.extend_from_slice(&span[..take]);
        done+=take;
    }
    Ok(())
}

/// Called only after both device tile routes have declined and any
/// mandatory-device request has failed closed. The output vector belongs
/// to the already reserved immutable writer block, not a second tensor.
pub(super) fn forward(op:&str,start:usize,count:usize,s:&[Vec<usize>],p:&mut Pages<'_>,
                      output:&mut Vec<f32>,b:&mut Budget,c:&AtomicBool)->Result<bool>{
    let batch=op=="batch_matmul";
    let (m,k,n)=if batch{(s[0][1],s[0][2],s[1][2])}
        else{(extent(&s[0])?/s[1][1],s[1][1],s[1][0])};
    let (first_row,first_col)=(start/n,start%n);
    let bank=first_row/m;
    // Leave a native span reader and its verification scratch free. A very
    // tight grant can still take the scalar route; nothing is re-authorized.
    let cells=usize::try_from(b.max_bytes.saturating_sub(b.live_bytes).saturating_sub(128<<10)/8)
        .unwrap_or(usize::MAX);
    let lanes=count.min(cells/2);
    if lanes==0{return Ok(false);}
    let columns=lanes.min(n-first_col);
    let rows=if columns==n{(lanes/n).min(m-first_row%m)}else{1};
    let take=columns.checked_mul(rows).ok_or("E_LIMIT: CPU matrix lanes")?;
    let inner=k.min((cells-take)/rows);
    if inner==0||take==0{return Err("E_INVARIANT: CPU matrix window progress".into());}
    b.with_live_scope(|b|{
        let source=rows.checked_mul(inner).ok_or("E_LIMIT: CPU matrix source window")?;
        let scratch=(source as u64).checked_add(take as u64).and_then(|x|x.checked_mul(8))
            .ok_or("E_LIMIT: CPU matrix window bytes")?;
        b.reserve(scratch)?;
        // Same arithmetic admission as forward_scalar: one per destination
        // and two per product. Page misses separately meter their own I/O.
        count_work(take,1,b,c)?;
        let mut sums=Vec::<f64>::new();sums.try_reserve_exact(take)?;
        if s.len()==3{
            append(p,2,first_col,columns,&mut sums,b,c)?;
            for _ in 1..rows{sums.extend_from_within(..columns);}
        }else{sums.resize(take,0.0);}
        let mut input=Vec::<f64>::new();input.try_reserve_exact(source)?;
        for base in (0..k).step_by(inner){
            let width=inner.min(k-base);
            input.clear();
            for row in 0..rows{
                append(p,0,(first_row+row)*k+base,width,&mut input,b,c)?;
            }
            if batch{
                // [batch,K,N]: a whole contiguous band of output columns
                // consumes the current B row before advancing K. This avoids
                // reading K distinct signed pages again for every column.
                for term in 0..width{
                    let offset=(bank*k+base+term)*n+first_col;
                    let mut col=0;
                    while col<columns{
                        let weights=p.window(1,offset+col,b,c)?;
                        let run=weights.len().min(columns-col).min(POLL);
                        for row in 0..rows{
                            count_work(run,2,b,c)?;
                            let x=input[row*width+term];
                            let out=row*columns+col;
                            for (sum,&w) in sums[out..out+run].iter_mut().zip(&weights[..run]){
                                *sum+=x*w;
                            }
                        }
                        col+=run;
                    }
                }
            }else{
                // [N,K]: read the ordered weight row once per group of
                // source rows. Bias, then every product in increasing K.
                for col in 0..columns{
                    let offset=(first_col+col)*k+base;
                    let mut term=0;
                    while term<width{
                        let weights=p.window(1,offset+term,b,c)?;
                        let run=weights.len().min(width-term).min(POLL);
                        for row in 0..rows{
                            count_work(run,2,b,c)?;
                            let from=row*width+term;
                            let sum=&mut sums[row*columns+col];
                            for (&x,&w) in input[from..from+run].iter().zip(&weights[..run]){
                                *sum+=x*w;
                            }
                        }
                        term+=run;
                    }
                }
            }
        }
        for value in sums{
            let rounded=value as f32;
            if !rounded.is_finite(){return Err("E_NUMERIC: paged forward result".into());}
            output.push(rounded);
        }
        b.charge(0,c)?;
        Ok(true)
    })
}
