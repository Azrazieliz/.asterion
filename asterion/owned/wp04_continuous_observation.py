"""Independent whole-interval separation of actual retained cubic geometry.

This verifies a frozen spatial separator, not general collision or intentional
contact. It operates on the native scene's original colliding triangles and
retained Hermite coordinates, never on a solver's coverage/pass declarations.
"""
from fractions import Fraction
import math

from .contracts import OwnedFault
from .conformance import rational, reserved


def fail(message, **details):
    raise OwnedFault("incomplete_worked_fixture", message, **details)


def _number(value):
    if type(value) not in (int,float) or (type(value) is int and value.bit_length() > 128) or not math.isfinite(value):
        fail("Spatial independent observation needs bounded finite native coefficients")
    return Fraction(value)


def _checked(value):
    if value.numerator.bit_length()>16384 or value.denominator.bit_length()>16384:
        fail("Independent exact spatial coefficient exhausted its rational precision grant")
    return value


def _affine(node, dimensions, remaining, budget, depth=0):
    remaining[0]-=1
    budget.charge(work=64)
    if depth>32 or remaining[0]<0:
        fail("Independent retained spatial expression exceeds its frozen domain")
    if type(node) in (float,int):
        return _number(node), {}
    if not isinstance(node,dict):
        fail("Actual retained spatial position is not an independently readable expression")
    op=node.get("op")
    if op=="constant":
        return _number(node.get("value")), {}
    if op=="coordinate":
        index=node.get("index")
        if type(index) is not int or not 0<=index<dimensions:
            fail("Actual retained spatial position names an absent native coordinate")
        return Fraction(0),{index:Fraction(1)}
    args=node.get("args")
    if (op not in ("add","sub","neg","mul","div") or not isinstance(args,list) or not args
            or (op in ("sub","div") and len(args)!=2) or (op=="neg" and len(args)!=1)):
        fail("The frozen affine separator cannot certify this retained deformation expression", op=op)
    # Stream each expression child into one sparse operator so wide trees
    # cannot retain all their intermediate coordinate arrays simultaneously.
    result=_affine(args[0],dimensions,remaining,budget,depth+1)
    if op=="neg":
        return -result[0],{i:-v for i,v in result[1].items()}
    for child in args[1:]:
        c0,p0=result
        c1,p1=_affine(child,dimensions,remaining,budget,depth+1)
        budget.charge(work=32*(1+len(p0)+len(p1)))
        if op in ("add","sub"):
            sign=-1 if op=="sub" else 1
            terms=dict(p0)
            for i,v in p1.items():
                changed=_checked(terms.get(i,Fraction(0))+sign*v)
                if changed:
                    terms[i]=changed
                else:
                    terms.pop(i,None)
            result=_checked(c0+sign*c1),terms
        else:
            if op=="div":
                if p1 or not c1:
                    fail("Independent affine separator cannot certify a dynamic or zero denominator")
                c1=1/c1
            if p0 and p1:
                fail("Independent affine separator cannot certify a nonlinear vertex product")
            p,factor=(p0,c1) if p0 else (p1,c0)
            result=_checked(c0*c1),{i:_checked(v*factor) for i,v in p.items() if v*factor}
    return result


def _project(expression, axis, dimensions, remaining, budget):
    if not isinstance(expression,list) or len(expression)!=3:
        fail("Independent spatial separator needs three actual world vertex axes")
    origin=Fraction(0)
    coefficients={}
    for node,scale in zip(expression,axis,strict=True):
        if not scale:
            continue
        c,terms=_affine(node,dimensions,remaining,budget)
        origin=_checked(origin+c*scale)
        for index,value in terms.items():
            term=_checked(coefficients.get(index,Fraction(0))+value*scale)
            if term:
                coefficients[index]=term
            else:
                coefficients.pop(index,None)
    return origin,coefficients


def _cubic(coefficients, old, new, duration, budget):
    origin,terms=coefficients
    def eval_(row):
        budget.charge(work=32*(1+len(terms)))
        return _checked(sum((value*_number(row[index]) for index,value in terms.items()),Fraction(0)))
    a,z=origin+eval_(old["coordinates"]),origin+eval_(new["coordinates"])
    va=eval_(old.get("outgoingVelocity",old["velocity"]))
    vz=eval_(new["velocity"])
    return a,_checked(a+duration*va/3),_checked(z-duration*vz/3),z


def _split(cubic):
    a,b,c,d=cubic
    p,q,r=(a+b)/2,(b+c)/2,(c+d)/2
    s,t=(p+q)/2,(q+r)/2
    m=_checked((s+t)/2)
    return (a,p,s,m),(m,t,r,d)


def observe_spatial_separation(geometry, clock, states, bindings, policy, budget):
    """Cover every protected facet against one independently frozen direction."""
    fields={"pairs","maximumVertices","maximumTriangles","maximumExpressions","maximumCells","maximumDepth"}
    if not isinstance(policy,dict) or set(policy)!=fields or not isinstance(geometry,dict):
        fail("Missing independently frozen continuous geometry and clearance roster")
    limits={key:policy[key] for key in fields-{"pairs"}}
    if any(type(n) is not int or not 0<n<=2**31 for n in limits.values()) or limits["maximumDepth"]>32:
        fail("Independent continuous geometry needs bounded subdivision and incidence grants")
    vertices,triangles=geometry.get("vertices"),geometry.get("triangles")
    if (geometry.get("sourceBindings")!=bindings or not isinstance(vertices,list) or not 0<len(vertices)<=limits["maximumVertices"]
            or not isinstance(triangles,list) or not 0<len(triangles)<=limits["maximumTriangles"]):
        fail("Actual native collision geometry differs from the frozen source/binding domain")
    if len(clock)!=len(states) or len(clock)<2:
        fail("Independent continuous geometry requires the exact retained source clock")
    for value,state in zip(clock,states,strict=True):
        budget.charge(work=1)
        if value.numerator.bit_length()>128 or value.denominator.bit_length()>128:
            fail("Independent native clock rational exceeds the retained integer domain")
        outgoing=state.get("outgoingVelocity",state["velocity"])
        if not isinstance(outgoing,list) or len(outgoing)!=len(bindings):
            fail("Observed impact changes the outgoing state coordinate contract")
        for value in outgoing:
            _number(value)
    pairs=policy["pairs"]
    if not isinstance(pairs,list) or not 0<len(pairs)<=len(triangles):
        fail("Independent clearance requires a complete nonempty frozen obstruction-pair roster")
    remaining=[limits["maximumExpressions"]]
    cells=0
    observed=[]
    memory=(len(vertices)*(limits["maximumDepth"]+1)*32768
            +len(triangles)*512+len(bindings)*len(vertices)*4448+len(pairs)*1024)
    with reserved(budget,memory):
        parts={}
        source_faces=set()
        for row in triangles:
            budget.charge(work=32)
            source=row.get("source") if isinstance(row,dict) else None
            if not isinstance(source,dict):
                fail("Actual collision face lacks its original native identity")
            component,identity=source.get("component"),source.get("triangle")
            incidence=row.get("vertices")
            if (not isinstance(component,str) or not component or type(identity) is not int or identity<0
                    or not isinstance(incidence,list) or len(incidence)!=3
                    or any(type(i) is not int or not 0<=i<len(vertices) for i in incidence)
                    or len(set(incidence))!=3 or (component,identity) in source_faces):
                fail("Actual native collision triangle has missing, duplicated or invalid incidence")
            source_faces.add((component,identity))
            ids,radius=parts.get(component,(set(),Fraction(0)))
            thickness=_number(row.get("thickness"))
            if thickness<0:
                fail("Actual retained collision facet has negative thickness")
            ids.update(incidence)
            parts[component]=ids,max(radius,thickness)
        seen=set()
        for pair in pairs:
            budget.charge(work=64)
            if not isinstance(pair,dict) or set(pair)!={"negative","positive","axis","minimumClearance"}:
                fail("Frozen independent obstruction pair lacks an oriented source selector")
            left,right=pair["negative"],pair["positive"]
            if not isinstance(left,str) or not isinstance(right,str) or left==right or left not in parts or right not in parts or frozenset((left,right)) in seen:
                fail("Frozen independent obstruction pair does not address two unique actual native surfaces")
            seen.add(frozenset((left,right)))
            axis=pair["axis"]
            if not isinstance(axis,list) or len(axis)!=3:
                fail("Frozen independent separator needs a three-dimensional world axis")
            axis=list(map(_number,axis))
            norm=sum(x*x for x in axis)
            threshold=_number(pair["minimumClearance"])
            if not norm or threshold<0:
                fail("Frozen independent separator needs a nonzero axis and a nonnegative clearance")
            threshold+=parts[left][1]+parts[right][1]
            threshold_squared=threshold*threshold*norm
            unique=sorted(parts[left][0]|parts[right][0])
            cache={i:_project(vertices[i].get("position"),axis,len(bindings),remaining,budget) for i in unique}
            names=(sorted(parts[left][0]),sorted(parts[right][0]))
            accepted=0
            min_projection=None
            def enough(gap):
                return gap>=0 and gap*gap>=threshold_squared
            def verify(a,b,depth):
                nonlocal cells,accepted,min_projection
                budget.charge(work=32*(1+len(a)+len(b)))
                cells+=1
                if cells>limits["maximumCells"]:
                    fail("Independent continuous separation exhausted its frozen cell grant")
                gap=min(min(row[j] for row in b)-max(row[j] for row in a) for j in range(4))
                if enough(gap):
                    accepted+=1
                    min_projection=gap if min_projection is None else min(min_projection,gap)
                    return
                for endpoint in (0,-1):
                    sample=min(row[endpoint] for row in b)-max(row[endpoint] for row in a)
                    if not enough(sample):
                        fail("Actual retained motion crosses the frozen independent clearance threshold",
                             negative=left,positive=right)
                if depth>=limits["maximumDepth"]:
                    fail("Independent continuous separation remains unresolved on an actual retained subcell",
                         negative=left,positive=right)
                a_halves=[_split(c) for c in a]
                b_halves=[_split(c) for c in b]
                for i in range(2):
                    verify([row[i] for row in a_halves],[row[i] for row in b_halves],depth+1)
            for k,(begin,end) in enumerate(zip(clock[:-1],clock[1:],strict=True)):
                if begin>=end:
                    fail("Independent continuous motion clock reverses within a retained interval")
                old,new=states[k],states[k+1]
                a,b=([_cubic(cache[i],old,new,end-begin,budget) for i in bank] for bank in names)
                verify(a,b,0)
            # Exact unnormalized projected separation is the certified value.
            # Do not round it into a portable distance or use a solver flag.
            observed.append({"negative":left,"positive":right,"actualCellsProved":accepted,
                "projectedGapLower":[min_projection.numerator,min_projection.denominator],
                "directionNormSquared":[norm.numerator,norm.denominator]})
    return {"scope":"actual-affine-facets-over-every-retained-cubic-interval","pairs":observed,"visitedCells":cells}
