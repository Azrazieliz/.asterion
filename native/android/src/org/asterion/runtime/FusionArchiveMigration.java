package org.asterion.runtime;

import android.os.CancellationSignal;
import android.os.ParcelFileDescriptor;
import java.io.File;
import java.io.FileInputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.security.MessageDigest;
import java.util.ArrayList;
import java.util.Collections;
import java.util.Enumeration;
import java.util.HashSet;
import java.util.Iterator;
import java.util.concurrent.atomic.AtomicReference;
import java.util.zip.ZipEntry;
import java.util.zip.ZipFile;
import org.json.JSONArray;
import org.json.JSONObject;

/** Trusted Android input adapter for the owner's exact local Fusion archive.
 * It admits source bytes only. No schema guessing, canonical mapping,
 * activation, network transfer or replacement of the original archive. */
public final class FusionArchiveMigration {
    private static final int BUFFER=64*1024;
    private FusionArchiveMigration(){}

    private static JSONObject invoke(NativePackage runtime,String operation,String expected,JSONObject source,JSONObject fields)throws IOException{
        try{
            JSONObject request=fields==null?new JSONObject():NexusCorpusClient.copy(fields);
            request.put("method","nativeCanonicalMigrate").put("operation",operation);
            if(expected!=null)request.put("expected",expected);
            if(source!=null)request.put("source",source);
            return new JSONObject(runtime.request(request.toString()));
        }catch(IOException e){throw e;}catch(Exception e){throw new IOException("E_SCHEMA: native K07 migration operation",e);}
    }
    public static JSONObject status(NativePackage runtime)throws IOException{
        return invoke(runtime,"status",null,null,null);
    }
    public static JSONObject begin(NativePackage runtime,String expected,JSONObject source,JSONObject header)throws IOException{
        try{return invoke(runtime,"begin",expected,source,new JSONObject().put("header",header));}
        catch(org.json.JSONException e){throw new IOException("E_SCHEMA: owner-pinned migration header",e);}
    }
    public static JSONObject projectionPage(NativePackage runtime,String expected,JSONObject source,long ordinal,String exactPageJson)throws IOException{
        try{
            NexusCorpusClient.require(ordinal>=0&&exactPageJson!=null,"E_SCHEMA: exact owner projection page");
            return invoke(runtime,"page",expected,source,new JSONObject().put("ordinal",ordinal).put("pageJson",exactPageJson)
                .put("sha256",NexusCorpusClient.sha256Text(exactPageJson)));
        }catch(IOException e){throw e;}catch(Exception e){throw new IOException("E_SCHEMA: original projection page",e);}
    }
    public static JSONObject verify(NativePackage runtime,String expected,JSONObject source,int pageSize)throws IOException{
        try{return invoke(runtime,"verify",expected,source,new JSONObject().put("pageSize",pageSize));}
        catch(org.json.JSONException e){throw new IOException("E_SCHEMA: bounded verification page",e);}
    }
    public static JSONObject activate(NativePackage runtime,String expected,JSONObject source,String freezeReceipt)throws IOException{
        try{return invoke(runtime,"activate",expected,source,new JSONObject().put("freezeReceipt",freezeReceipt));}
        catch(org.json.JSONException e){throw new IOException("E_SCHEMA: actual legacy writer freeze receipt",e);}
    }
    public static JSONObject abort(NativePackage runtime,String expected,JSONObject source)throws IOException{
        return invoke(runtime,"abort",expected,source,null);
    }
    public static JSONObject rollback(NativePackage runtime,String expected,JSONObject source)throws IOException{
        return invoke(runtime,"rollback",expected,source,null);
    }
    /** Recovery is never implied by opening a file. The native session
     * independently enforces the exact owner grant and signed current head. */
    public static JSONObject recover(NativePackage runtime,String operation,String expected,JSONObject source,String recoveryReceipt,
            String reconciliationReceipt)throws IOException{
        try{
            NexusCorpusClient.require("pause-native".equals(operation)||"resume-native".equals(operation)||"reactivate".equals(operation),
                "E_PERMISSION: typed native recovery operation");
            return invoke(runtime,operation,expected,source,new JSONObject().put("recoveryReceipt",recoveryReceipt)
                .put("reconciliationReceipt",reconciliationReceipt==null?JSONObject.NULL:reconciliationReceipt));
        }catch(IOException e){throw e;}catch(Exception e){throw new IOException("E_SCHEMA: native recovery receipt",e);}
    }

    private static void check(CancellationSignal signal)throws IOException{
        NexusCorpusClient.require(!Thread.currentThread().isInterrupted(),"E_CANCELLED: original Fusion archive");
        if(signal!=null)signal.throwIfCanceled();
    }

    private static String hash(File archive,long maximumBytes,CancellationSignal signal)throws Exception{
        long extent=archive.length(),read=0;
        NexusCorpusClient.require(archive.isFile()&&extent>0&&extent<=maximumBytes,"E_RESOURCE: authorized archive byte extent");
        MessageDigest sha=MessageDigest.getInstance("SHA-256");
        try(InputStream input=new FileInputStream(archive)){
            byte[] block=new byte[BUFFER];int n;
            while((n=input.read(block))!=-1){
                check(signal);
                NexusCorpusClient.require(n>0&&read<=extent-n,"E_STALE: Fusion archive extent changed during verification");
                read+=n;sha.update(block,0,n);
            }
        }
        NexusCorpusClient.require(read==extent,"E_STALE: truncated Fusion archive");
        StringBuilder out=new StringBuilder(64);
        for(byte b:sha.digest())out.append(Character.forDigit((b>>>4)&15,16)).append(Character.forDigit(b&15,16));
        return out.toString();
    }

    private static boolean admittedName(String name){
        if(name.isEmpty()||name.length()>1024||name.indexOf('\\')>=0||name.indexOf('\0')>=0)return false;
        for(String part:name.split("/",-1))if(part.isEmpty()||".".equals(part)||"..".equals(part))return false;
        return true;
    }

    /** Retain a bounded slice of the exact archive's declared raw members.
     * Exact layout/projection and later corrections remain separate signed
     * inputs. A failure changes neither active canonical authority nor the
     * historic signed archive. Retry the same member after reading status. */
    public static JSONObject retainMembers(NativePackage runtime,File authorizedArchive,JSONObject source,JSONObject exactMembers,
            String expectedRevision,String after,int maximumMembers,long maximumArchiveBytes,CancellationSignal signal)throws IOException{
        try{
            check(signal);
            NexusCorpusClient.require(runtime!=null&&authorizedArchive!=null&&source!=null&&exactMembers!=null&&exactMembers.length()>0&&
                exactMembers.length()<=100000&&maximumMembers>0&&maximumMembers<=16&&maximumArchiveBytes>0,
                "E_RESOURCE: bounded Fusion archive activation");
            String expected=source.getString("archiveSha256");NexusCorpusClient.digest(expected);
            long extent=authorizedArchive.length(),modified=authorizedArchive.lastModified();
            NexusCorpusClient.require(expected.equals(hash(authorizedArchive,maximumArchiveBytes,signal)),
                "E_INTEGRITY: original archive differs from the owner's pinned SHA-256");
            ArrayList<String> order=new ArrayList<>();
            for(Iterator<String> keys=exactMembers.keys();keys.hasNext();){
                String name=keys.next();NexusCorpusClient.require(admittedName(name),"E_SCHEMA: relative original archive member");
                if("original-zip".equals(exactMembers.getJSONObject(name).optString("container","original-zip")))order.add(name);
            }
            NexusCorpusClient.require(!order.isEmpty(),"E_INCOMPLETE: original ZIP member inventory");
            Collections.sort(order);int index=after==null?0:Collections.binarySearch(order,after)+1;
            NexusCorpusClient.require(after==null||index>0,"E_SCOPE: archive continuation is not in this exact index");
            String head=expectedRevision;JSONArray receipts=new JSONArray();
            try(ZipFile zip=new ZipFile(authorizedArchive)){
                HashSet<String> seen=new HashSet<>();Enumeration<? extends ZipEntry> entries=zip.entries();
                int scanned=0;
                while(entries.hasMoreElements()){
                    check(signal);
                    NexusCorpusClient.require(++scanned<=100000,"E_RESOURCE: archive entry inventory");
                    ZipEntry entry=entries.nextElement();if(entry.isDirectory())continue;
                    String name=entry.getName();
                    NexusCorpusClient.require(admittedName(name)&&seen.add(name),"E_INTEGRITY: ambiguous archive member name");
                    // Non-JSON archive attachments are retained in the exact
                    // original archive. They are not fabricated as taxonomy.
                    if(name.toLowerCase(java.util.Locale.ROOT).endsWith(".json"))
                        NexusCorpusClient.require(exactMembers.has(name)&&"original-zip".equals(exactMembers.getJSONObject(name).optString("container","original-zip")),
                            "E_INCOMPLETE: original JSON member not in the owner-pinned ZIP inventory");
                }
                NexusCorpusClient.require(seen.containsAll(order)&&extent==authorizedArchive.length()&&modified==authorizedArchive.lastModified(),
                    "E_STALE: pinned archive member inventory or file changed");
                for(int n=0;index<order.size()&&n<maximumMembers;n++,index++){
                    check(signal);
                    String name=order.get(index);ZipEntry entry=zip.getEntry(name);long bytes=exactMembers.getJSONObject(name).getLong("bytes");
                    // Native retain-member meters the exact expanded extent,
                    // chunk storage, parsing and per-record working set.
                    NexusCorpusClient.require(entry!=null&&bytes>0&&entry.getSize()==bytes,
                        "E_INTEGRITY: original JSON member differs from the exact declared extent");
                    JSONObject result=streamMember(runtime,zip,entry,source,head,bytes,signal);
                    head=result.getString("revision");receipts.put(result);
                    if("reopen-required".equals(result.optString("sessionState"))){index++;break;}
                }
            }
            return new JSONObject().put("revision",head).put("receipts",receipts).put("complete",index==order.size())
                .put("after",index==0?JSONObject.NULL:order.get(index-1)).put("authorityActivated",false);
        }catch(IOException e){throw e;}catch(Exception e){throw new IOException("E_PENDING: exact original archive stage remains resumable",e);}
    }

    /** Separate owner-authorized correction or retained legacy evidence file.
     * Its exact SHA-256 and length are pinned by the same signed native
     * manifest; it is not misrepresented as a member of the original ZIP. */
    public static JSONObject retainCorrection(NativePackage runtime,File authorizedJson,JSONObject source,JSONObject exactMembers,
            String member,String expectedRevision,CancellationSignal signal)throws IOException{
        try{
            check(signal);NexusCorpusClient.require(runtime!=null&&authorizedJson!=null&&admittedName(member),"E_PERMISSION: exact authorized correction file");
            JSONObject pin=exactMembers.getJSONObject(member);
            NexusCorpusClient.require("correction-file".equals(pin.getString("container"))&&!"original".equals(pin.getString("role"))&&
                authorizedJson.isFile()&&authorizedJson.length()==pin.getLong("bytes"),"E_INTEGRITY: correction file differs from its pinned source");
            try(ParcelFileDescriptor fd=ParcelFileDescriptor.open(authorizedJson,ParcelFileDescriptor.MODE_READ_ONLY)){
                if(signal!=null)signal.setOnCancelListener(runtime::cancel);
                try{
                    check(signal);
                    return new JSONObject(runtime.request(new JSONObject().put("method","nativeCanonicalMigrate").put("operation","retain-member")
                        .put("expected",expectedRevision).put("source",source).put("member",member).put("memberFd",fd.getFd()).toString()));
                }finally{if(signal!=null)signal.setOnCancelListener(null);}
            }
        }catch(IOException e){throw e;}catch(Exception e){throw new IOException("E_PENDING: exact correction evidence retention",e);}
    }

    private static JSONObject streamMember(NativePackage runtime,ZipFile archive,ZipEntry entry,JSONObject source,String expected,
            long extent,CancellationSignal signal)throws Exception{
        ParcelFileDescriptor[] ends=ParcelFileDescriptor.createReliablePipe();
        AtomicReference<Exception> producerFailure=new AtomicReference<>();
        Thread producer=new Thread(()->{
            try(InputStream input=archive.getInputStream(entry)){
                OutputStream output=new ParcelFileDescriptor.AutoCloseOutputStream(ends[1]);
                byte[] block=new byte[BUFFER];long total=0;int size;
                while((size=input.read(block))!=-1){
                    check(signal);NexusCorpusClient.require(size>0&&total<=extent-size,"E_INTEGRITY: source member changed its admitted extent");
                    output.write(block,0,size);total+=size;
                }
                NexusCorpusClient.require(total==extent,"E_INTEGRITY: truncated source member");output.close();
            }catch(Exception failure){
                producerFailure.set(failure);
                try{ends[1].closeWithError("Original Fusion archive member read failed");}catch(IOException ignored){}
            }
        },"asterion-fusion-json");
        try(ParcelFileDescriptor read=ends[0]){
            check(signal);producer.start();
            if(signal!=null)signal.setOnCancelListener(runtime::cancel);
            JSONObject query=new JSONObject().put("method","nativeCanonicalMigrate").put("operation","retain-member")
                .put("expected",expected).put("source",source).put("member",entry.getName()).put("memberFd",read.getFd());
            JSONObject result=new JSONObject(runtime.request(query.toString()));
            Exception failure=producerFailure.get();if(failure!=null)throw failure;
            return result;
        }finally{
            if(signal!=null)signal.setOnCancelListener(null);
            if(producer.isAlive())producer.interrupt();
            try{ends[1].close();}catch(IOException ignored){}
            producer.join(1000);
        }
    }
}
