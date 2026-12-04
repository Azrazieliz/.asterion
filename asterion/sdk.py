"""One session API for Studio and headless clients. Writes need explicit host grants."""
from typing import TypedDict, Any
from .store import Package, Fault, require, canonical
from .engine import Environment
from .composition import counterfactual, fuse
from .evolution import replay
from .model import infer
from .reason import verify_derivation, check_formula
from .training import example

class Request(TypedDict):
    method:str
    params:dict[str,Any]

class Session:
    def __init__(self,root,packages=(),*,edit=False,grants=()):
        self.root=root
        self.packages=tuple(packages)
        self.edit=edit
        self.grants=frozenset(grants)
        self.env=Environment(root,self.packages)
    def request(self,req:Request):
        method,p=req.get("method"),req.get("params",{})
        require(isinstance(p,dict),"E_TYPE","Expected named parameters")
        env=self.env
        if method=="inspect":
            return env.inspect(p["address"])
        if method=="query":
            return env.query(**p)
        if method=="packages":
            return {k:{"revision":s.revision,"manifest":s.manifest} for k,s in env.active.items()}
        if method in ("run","preview"):
            return env.run(p["entry"],p.get("inputs"),seed=p.get("seed",0),grants=self.grants if method=="run" else ())
        if method=="capabilities":
            return {"protocol":"asterion.session/2","numeric":"safe-int-v1","grants":sorted(self.grants),
                    "edit":self.edit,"root":env.root,"gaps":[list(k) for k in sorted(env.gaps)]}
        if method=="proof":
            o=env.inspect(p["address"])
            if o["type"]=="theory:derivation": return verify_derivation(**o["value"])
            if o["type"]=="theory:formula": return check_formula(o["value"])
            raise Fault("E_PROOF_OBLIGATION","Object has no supported verifier")
        if method=="model":
            name,key=p["address"].split("/")
            s=env.active[name]
            return infer(s.package,s.revision,key,p["conditioning"],p.get("adapter"))
        if method=="fuse":
            return fuse(env,p["entry"],p["bindings"],seed=p.get("seed",0))
        if method=="counterfactual":
            return counterfactual(env,p["entry"],p["inputs"],p["intervention"])
        if method=="example":
            return example(env,p["entry"],p["index"],p.get("seed",0))
        if method=="history":
            return [r[0] for r in self.root.db.execute("SELECT hash FROM snapshots ORDER BY hash")]
        if method=="compare":
            a=self.root.manifest(p["before"])
            b=self.root.manifest(p["after"])
            return {k:{name:[a[k].get(name),b[k].get(name)] for name in sorted(a[k].keys()|b[k].keys())
                       if a[k].get(name)!=b[k].get(name)} for k in ("objects","resources","embedded","dependencies")}
        if method=="edit":
            require(self.edit,"E_PERMISSION","Session is read-only")
            old=self.root.object(p["id"],p["expected"])
            require(old.get("authority")=="editable","E_AUTHORITY","Object is protected")
            obj={**old,"value":p["value"]}
            rev=self.root.commit(expected=p["expected"],objects=[obj],reason="object edit")
            self.env=Environment(self.root,self.packages)
            return {"revision":rev}
        raise Fault("E_CAPABILITY","Unknown session method",method=method)
