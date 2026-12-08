package org.asterion.runtime;

import android.test.AndroidTestCase;
import java.io.File;
import java.io.FileOutputStream;
import java.io.IOException;
import java.util.zip.ZipEntry;
import java.util.zip.ZipFile;
import java.util.zip.ZipOutputStream;

/** Future synthetic Android fixtures for original archive descriptor identity. */
public final class FusionArchiveMigrationTest extends AndroidTestCase {
    public void testPinnedZipReadsTheVerifiedDescriptorAndRejectsChangedExtent()throws Exception{
        File file=File.createTempFile("future-fusion-archive-", ".zip", getContext().getCacheDir());
        try{
            try(ZipOutputStream writer=new ZipOutputStream(new FileOutputStream(file))){
                writer.putNextEntry(new ZipEntry("original.json"));
                writer.write(new byte[]{'{','}'});
                writer.closeEntry();
            }
            try(FusionArchiveMigration.ArchivePin original=new FusionArchiveMigration.ArchivePin(file,65536)){
                String digest=original.digest(null);
                assertEquals(64,digest.length());
                try(ZipFile index=original.index()){
                    assertEquals(2,index.getEntry("original.json").getSize());
                }
                try(FileOutputStream changed=new FileOutputStream(file,true)){changed.write(0);}
                try{original.index().close();fail("Changed archive extent was accepted");}
                catch(IOException expected){assertTrue(expected.getMessage().startsWith("E_STALE:"));}
            }
        }finally{file.delete();}
    }
    public void testCentralDirectoryScratchIsSeparateFromZipExtent()throws Exception{
        File file=File.createTempFile("future-fusion-index-", ".zip", getContext().getCacheDir());
        try{
            String name=new String(new char[700]).replace((char)0,'x');
            try(ZipOutputStream writer=new ZipOutputStream(new FileOutputStream(file))){
                for(int i=0;i<70;i++){
                    writer.putNextEntry(new ZipEntry(i+"-"+name+".json"));
                    writer.write(new byte[]{'{','}'});writer.closeEntry();
                }
            }
            try(FusionArchiveMigration.ArchivePin original=new FusionArchiveMigration.ArchivePin(file,1<<20)){
                try{original.index(128*1024,null).close();fail("Index was built despite insufficient scratch");}
                catch(IOException expected){assertTrue(expected.getMessage().contains("working set"));}
                try(ZipFile admitted=original.index(2*1024*1024,null)){assertEquals(70,admitted.size());}
            }
        }finally{file.delete();}
    }
}
