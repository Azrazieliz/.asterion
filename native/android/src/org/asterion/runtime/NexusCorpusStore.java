package org.asterion.runtime;

import android.content.ContentValues;
import android.content.Context;
import android.database.Cursor;
import android.database.sqlite.SQLiteDatabase;
import android.database.sqlite.SQLiteOpenHelper;
import android.os.CancellationSignal;
import org.json.JSONArray;
import org.json.JSONObject;
import java.io.Closeable;
import java.io.File;
import java.io.IOException;

/** Durable, disposable metadata/cursor replica and exact canonical outbox.
 * It never allocates canonical identities or owns independently editable
 * canonical facts, and stores no original media. All updates are snapshot
 * pages or receipts returned by the one configured authority. */
public final class NexusCorpusStore implements Closeable {
    private final SQLiteOpenHelper helper;
    private final SQLiteDatabase db;
    private final long maximumBytes;
    public NexusCorpusStore(Context context,File file,long maximumBytes)throws IOException {
        NexusCorpusClient.require(file!=null&&maximumBytes>0,"E_RESOURCE: metadata storage grant required");this.maximumBytes=maximumBytes;
        helper=new SQLiteOpenHelper(context,file.getAbsolutePath(),null,1){
            @Override public void onCreate(SQLiteDatabase database){
                database.execSQL("CREATE TABLE snapshots(id TEXT PRIMARY KEY,pin TEXT NOT NULL,query_digest TEXT NOT NULL,asset_cursor TEXT,asset_count INTEGER NOT NULL DEFAULT 0,asset_complete INTEGER NOT NULL DEFAULT 0,taxonomy_cursor TEXT,taxonomy_count INTEGER NOT NULL DEFAULT 0,taxonomy_complete INTEGER NOT NULL DEFAULT 0,taxonomy_header TEXT)");
                database.execSQL("CREATE TABLE assets(snapshot TEXT NOT NULL,id TEXT NOT NULL,ordinal INTEGER NOT NULL,payload TEXT NOT NULL,PRIMARY KEY(snapshot,id),UNIQUE(snapshot,ordinal))");
                database.execSQL("CREATE TABLE taxonomy(snapshot TEXT NOT NULL,namespace TEXT NOT NULL,id TEXT NOT NULL,ordinal INTEGER NOT NULL,payload TEXT NOT NULL,PRIMARY KEY(snapshot,namespace,id),UNIQUE(snapshot,ordinal))");
                database.execSQL("CREATE TABLE mutations(id TEXT PRIMARY KEY,digest TEXT NOT NULL,request TEXT NOT NULL,state TEXT NOT NULL,response TEXT)");
                database.execSQL("CREATE TABLE prepared(snapshot TEXT NOT NULL,asset TEXT NOT NULL,recipe TEXT NOT NULL,source_revision TEXT NOT NULL,observation TEXT NOT NULL,PRIMARY KEY(snapshot,asset,recipe))");
            }
            @Override public void onUpgrade(SQLiteDatabase database,int oldVersion,int newVersion){throw new IllegalStateException("E_UNSUPPORTED: explicit metadata schema migration required");}
        };
        db=helper.getWritableDatabase();db.execSQL("PRAGMA foreign_keys=ON");db.execSQL("PRAGMA journal_mode=DELETE");db.execSQL("PRAGMA synchronous=FULL");
        checkStorage();
    }
    private long scalar(String query){try(Cursor cursor=db.rawQuery(query,null)){if(!cursor.moveToFirst())throw new IllegalStateException("E_INTEGRITY: SQLite page accounting");return cursor.getLong(0);}}
    private void checkStorage()throws IOException {
        long pages=scalar("PRAGMA page_count"),page=scalar("PRAGMA page_size");
        NexusCorpusClient.require(page>0&&pages<=maximumBytes/page,"E_RESOURCE_EXHAUSTED: metadata and cursor storage grant exhausted");
    }
    public synchronized void retain(JSONObject snapshot)throws IOException {
        try{String id=NexusCorpusClient.nonempty(snapshot,"id");String encoded=snapshot.toString();db.beginTransaction();
            try{try(Cursor cursor=db.rawQuery("SELECT pin FROM snapshots WHERE id=?",new String[]{id})){
                if(cursor.moveToFirst()){JSONObject prior=new JSONObject(cursor.getString(0));
                    for(String key:new String[]{"revision","taxonomyRevision","queryDigest","canonicalAuthority","authorityEpoch","assetCount"})
                        NexusCorpusClient.require(prior.get(key).equals(snapshot.get(key)),"E_CONFLICT: existing immutable corpus snapshot cannot be replaced");
                    NexusCorpusClient.require(NexusCorpusClient.canonical(prior.getJSONArray("purposes")).equals(NexusCorpusClient.canonical(snapshot.getJSONArray("purposes"))),"E_PERMISSION: renewal cannot change acquisition scope");
                    ContentValues values=new ContentValues();values.put("pin",encoded);db.update("snapshots",values,"id=?",new String[]{id});
                }else{ContentValues values=new ContentValues();values.put("id",id);values.put("pin",encoded);values.put("query_digest",snapshot.getString("queryDigest"));db.insertOrThrow("snapshots",null,values);}
            }checkStorage();db.setTransactionSuccessful();}finally{db.endTransaction();}
        }catch(IOException error){throw error;}catch(Exception error){throw new IOException("E_STORAGE: retain exact corpus snapshot",error);}
    }
    public synchronized JSONObject snapshot(String id)throws IOException {
        try(Cursor cursor=db.rawQuery("SELECT pin FROM snapshots WHERE id=?",new String[]{id})){
            NexusCorpusClient.require(cursor.moveToFirst(),"E_UNAVAILABLE: actual retained corpus snapshot");return new JSONObject(cursor.getString(0));
        }catch(IOException error){throw error;}catch(Exception error){throw new IOException("E_STORAGE: corpus snapshot read",error);}
    }
    public synchronized JSONObject progress(String id)throws IOException {
        try(Cursor cursor=db.rawQuery("SELECT asset_cursor,asset_count,asset_complete,taxonomy_cursor,taxonomy_count,taxonomy_complete FROM snapshots WHERE id=?",new String[]{id})){
            NexusCorpusClient.require(cursor.moveToFirst(),"E_UNAVAILABLE: retained corpus cursor");
            return new JSONObject().put("snapshot",id).put("assetCursor",cursor.isNull(0)?JSONObject.NULL:new JSONObject(cursor.getString(0)).get("cursor"))
                .put("assetCount",cursor.getLong(1)).put("assetComplete",cursor.getInt(2)!=0)
                .put("taxonomyCursor",cursor.isNull(3)?JSONObject.NULL:new JSONObject(cursor.getString(3)).get("cursor"))
                .put("taxonomyCount",cursor.getLong(4)).put("taxonomyComplete",cursor.getInt(5)!=0)
                .put("canonicalAuthority","external-read-only-snapshot").put("originalMediaCopied",false);
        }catch(IOException error){throw error;}catch(Exception error){throw new IOException("E_STORAGE: corpus cursor read",error);}
    }
    private synchronized void accept(String id,JSONObject prior,JSONObject page,boolean taxonomy)throws Exception {
        String prefix=taxonomy?"taxonomy":"asset",table=taxonomy?"taxonomy":"assets";
        JSONArray rows=page.getJSONArray(taxonomy?"entries":"assets");long first=page.getLong("first");
        db.beginTransaction();try{
            JSONObject current=progress(id);NexusCorpusClient.require(current.getLong(prefix+"Count")==prior.getLong(prefix+"Count")&&
                NexusCorpusClient.canonical(current.get(prefix+"Cursor")).equals(NexusCorpusClient.canonical(prior.get(prefix+"Cursor")))&&
                !current.getBoolean(prefix+"Complete")&&first==current.getLong(prefix+"Count"),"E_CONFLICT: another corpus worker advanced this cursor");
            for(int i=0;i<rows.length();i++){JSONObject row=rows.getJSONObject(i);ContentValues value=new ContentValues();
                value.put("snapshot",id);value.put("id",row.getString(taxonomy?"canonicalId":"assetId"));value.put("ordinal",Math.addExact(first,i));value.put("payload",row.toString());
                if(taxonomy)value.put("namespace",row.getString("canonicalNamespace"));
                // Duplicate IDs across pages are an integrity error, never a
                // last-writer-wins alias or a silently shortened population.
                db.insertOrThrow(table,null,value);
            }
            ContentValues values=new ContentValues();values.put(prefix+"_cursor",new JSONObject().put("cursor",page.get("next")).toString());
            values.put(prefix+"_count",Math.addExact(first,rows.length()));values.put(prefix+"_complete",page.getBoolean("complete")?1:0);
            if(taxonomy&&first==0)values.put("taxonomy_header",new JSONObject().put("namespaces",page.getJSONArray("namespaces"))
                .put("families",page.getJSONArray("families")).put("recognitionOrder",page.getJSONArray("recognitionOrder")).put("taxonomy",page.getJSONObject("taxonomySemantics")).toString());
            db.update("snapshots",values,"id=?",new String[]{id});checkStorage();db.setTransactionSuccessful();
        }finally{db.endTransaction();}
    }
    /** One page is one durable transaction. No fixed collection ceiling or
     * full-corpus restart is imposed when this bounded activation ends. */
    public synchronized JSONObject advance(NexusCorpusClient client,String id,int pageSize,int maximumPages,boolean taxonomy,CancellationSignal cancelled)throws IOException {
        try{NexusCorpusClient.require(pageSize>0&&maximumPages>0,"E_RESOURCE: bounded enumeration activation required");
            JSONObject pin=snapshot(id);String prefix=taxonomy?"taxonomy":"asset";
            for(int i=0;i<maximumPages;i++){
                if(cancelled!=null)cancelled.throwIfCanceled();JSONObject state=progress(id);if(state.getBoolean(prefix+"Complete"))return state;
                if(pin.getLong("expiresAtEpochMs")<=System.currentTimeMillis()+30000){pin=client.renew(pin);retain(pin);}
                JSONObject page=taxonomy?client.taxonomy(pin,state.get(prefix+"Cursor"),pageSize):client.page(pin,state.get(prefix+"Cursor"),pageSize);
                accept(id,state,page,taxonomy);
            }return progress(id);
        }catch(IOException error){throw error;}catch(Exception error){throw new IOException("E_PENDING: enumeration paused at its last committed exact page",error);}
    }
    public synchronized JSONObject asset(String snapshot,String id)throws IOException {
        try(Cursor cursor=db.rawQuery("SELECT payload FROM assets WHERE snapshot=? AND id=?",new String[]{snapshot,id})){
            NexusCorpusClient.require(cursor.moveToFirst(),"E_UNAVAILABLE: exact snapshot asset");return new JSONObject(cursor.getString(0));
        }catch(IOException error){throw error;}catch(Exception error){throw new IOException("E_STORAGE: snapshot asset",error);}
    }
    public synchronized JSONArray assets(String snapshot,long first,int limit)throws IOException {
        NexusCorpusClient.require(first>=0&&limit>0,"E_RESOURCE: bounded metadata page");JSONArray rows=new JSONArray();
        try(Cursor cursor=db.rawQuery("SELECT payload FROM assets WHERE snapshot=? AND ordinal>=? ORDER BY ordinal LIMIT ?",new String[]{snapshot,Long.toString(first),Integer.toString(limit)})){
            while(cursor.moveToNext())rows.put(new JSONObject(cursor.getString(0)));return rows;
        }catch(Exception error){throw new IOException("E_STORAGE: indexed source metadata page",error);}
    }
    public synchronized JSONObject taxonomy(String snapshot,long first,int limit)throws IOException {
        try{NexusCorpusClient.require(first>=0&&limit>0&&progress(snapshot).getBoolean("taxonomyComplete"),"E_PENDING: canonical replica must be completely enumerated before use");
            JSONObject header;try(Cursor cursor=db.rawQuery("SELECT taxonomy_header FROM snapshots WHERE id=?",new String[]{snapshot})){
                NexusCorpusClient.require(cursor.moveToFirst()&&!cursor.isNull(0),"E_INCOMPLETE: canonical family definitions");header=new JSONObject(cursor.getString(0));}
            JSONArray rows=new JSONArray();try(Cursor cursor=db.rawQuery("SELECT payload FROM taxonomy WHERE snapshot=? AND ordinal>=? ORDER BY ordinal LIMIT ?",new String[]{snapshot,Long.toString(first),Integer.toString(limit)})){
                while(cursor.moveToNext())rows.put(new JSONObject(cursor.getString(0)));}
            return header.put("entries",rows).put("first",first).put("snapshot",snapshot(snapshot)).put("localAllocationAllowed",false).put("localCanonicalEditsAllowed",false);
        }catch(IOException error){throw error;}catch(Exception error){throw new IOException("E_STORAGE: complete canonical mirror page",error);}
    }
    /** Freeze before the first remote effect. Retrying always sends exactly
     * the same operation bytes; crashes cannot allocate a second CH/SE ID. */
    public synchronized JSONObject mutate(NexusCorpusClient client,JSONObject mutation)throws IOException {
        try{NexusCorpusClient.validateMutation(mutation);String id=mutation.getString("idempotencyKey"),digest=NexusCorpusClient.sha256(mutation);boolean retry=false;
            db.beginTransaction();try{try(Cursor cursor=db.rawQuery("SELECT digest,state,response FROM mutations WHERE id=?",new String[]{id})){
                if(cursor.moveToFirst()){NexusCorpusClient.require(digest.equals(cursor.getString(0)),"E_CONFLICT: canonical idempotency key already binds different effects");
                    if(!cursor.isNull(2)&&!"pending".equals(cursor.getString(1)))return new JSONObject(cursor.getString(2));retry=true;
                }else{ContentValues value=new ContentValues();value.put("id",id);value.put("digest",digest);value.put("request",mutation.toString());value.put("state","pending");db.insertOrThrow("mutations",null,value);}
            }checkStorage();db.setTransactionSuccessful();}finally{db.endTransaction();}
            JSONObject response=retry?client.mutationStatus(mutation):client.canonical(mutation);
            // The partner's pending state means no decision yet; replay is
            // safe only under its advertised exact idempotency contract.
            if(retry&&"pending".equals(response.getString("state")))response=client.canonical(mutation);
            db.beginTransaction();try{ContentValues value=new ContentValues();value.put("state",response.getString("state"));value.put("response",response.toString());
                NexusCorpusClient.require(db.update("mutations",value,"id=? AND digest=?",new String[]{id,digest})==1,"E_INTEGRITY: canonical outbox changed");checkStorage();db.setTransactionSuccessful();
            }finally{db.endTransaction();}return response;
        }catch(IOException error){throw error;}catch(Exception error){throw new IOException("E_PENDING: canonical outbox retained for exact idempotent recovery",error);}
    }
    /** Execute the existing file-owned native preparation mechanism on exact
     * provider bytes. The cached observation is recipe/revision/source pinned;
     * canon, observations, ratings and corrections stay separately attributed. */
    public synchronized JSONObject prepare(NexusCorpusClient client,NativePackage file,String snapshotId,String assetId,String purpose,
            String operation,String executableRevision,JSONObject selection,long maximumOriginalBytes,CancellationSignal cancelled)throws IOException {
        JSONObject input=null;
        try{JSONObject asset=asset(snapshotId,assetId),pin=snapshot(snapshotId);
            JSONObject binding=new JSONObject().put("asset",asset).put("operation",operation).put("revision",executableRevision).put("selection",selection).put("purpose",purpose);
            String recipe=NexusCorpusClient.sha256(binding);
            try(Cursor cursor=db.rawQuery("SELECT observation,source_revision FROM prepared WHERE snapshot=? AND asset=? AND recipe=?",new String[]{snapshotId,assetId,recipe})){
                if(cursor.moveToFirst()&&asset.getString("assetRevision").equals(cursor.getString(1)))return new JSONObject(cursor.getString(0));}
            if(pin.getLong("expiresAtEpochMs")<=System.currentTimeMillis()+30000){pin=client.renew(pin);retain(pin);}
            try(NexusCorpusClient.Original original=client.original(pin,asset,purpose,cancelled)){
                input=original.prepareInput(file,maximumOriginalBytes);
                JSONObject handle=new JSONObject();for(String key:new String[]{"namespace","revision","object","lease","lease_epoch","generation","selector"})handle.put(key,input.get(key));
                JSONObject request=new JSONObject().put("method","nativeInvoke").put("operation",operation).put("revision",executableRevision)
                    .put("inputs",new JSONObject().put("resource",handle).put("selection",selection).put("revision",executableRevision));
                JSONObject output=new JSONObject(file.request(request.toString()));original.checkLive();
                JSONObject observed=output.getJSONObject("result");NexusCorpusClient.require(!observed.getBoolean("canonicalWrite")&&observed.getBoolean("empiricalTruthNotInvented")&&
                    executableRevision.equals(observed.getString("sourceRevision")),"E_INTEGRITY: preparation lost its actual operative producer");
                JSONObject result=new JSONObject().put("schema","asterion.nexus-prepared-observation/1").put("asset",asset).put("recipeDigest",recipe)
                    .put("producerRevision",executableRevision).put("operation",operation).put("observation",observed).put("execution",output.getJSONObject("receipt"))
                    .put("originalReceipt",original.receipt).put("claimsCanonicalTruth",false).put("inputLifetime","released-after-preparation");
                db.beginTransaction();try{ContentValues value=new ContentValues();value.put("snapshot",snapshotId);value.put("asset",assetId);value.put("recipe",recipe);
                    value.put("source_revision",asset.getString("assetRevision"));value.put("observation",result.toString());db.insertOrThrow("prepared",null,value);checkStorage();db.setTransactionSuccessful();
                }finally{db.endTransaction();}return result;
            }
        }catch(IOException error){throw error;}catch(Exception error){throw new IOException("E_EVIDENCE: exact native corpus preparation incomplete",error);}
        finally{if(input!=null)try{file.request(new JSONObject().put("method","nativeReleaseInput").put("namespace",input.getString("namespace")).put("revision",input.getString("revision")).toString());}
            catch(Exception release){/* The session still owns the bounded temporary file; close releases it. No original library bytes are affected. */}}
    }
    @Override public synchronized void close(){helper.close();}
}
