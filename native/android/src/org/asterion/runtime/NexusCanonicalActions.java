package org.asterion.runtime;

import java.io.IOException;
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
    public NexusCanonicalActions(NexusCorpusClient client,NexusCorpusStore store,String nativeNamespace,String providerPackage,
            String providerSigner,String authority,String epoch,String ownerAuthorization)throws IOException {
        NexusCorpusClient.require(client!=null&&store!=null&&nativeNamespace!=null&&!nativeNamespace.isEmpty()&&
            providerPackage!=null&&providerSigner!=null&&authority!=null&&!authority.isEmpty()&&epoch!=null&&!epoch.isEmpty()&&
            ownerAuthorization!=null&&!ownerAuthorization.isEmpty(),"E_PERMISSION: actual host canonical writeback grant required");
        this.client=client;this.store=store;this.nativeNamespace=nativeNamespace;this.providerPackage=providerPackage;this.providerSigner=providerSigner;
        this.authority=authority;this.epoch=epoch;this.authorization=ownerAuthorization;
    }
    String complete(NativePackage file,String request,String returned)throws IOException {
        try{JSONObject result=new JSONObject(returned);if(!"external-canonical-required".equals(result.optString("status")))return returned;
            String method=new JSONObject(request).getString("method");
            NexusCorpusClient.require("conversationResolve".equals(method)||"contextCommand".equals(method)||"conversationCommit".equals(method),
                "E_PERMISSION: external canonical effects require an actual resolved owner conversation");
            NexusCorpusClient.require(nativeNamespace.equals(result.getString("namespace"))&&!result.getBoolean("published"),
                "E_AUTHORITY: external canonical operation belongs to another native owner");
            JSONObject action=result.getJSONObject("externalCanonical");
            NexusCorpusClient.require(NexusCorpusClient.CONTRACT.equals(action.getString("contract"))&&providerPackage.equals(action.getString("providerPackage"))&&
                providerSigner.equals(action.getString("providerSigner")),"E_AUTHORITY: actual provider binding differs from the native canonical mirror");
            JSONObject mutation=NexusCorpusClient.copy(action.getJSONObject("mutation"));
            NexusCorpusClient.require(authority.equals(mutation.getString("canonicalAuthority"))&&epoch.equals(mutation.getString("authorityEpoch")),
                "E_AUTHORITY: external canonical authority changed");
            mutation.put("ownerAuthorization",authorization);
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
