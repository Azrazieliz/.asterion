"""Cross-check independent writers/readers, including Unicode order and compressed range reads."""
from pathlib import Path
import tempfile,subprocess,json
from asterion.store import Package,canonical,CHUNK
NATIVE=Path("native/target/debug/asterion-store").resolve()
JS=Path("reference/v2.mjs").resolve().as_uri()
def node(source,*args):
    return subprocess.check_output(["node","--no-warnings","--input-type=module","-e",f"import {{openPackage,writePackage}} from '{JS}';"+source,*map(str,args)])
def run():
    with tempfile.TemporaryDirectory() as d:
        a,b=Path(d)/"a.astk",Path(d)/"b.astk"
        obj={"id":"Meaning","type":"core:data","value":{"\U00010001":"é","\ue001":True,"test":"\x7f"},"refs":[]}
        with Package(a,create=True) as p:
            initial=p.commit(expected=None,package_id="K",profile="knowledge",objects=[obj])
            other=node("console.log(writePackage(process.argv[1],'K',[JSON.parse(process.argv[2])]))",b,canonical(obj).decode()).decode().strip()
            assert initial==other
            p.commit(expected=initial,resources={"bytes":b"x"*CHUNK+b"ending"})
        with Package(b) as p:
            assert p.object("Meaning")==obj and p.verify()==1
        for path in [a,b]:
            assert json.loads(subprocess.check_output([NATIVE,"object",path,"Meaning"]))==obj
            assert json.loads(node("const p=openPackage(process.argv[1]);console.log(JSON.stringify(p.object('Meaning')));p.close()",path))==obj
        assert subprocess.check_output([NATIVE,"range",a,"bytes",str(CHUNK-2),str(CHUNK+3)])==b"xxend"
        return {"writers":["python","javascript"],"readers":["rust","javascript","python"],"identicalSnapshot":initial}
if __name__=="__main__": print(json.dumps(run()))
