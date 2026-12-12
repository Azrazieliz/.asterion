package org.asterion.runtime;

import java.io.IOException;
import java.io.File;
import java.nio.charset.StandardCharsets;
import java.security.GeneralSecurityException;
import java.security.MessageDigest;
import java.security.PublicKey;
import java.security.Signature;
import java.security.interfaces.ECPublicKey;

/**
 * Standalone private acquisition before any package is available. The trusted
 * host supplies its enrolled local evidence key, never a key read from a job.
 * The host reopens the exact original selection, authenticates its current
 * cursor, and signs the returned bytes before retaining the next generation.
 * This local signature is NOT package authority or independent evaluation.
 */
public final class InitialAcquisition {
    private InitialAcquisition() {}

    private static byte[] checked(byte[] input, byte[] signature, int maximum,
                                  PublicKey key) throws GeneralSecurityException, IOException {
        if (input == null || input.length == 0 || input.length > maximum ||
                signature == null || signature.length == 0 || signature.length > 128) {
            throw new IOException("E_LIMIT: signed acquisition extent");
        }
        // Verify a private copy. No writable reference crosses the
        // verification-to-JNI boundary, including the previous checkpoint.
        byte[] copy = input.clone();
        Signature verifier = Signature.getInstance("SHA256withECDSA");
        verifier.initVerify(key);
        verifier.update(copy);
        if (!verifier.verify(signature.clone())) {
            throw new IOException("E_PERMISSION: unauthenticated acquisition bytes");
        }
        return copy;
    }

    /** Advance one explicitly enrolled numerical slice, not a package build. */
    public static byte[] advance(byte[] requestUtf8, byte[] requestSignature,
                                 byte[] previousUtf8, byte[] previousSignature,
                                 PublicKey pinnedLocalKey) throws IOException {
        return invoke(requestUtf8, requestSignature, previousUtf8, previousSignature, pinnedLocalKey, null, 0, false, null);
    }

    /** Advance one authenticated private sample window, retaining actual native
     * tensor and optimizer spans. The host chooses only its isolated job path,
     * never a path taken from a request, URI or external storage selection. */
    public static byte[] advanceStored(byte[] requestUtf8, byte[] requestSignature,
                                 byte[] previousUtf8, byte[] previousSignature,
                                 PublicKey pinnedLocalKey, File privateRoot, long maximumBytes) throws IOException {
        if (privateRoot == null) throw new IOException("E_PERMISSION: private job directory required");
        return invoke(requestUtf8, requestSignature, previousUtf8, previousSignature, pinnedLocalKey,
                privateRoot, maximumBytes, false, null);
    }

    /** Read back every selected sample and every retained parameter, first
     * moment and variance from the exact retained revision. No optimizer work
     * is performed and no installation or evaluation authority is implied. */
    public static void verifyStored(byte[] requestUtf8, byte[] requestSignature,
                                 byte[] previousUtf8, byte[] previousSignature,
                                 PublicKey pinnedLocalKey, File privateRoot, long maximumBytes) throws IOException {
        if (privateRoot == null || previousUtf8 == null)
            throw new IOException("E_PERMISSION: signed progress and job directory required");
        invoke(requestUtf8, requestSignature, previousUtf8, previousSignature, pinnedLocalKey,
                privateRoot, maximumBytes, true, null);
    }

    /** Run only the signed private sequence component. The host selects the
     * current exact committed checkpoint, never a package, document or URI.
     * Returned UTF-8 is plain data, including E09; it must not be executed,
     * imported as a proposal or mistaken for any form of approval. */
    public static byte[] continueStored(byte[] requestUtf8, byte[] requestSignature,
                                 byte[] previousUtf8, byte[] previousSignature,
                                 PublicKey pinnedLocalKey, File privateRoot, long maximumBytes,
                                 byte[] promptUtf8) throws IOException {
        if (privateRoot == null || previousUtf8 == null || promptUtf8 == null ||
                promptUtf8.length == 0 || promptUtf8.length > 512)
            throw new IOException("E_PERMISSION: exact signed progress, private storage and prompt required");
        return invoke(requestUtf8, requestSignature, previousUtf8, previousSignature, pinnedLocalKey,
                privateRoot, maximumBytes, true, promptUtf8.clone());
    }

    private static byte[] invoke(byte[] requestUtf8, byte[] requestSignature,
                                 byte[] previousUtf8, byte[] previousSignature,
                                 PublicKey pinnedLocalKey, File privateRoot, long maximumBytes,
                                 boolean verify, byte[] prompt) throws IOException {
        if (!(pinnedLocalKey instanceof ECPublicKey) ||
                ((ECPublicKey)pinnedLocalKey).getParams().getCurve().getField().getFieldSize() != 256 ||
                (previousUtf8 == null) != (previousSignature == null)) {
            throw new IOException("E_PERMISSION: expected the enrolled local P-256 key and complete continuation");
        }
        try {
            byte[] key = pinnedLocalKey.getEncoded();
            if (key == null || key.length == 0 || key.length > 512) {
                throw new IOException("E_PERMISSION: invalid local acquisition key");
            }
            byte[] request = checked(requestUtf8, requestSignature, 1 << 20, pinnedLocalKey);
            byte[] previous = previousUtf8 == null ? new byte[0] :
                    checked(previousUtf8, previousSignature, 2 << 20, pinnedLocalKey);
            System.loadLibrary("asterion_store");
            byte[] fingerprint = MessageDigest.getInstance("SHA-256").digest(key);
            if (privateRoot == null) return advance0(request, previous, fingerprint);
            if (maximumBytes < (4L << 20) || maximumBytes > (8L << 30) ||
                    !privateRoot.isDirectory() || !privateRoot.isAbsolute()) {
                throw new IOException("E_PERMISSION: private component storage grant");
            }
            if (prompt != null) {
                if (!verify) throw new IOException("E_PERMISSION: sequence query must be read only");
                return sequence0(request, previous, fingerprint,
                        privateRoot.getAbsolutePath().getBytes(StandardCharsets.UTF_8), maximumBytes, prompt);
            }
            return stored0(request, previous, fingerprint,
                    privateRoot.getAbsolutePath().getBytes(StandardCharsets.UTF_8), maximumBytes, verify);
        } catch (GeneralSecurityException ex) {
            throw new IOException("E_PERMISSION: local acquisition authentication", ex);
        }
    }

    private static native byte[] sequence0(byte[] request, byte[] previous, byte[] keyDigest,
            byte[] privatePath, long maximumBytes, byte[] prompt) throws IOException;
    private static native byte[] stored0(byte[] request, byte[] previous, byte[] keyDigest,
            byte[] privatePath, long maximumBytes, boolean verify) throws IOException;
    private static native byte[] advance0(byte[] request, byte[] previous, byte[] keyDigest)
            throws IOException;
}
