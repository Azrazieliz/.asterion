import java.io.File;
import java.io.IOException;
import java.nio.charset.StandardCharsets;
import java.util.regex.Matcher;
import java.util.regex.Pattern;
import java.security.PublicKey;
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
    private static File store;
    private static long maximum;

    private static byte[] advance(byte[] request, byte[] signature, byte[] previous,
                                  byte[] priorProof, PublicKey key) throws IOException {
        return store == null ? InitialAcquisition.advance(request, signature, previous, priorProof, key) :
                InitialAcquisition.advanceStored(request, signature, previous, priorProof, key, store, maximum);
    }
    private static void corruptAndReject(Path path, Call verify) throws Exception {
        byte[] raw = Files.readAllBytes(path);
        raw[0] ^= 1;
        Files.write(path, raw);
        try {
            rejects(verify);
        } finally {
            raw[0] ^= 1;
            Files.write(path, raw);
        }
        verify.run();
    }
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
        if (args.length == 5) {
            store = new File(args[3]);
            maximum = Long.parseLong(args[4]);
        }
        if (slices == 0) {
            rejects(() -> advance(request, signature, null, null, key.getPublic()));
            return;
        }
        Path out = Paths.get(args[1]);
        Files.createDirectory(out);
        rejects(() -> advance(request, signature, null, null, other.getPublic()));
        byte[] previous = null;
        byte[] signed = null;
        for (int slice = 0; slice < slices; ++slice) {
            byte[] result = advance(request, signature, previous, signed, key.getPublic());
            byte[] receipt = sign(key, result);
            if (store != null) {
                InitialAcquisition.verifyStored(request, signature, result, receipt, key.getPublic(), store, maximum);
            }
            Path file = out.resolve(slice + ".json");
            Files.write(file, result);
            previous = Files.readAllBytes(file);
            signed = receipt;
            if (slice == 0) {
                byte[] changed = Arrays.copyOf(request, request.length + 1);
                changed[changed.length - 1] = ' ';
                rejects(() -> advance(changed, signature, result, receipt, key.getPublic()));
                rejects(() -> advance(changed, sign(key, changed), result, receipt, key.getPublic()));
                rejects(() -> advance(request, signature, result, null, key.getPublic()));
                rejects(() -> advance(request, signature, result, sign(other, result), key.getPublic()));
                rejects(() -> advance(request, sign(other, request), result, sign(other, result), other.getPublic()));
            }
        }
        final byte[] done = previous, proof = signed;
        rejects(() -> advance(request, signature, done, proof, key.getPublic()));
        if (store != null) {
            Call verify = () -> InitialAcquisition.verifyStored(request, signature, done, proof, key.getPublic(), store, maximum);
            rejects(() -> InitialAcquisition.verifyStored(request, signature, done, proof, key.getPublic(), store, maximum + 1));
            Matcher span = Pattern.compile("\"nativeSpans\":\\[\\{[^}]*\"sha256\":\"([a-f0-9]{64})\"")
                    .matcher(new String(done, StandardCharsets.UTF_8));
            Matcher sample = Pattern.compile("\"sampleSha256\":\"([a-f0-9]{64})\"")
                    .matcher(new String(request, StandardCharsets.UTF_8));
            if (!span.find() || !sample.find()) throw new AssertionError("Missing authenticated private state");
            corruptAndReject(store.toPath().resolve("acquisition-span-" + span.group(1)), verify);
            corruptAndReject(store.toPath().resolve("sample-" + sample.group(1) + ".json"), verify);
            byte[] baseline = Files.readAllBytes(out.resolve("0.json"));
            InitialAcquisition.verifyStored(request, signature, baseline, sign(key, baseline), key.getPublic(), store, maximum);
        }
    }
}
