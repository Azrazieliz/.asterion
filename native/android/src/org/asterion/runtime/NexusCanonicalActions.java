package org.asterion.runtime;

import java.io.IOException;
import java.nio.charset.StandardCharsets;
import java.security.PrivateKey;
import java.security.Signature;
import org.json.JSONArray;
import org.json.JSONObject;

/** Host binding for already resolved, owner-authorized canonical conversation.
 * Native code supplies exact semantics; the single external authority performs
 * duplicate detection, sequential allocation and atomic relationship updates.
 * The durable outbox makes a repeated conversation commit idempotent. */
public final class NexusCanonicalActions {
    private final NexusCorpusClient client;
    private final NexusCorpusStore store;
    private final String nativeNamespace,providerPackage,providerSigner,authority,epoch,authorization;
    private final String researchIssuer,researchPublicKey;
    private final PrivateKey researchSigningKey;
    public NexusCanonicalActions(NexusCorpusClient client,NexusCorpusStore store,String nativeNamespace,String providerPackage,
            String providerSigner,String authority,String epoch,String ownerAuthorization)throws IOException {
        this(client,store,nativeNamespace,providerPackage,providerSigner,authority,epoch,ownerAuthorization,null,null,null);
    }
    /** The optional receipt key belongs to the authorized opening research host.
     * It is never passed into a file-owned mechanism or written into the outbox. */
    public NexusCanonicalActions(NexusCorpusClient client,NexusCorpusStore store,String nativeNamespace,String providerPackage,
            String providerSigner,String authority,String epoch,String ownerAuthorization,String researchIssuer,
            String researchPublicKey,PrivateKey researchSigningKey)throws IOException {
        NexusCorpusClient.require(client!=null&&store!=null&&nativeNamespace!=null&&!nativeNamespace.isEmpty()&&
            providerPackage!=null&&providerSigner!=null&&authority!=null&&!authority.isEmpty()&&epoch!=null&&!epoch.isEmpty()&&
            ownerAuthorization!=null&&!ownerAuthorization.isEmpty(),"E_PERMISSION: actual host canonical writeback grant required");
        this.client=client;this.store=store;this.nativeNamespace=nativeNamespace;this.providerPackage=providerPackage;this.providerSigner=providerSigner;
        this.authority=authority;this.epoch=epoch;this.authorization=ownerAuthorization;
        NexusCorpusClient.require((researchIssuer==null&&researchPublicKey==null&&researchSigningKey==null)||
            (researchIssuer!=null&&!researchIssuer.isEmpty()&&researchPublicKey!=null&&researchPublicKey.matches("[0-9a-f]{64}")&&researchSigningKey!=null),
            "E_PERMISSION: complete exact research receipt signing binding required");
        this.researchIssuer=researchIssuer;this.researchPublicKey=researchPublicKey;this.researchSigningKey=researchSigningKey;
    }
    private JSONObject approvedMutation(JSONObject action)throws Exception {
        NexusCorpusClient.require(NexusCorpusClient.CONTRACT.equals(action.getString("contract"))&&providerPackage.equals(action.getString("providerPackage"))&&
            providerSigner.equals(action.getString("providerSigner")),"E_AUTHORITY: actual provider binding differs from the native canonical mirror");
        JSONObject mutation=NexusCorpusClient.copy(action.getJSONObject("mutation"));
        NexusCorpusClient.require(authority.equals(mutation.getString("canonicalAuthority"))&&epoch.equals(mutation.getString("authorityEpoch")),
            "E_AUTHORITY: external canonical authority changed");
        mutation.put("ownerAuthorization",authorization);return mutation;
    }
    private static String hex(byte[] value){
        StringBuilder text=new StringBuilder(value.length*2);
        for(byte b:value)text.append(Character.forDigit((b&255)>>>4,16)).append(Character.forDigit(b&15,16));
        return text.toString();
    }
    private String completeResearch(NativePackage file,JSONObject request,JSONObject result,String returned)throws Exception {
        if(!"admit".equals(request.optString("operation"))||!"asterion.native-research/1".equals(result.optString("protocol"))||
            !"admitting".equals(result.optString("phase")))return returned;
        JSONObject admission=result.optJSONObject("admission");
        JSONObject pending=admission==null?null:admission.optJSONObject("pending");
        JSONObject action=pending==null?null:pending.optJSONObject("externalRequest");
        if(action==null||researchSigningKey==null)return returned;
        JSONObject retained=pending.optJSONObject("externalReceipt");
        if(retained!=null&&!"pending".equals(retained.getJSONObject("body").getJSONObject("receipt").getString("state")))return returned;
        NexusCorpusClient.require(request.getString("run").equals(result.getString("run"))&&nativeNamespace.equals(pending.getString("externalNamespace")),
            "E_AUTHORITY: exact pending research run and K07 binding required");
        JSONObject mutation=approvedMutation(action);
        NexusCorpusClient.require(admission.getString("submission").equals(mutation.getString("ownerContext")),
            "E_AUTHORITY: external mutation is not bound to the reviewed roster");
        // Prove possession of the actual trusted, non-revoked opening
        // host key before the transaction. No synthetic receipt is produced.
        JSONObject challengeRequest=new JSONObject().put("method","nativeResearch").put("operation","canonicalHostPreflight")
            .put("run",result.getString("run")).put("expectedSequence",result.getLong("sequence"));
        JSONObject preflight=new JSONObject(file.requestDirect(challengeRequest.toString()));
        NexusCorpusClient.require(researchIssuer.equals(preflight.getString("issuer"))&&nativeNamespace.equals(preflight.getJSONObject("body").getString("nativeNamespace")),
            "E_AUTHORITY: research receipt signer differs from the actual opening host");
        Signature signer=Signature.getInstance("Ed25519");signer.initSign(researchSigningKey);
        signer.update(preflight.getString("digest").getBytes(StandardCharsets.US_ASCII));
        challengeRequest.put("proof",new JSONObject().put("publicKey",researchPublicKey).put("signature",hex(signer.sign())));
        JSONObject verified=new JSONObject(file.requestDirect(challengeRequest.toString()));
        NexusCorpusClient.require(verified.getBoolean("verifiedHostKey")&&preflight.getString("digest").equals(verified.getString("digest")),
            "E_AUTHORITY: native research host did not authorize this exact pending effect");
        JSONObject digestRequest=new JSONObject().put("method","nativeResearch").put("operation","canonicalReceiptDigest")
            .put("run",result.getString("run")).put("expectedSequence",result.getLong("sequence"));
        // Durable outbox performs the authenticated provider call or resumes
        // the exact previously submitted mutation; no local allocator exists.
        JSONObject receipt=store.mutate(client,mutation);
        JSONObject signed=new JSONObject(file.requestDirect(digestRequest.put("receipt",receipt).toString()));
        NexusCorpusClient.require(researchIssuer.equals(signed.getString("issuer"))&&nativeNamespace.equals(signed.getJSONObject("body").getString("nativeNamespace")),
            "E_AUTHORITY: actual receipt signer binding changed");
        signer.initSign(researchSigningKey);signer.update(signed.getString("digest").getBytes(StandardCharsets.US_ASCII));
        JSONObject handoff=new JSONObject().put("body",signed.getJSONObject("body"))
            .put("proof",new JSONObject().put("publicKey",researchPublicKey).put("signature",hex(signer.sign())));
        JSONObject accept=new JSONObject().put("method","nativeResearch").put("operation","canonicalHandoff")
            .put("run",result.getString("run")).put("expectedSequence",result.getLong("sequence")).put("receipt",handoff);
        // The native journal checks the host signature and records the
        // receipt before returning a snapshot-reconciliation obligation.
        return file.requestDirect(accept.toString());
    }
    String complete(NativePackage file,String request,String returned)throws IOException {
        try{JSONObject result=new JSONObject(returned);JSONObject envelope=new JSONObject(request);
            String method=envelope.getString("method");
            if("nativeResearch".equals(method))return completeResearch(file,envelope,result,returned);
            if(!"external-canonical-required".equals(result.optString("status")))return returned;
            NexusCorpusClient.require("conversationResolve".equals(method)||"contextCommand".equals(method)||"conversationCommit".equals(method),
                "E_PERMISSION: external canonical effects require an actual resolved owner conversation");
            NexusCorpusClient.require(nativeNamespace.equals(result.getString("namespace"))&&!result.getBoolean("published"),
                "E_AUTHORITY: external canonical operation belongs to another native owner");
            JSONObject action=result.getJSONObject("externalCanonical");
            JSONObject mutation=approvedMutation(action);
            JSONObject receipt=store.mutate(client,mutation);String state=receipt.getString("state");
            result.put("status","external-canonical-"+state).put("externalPublication",receipt).put("localCanonicalWrite",false);
            if("committed".equals(state)||"unchanged".equals(state)){
                JSONObject observed=new JSONObject().put("method","nativeCanonicalObserved").put("canonicalAuthority",authority).put("authorityEpoch",epoch)
                    .put("revision",receipt.getString("revision"));
                result.put("snapshotState",new JSONObject(file.request(observed.toString()))).put("published",true);
                JSONArray effects=receipt.getJSONArray("effects");StringBuilder text=new StringBuilder();
                for(int i=0;i<effects.length();i++){if(i>0)text.append("; ");JSONObject effect=effects.getJSONObject(i);
                    text.append(effect.getString("canonicalId")).append(": ").append(effect.optString("state",state));}
                result.put("answer",new JSONObject().put("text",text.toString()));
            }else result.put("answer",new JSONObject().put("text",receipt.optString("reason","The canonical transaction is "+state+"; its exact request is retained.")));
            return result.toString();
        }catch(IOException error){throw error;}catch(Exception error){throw new IOException("E_PENDING: canonical operation remains bound to its retained authority transaction",error);}
    }
}
