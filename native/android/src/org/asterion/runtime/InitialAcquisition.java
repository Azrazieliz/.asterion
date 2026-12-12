package org.asterion.runtime;

import java.io.IOException;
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
            return advance0(request, previous, MessageDigest.getInstance("SHA-256").digest(key));
        } catch (GeneralSecurityException ex) {
            throw new IOException("E_PERMISSION: local acquisition authentication", ex);
        }
    }

    private static native byte[] advance0(byte[] request, byte[] previous, byte[] keyDigest)
            throws IOException;
}
