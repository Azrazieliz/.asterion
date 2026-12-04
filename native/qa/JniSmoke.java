import java.io.File;
import java.io.IOException;
import org.asterion.runtime.NativePackage;

public final class JniSmoke {
    public static void main(String[] args) throws Exception {
        NativePackage p=new NativePackage(new File(args[0]));
        try {
            if (!p.request("{\"method\":\"inspect\"}").contains("\"Acoustics\"")) throw new AssertionError("manifest");
            p.request("{\"method\":\"embedded\",\"id\":\"Echo\"}");
            String result=p.request("{\"method\":\"run\",\"entry\":\"Echo/sampleTime\",\"inputs\":{\"seconds\":2}}");
            if (!result.contains("\"result\":16000")) throw new AssertionError(result);
            if (!"RIFF".equals(new String(p.range("sound",0,4),"US-ASCII"))) throw new AssertionError("range");
            if (p.frame(400,240).length!=96000) throw new AssertionError("frame");
            System.out.println(result);
        } finally { p.close(); }
        try { p.request("{\"method\":\"inspect\"}"); throw new AssertionError("closed handle"); }
        catch (IOException expected) { if(!expected.getMessage().contains("E_HANDLE")) throw expected; }
    }
}
