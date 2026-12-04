"""Loopback-only local Studio. Package content is always treated as data by the browser."""
import json,re,secrets,tempfile,shutil,sqlite3
from contextlib import ExitStack
from .store import Package
from .sdk import Session
from pathlib import Path
from http.server import BaseHTTPRequestHandler,HTTPServer
from urllib.parse import urlsplit,parse_qs
from .store import Fault,require
STATIC=Path(__file__).resolve().parents[1]/"studio"

def serve(session,port=0,*,ready=None):
    opened=ExitStack()
    token=secrets.token_urlsafe(24)
    class Handler(BaseHTTPRequestHandler):
        def log_message(self,*a): pass
        def headers_for(self,status,mime,n):
            self.send_response(status)
            self.send_header("Content-Type",mime)
            self.send_header("Content-Length",str(n))
            self.send_header("Cache-Control","no-store")
            self.send_header("X-Content-Type-Options","nosniff")
            self.send_header("Referrer-Policy","no-referrer")
            self.send_header("Content-Security-Policy","default-src 'self'; connect-src 'self'; img-src 'self' blob:; media-src 'self'; script-src 'self'; style-src 'self'; object-src 'none'; frame-ancestors 'none'; base-uri 'none'")
        def body(self,status,mime,raw):
            self.headers_for(status,mime,len(raw))
            self.end_headers()
            self.wfile.write(raw)
        def local(self):
            return self.headers.get("Host")==f"127.0.0.1:{self.server.server_port}"
        def do_GET(self):
            if not self.local(): return self.send_error(403)
            u=urlsplit(self.path)
            assets={"/":("index.html","text/html"),"/studio.js":("studio.js","text/javascript"),"/style.css":("style.css","text/css")}
            if u.path in assets:
                name,mime=assets[u.path]
                return self.body(200,mime,(STATIC/name).read_bytes())
            if u.path!="/media": return self.send_error(404)
            try:
                q={k:v[0] for k,v in parse_qs(u.query).items()}
                require(secrets.compare_digest(q.get("token",""),token),"E_PERMISSION","Invalid session")
                snap=session.env.active[q["package"]]
                m=snap.manifest
                rev=snap.revision
                if "embedded" in q:
                    rev=m["embedded"][q["embedded"]]
                    m=snap.package.manifest(rev)
                name=q["resource"]
                size=m["resources"][name]["size"]
                mime=q["mime"]
                require(mime in ("audio/wav","audio/ogg","video/mp4","video/webm","image/png","image/jpeg","image/webp"),"E_TYPE","Unsupported media")
                first,last=0,size
                header=self.headers.get("Range")
                if header:
                    match=re.fullmatch(r"bytes=(\d+)-(\d*)",header)
                    require(match,"E_RANGE","Single explicit range required")
                    first=int(match[1])
                    last=min(size,int(match[2])+1) if match[2] else size
                    require(0<=first<last<=size,"E_RANGE","Range outside resource")
                pieces=snap.package.stream(name,rev,first,last)
                chunk=next(pieces,b"")
            except (KeyError,ValueError,TypeError):
                return self.send_error(416)
            self.headers_for(206 if header else 200,mime,last-first)
            self.send_header("Accept-Ranges","bytes")
            if header: self.send_header("Content-Range",f"bytes {first}-{last-1}/{size}")
            self.end_headers()
            self.wfile.write(chunk)
            for chunk in pieces: self.wfile.write(chunk)
        def do_POST(self):
            nonlocal session,opened
            if not self.local() or self.path not in ("/session","/open","/link") or not secrets.compare_digest(self.headers.get("X-Asterion",""),token):
                return self.send_error(403)
            try:
                n=int(self.headers.get("Content-Length","0"))
                if self.path in ("/open","/link"):
                    require(16<=n<=shutil.disk_usage(tempfile.gettempdir()).free-16*1024*1024,"E_LIMIT","Insufficient staging space")
                    with ExitStack() as stage:
                        directory=Path(stage.enter_context(tempfile.TemporaryDirectory()))
                        path=directory/"selection"
                        with path.open("xb") as f:
                            left=n
                            while left:
                                chunk=self.rfile.read(min(left,1024*1024))
                                require(chunk,"E_IO","Incomplete upload")
                                f.write(chunk)
                                left-=len(chunk)
                        package=stage.enter_context(Package(path))
                        if self.path=="/open":
                            new=Session(package)
                            opened.close()
                            opened=ExitStack()
                        else:
                            new=Session(session.root,(*session.packages,package),grants=session.grants,edit=session.edit)
                            require(package.manifest()["id"] in new.env.active,"E_DEP","Selection is not a pinned dependency")
                        opened.enter_context(stage.pop_all())
                        session=new
                    return self.body(200,"application/json",b'{"ok":true}')
                require(0<n<=2**20,"E_LIMIT","Request size")
                req=json.loads(self.rfile.read(n))
                result={"ok":True,"result":session.request(req)}
            except (Fault,KeyError,ValueError,TypeError,OverflowError,RecursionError,OSError,sqlite3.Error) as e:
                result={"ok":False,"code":getattr(e,"code","E_SCHEMA"),"message":str(e),"context":getattr(e,"context",{})}
            self.body(200,"application/json",json.dumps(result,allow_nan=False).encode())
    with opened, HTTPServer(("127.0.0.1",port),Handler) as server:
        server.timeout=2
        url=f"http://127.0.0.1:{server.server_port}/#{token}"
        print(url,flush=True)
        if ready: ready(url)
        try:
            server.serve_forever()
        finally:
            opened.close()
