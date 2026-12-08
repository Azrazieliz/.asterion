package org.asterion.runtime;

import android.content.Context;
import java.io.*;
import java.nio.channels.FileChannel;
import java.nio.channels.FileLock;
import java.nio.file.DirectoryStream;
import java.nio.file.Path;
import java.nio.file.StandardOpenOption;
import java.nio.file.Files;
import java.nio.file.StandardCopyOption;
import java.security.MessageDigest;

/** Host configuration for the generic phone runtime, with disposable compiled
 * caches scoped to the current native worker. Asterion files cannot supply a
 * library directory or replace the trusted driver. Thermal polling also runs
 * through the NDK for programmatic users without an Activity. */
public final class NativeAcceleration {
    static { System.loadLibrary("asterion_store"); }
    private static volatile File cacheDirectory;
    private static final long MAXIMUM_CACHE_BYTES=64L<<20;
    private static final long MAXIMUM_CACHE_TRANSFER_BYTES=192L<<20;
    private static final long MAXIMUM_CACHE_STORAGE_BYTES=192L<<20;
    private static final Object CACHE_TRANSFER=new Object();
    private static final ThreadLocal<Boolean> entered=new ThreadLocal<>();
    private NativeAcceleration() {}
    public static synchronized void initialize(Context context) throws IOException {
        Context app=context.getApplicationContext();
        File libraries=new File(app.getApplicationInfo().nativeLibraryDir).getCanonicalFile();
        if(!libraries.isDirectory())throw new IOException("E_UNAVAILABLE: actual packaged native libraries");
        initialize0(libraries.getPath());
        File cache=new File(app.getCodeCacheDir(),"asterion-numerical");
        if(!cache.isDirectory()&&!cache.mkdirs())throw new IOException("E_UNAVAILABLE: private compiled cache directory");
        cacheDirectory=cache.getCanonicalFile();
    }
    /** Call on the same worker that will perform numerical work. A damaged or
     * incompatible disposable cache is deleted and compilation remains local. */
    static void enterWorker() {
        File root=cacheDirectory;if(root==null||Boolean.TRUE.equals(entered.get()))return;
        entered.set(true);
        synchronized(CACHE_TRANSFER){
        for(String backend:new String[]{"vulkan","qnn-htp"}){
            File file=new File(root,backend+".cache");if(!file.isFile())continue;
            try {
                long length=file.length();if(length<32||length>MAXIMUM_CACHE_BYTES+32)throw new DamagedCache("E_CACHE: bounded cache length");
                long transfer=(MAXIMUM_CACHE_TRANSFER_BYTES-(64L<<10))/3;
                if(length-32>transfer)continue; // Optional cache outside this workspace is not damaged.
                cacheTransfer0(transferWorkspace(length-32),()->{
                    byte[] expected=new byte[32],body=new byte[(int)length-32];
                    try(DataInputStream input=new DataInputStream(new FileInputStream(file))){
                        input.readFully(expected);input.readFully(body);
                        if(input.read()!=-1)throw new DamagedCache("E_CACHE: changed cache length");
                    }catch(EOFException incomplete){throw new DamagedCache("E_CACHE: incomplete compiled cache");}
                    if(!MessageDigest.isEqual(expected,sha256(body)))throw new DamagedCache("E_CACHE: compiled bytes changed");
                    import0(backend,body,MAXIMUM_CACHE_TRANSFER_BYTES);
                });
            }catch(DamagedCache damaged){if(!file.delete())file.deleteOnExit();}
            catch(IOException unavailable){/* Admission or I/O failure does not invalidate these bytes. */}
        }
        }
    }
    private static long remainingCacheStorage(File root)throws IOException{
        long existing=0;int files=0;
        try(DirectoryStream<Path> entries=Files.newDirectoryStream(root.toPath())){
            for(Path path:entries){
                if(++files>4096)return 0; // Refuse optional caching if its retained inventory cannot be bounded.
                long length=Files.size(path);
                if(length<0||length>MAXIMUM_CACHE_STORAGE_BYTES-existing)return 0;
                existing+=length; // Includes a prior interrupted .pending file.
            }
        }
        return MAXIMUM_CACHE_STORAGE_BYTES-existing;
    }
    /** Worker-thread only. Writes a complete temporary and atomically renames;
     * caches contain no canonical parameters and never prove competence. */
    static void saveWorkerCaches() {
        File root=cacheDirectory;if(root==null)return;
        synchronized(CACHE_TRANSFER){
        try(FileChannel journal=FileChannel.open(new File(root,".cache-write.lock").toPath(),
                StandardOpenOption.CREATE,StandardOpenOption.WRITE);FileLock writer=journal.tryLock()){
        if(writer==null)return;
        for(String backend:new String[]{"vulkan","qnn-htp"}){
            try {
                long maximum=Math.min((MAXIMUM_CACHE_TRANSFER_BYTES-(64L<<10))/3,remainingCacheStorage(root)-32);
                if(maximum<=0)continue;
                cacheTransfer0(transferWorkspace(maximum),()->{
                    File temporary=null;
                    try{
                        byte[] body=export0(backend,maximum,MAXIMUM_CACHE_TRANSFER_BYTES);if(body==null)return;
                        temporary=File.createTempFile(backend+"-",".pending",root);
                        try(FileOutputStream output=new FileOutputStream(temporary)){output.write(sha256(body));output.write(body);output.getFD().sync();}
                        Files.move(temporary.toPath(),new File(root,backend+".cache").toPath(),StandardCopyOption.ATOMIC_MOVE,StandardCopyOption.REPLACE_EXISTING);
                    }finally{if(temporary!=null&&temporary.exists())temporary.delete();}
                });
            } catch(IOException ignored) { /* Cache creation is not operation acceptance. */ }
        }
        }catch(IOException|java.nio.channels.OverlappingFileLockException ignored){ /* Disposable caching never blocks native operation. */ }
        }
    }
    public static void trimWorker(){trim0();}
    public static void thermalStatus(int status)throws IOException{thermal0(status);}
    /** Independent evaluator use only. The result remains unsigned; native file
     * programs have no access to this host method or to an evaluator's key.
     * The evaluator signs the returned body only after collecting these actual
     * observations itself and checking its independently selected hold-out plan. */
    public static String prepareQualificationCandidate(String signedPlan,String actualObservations,String trustedOpeningOptions,long maximumBytes)throws IOException{
        return assemble0(signedPlan,actualObservations,trustedOpeningOptions,System.currentTimeMillis()/1000L,maximumBytes);
    }
    static long transferWorkspace(long payload){return (64L<<10)+2*payload;}
    private static final class DamagedCache extends IOException{
        DamagedCache(String reason){super(reason);}
    }
    // Called synchronously by the native scope. It may keep Java and Rust
    // copies live; the actual retained backend bytes have their own debit.
    private interface CacheTransfer{void run()throws IOException;}
    private static native void cacheTransfer0(long workspace,CacheTransfer operation)throws IOException;
    private static byte[] sha256(byte[]bytes)throws IOException{try{return MessageDigest.getInstance("SHA-256").digest(bytes);}catch(java.security.NoSuchAlgorithmException error){throw new IOException(error);}}
    private static native void initialize0(String appNativeLibraryDirectory)throws IOException;
    private static native void import0(String backend,byte[]bytes,long workspace)throws IOException;
    private static native byte[] export0(String backend,long maximumBytes,long workspace)throws IOException;
    private static native void thermal0(int status)throws IOException;
    private static native void trim0();
    private static native String assemble0(String plan,String observations,String trustedOpeningOptions,long now,long maximumBytes)throws IOException;
}
