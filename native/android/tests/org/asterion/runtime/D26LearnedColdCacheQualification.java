package org.asterion.runtime;

import android.app.Application;
import android.content.Context;
import android.content.ContextWrapper;
import java.io.DataInputStream;
import java.io.File;
import java.io.FileInputStream;
import java.io.IOException;
import java.nio.file.Files;
import java.nio.file.Path;
import java.security.MessageDigest;
import java.util.Iterator;
import java.util.Locale;
import java.util.concurrent.FutureTask;
import java.util.concurrent.TimeUnit;
import java.util.concurrent.TimeoutException;
import java.util.concurrent.atomic.AtomicReference;
import org.json.JSONArray;
import org.json.JSONObject;

/** Future independently authorized D26 ordinary E03/E04 cache test.
 * No acquisition, installer, production cache, or package mutation. */
public final class D26LearnedColdCacheQualification {
    private static final String[] CACHE_BACKENDS={"vulkan","qnn-htp"};
    private D26LearnedColdCacheQualification(){}
    private static final class LiveWorker extends IOException {
        LiveWorker(){super("E_RESOURCE_EXHAUSTED: private D26 worker did not stop; terminate its dedicated process");}
    }

    private static void require(boolean value,String detail)throws IOException{
        if(!value)throw new IOException("E_EVIDENCE: D26 "+detail);
    }
    private static String hex(byte[] bytes){
        StringBuilder out=new StringBuilder();
        for(byte v:bytes)out.append(String.format(Locale.ROOT,"%02x",v&255));
        return out.toString();
    }
    private static JSONObject actualCache(File file,long maximum)throws Exception{
        long length=file.length();
        require(file.isFile()&&length>32&&length<=maximum+32,"actual private compiled cache extent");
        MessageDigest digest=MessageDigest.getInstance("SHA-256");
        byte[] declared=new byte[32],block=new byte[65536];
        long reads=0;
        try(DataInputStream source=new DataInputStream(new FileInputStream(file))){
            source.readFully(declared);
            for(int n;(n=source.read(block))!=-1;){
                reads+=n;
                require(reads<=maximum,"private cache changed extent mid-read");
                digest.update(block,0,n);
            }
        }
        byte[] actual=digest.digest();
        require(reads==length-32&&MessageDigest.isEqual(actual,declared),"real newly generated compiler cache digest");
        return new JSONObject().put("sha256",hex(actual)).put("bytes",reads);
    }
    private static void checkPin(JSONObject receipt,JSONObject owner)throws Exception{
        JSONObject report=receipt.getJSONObject("report");
        for(String k:new String[]{"namespace","revision","signedManifestChunk","profile"})
            require(owner.getString(k).equals(report.getString(k)),"source pin "+k);
        require("authorized-for-observation".equals(report.getString("authority"))
            &&owner.getString("closureDigest").equals(receipt.getJSONObject("closure").getString("closureDigest")),
            "full source program/weight closure changed");
    }
    private static JSONObject conventional(JSONObject result,String profile,long limit)throws Exception{
        JSONArray artifacts=result.getJSONObject("result").getJSONArray("artifacts");
        require(artifacts.length()>=1&&artifacts.length()<=16,"whole native ordinary production artifact population");
        String mime="E03".equals(profile)?"model/gltf-binary":"image/apng";
        JSONObject selected=null;
        for(int i=0;i<artifacts.length();i++){
            JSONObject item=artifacts.getJSONObject(i);
            if(mime.equals(item.optString("mime"))){
                require(selected==null,"unambiguous selected conventional production payload");
                selected=item;
            }
        }
        require(selected!=null,"ordinary actual whole conventional artifact missing");
        JSONArray octets=selected.getJSONObject("bytes").getJSONArray("nativeBytes");
        require(octets.length()>20&&octets.length()<=limit,"ordinary result exceeds native fixture byte extent");
        MessageDigest digest=MessageDigest.getInstance("SHA-256");
        for(int i=0;i<octets.length();i++){
            Object value=octets.get(i);
            require(value instanceof Integer||value instanceof Long,"inline native bytes are exact octets");
            long n=((Number)value).longValue();
            require(n>=0&&n<=255,"inline native octet escaped its admitted extent");
            digest.update((byte)n);
        }
        String actual=hex(digest.digest());
        require(actual.equals(selected.getString("sha256")),"ordinary conventional output bytes do not match actual native identity");
        return new JSONObject().put("mediaType",mime).put("sha256",actual).put("bytes",octets.length());
    }
    private static long[] collectBackend(Object value,String backend,int depth)throws Exception{
        if(depth>128)throw new IOException("E_RESOURCE_EXHAUSTED: D26 dispatch receipt tree depth");
        long[] out=new long[2];
        if(value instanceof JSONObject){
            JSONObject object=(JSONObject)value;
            if("asterion.actual-dispatch-receipt/1".equals(object.optString("schema"))){
                JSONArray paths=object.getJSONArray("paths");
                for(int i=0;i<paths.length();i++){
                    JSONObject route=paths.getJSONObject(i);
                    JSONObject device=route.optJSONObject("actualDevice");
                    if(device!=null&&backend.equals(device.optString("backend"))&&route.getString("path").endsWith("/0")){
                        out[0]=Math.addExact(out[0],route.getLong("calls"));
                        out[1]=Math.addExact(out[1],route.getLong("cacheHits"));
                    }
                }
            }else{
                Iterator<String>keys=object.keys();
                while(keys.hasNext()){
                    long[] branch=collectBackend(object.get(keys.next()),backend,depth+1);
                    out[0]=Math.addExact(out[0],branch[0]);out[1]=Math.addExact(out[1],branch[1]);
                }
            }
        }else if(value instanceof JSONArray){
            JSONArray array=(JSONArray)value;
            // Never recursively walk a potentially large inline numeric/codec buffer.
            if(array.length()>0&&(array.get(0) instanceof JSONObject||array.get(0) instanceof JSONArray))
                for(int i=0;i<array.length();i++){
                    long[] branch=collectBackend(array.get(i),backend,depth+1);
                    out[0]=Math.addExact(out[0],branch[0]);out[1]=Math.addExact(out[1],branch[1]);
                }
        }
        return out;
    }
    private static JSONObject once(File source,JSONObject options,JSONObject owner,JSONObject request,String backend,
            boolean persist,long limit,long milliseconds)throws Exception{
        AtomicReference<NativePackage>live=new AtomicReference<>();
        FutureTask<JSONObject>job=new FutureTask<>(()->{
            try(NativePackage nativeFile=new NativePackage(source,options.toString())){
                live.set(nativeFile);
                JSONObject inspect=new JSONObject().put("method","verifyClosure").put("budget",request.getJSONObject("budget"));
                checkPin(new JSONObject(nativeFile.request(inspect.toString())),owner);
                JSONObject response=new JSONObject(nativeFile.request(request.toString()));
                require(owner.getString("revision").equals(response.getString("revision"))
                        &&owner.getString("namespace").equals(response.getString("namespace"))
                        &&owner.getString("mechanism").equals(response.getString("mechanism")),
                        "ordinary signed production went through a different source");
                JSONObject bytes=conventional(response,owner.getString("profile"),limit);
                long[] dispatch=collectBackend(response.optJSONObject("budget"),backend,0);
                require(dispatch[0]>0,"ordinary production did not run the requested actual phone backend");
                if(persist)nativeFile.retainCompiledMechanisms();
                checkPin(new JSONObject(nativeFile.request(inspect.toString())),owner);
                return new JSONObject().put("actualOutput",bytes).put("actualAcceleratorCalls",dispatch[0])
                    .put("reportedCacheHits",dispatch[1]).put("sourceRevision",response.getString("revision"));
            }finally{live.set(null);}
        });
        Thread worker=new Thread(job,"asterion-d26-private-fresh-worker");
        worker.setDaemon(true);
        worker.start();
        try{return job.get(milliseconds,TimeUnit.MILLISECONDS);}
        catch(TimeoutException error){
            NativePackage active=live.get();
            if(active!=null)active.cancel();
            job.cancel(true);
            throw new IOException("E_RESOURCE_EXHAUSTED: D26 private worker deadline",error);
        }finally{
            worker.join(milliseconds);
            if(worker.isAlive())throw new LiveWorker();
        }
    }

    /** Called only from a separately provisioned standalone instrumentation worker process. */
    public static JSONObject run(Context isolated,File producer,JSONObject plan)throws Exception{
        require("asterion.wp04.d26-phone-cold-cache/1".equals(plan.getString("schema"))
            &&plan.getBoolean("executionAuthorized")&&plan.getBoolean("independentEvaluationAuthorized"),
            "later explicit independent product execution grant");
        String process=Application.getProcessName();
        require(process!=null&&process.equals(isolated.getPackageName()+":asterion_qualification")
                &&process.equals(plan.getString("qualificationProcess")),
                "standalone qualification process only; never a production worker or live app cache");
        JSONObject owner=plan.getJSONObject("source"),request=plan.getJSONObject("request"),
                options=new JSONObject(plan.getJSONObject("openingOptions").toString());
        String profile=owner.getString("profile"),backend=plan.getString("backend");
        require(("E03".equals(profile)||"E04".equals(profile))&&("vulkan".equals(backend)||"qnn-htp".equals(backend)),
                "independently enrolled ordinary 3D/Animation and phone accelerator");
        require("nativeInvoke".equals(request.getString("method"))&&request.getString("operation").equals(owner.getString("operation"))
            &&request.getString("operation").matches("E03".equals(profile)?"produce/[a-zA-Z0-9._-]+":"produce/spatial/[a-zA-Z0-9._-]+")
            &&owner.getString("revision").equals(request.getJSONObject("inputs").getString("revision")),
            "exact original distinct ordinary native request and owner revision");
        JSONObject input=request.getJSONObject("inputs");
        for(String k:new String[]{"nativeScene","nativeDynamics","nativeSurfaceCorrection","nativeSpatialCorrection","nativeDepthReconstruction",
                "nativeCharacterScene","nativeEditableCharacterScene","nativeConstruction","motionSources","nativeInputs"}){
            Object value=input.opt(k);
            require(value==null||value==JSONObject.NULL||value instanceof JSONArray&&((JSONArray)value).length()==0
                    ||value instanceof JSONObject&&((JSONObject)value).length()==0,
                    "cold comparison must actually use the ordinary owned learned graph, not caller-supplied "+k);
        }
        require(options.has("trustedKeys")&&!options.optBoolean("inspectUntrusted")&&!options.optBoolean("edit")&&!options.has("create"),
            "read-only exact granted source package");
        options.put("revision",owner.getString("revision")).put("compute",true);
        long cap=plan.getLong("maximumCompiledCacheBytes"),artifactLimit=plan.getLong("maximumArtifactBytes"),
            wait=plan.getLong("maximumWorkerMilliseconds");
        require(cap>0&&cap<=64L<<20&&artifactLimit>0&&artifactLimit<=64L<<20&&wait>0&&wait<=600000,"finite authorized artifact, cache and worker budgets");
        Path root=Files.createTempDirectory(isolated.getCodeCacheDir().getCanonicalFile().toPath(),"wp04-d26-");
        Context privateCache=new ContextWrapper(isolated){
            @Override public Context getApplicationContext(){return this;}
            @Override public File getCodeCacheDir(){return root.toFile();}
        };
        File cacheRoot=root.resolve("asterion-numerical").toFile();
        boolean cleanup=true;
        try{
            NativeAcceleration.initialize(privateCache);
            File realCache=new File(cacheRoot,backend+".cache");
            require(!realCache.exists(),"new private compiler cache directory already contains cache bytes");
            JSONObject built=once(producer,options,owner,request,backend,true,artifactLimit,wait);
            JSONObject actualFile=actualCache(realCache,cap);
            JSONObject warm=once(producer,options,owner,request,backend,false,artifactLimit,wait);
            require(actualFile.toString().equals(actualCache(realCache,cap).toString()),"warm source's actual cache changed before deletion");
            for(String available:CACHE_BACKENDS){
                File old=new File(cacheRoot,available+".cache");
                if(old.exists())require(old.delete(),"could not remove an actual private compiled cache before cold reopen");
                require(!old.exists(),"compiled cache remains physically available before the cold worker");
            }
            JSONObject cold=once(producer,options,owner,request,backend,false,artifactLimit,wait);
            require(built.getJSONObject("actualOutput").toString().equals(warm.getJSONObject("actualOutput").toString())
                    &&warm.getJSONObject("actualOutput").toString().equals(cold.getJSONObject("actualOutput").toString()),
                    "cold ordinary production changed actual conventional output after deleting compiled acceleration state");
            return new JSONObject().put("schema","asterion.wp04.d26-phone-cold-cache-observation/1").put("actualRemovedCache",actualFile)
                .put("backend",backend).put("signedSource",owner).put("warm",warm).put("cold",cold)
                .put("persistentCacheRequired",false).put("artisticAcceptanceEstablished",false);
        }catch(LiveWorker unfinished){
            // Do not race a native worker with fixture cache cleanup. The
            // standalone qualification host must terminate, preserving its
            // private partial evidence without touching the production cache.
            cleanup=false;
            throw unfinished;
        }finally{
            if(cleanup){
                File[] entries=cacheRoot.listFiles();
                if(entries!=null)for(File entry:entries)Files.deleteIfExists(entry.toPath());
                Files.deleteIfExists(cacheRoot.toPath());
                Files.deleteIfExists(root);
            }
        }
    }
}
