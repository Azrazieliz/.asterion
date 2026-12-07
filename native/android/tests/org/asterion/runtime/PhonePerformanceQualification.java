package org.asterion.runtime;

import android.app.ActivityManager;
import android.content.Context;
import android.graphics.Bitmap;
import android.graphics.BitmapFactory;
import android.net.Uri;
import android.os.Debug;
import android.os.PowerManager;
import android.os.SystemClock;
import org.json.JSONArray;
import org.json.JSONObject;
import java.io.*;
import java.security.MessageDigest;
import java.util.List;

/** Future device qualification, authored but never executed in the code-only
 * phase. Runs real authorized native requests, original-source streaming and
 * actual Android decode. It writes observations, not acceptance assertions.
 * Numerical qualification signatures belong to an independent host evaluator.
 */
public final class PhonePerformanceQualification {
    public static final class Original {
        public final String assetId,revision,sha256,mime;public final Uri original;
        public final long maximumBytes,maximumPixels;
        public Original(String assetId,String revision,String sha256,String mime,Uri original,long maximumBytes,long maximumPixels){
            this.assetId=assetId;this.revision=revision;this.sha256=sha256;this.mime=mime;this.original=original;this.maximumBytes=maximumBytes;this.maximumPixels=maximumPixels;
        }
    }
    public static final class Case {
        public final String identity,phase;public final JSONObject request;public final long units;
        /** phase is forward, backward, update, acquisition, or complete-pipeline. */
        public Case(String identity,String phase,JSONObject request,long units){this.identity=identity;this.phase=phase;this.request=request;this.units=units;}
    }
    /** A separately governed probe derives quality/invariants from actual output
     * bytes/state. Returning a descriptive "passed" field is not a signature. */
    public interface IndependentProbe {
        JSONObject inspect(Case operation,JSONObject actualResult)throws Exception;
    }
    private static void write(Writer output,JSONObject row)throws Exception{output.write(row.toString());output.write('\n');output.flush();}
    private static JSONObject state(Context context)throws Exception{
        ActivityManager.MemoryInfo memory=new ActivityManager.MemoryInfo();((ActivityManager)context.getSystemService(Context.ACTIVITY_SERVICE)).getMemoryInfo(memory);
        JSONObject state=new JSONObject().put("elapsedRealtimeNanoseconds",SystemClock.elapsedRealtimeNanos()).put("availableBytes",memory.availMem)
            .put("totalBytes",memory.totalMem).put("lowMemory",memory.lowMemory).put("nativeHeapAllocatedBytes",Debug.getNativeHeapAllocatedSize())
            .put("processPssKilobytes",Debug.getPss());
        if(android.os.Build.VERSION.SDK_INT>=29){PowerManager power=(PowerManager)context.getSystemService(Context.POWER_SERVICE);state.put("thermalStatus",power.getCurrentThermalStatus());
            if(android.os.Build.VERSION.SDK_INT>=30){float headroom=power.getThermalHeadroom(0);state.put("thermalHeadroom",Float.isFinite(headroom)?headroom:JSONObject.NULL);}}
        return state;
    }
    private static JSONObject source(Context context,Original original)throws Exception{
        if(original.original==null||!"content".equals(original.original.getScheme())||original.maximumBytes<=0||original.maximumBytes>Integer.MAX_VALUE||original.maximumPixels<=0)
            throw new IOException("E_PERMISSION: bounded actual granted Nexus original required");
        MessageDigest digest=MessageDigest.getInstance("SHA-256");long start=SystemClock.elapsedRealtimeNanos();byte[] raw;
        try(InputStream input=context.getContentResolver().openInputStream(original.original);ByteArrayOutputStream bytes=new ByteArrayOutputStream()){
            if(input==null)throw new IOException("E_UNAVAILABLE: actual original stream");byte[] block=new byte[65536];int count;long total=0;
            while((count=input.read(block))!=-1){if(Thread.currentThread().isInterrupted())throw new InterruptedIOException("E_CANCELLED: source qualification");if(count==0)continue;
                if(total>original.maximumBytes-count)throw new IOException("E_RESOURCE_EXHAUSTED: original probe byte grant");digest.update(block,0,count);bytes.write(block,0,count);total+=count;}raw=bytes.toByteArray();}
        long stream=SystemClock.elapsedRealtimeNanos()-start;StringBuilder hash=new StringBuilder();for(byte value:digest.digest())hash.append(String.format(java.util.Locale.ROOT,"%02x",value&255));
        if(!hash.toString().equals(original.sha256))throw new IOException("E_INTEGRITY: original changed during qualification");
        JSONObject result=new JSONObject().put("kind","original-stream").put("assetId",original.assetId).put("revision",original.revision).put("sha256",hash.toString())
            .put("originalBytes",raw.length).put("streamNanoseconds",stream).put("mediaDuplicatedPersistently",false);
        if(original.mime.startsWith("image/")){
            BitmapFactory.Options bounds=new BitmapFactory.Options();bounds.inJustDecodeBounds=true;BitmapFactory.decodeByteArray(raw,0,raw.length,bounds);
            if(bounds.outWidth<=0||bounds.outHeight<=0||(long)bounds.outWidth*bounds.outHeight>original.maximumPixels)throw new IOException("E_RESOURCE_EXHAUSTED: decoded source image extent");
            BitmapFactory.Options options=new BitmapFactory.Options();options.inScaled=false;options.inPreferredConfig=Bitmap.Config.ARGB_8888;
            start=SystemClock.elapsedRealtimeNanos();Bitmap bitmap=BitmapFactory.decodeByteArray(raw,0,raw.length,options);long decode=SystemClock.elapsedRealtimeNanos()-start;
            if(bitmap==null)throw new IOException("E_MEDIA: actual source decode failed");try{result.put("androidDecodeNanoseconds",decode).put("decodedWidth",bitmap.getWidth()).put("decodedHeight",bitmap.getHeight()).put("decodedAllocationBytes",bitmap.getAllocationByteCount());}finally{bitmap.recycle();}
        }else result.put("androidDecodeNanoseconds",JSONObject.NULL).put("decodeScope","use the native media acquisition case for this format");
        return result;
    }
    /** The caller grants the duration, invocation count and output file. The
     * run never estimates training duration from an inference result. Original
     * probes and all complete-pipeline cases are repeated across the sustained
     * interval, exposing thermal, storage and decoding costs in the same run. */
    public static JSONObject run(Context context,NativePackage file,List<Original> originals,List<Case> cases,
            IndependentProbe verifier,long minimumDurationMilliseconds,long maximumInvocations,File observations)throws Exception{
        if(cases.isEmpty()||maximumInvocations<=0||minimumDurationMilliseconds<=0||verifier==null)
            throw new IOException("E_PERMISSION: explicit independent bounded qualification plan required");
        NativeAcceleration.initialize(context);long started=SystemClock.elapsedRealtimeNanos(),calls=0,samples=0;boolean durationReached=false;
        try(FileOutputStream stream=new FileOutputStream(observations);Writer output=new BufferedWriter(new OutputStreamWriter(stream,java.nio.charset.StandardCharsets.UTF_8))){
            write(output,new JSONObject().put("schema","asterion.phone-qualification-observations/1").put("device",android.os.Build.MANUFACTURER+" "+android.os.Build.MODEL)
                .put("sdk",android.os.Build.VERSION.SDK_INT).put("fingerprint",android.os.Build.FINGERPRINT).put("initialState",state(context)).put("acceptanceEstablished",false));
            while(calls<maximumInvocations){
                for(Original original:originals){write(output,source(context,original).put("state",state(context)));samples++;}
                for(Case operation:cases){if(calls>=maximumInvocations)break;if(Thread.currentThread().isInterrupted()){file.cancel();throw new InterruptedIOException("E_CANCELLED: actual sustained qualification");}
                    if(!operation.phase.matches("forward|backward|update|acquisition|complete-pipeline")||operation.units<=0)throw new IOException("E_TYPE: actual measured operation phase/units");
                    long begin=SystemClock.elapsedRealtimeNanos();JSONObject before=state(context);JSONObject result=new JSONObject(file.request(operation.request.toString()));long elapsed=SystemClock.elapsedRealtimeNanos()-begin;
                    JSONObject quality=verifier.inspect(operation,result);JSONArray dispatch=new JSONArray();collectDispatch(result,dispatch);
                    write(output,new JSONObject().put("kind","native-operation").put("identity",operation.identity).put("phase",operation.phase).put("ordinal",calls)
                        .put("units",operation.units).put("wallNanoseconds",elapsed).put("unitsPerSecond",operation.units*1e9/Math.max(1,elapsed)).put("before",before).put("after",state(context))
                        .put("actualDispatch",dispatch).put("qualityAndExactInvariants",quality).put("observedLoss",find(result,"loss")).put("observedAcquisitionStep",find(result,"step"))
                        .put("sourceRevision",find(result,"sourceRevision")).put("sampleEfficiencyEstablished",false));calls++;
                }
                durationReached=(SystemClock.elapsedRealtimeNanos()-started)/1000000>=minimumDurationMilliseconds;if(durationReached)break;
            }
            file.retainCompiledMechanisms();JSONObject summary=new JSONObject().put("kind","summary").put("actualInvocations",calls).put("sourceWindows",samples)
                .put("durationNanoseconds",SystemClock.elapsedRealtimeNanos()-started).put("sustainedDurationReached",durationReached).put("complete",durationReached)
                .put("acceptanceEstablished",false).put("trainingDurationExtrapolated",false);write(output,summary);stream.getFD().sync();return summary;
        }
    }
    private static void collectDispatch(Object value,JSONArray result)throws Exception{
        if(value instanceof JSONObject){JSONObject object=(JSONObject)value;if("asterion.actual-dispatch-receipt/1".equals(object.optString("schema")))result.put(object);
            java.util.Iterator<String>keys=object.keys();while(keys.hasNext())collectDispatch(object.get(keys.next()),result);}
        else if(value instanceof JSONArray){JSONArray array=(JSONArray)value;for(int i=0;i<array.length();i++)collectDispatch(array.get(i),result);}
    }
    private static Object find(Object value,String key)throws Exception{
        if(value instanceof JSONObject){JSONObject object=(JSONObject)value;if(object.has(key))return object.get(key);java.util.Iterator<String>keys=object.keys();while(keys.hasNext()){Object found=find(object.get(keys.next()),key);if(found!=JSONObject.NULL)return found;}}
        else if(value instanceof JSONArray){JSONArray array=(JSONArray)value;for(int i=0;i<array.length();i++){Object found=find(array.get(i),key);if(found!=JSONObject.NULL)return found;}}
        return JSONObject.NULL;
    }
}
