"""Exact finite-byte E04 foreground reconstruction from admitted composites.

An RGB composite against a known opaque background does not reveal the
foreground alpha or color in general. Intersect the actual quantization
preimages across distinct fit originals; reject ambiguity before consulting
the independent held-out pair. No inferred texel becomes an observation.
"""
from __future__ import annotations

from itertools import combinations
from .contracts import OwnedFault


def _fault(message):
    raise OwnedFault("unresolved_original_inverse_matte",message)


def inverse_alpha_matte(fit,holdout,maximum_candidates,budget):
    """Return unique, held-out verified straight RGBA and its live byte charge."""
    import numpy as np
    if not 2<=len(fit)<=8 or type(maximum_candidates) is not int or not 1<=maximum_candidates<=256:
        _fault("Inverse matte needs bounded actual separately admitted fit views")
    pairs=(*fit,holdout)
    channels=fit[0][0].shape
    if len(channels)!=3 or channels[2]!=4 or any(
        c.shape!=channels or b.shape!=channels or c.dtype!=np.uint8 or b.dtype!=np.uint8 for c,b in pairs):
        _fault("Inverse matte requires all original composites/backgrounds on the same calibrated byte lattice")
    h,w,_=channels
    if min(h,w)<=0:
        _fault("Inverse matte has no actual shared projected canvas")
    # Keep one retained RGBA, and budget all simultaneously live integer
    # candidates and support predicates before opening each bounded stripe.
    rows=min(h,32,max(1,(1<<14)//w))
    result_bytes=h*w*4
    scratch=rows*w*(96+72*len(pairs))+8192
    budget.charge(reserve=result_bytes+scratch)
    ok=False
    def ceildiv(n,d):
        return -((-n)//d)
    try:
        rgba=np.empty(channels,dtype=np.uint8)
        hold_diff=[False]*len(fit)
        for start in range(0,h,rows):
            stop=min(h,start+rows)
            area=(stop-start)*w
            budget.charge(work=area*(96+len(pairs)**2*44))
            if any(np.any(a[start:stop,:,3]!=255) for pair in pairs for a in pair):
                _fault("Inverse matte composites and backgrounds must prove opaque input alpha")
            measured=[(c[start:stop,:,:3].astype(np.int32),b[start:stop,:,:3].astype(np.int32)) for c,b in fit]
            low=np.zeros((stop-start,w),dtype=np.int32)
            high=np.full((stop-start,w),255,dtype=np.int32)
            contrast=np.zeros_like(low,dtype=bool)
            for (c,b),(z,e) in combinations(measured,2):
                delta=b-e
                sign=np.where(delta<0,-1,1)
                difference=(c-z)*255*sign
                width=np.abs(delta)
                supported=width>0
                contrast|=supported.any(axis=2)
                safe=np.maximum(width,1)
                # With odd denominator 255, the integer preimage radius
                # of a rounded output byte is exactly 127, never a tie.
                # Subtracting two samples gives the shared radius 254.
                lo=np.where(supported,ceildiv(difference-254,safe),0).max(axis=2)
                hi=np.where(supported,(difference+254)//safe,255).min(axis=2)
                np.maximum(low,lo,out=low);np.minimum(high,hi,out=high)
            span=high-low+1
            if np.any(~contrast) or np.any(span<=0) or np.any(span>maximum_candidates):
                _fault("Original background contrast does not admit a bounded complete foreground solution")
            choices=np.zeros_like(low,dtype=np.uint8)
            selected=rgba[start:stop]
            for offset in range(int(span.max())):
                budget.charge(work=area*(42+len(measured)*56))
                t=low+offset
                active=t<=high
                alpha=255-t
                alpha_safe=np.maximum(alpha,1)[:,:,None]
                lo=np.zeros((stop-start,w,3),dtype=np.int32)
                hi=np.full_like(lo,255)
                invisible_ok=np.ones_like(active)
                for observed,background in measured:
                    translated=255*observed-t[:,:,None]*background
                    np.maximum(lo,ceildiv(translated-127,alpha_safe),out=lo)
                    np.minimum(hi,(translated+127)//alpha_safe,out=hi)
                    invisible_ok&=(observed==background).all(axis=2)
                transparent=active&(alpha==0)&invisible_ok
                feasible=active&(alpha>0)&(lo<=hi).all(axis=2)
                singleton=feasible&(lo==hi).all(axis=2)
                unique=transparent|singleton
                first=unique&(choices==0)
                color=selected[:,:,:3]
                color[first&transparent]=0
                color[first&singleton]=lo[first&singleton]
                selected[:,:,3][first]=alpha[first]
                increment=np.where(unique,1,np.where(feasible,2,0))
                choices[:]=np.minimum(2,choices+increment)
            if np.any(choices!=1):
                _fault("Fit originals leave genuinely ambiguous or impossible foreground color/alpha")
            # This independent original can reject the recovered layer.
            # It must never choose between two surviving fitted candidates.
            held_composite,held_background=(im[start:stop,:,:3].astype(np.int32) for im in holdout)
            a=selected[:,:,3:4].astype(np.int32)
            b=held_background
            predicted=(a*selected[:,:,:3]+(255-a)*b+127)//255
            if np.any(predicted!=held_composite):
                _fault("Reconstructed paint does not predict the exact withheld composite")
            support=selected[:,:,3]>0
            for index,(_,background) in enumerate(measured):
                hold_diff[index]|=bool(np.any((background!=held_background).any(axis=2)&support))
        if not all(hold_diff):
            _fault("Held-out backdrop must independently change the foreground support relative to each fit view")
        ok=True
        return rgba,result_bytes
    finally:
        budget.release(scratch+(0 if ok else result_bytes))
