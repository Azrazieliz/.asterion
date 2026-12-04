package org.asterion.runtime;

import android.content.ContentResolver;
import android.content.Context;
import android.net.Uri;
import android.os.ParcelFileDescriptor;
import android.system.Os;
import android.system.OsConstants;
import java.io.*;

/** Opens an explicitly granted document URI. Seekable files use their native descriptor when possible. */
public final class DocumentPackage implements Closeable {
    private final NativePackage file;
    private final ParcelFileDescriptor descriptor;
    private final File staged;
    private DocumentPackage(NativePackage file, ParcelFileDescriptor descriptor, File staged) {
        this.file=file;this.descriptor=descriptor;this.staged=staged;
    }
    public NativePackage runtime() {return file;}
    public boolean usesStagedCopy() {return staged!=null;}
    /** Call on a worker thread. Selecting this URI grants inspection only. */
    public static DocumentPackage open(Context context,Uri selected) throws IOException {
        return open(context,selected,false);
    }
    /** The caller must obtain explicit component-compute authorization before setting wasm. */
    static DocumentPackage open(Context context,Uri selected,boolean wasm) throws IOException {
        ContentResolver resolver=context.getContentResolver();
        ParcelFileDescriptor fd=resolver.openFileDescriptor(selected,"r");
        if(fd==null)throw new FileNotFoundException("Document unavailable");
        try {
            boolean regular=false;
            try {regular=OsConstants.S_ISREG(Os.fstat(fd.getFileDescriptor()).st_mode);}
            catch(android.system.ErrnoException ignored) { /* Provider may expose a pipe. */ }
            if(regular){
                try {return new DocumentPackage(NativePackage.openDescriptor(fd.getFd(),wasm),fd,null);}
                catch(IOException direct){
                    String diagnostic=direct.getMessage();
                    if(diagnostic!=null && (diagnostic.startsWith("E_") || diagnostic.contains("file is not a database")))throw direct;
                }
            }
            File tmp=File.createTempFile("asterion-document-",".pkg",context.getCacheDir());
            boolean opened=false;
            try {
                try(InputStream in=new ParcelFileDescriptor.AutoCloseInputStream(fd);OutputStream out=new FileOutputStream(tmp)){
                    byte[] buf=new byte[65536];int n;
                    while((n=in.read(buf))!=-1) {
                        if(Thread.currentThread().isInterrupted())throw new InterruptedIOException();
                        out.write(buf,0,n);
                    }
                }
                NativePackage file=new NativePackage(tmp,wasm?"{\"wasm\":true}":"{}");opened=true;return new DocumentPackage(file,null,tmp);
            } finally {if(!opened)tmp.delete();}
        } catch(IOException | RuntimeException error){fd.close();throw error;}
    }
    @Override public void close() throws IOException {
        try {file.close();} finally {try {if(descriptor!=null)descriptor.close();}finally {if(staged!=null)staged.delete();}}
    }
}
