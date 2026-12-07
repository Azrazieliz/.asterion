package org.asterion.runtime;

import java.io.Closeable;
import java.io.File;
import java.io.IOException;
import java.util.concurrent.atomic.AtomicLong;

/** Thread-safe owning handle. A document opens with inspection privileges by default. */
public final class NativePackage implements Closeable {
    static { System.loadLibrary("asterion_store"); }
    private final AtomicLong handle;
    public NativePackage(File file) throws IOException { this(file, "{}"); }
    public NativePackage(File file, String hostOptionsJson) throws IOException {
        this(file.getCanonicalPath(),hostOptionsJson);
    }
    /** Creates a blank v2 package at a host-authorized, nonexistent local path. */
    public static NativePackage create(File file, String id) throws IOException {
        return create(file,id,"intelligence");
    }
    public static NativePackage create(File file, String id, String profile) throws IOException {
        if (id==null || !id.matches("[A-Za-z][A-Za-z0-9._-]{0,127}") ||
            profile==null || !profile.matches("intelligence|knowledge|asset|model"))
            throw new IOException("E_SCHEMA: profile or identity");
        return new NativePackage(file,"{\"edit\":true,\"create\":{\"id\":\""+id+
            "\",\"profile\":\""+profile+"\"}}");
    }
    private NativePackage(String path,String options) throws IOException {
        handle=new AtomicLong(open0(path,options));
    }
    static NativePackage openDescriptor(int fd) throws IOException {
        return openDescriptor(fd,false);
    }
    static NativePackage openDescriptor(int fd,boolean wasm) throws IOException {
        return new NativePackage("/proc/self/fd/"+fd,wasm?"{\"wasm\":true}":"{}");
    }
    public String request(String json) throws IOException { return request0(handle.get(), json); }
    /** Worker-thread only. The caller must expose this as its approved asset.import capability.
     * A live Nexus grant is held until native construction returns; no library copy,
     * remote compute service, or credential transfer is involved. */
    public String requestNexusOriginal(android.content.Context context, String constructionJson,
            String expectedNexusPackage, String trustedNexusSigner, String expectedImportCapability,
            String nexusActionPayload, String evidenceObject) throws IOException {
        return NexusOriginalImport.construct(this,context,constructionJson,expectedNexusPackage,
                trustedNexusSigner,expectedImportCapability,nexusActionPayload,evidenceObject);
    }
    public int[] frame(int width, int height) throws IOException { return frame0(handle.get(), width, height); }
    public byte[] range(String resource, long start, long end) throws IOException {
        return range0(handle.get(), resource, start, end);
    }
    public void cancel() { cancel0(handle.get()); }
    @Override public void close() { close0(handle.getAndSet(0)); }
    private static native long open0(String path, String options) throws IOException;
    private static native String request0(long handle, String request) throws IOException;
    private static native int[] frame0(long handle, int width, int height) throws IOException;
    private static native byte[] range0(long handle, String name, long start, long end) throws IOException;
    private static native void cancel0(long handle);
    private static native void close0(long handle);
}
