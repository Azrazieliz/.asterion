import java.io.IOException;
import java.nio.file.Files;
import java.nio.file.Path;
import java.nio.file.Paths;
import java.security.KeyPair;
import java.security.KeyPairGenerator;
import java.security.Signature;
import java.security.spec.ECGenParameterSpec;
import java.util.Arrays;
import org.asterion.runtime.InitialAcquisition;

/** Offline JNI regression; signing authority is ephemeral and test-only. */
public final class InitialAcquisitionSmoke {
    private static byte[] sign(KeyPair key, byte[] bytes) throws Exception {
        Signature op = Signature.getInstance("SHA256withECDSA");
        op.initSign(key.getPrivate());
        op.update(bytes);
        return op.sign();
    }
    private interface Call { void run() throws Exception; }
    private static void rejects(Call call) throws Exception {
        try {
            call.run();
            throw new AssertionError("Invalid acquisition accepted");
        } catch (IOException expected) {
            if (expected.getMessage() == null) throw expected;
        }
    }

    /** Input is a generated numerical regression case, never owner evidence. */
    public static void main(String[] args) throws Exception {
        KeyPairGenerator generator = KeyPairGenerator.getInstance("EC");
        generator.initialize(new ECGenParameterSpec("secp256r1"));
        KeyPair key = generator.generateKeyPair(), other = generator.generateKeyPair();
        byte[] request = Files.readAllBytes(Paths.get(args[0]));
        byte[] signature = sign(key, request);
        int slices = Integer.parseInt(args[2]);
        if (slices == 0) {
            rejects(() -> InitialAcquisition.advance(request, signature, null, null, key.getPublic()));
            return;
        }
        Path out = Paths.get(args[1]);
        Files.createDirectory(out);
        rejects(() -> InitialAcquisition.advance(request, signature, null, null, other.getPublic()));
        byte[] previous = null;
        byte[] signed = null;
        for (int slice = 0; slice < slices; ++slice) {
            byte[] result = InitialAcquisition.advance(request, signature, previous, signed, key.getPublic());
            byte[] receipt = sign(key, result);
            Path file = out.resolve(slice + ".json");
            Files.write(file, result);
            previous = Files.readAllBytes(file);
            signed = receipt;
            if (slice == 0) {
                byte[] changed = Arrays.copyOf(request, request.length + 1);
                changed[changed.length - 1] = ' ';
                rejects(() -> InitialAcquisition.advance(changed, signature, result, receipt, key.getPublic()));
                rejects(() -> InitialAcquisition.advance(changed, sign(key, changed), result, receipt, key.getPublic()));
                rejects(() -> InitialAcquisition.advance(request, signature, result, null, key.getPublic()));
                rejects(() -> InitialAcquisition.advance(request, signature, result, sign(other, result), key.getPublic()));
                rejects(() -> InitialAcquisition.advance(request, sign(other, request), result, sign(other, result), other.getPublic()));
            }
        }
        final byte[] done = previous, proof = signed;
        rejects(() -> InitialAcquisition.advance(request, signature, done, proof, key.getPublic()));
    }
}
