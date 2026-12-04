"""Drive normal Studio controls over loopback in an actual Chromium renderer."""
from contextlib import contextmanager
import json,shutil,tempfile,subprocess,sys,os,time
from pathlib import Path
from playwright.sync_api import sync_playwright
from asterion.store import Package,digest
PKG=Path("samples/packages")
@contextmanager
def studio(file,*args):
    p=subprocess.Popen([sys.executable,"-m","asterion","studio",str(file),*map(str,args)],stdout=subprocess.PIPE,text=True)
    try:yield p.stdout.readline().strip()
    finally:p.terminate();p.wait(timeout=10)
def until(test):
    deadline=time.monotonic()+15
    while not test():
        if time.monotonic()>deadline: raise AssertionError("Browser condition timed out")
        time.sleep(.075)
def run(out):
    out.mkdir(exist_ok=True,parents=True)
    with sync_playwright() as pw,tempfile.TemporaryDirectory() as d:
        browser=pw.chromium.launch(executable_path=os.environ.get("CHROMIUM"),headless=True,args=["--no-sandbox","--disable-dev-shm-usage"])
        page=browser.new_page(viewport={"width":1200,"height":800})
        errors=[];page.on("pageerror",lambda e:errors.append(str(e)))
        with studio(PKG/"FieldNotes.asterion") as url:
            page.goto(url);page.get_by_role("button",name="Explore the station measurements").click()
            page.wait_for_selector("tbody,tr")
            assert page.locator("tr").count()==4
            page.get_by_role("spinbutton").fill("90")
            until(lambda:page.locator("tr").count()==2)
            page.get_by_role("button",name="FieldNotes/listen",exact=True).click()
            page.locator("audio").wait_for()
            until(lambda:page.locator("audio").evaluate("a=>a.readyState>=1"))
            duration=page.locator("audio").evaluate("a=>a.duration")
            assert duration==1
        local=Path(d)/"waves"
        shutil.copyfile(PKG/"Waves.asterion",local)
        with studio(local,"--edit") as url:
            page.goto(url);page.locator("#play").wait_for()
            page.wait_for_timeout(150)
            before=page.locator("canvas").evaluate("c=>c.toDataURL()")
            page.get_by_role("button",name="Play",exact=True).click()
            until(lambda:int(page.locator("#clock").inner_text())>=3)
            page.get_by_role("button",name="Pause").click()
            assert before!=page.locator("canvas").evaluate("c=>c.toDataURL()")
            page.screenshot(path=out/"studio-motion.png")
            page.get_by_role("button",name="Waves/amplitude",exact=True).click()
            page.locator("summary").click()
            page.get_by_role("textbox",name="Object value").fill("5")
            page.get_by_role("button",name="Save revision").click()
            until(lambda:json.loads(page.locator("#inspect").text_content())["value"]==5)
        with Package(local) as p: assert p.object("amplitude")["value"]==5
        with studio(PKG/"Cranial.asterion","--wasm","--dep",PKG/"Ione.astk","--dep",PKG/"ConceptMechanics.astk") as url:
            page.goto(url);page.get_by_role("button",name="Construct surface").click()
            until(lambda:page.locator("canvas").evaluate("c=>c.getContext('2d').getImageData(0,0,1,1).data[3]===255"))
            first=page.locator("canvas").evaluate("c=>c.toDataURL()")
            page.get_by_label("strategy",exact=False).first.fill("2")
            page.get_by_label("strategy",exact=False).first.dispatch_event("change")
            until(lambda:page.locator("canvas").evaluate("c=>c.toDataURL()")!=first)
            page.screenshot(path=out/"studio-cranial.png")
        with studio(PKG/"SignalStudy.astk") as url:
            page.goto(url);page.get_by_role("button",name="Play together").click()
            until(lambda:page.locator("video").evaluate("e=>e.currentTime>0.1"))
            delta=page.evaluate("Math.abs(document.querySelector('video').currentTime-document.querySelector('audio').currentTime)")
            assert delta<.25,delta
        with studio(PKG/"Array.astk") as url:
            page.goto(url);page.get_by_role("button",name="Play",exact=True).click()
            until(lambda:int(page.locator("#clock").inner_text())>=3);page.get_by_role("button",name="Pause").click()
        with studio(PKG/"Cells.asterion") as url:
            page.goto(url);until(lambda:page.locator("#clock").text_content()=="12")
            page.get_by_role("button",name="Play",exact=True).click()
            until(lambda:int(page.locator("#clock").inner_text())>=13);page.get_by_role("button",name="Pause").click()
        section=Path(d)/"section.astk";shutil.copyfile(PKG/"Section.astk",section)
        with studio(section,"--edit") as url:
            page.goto(url);box=page.locator("canvas").bounding_box()
            x=box["x"]+70*box["width"]/256;y=box["y"]+45*box["height"]/112
            page.mouse.move(x,y);page.mouse.down();page.mouse.move(x+20,y-12);page.mouse.up()
            until(lambda:"saved" in page.locator("#status").text_content())
            page.get_by_role("button",name="Relationships",exact=True).click()
            page.locator("svg").get_by_role("button",name="Section/ridge").click()
            until(lambda:page.locator("#package").text_content().startswith("Section/ridge"))
            with page.expect_file_chooser() as chooser: page.get_by_role("button",name="Open file",exact=True).click()
            chooser.value.set_files(PKG/"Inclusion.asterion")
            until(lambda:"proven" in page.locator("#surface").text_content())
        with Package(section) as p: assert p.object("ridge")["value"]["points"][1]!=[70,45]
        browser.close()
        assert not errors,errors
        print(json.dumps({"browser":"Chromium","documentTable":True,"audioSeconds":duration,"changedCanvasDuringPlayback":True,
                          "editReopened":True,"wasmMeshRendered":True,"strategyChangedCanvas":True,"rigPlayback":True,"simulationPlayback":True,"openedFile":True,"inverseEditReopened":True,"relationshipNavigation":True,"mediaClockDriftMs":round(1000*delta),"browserErrors":errors}))
if __name__=="__main__":run(Path(sys.argv[1]) if len(sys.argv)>1 else Path("evidence"))
