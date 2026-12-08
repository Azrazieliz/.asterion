package org.asterion.runtime;

import android.app.AlertDialog;
import android.content.Context;
import android.graphics.Bitmap;
import android.graphics.BitmapFactory;
import android.graphics.Color;
import android.widget.*;
import android.view.View;
import java.io.*;
import java.nio.charset.StandardCharsets;
import java.security.MessageDigest;
import java.security.PrivateKey;
import java.security.Signature;
import java.util.ArrayList;
import java.util.Iterator;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.atomic.AtomicBoolean;
import java.util.function.Consumer;
import org.json.JSONArray;
import org.json.JSONObject;

/**
 * Independent, score-free original-pair review in the existing document host.
 * The embedding owner opens a distinct reviewer package with a frozen native
 * portraitReference grant. Nothing in a prediction response, Intent, UI or
 * research session can create this opening capability.
 */
public final class PortraitReferenceWorkspace {
    public interface ReceiptSink {
        void retain(JSONObject receipt) throws Exception;
    }
    public static final class WorkspaceGrant {
        private final File exactFile;
        private final JSONObject options;
        private final String publicKey;
        private final PrivateKey key;
        private final long maximumPreviewBytes;
        private final int maximumDisplaySide;
        private final ReceiptSink receipts;

        public WorkspaceGrant(File file, JSONObject ownerOptions, String publicKey,
                PrivateKey independentReviewerKey, long maximumPreviewBytes,
                int maximumDisplaySide, ReceiptSink receipts) throws Exception {
            this.exactFile=file.getCanonicalFile();
            this.options=NexusCorpusClient.copy(ownerOptions);
            JSONObject task=options.getJSONObject("taskRuntime");
            JSONObject grant=task.getJSONObject("portraitReference");
            NexusCorpusClient.require(exactFile.isFile()&&!options.has("create")&&options.getBoolean("edit")&&
                grant.getBoolean("reviewGrant")&&grant.getBoolean("evaluationGrant")&&
                !task.has("research")&&!task.has("canonicalAuthority")&&
                independentReviewerKey!=null&&receipts!=null,
                "E_PERMISSION: separately opened independent review authority required");
            NexusCorpusClient.digest(publicKey);
            NexusCorpusClient.require(maximumPreviewBytes>0&&maximumPreviewBytes<=grant.getLong("maximumOriginalBytes")&&
                maximumDisplaySide>=256&&maximumDisplaySide<=4096,
                "E_RESOURCE: independent review preview bounds");
            this.publicKey=publicKey;this.key=independentReviewerKey;
            this.maximumPreviewBytes=maximumPreviewBytes;this.maximumDisplaySide=maximumDisplaySide;
            this.receipts=receipts;
        }
        public NativePackage open(File file,boolean componentAllowed)throws Exception {
            NexusCorpusClient.require(exactFile.equals(file.getCanonicalFile()),
                "E_AUTHORITY: independent review grant cannot retarget another package");
            JSONObject actual=NexusCorpusClient.copy(options);
            if(!componentAllowed)actual.remove("wasm");
            NativePackage nativeFile=new NativePackage(file,actual.toString());
            try {
                JSONObject cap=new JSONObject(nativeFile.requestDirect("{\"method\":\"capabilities\"}"));
                NexusCorpusClient.require(cap.getBoolean("edit")&&"Authorized".equals(cap.getString("authority")),
                    "E_AUTHORITY: actual authorized independent reviewer package");
                nativeFile.bindPortraitReference(new PortraitReferenceWorkspace(
                    actual.getJSONObject("taskRuntime").getJSONObject("portraitReference"),cap,
                    publicKey,key,maximumPreviewBytes,maximumDisplaySide,receipts));
                return nativeFile;
            }catch(Exception e){nativeFile.close();throw e;}
        }
    }

    private final JSONObject grant;
    private final String reviewer,revision,publicKey;
    private final PrivateKey signer;
    private final long maximumPreviewBytes;
    private final int maximumDisplaySide;
    private final ReceiptSink receipts;
    private PortraitReferenceWorkspace(JSONObject grant,JSONObject cap,String publicKey,PrivateKey signer,
            long maximumPreviewBytes,int maximumDisplaySide,ReceiptSink receipts)throws Exception {
        this.grant=NexusCorpusClient.copy(grant);this.reviewer=cap.getString("namespace");
        this.revision=cap.getString("revision");this.publicKey=publicKey;this.signer=signer;
        this.maximumPreviewBytes=maximumPreviewBytes;this.maximumDisplaySide=maximumDisplaySide;this.receipts=receipts;
    }
    private static long now(){return System.currentTimeMillis()/1000;}
    private static String hex(byte[] bytes){
        StringBuilder text=new StringBuilder(bytes.length*2);
        for(byte v:bytes){int n=v&255;text.append(Character.forDigit(n>>>4,16)).append(Character.forDigit(n&15,16));}
        return text.toString();
    }
    private JSONObject call(NativePackage file,JSONObject q)throws Exception {
        JSONObject answer=new JSONObject(file.requestDirect(q.put("method","nativeCalibrationReference")
            .put("consumerRevision",revision).toString()));
        NexusCorpusClient.require("asterion.native-portrait-reference/1".equals(answer.getString("protocol")),
            "E_INTEGRITY: exact native independent review response");
        return answer;
    }
    private static void requireActive(AtomicBoolean cancelled)throws IOException {
        if(cancelled.get()||Thread.currentThread().isInterrupted())throw new IOException("E_CANCELLED: independent review interrupted");
    }
    private JSONObject prepare(NativePackage file,String plan)throws Exception {
        JSONObject result=call(file,new JSONObject().put("operation","prepare").put("plan",plan));
        JSONObject presentation=result.getJSONObject("presentation");
        NexusCorpusClient.digest(result.getString("presentationDigest"));
        NexusCorpusClient.require("awaiting-independent-original-inspection".equals(result.getString("state"))&&
            "asterion.blind-portrait-presentation/1".equals(presentation.getString("schema"))&&
            plan.equals(presentation.getString("plan"))&&reviewer.equals(presentation.getString("reviewer"))&&
            revision.equals(presentation.getString("reviewerRevision"))&&!presentation.getBoolean("predictionScoresSupplied")&&
            !result.getBoolean("labelSupplied")&&!result.getBoolean("canonicalWrite")&&
            result.getLong("notBefore")<=now()&&result.getLong("expires")>now(),
            "E_EVIDENCE: current score-free independent original-pair presentation required");
        return result;
    }
    private JSONObject publish(NativePackage file,JSONObject prepared,String decision,String rationale,AtomicBoolean cancelled)throws Exception {
        requireActive(cancelled);
        JSONObject presentation=prepared.getJSONObject("presentation");
        String plan=presentation.getString("plan"),digest=prepared.getString("presentationDigest");
        NexusCorpusClient.require(prepared.getLong("expires")>now(),"E_REVOKED: review rights expired; reopen exact plan");
        JSONObject inspection=new JSONObject().put("presentationDigest",digest)
            .put("originalsInspected",true).put("regionsInspected",true);
        JSONObject request=new JSONObject().put("operation","preflight").put("plan",plan)
            .put("decision",decision).put("rationale",rationale).put("previewInspection",inspection);
        JSONObject challenge=call(file,request),body=challenge.getJSONObject("body");
        String expected=challenge.getString("digest");NexusCorpusClient.digest(expected);
        NexusCorpusClient.require(challenge.getBoolean("requiresOwnerSignature")&&
            reviewer.equals(body.getString("reviewer"))&&revision.equals(body.getString("reviewerRevision"))&&
            plan.equals(body.getString("plan"))&&decision.equals(body.getString("decision"))&&
            rationale.equals(body.getString("rationale"))&&body.getLong("expires")>now()&&
            NexusCorpusClient.canonical(inspection).equals(NexusCorpusClient.canonical(body.getJSONObject("previewInspection")))&&
            NexusCorpusClient.canonical(presentation.getJSONObject("sourcePair")).equals(
                NexusCorpusClient.canonical(body.getJSONObject("sourcePair")))&&
            !body.getBoolean("predictionScoresSupplied")&&!body.getBoolean("canonicalWrite"),
            "E_CONFLICT: signed native adjudication differs from the inspected pair");
        requireActive(cancelled);
        Signature signature=Signature.getInstance("Ed25519");signature.initSign(signer);
        signature.update(expected.getBytes(StandardCharsets.US_ASCII));
        JSONObject proof=new JSONObject().put("publicKey",publicKey).put("signature",hex(signature.sign()));
        requireActive(cancelled);
        JSONObject result=call(file,request.put("operation","capture").put("expectedDigest",expected).put("proof",proof));
        NexusCorpusClient.require(!result.getBoolean("canonicalWrite")&&
            ("unresolved".equals(decision)?"unresolved".equals(result.getString("state"))&&!result.getBoolean("labelSupplied"):
                "independently-adjudicated".equals(result.getString("state"))&&!result.getBoolean("calibrationAccepted")&&
                publicKey.equals(result.getString("ownerPublicKey"))&&grant.getString("consumerNamespace").equals(result.getString("consumer"))),
            "E_INTEGRITY: native reference publication state");
        // The authorized host retains the signed reference receipt, not a
        // UI label or a claim that calibration itself has already succeeded.
        receipts.retain(NexusCorpusClient.copy(result));
        return result;
    }
    private Bitmap original(Context context,NativePackage file,JSONObject prepared,int index,AtomicBoolean cancelled)throws Exception{
        requireActive(cancelled);
        JSONObject presentation=prepared.getJSONObject("presentation");
        String side=index==0?"left":"right";
        JSONObject binding=presentation.getJSONArray("originalBindings").getJSONObject(index);
        JSONObject handle=prepared.getJSONObject("originals").getJSONObject(side);
        JSONObject pin=presentation.getJSONObject("sourcePair").getJSONObject(side);
        String digest=pin.getString("sha256");NexusCorpusClient.digest(digest);
        JSONObject exact=binding.getJSONObject("resource");
        for(String k:new String[]{"namespace","revision","object"})
            NexusCorpusClient.require(exact.getString(k).equals(handle.getString(k)),"E_INTEGRITY: original review handle changed");
        long size=binding.getLong("bytes"),expiry=prepared.getLong("expires");
        NexusCorpusClient.require(size>0&&size<=maximumPreviewBytes&&expiry>now()&&digest.equals(binding.getString("sha256")),
            "E_RESOURCE: exact independent original preview exceeds current grant");
        File spool=File.createTempFile("portrait-review-",".tmp",context.getCacheDir());
        Bitmap image=null;
        try {
            MessageDigest hash=MessageDigest.getInstance("SHA-256");
            try(OutputStream out=new BufferedOutputStream(new FileOutputStream(spool))){
                for(long start=0;start<size;){
                    requireActive(cancelled);
                    if(now()>=expiry)throw new IOException("E_REVOKED: original inspection expired");
                    long end=Math.min(size,start+32768);
                    JSONObject query=NexusCorpusClient.copy(handle).put("method","nativeResourceRead")
                        .put("id",handle.getString("object")).put("retention","export").put("start",start).put("end",end);
                    JSONObject actual=new JSONObject(file.requestDirect(query.toString()));
                    NexusCorpusClient.require(handle.getString("namespace").equals(actual.getString("namespace"))&&
                        handle.getString("revision").equals(actual.getString("revision"))&&handle.getString("object").equals(actual.getString("resource"))&&
                        digest.equals(actual.getString("sha256"))&&actual.getLong("start")==start&&actual.getLong("end")==end,
                        "E_INTEGRITY: actual original range differs from review pin");
                    Object raw=actual.get("bytes");
                    JSONArray values=raw instanceof JSONObject?((JSONObject)raw).getJSONArray("nativeBytes"):(JSONArray)raw;
                    NexusCorpusClient.require(values.length()==end-start,"E_INTEGRITY: incomplete original review range");
                    byte[] bytes=new byte[values.length()];
                    for(int i=0;i<bytes.length;i++){int v=values.getInt(i);if(v<0||v>255)throw new IOException("E_TYPE: original byte");bytes[i]=(byte)v;}
                    hash.update(bytes);out.write(bytes);start=end;
                }
            }
            NexusCorpusClient.require(digest.equals(hex(hash.digest()))&&now()<expiry,
                "E_INTEGRITY: verified complete original bytes under current review rights");
            BitmapFactory.Options opts=new BitmapFactory.Options();opts.inJustDecodeBounds=true;
            BitmapFactory.decodeFile(spool.getAbsolutePath(),opts);
            NexusCorpusClient.require(opts.outWidth>0&&opts.outHeight>0,"E_TYPE: actual original not decodable");
            requireActive(cancelled);
            opts.inSampleSize=1;while((Math.max(opts.outWidth,opts.outHeight)+(long)opts.inSampleSize-1)/opts.inSampleSize>maximumDisplaySide)opts.inSampleSize*=2;
            opts.inJustDecodeBounds=false;opts.inPreferredConfig=Bitmap.Config.ARGB_8888;
            image=BitmapFactory.decodeFile(spool.getAbsolutePath(),opts);
            if(image==null)throw new IOException("E_UNAVAILABLE: actual original preview");
            if(image.getWidth()>maximumDisplaySide||image.getHeight()>maximumDisplaySide||now()>=expiry){
                throw new IOException("E_RESOURCE: original review display bound or expired rights");
            }
            requireActive(cancelled);
            if(!spool.delete())throw new IOException("E_STORAGE: failed to remove private review spool");
            Bitmap verified=image;image=null;return verified;
        }finally{
            if(image!=null)image.recycle();
            if(spool.exists()&&!spool.delete())throw new IOException("E_STORAGE: failed to remove private review spool");
        }
    }
    private Bitmap mask(JSONObject prepared,int index)throws Exception {
        String side=index==0?"left":"right";
        JSONObject presentation=prepared.getJSONObject("presentation");
        JSONObject mask=presentation.getJSONObject("reviewMasks").getJSONObject(side);
        JSONObject region=presentation.getJSONObject("sourcePair").getJSONObject(side);
        JSONArray shape=mask.getJSONArray("shape"),values=mask.getJSONArray("values");
        NexusCorpusClient.require("asterion.grounded-review-mask/2".equals(mask.getString("schema"))&&
            "E08-perception-grid".equals(mask.getString("frame"))&&mask.getString("digest").equals(region.getString("maskDigest"))&&shape.length()==2,
            "E_INTEGRITY: exact assigned review mask frame and geometry");
        int h=shape.getInt(0),w=shape.getInt(1);
        NexusCorpusClient.require(w>0&&h>0&&w<=maximumDisplaySide&&h<=maximumDisplaySide&&(long)w*h==values.length(),
            "E_RESOURCE: exact mask display bound");
        int[] pixels=new int[values.length()];boolean any=false;
        for(int i=0;i<pixels.length;i++){Object v=values.get(i);if(!(v instanceof Boolean))throw new IOException("E_TYPE: binary review mask");
            if((Boolean)v){pixels[i]=Color.WHITE;any=true;}else pixels[i]=Color.BLACK;}
        NexusCorpusClient.require(any,"E_EVIDENCE: nonempty actual subject region");
        return Bitmap.createBitmap(pixels,w,h,Bitmap.Config.ARGB_8888);
    }

    /** Existing PackageView worker and lifetime; not an autonomous authority
     * or a background research/calibration service. */
    final class Pane implements AutoCloseable {
        private final View view;private final NativePackage file;
        private final ExecutorService worker;private final Consumer<Exception> errors;
        private AlertDialog dialog;private final ArrayList<Bitmap> images=new ArrayList<>();
        private boolean closed,busy;private int generation;
        private AtomicBoolean active;
        private void interrupt(){generation++;if(active!=null)active.set(true);file.cancel();}
        Pane(View view,NativePackage file,ExecutorService worker,Consumer<Exception> errors){
            this.view=view;this.file=file;this.worker=worker;this.errors=errors;
        }
        private void clear(){for(Bitmap b:images)b.recycle();images.clear();}
        private TextView label(LinearLayout layout,String value){
            TextView t=new TextView(view.getContext());t.setText(value);t.setTextIsSelectable(true);layout.addView(t);return t;
        }
        private void addImage(LinearLayout layout,Bitmap bitmap){
            images.add(bitmap);ImageView image=new ImageView(view.getContext());image.setAdjustViewBounds(true);
            image.setImageBitmap(bitmap);layout.addView(image,new LinearLayout.LayoutParams(-1,-2));
        }
        void open(){
            if(closed||busy)return;
            try{
                JSONObject plans=grant.getJSONObject("plans");ArrayList<String> ids=new ArrayList<>();
                for(Iterator<String> it=plans.keys();it.hasNext();)ids.add(it.next());
                java.util.Collections.sort(ids);
                NexusCorpusClient.require(!ids.isEmpty(),"E_UNAVAILABLE: no independent reviewer plan assigned");
                String[] labels=new String[ids.size()];for(int i=0;i<labels.length;i++)labels[i]="Assigned pair "+(i+1);
                new AlertDialog.Builder(view.getContext()).setTitle("Independent portrait reference")
                    .setItems(labels,(d,i)->load(ids.get(i))).setNegativeButton("Close",null).show();
            }catch(Exception e){errors.accept(e);}
        }
        private void load(String plan){
            if(closed||busy)return;busy=true;final int token=++generation;
            final AtomicBoolean cancelled=new AtomicBoolean();active=cancelled;
            final Context context=view.getContext().getApplicationContext();
            dialog=new AlertDialog.Builder(view.getContext()).setTitle("Preparing exact independent originals")
                .setMessage("Verifying both originals and the assigned native regions.")
                .setNegativeButton("Cancel",(d,w)->interrupt()).create();dialog.setOnCancelListener(d->interrupt());dialog.show();
            worker.execute(()->{
                ArrayList<Bitmap> ready=new ArrayList<>();
                try{
                    JSONObject p=prepare(file,plan);
                    for(int i=0;i<2;i++){requireActive(cancelled);ready.add(original(context,file,p,i,cancelled));requireActive(cancelled);ready.add(mask(p,i));}
                    requireActive(cancelled);
                    view.post(()->{busy=false;if(closed||token!=generation){for(Bitmap b:ready)b.recycle();return;}
                        if(dialog!=null)dialog.dismiss();show(p,ready);});
                }catch(Exception e){
                    for(Bitmap b:ready)b.recycle();
                    view.post(()->{busy=false;if(closed||token!=generation)return;if(dialog!=null)dialog.dismiss();errors.accept(e);});
                }
            });
        }
        private void show(JSONObject prepared,ArrayList<Bitmap> ready){
            clear();
            try{
                Context c=view.getContext();LinearLayout layout=new LinearLayout(c);layout.setOrientation(1);
                ScrollView scroll=new ScrollView(c);scroll.addView(layout);
                JSONObject p=prepared.getJSONObject("presentation");
                label(layout,"Independent original-pair review. No prediction scores or proposed identity supplied.");
                for(int i=0;i<2;i++){
                    String side=i==0?"left":"right";JSONObject region=p.getJSONObject("sourcePair").getJSONObject(side);
                    label(layout,(i==0?"Original A":"Original B")+" — SHA-256 "+region.getString("sha256"));addImage(layout,ready.get(i*2));
                    label(layout,"Assigned subject region "+region.getLong("region")+" — actual binary E08 perception grid; not an assumed pixel overlay.");
                    addImage(layout,ready.get(i*2+1));
                }
                CheckBox originalCheck=new CheckBox(c);originalCheck.setText("I inspected both original images.");layout.addView(originalCheck);
                CheckBox regionCheck=new CheckBox(c);regionCheck.setText("I inspected both assigned native region masks.");layout.addView(regionCheck);
                EditText rationale=new EditText(c);rationale.setHint("Independent identity reasoning, attribution and uncertainty");layout.addView(rationale);
                RadioGroup choices=new RadioGroup(c);String[] decision={"same","distinct","unresolved"};
                String[] titles={"Same identity","Distinct identities","Unresolved / insufficient evidence"};
                for(int i=0;i<3;i++){RadioButton b=new RadioButton(c);b.setId(View.generateViewId());b.setTag(decision[i]);b.setText(titles[i]);choices.addView(b);}
                layout.addView(choices);
                dialog=new AlertDialog.Builder(c).setTitle("Adjudicate exact original pair").setView(scroll)
                    .setPositiveButton("Sign adjudication",null).setNegativeButton("Close",null).create();
                dialog.setOnDismissListener(d->clear());dialog.show();
                dialog.getButton(AlertDialog.BUTTON_POSITIVE).setOnClickListener(v->{
                    if(busy||closed)return;
                    RadioButton selected=choices.findViewById(choices.getCheckedRadioButtonId());
                    String text=rationale.getText().toString().trim();
                    if(!originalCheck.isChecked()||!regionCheck.isChecked()||selected==null||text.isEmpty()){
                        rationale.setError("Inspect both originals and masks, select a decision, and explain it.");return;
                    }
                    if(prepared.optLong("expires")<=now()){dialog.dismiss();errors.accept(new IOException("E_REVOKED: reopen and inspect a current review grant"));return;}
                    String value=(String)selected.getTag();
                    new AlertDialog.Builder(c).setTitle("Authorize independent adjudication")
                        .setMessage("Sign this exact pair and decision. This does not change canonical identities or accept calibration.")
                        .setPositiveButton("Sign",(d,w)->submit(prepared,value,text))
                        .setNegativeButton("Cancel",null).show();
                });
            }catch(Exception e){for(Bitmap b:ready)if(!b.isRecycled())b.recycle();images.clear();errors.accept(e);}
        }
        private void submit(JSONObject prepared,String decision,String rationale){
            if(closed||busy)return;busy=true;final int token=++generation;
            final AtomicBoolean cancelled=new AtomicBoolean();active=cancelled;
            if(dialog!=null)dialog.dismiss();
            dialog=new AlertDialog.Builder(view.getContext()).setTitle("Signing independent reference")
                .setMessage("Rechecking original rights and exact native adjudication.")
                .setNegativeButton("Interrupt",(d,w)->interrupt()).create();dialog.setOnCancelListener(d->interrupt());dialog.show();
            worker.execute(()->{try{
                JSONObject result=publish(file,prepared,decision,rationale,cancelled);
                view.post(()->{busy=false;if(closed||token!=generation)return;if(dialog!=null)dialog.dismiss();
                    new AlertDialog.Builder(view.getContext()).setTitle("Independent review retained")
                        .setMessage("unresolved".equals(result.optString("state"))?"Unresolved decision retained; no calibration label supplied.":
                            "Signed native reference retained for separately authorized calibration enrollment.")
                        .setPositiveButton("Close",null).show();});
            }catch(Exception e){view.post(()->{busy=false;if(closed||token!=generation)return;if(dialog!=null)dialog.dismiss();errors.accept(e);});}});
        }
        @Override public void close(){closed=true;interrupt();if(dialog!=null)dialog.dismiss();clear();}
    }
}
