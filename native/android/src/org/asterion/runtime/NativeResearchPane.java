package org.asterion.runtime;

import android.app.AlertDialog;
import android.content.Context;
import android.graphics.Bitmap;
import android.graphics.BitmapFactory;
import android.view.View;
import android.widget.*;
import java.io.IOException;
import java.io.InputStream;
import java.util.ArrayList;
import java.util.UUID;
import java.util.concurrent.ExecutorService;
import java.util.function.Consumer;
import org.json.JSONArray;
import org.json.JSONObject;

/** Owner-facing research inside the existing native document workspace.
 * Decisions are bound to the displayed proposal and exact durable sequence.
 * No generated thumbnail, search label or UI inference verifies an identity. */
final class NativeResearchPane implements AutoCloseable {
    private final View view;
    private final NativePackage file;
    private final ExecutorService worker;
    private final Consumer<Exception> failure;
    private AlertDialog dialog;
    private LinearLayout body;
    private JSONObject state;
    private int candidateIndex,portraitIndex,displayGeneration;
    private boolean closed,busy;
    private Bitmap displayed;
    private ImageView image;
    private String viewedHash;
    private Button includeChoice;
    private boolean previewPending;
    NativeResearchPane(View view,NativePackage file,ExecutorService worker,Consumer<Exception> failure){
        this.view=view;this.file=file;this.worker=worker;this.failure=failure;
    }
    private Context context(){return view.getContext();}
    private LinearLayout column(){LinearLayout layout=new LinearLayout(context());layout.setOrientation(1);return layout;}
    private TextView text(LinearLayout layout,String value){TextView t=new TextView(context());t.setText(value);t.setTextIsSelectable(true);layout.addView(t);return t;}
    private Button button(LinearLayout layout,String label,Runnable action){Button b=new Button(context());b.setAllCaps(false);b.setText(label);b.setOnClickListener(v->action.run());layout.addView(b);return b;}
    private EditText field(LinearLayout layout,String hint){EditText e=new EditText(context());e.setSingleLine(true);e.setHint(hint);layout.addView(e);return e;}
    private static JSONArray rows(JSONObject value,String name){JSONArray a=value==null?null:value.optJSONArray(name);return a==null?new JSONArray():a;}
    private static JSONObject obj(JSONObject value,String name){JSONObject o=value==null?null:value.optJSONObject(name);return o==null?new JSONObject():o;}
    private static JSONObject copy(JSONObject value)throws Exception{return new JSONObject(value.toString());}
    private void error(Exception e){if(!closed)failure.accept(e);}
    private JSONObject request(JSONObject request)throws Exception{
        JSONObject result=new JSONObject(file.request(request.put("method","nativeResearch").toString()));
        if(!"asterion.native-research/1".equals(result.optString("protocol"))||!request.getString("run").equals(result.optString("run")))
            throw new IOException("E_INTEGRITY: exact native research result");
        return result;
    }
    void open(){
        if(closed||!file.hasResearchWorkspace())return;
        LinearLayout form=column();EditText ref=field(form,"Series title or exact SE identifier"),locale=field(form,"Research language/locale");
        locale.setText("en");EditText resume=field(form,"Existing research run ID (to reopen)");
        new AlertDialog.Builder(context()).setTitle("Series and Character research").setView(form)
            .setPositiveButton("Add series",(d,w)->start("add-series",ref.getText().toString(),locale.getText().toString(),null))
            .setNeutralButton("Update Characters",(d,w)->start("update-characters",ref.getText().toString(),locale.getText().toString(),null))
            .setNegativeButton("Reopen run",(d,w)->start(null,null,null,resume.getText().toString())).show();
    }
    private void start(String mode,String reference,String locale,String retained){
        if(busy||closed)return;busy=true;
        worker.execute(()->{try{
            JSONObject q=new JSONObject().put("run",retained==null?"research-"+UUID.randomUUID():retained).put("operation",retained==null?"start":"inspect");
            if(retained==null){q.put("mode",mode).put("reference",reference).put("locale",locale);if("update-characters".equals(mode))q.put("series",reference);}
            JSONObject actual=request(q);view.post(()->{busy=false;show(actual);});
        }catch(Exception e){view.post(()->{busy=false;error(e);});}});
    }
    void show(JSONObject actual){
        if(closed)return;
        if(dialog!=null)dialog.dismiss();state=actual;candidateIndex=0;portraitIndex=0;
        ScrollView scroll=new ScrollView(context());body=column();scroll.addView(body);
        dialog=new AlertDialog.Builder(context()).setTitle("Native research and owner selection").setView(scroll).setNegativeButton("Close",null).create();
        dialog.setOnDismissListener(d->{displayGeneration++;clearImage();});render();dialog.show();
    }
    private void clearImage(){viewedHash=null;includeChoice=null;previewPending=false;if(image!=null)image.setImageDrawable(null);image=null;if(displayed!=null){displayed.recycle();displayed=null;}}
    private void send(String operation,JSONObject fields){
        if(closed||busy||state==null)return;
        final JSONObject q;
        try{q=fields==null?new JSONObject():copy(fields);q.put("operation",operation).put("run",state.getString("run"))
            .put("expectedSequence",state.getLong("sequence")).put("proposalDigest",state.opt("proposalDigest"));}
        catch(Exception e){error(e);return;}
        busy=true;render();
        worker.execute(()->{try{
            JSONObject actual=request(q);
            view.post(()->{busy=false;if(closed||dialog==null||!dialog.isShowing())return;state=actual;render();});
        }catch(Exception e){view.post(()->{busy=false;if(closed)return;error(e);if(dialog!=null&&dialog.isShowing())render();});}});
    }
    private Button action(String title,Runnable run){Button b=button(body,title,run);b.setEnabled(!busy);return b;}
    private void confirm(String title,String message,Runnable run){new AlertDialog.Builder(context()).setTitle(title).setMessage(message).setPositiveButton("Confirm",(d,w)->run.run()).setNegativeButton("Cancel",null).show();}
    private void render(){
        displayGeneration++;clearImage();if(body==null)return;body.removeAllViews();
        String phase=state.optString("phase");text(body,"Run "+state.optString("run")+" · "+phase+" · "+state.optLong("sequence"));
        text(body,obj(state,"objective").optString("reference"));
        if(busy){text(body,"Working on the next bounded native stage.");button(body,"Interrupt stage",file::cancel);return;}
        if("review".equals(phase)){
            JSONObject proposal=obj(state,"proposal");JSONArray candidates=rows(proposal,"candidates");
            if(candidates.length()>0){
                candidateIndex=Math.min(candidateIndex,candidates.length()-1);
                JSONObject candidate=candidates.optJSONObject(candidateIndex);JSONArray portraits=rows(candidate,"portraits");
                portraitIndex=Math.min(portraitIndex,Math.max(0,portraits.length()-1));
                JSONObject portrait=portraits.optJSONObject(portraitIndex);
                text(body,"Character "+(candidateIndex+1)+" of "+candidates.length());
                if(portrait!=null){
                    image=new ImageView(context());image.setAdjustViewBounds(true);image.setMaxHeight(640);body.addView(image,new LinearLayout.LayoutParams(-1,-2));
                    TextView visual=text(body,"Reading actual retained original…");
                    previewPending=true;preview(portrait,image,visual,displayGeneration);
                    text(body,"Original "+(portraitIndex+1)+" of "+portraits.length()+" · "+(portrait.optBoolean("identityVerified")?"native identity witness":"identity unverified"));
                    if(file.hasResearchCalibration())action("Prepare independent calibration case",()->calibrationCases(candidate,portrait));
                    if(portraits.length()>1){
                        action("Previous original",()->{portraitIndex=(portraitIndex+portraits.length()-1)%portraits.length();render();});
                        action("Next original",()->{portraitIndex=(portraitIndex+1)%portraits.length();render();});
                    }
                }else text(body,"No original portrait available. Visual identity is unresolved.");
                text(body,candidate.optString("name")+" · "+candidate.optString("classification","unresolved"));
                text(body,"Affiliations: "+candidate.opt("affiliations")+"\nContinuity: "+candidate.opt("continuity")+"\nIdentity: "+candidate.opt("identityConfidence"));
                text(body,"Owner decision: "+obj(state,"decisions").optString(candidate.optString("key"),"undecided"));
                if(candidate.optBoolean("previouslyExcluded"))text(body,"Previously excluded by the owner; current selection remains explicit.");
                // The exact original must finish loading (or fail
                // explicitly) before an inclusion choice becomes available.
                includeChoice=action("Include — choose identity",()->chooseIdentity(candidate,portrait));
                includeChoice.setEnabled(!busy&&!previewPending);
                action("Exclude",()->confirm("Exclude Character",candidate.optString("name"),()->select(candidate,"exclude",null)));
                action("Undecided",()->select(candidate,"undecided",null));
                action("Inspect source assertions and conflicts",()->new AlertDialog.Builder(context()).setTitle("Retained evidence")
                    .setMessage(String.valueOf(candidate.opt("evidence"))+"\nUnresolved: "+candidate.opt("unresolved")).setPositiveButton("Close",null).show());
                action("Previous Character",()->{candidateIndex=(candidateIndex+candidates.length()-1)%candidates.length();portraitIndex=0;render();});
                action("Next Character",()->{candidateIndex=(candidateIndex+1)%candidates.length();portraitIndex=0;render();});
            }
            JSONArray stale=rows(state,"staleSelections");
            if(stale.length()>0){
                text(body,"Changed roster evidence requires renewed selection: "+stale.length());
                action("Withdraw a prior changed selection",()->{
                    ArrayList<String> keys=new ArrayList<>();for(int i=0;i<stale.length();i++)keys.add(stale.optString(i));
                    choose("Withdraw previous decision",keys,index->{try{select(new JSONObject().put("key",keys.get(index)),"undecided",null);}catch(Exception e){error(e);}});
                });
            }
            text(body,"Series placement: "+state.opt("placementDecision"));
            action("Choose canonical series placement",this::placement);
            action("Continue investigation",()->send("continueResearch",null));
            action("Submit reviewed roster",()->confirm("Submit owner selection","Freeze only the reviewed decisions and placement. Undecided identities are not included.",()->send("submit",null)));
        }else if("admitted".equals(phase)||"complete".equals(phase)){
            text(body,"Admission: "+state.opt("admission"));
            if(state.optBoolean("constructionQueueRenewalRequired"))action("Renew original construction grants",()->send("advance",null));
        }else if("approved".equals(phase)||"admitting".equals(phase)){
            text(body,"Signed owner selection retained. Canonical admission is a separate authorized operation.");
            action("Continue canonical admission",()->send("admit",null));
            action("Restore research evidence",()->send("advance",null));
        }else if(!"cancelled".equals(phase)){
            action("Advance research",()->send("advance",null));
            if("investigating".equals(phase)&&state.optJSONObject("proposal")!=null)action("Review current proposal",()->send("review",null));
            if(!"submitted".equals(phase))action("Cancel research",()->confirm("Cancel research","Keep the durable history; cancel this unsubmitted investigation.",()->send("cancel",null)));
        }
        action("Refresh",()->send("inspect",null));
    }
    private void choose(String title,ArrayList<String> labels,Consumer<Integer> selection){
        if(labels.isEmpty()){error(new IOException("No actual supported alternatives"));return;}
        new AlertDialog.Builder(context()).setTitle(title).setItems(labels.toArray(new String[0]),(d,w)->selection.accept(w)).setNegativeButton("Cancel",null).show();
    }
    private void select(JSONObject candidate,String decision,JSONObject choice){
        try{JSONObject q=new JSONObject().put("decision",decision).put("keys",new JSONArray().put(candidate.getString("key")));
            if(choice!=null)q.put("identityChoices",new JSONObject().put(candidate.getString("key"),choice));send("select",q);
        }catch(Exception e){error(e);}
    }
    private void calibrationCases(JSONObject candidate,JSONObject portrait){
        if(closed||busy||state==null||!file.hasResearchCalibration()||portrait==null)return;
        final JSONObject selected;
        try{selected=new JSONObject().put("run",state.getString("run")).put("expectedSequence",state.getLong("sequence"))
            .put("candidate",candidate.getString("key")).put("originalSha256",portrait.getJSONObject("source").getString("sha256"));}
        catch(Exception e){error(e);return;}
        busy=true;render();
        worker.execute(()->{try{
            JSONObject cases=file.researchCalibrationCases(selected);
            JSONArray entries=cases.getJSONArray("cases");
            view.post(()->{
                busy=false;if(closed||dialog==null||!dialog.isShowing())return;render();
                if(entries.length()==0){new AlertDialog.Builder(context()).setTitle("No retained calibration comparison")
                    .setMessage("An actual cross-original measured comparison with retained grounded regions is required. No label or prediction has been invented.")
                    .setPositiveButton("Close",null).show();return;}
                ArrayList<String> labels=new ArrayList<>();
                for(int i=0;i<entries.length();i++){
                    JSONObject row=entries.optJSONObject(i),pair=obj(row,"sourcePair");
                    String left=obj(pair,"left").optString("sha256"),right=obj(pair,"right").optString("sha256");
                    labels.add("Pair "+(i+1)+" · "+left.substring(0,Math.min(12,left.length()))+" / "+right.substring(0,Math.min(12,right.length())));
                }
                choose("Select exact measured original pair",labels,index->{
                    JSONObject row=entries.optJSONObject(index);if(row==null)return;
                    confirm("Separate calibration authorization","Transfer this retained unadjudicated comparison and prepare the independent original-pair review without supplying scores or a label. The trusted host must separately authorize both originals.",
                        ()->transferCalibration(selected,row));
                });
            });
        }catch(Exception e){view.post(()->{busy=false;if(closed)return;error(e);if(dialog!=null&&dialog.isShowing())render();});}});
    }
    private void transferCalibration(JSONObject selection,JSONObject row){
        if(closed||busy||state==null||dialog==null||!dialog.isShowing())return;
        final JSONObject selected;
        try{
            if(!state.getString("run").equals(selection.getString("run"))||state.getLong("sequence")!=selection.getLong("expectedSequence"))
                throw new IOException("E_CONFLICT: inspect the current original comparison again");
            selected=copy(selection).put("comparison",row.getString("comparison"));
        }catch(Exception e){error(e);return;}
        busy=true;render();
        worker.execute(()->{try{
            file.transferResearchCalibration(selected);
            JSONObject actual=request(new JSONObject().put("run",selected.getString("run")).put("operation","inspect"));
            view.post(()->{busy=false;if(closed||dialog==null||!dialog.isShowing())return;state=actual;render();
                new AlertDialog.Builder(context()).setTitle("Independent review required")
                    .setMessage("The measured prediction and score-free review material were transferred to their separate authorized sinks. Calibration is not accepted and no canonical identity was changed.")
                    .setPositiveButton("Close",null).show();});
        }catch(Exception e){
            JSONObject recovered=null;
            try{recovered=request(new JSONObject().put("run",selected.getString("run")).put("operation","inspect"));}catch(Exception ignored){}
            final JSONObject actual=recovered;
            view.post(()->{busy=false;if(closed)return;if(actual!=null)state=actual;error(e);if(dialog!=null&&dialog.isShowing())render();});
        }});
    }

    private void chooseIdentity(JSONObject candidate,JSONObject portrait){
        JSONArray matches=rows(obj(candidate,"canonicalMatches"),"entries");ArrayList<String> labels=new ArrayList<>();ArrayList<JSONObject> choices=new ArrayList<>();
        try{
            for(int i=0;i<matches.length();i++){JSONObject match=matches.getJSONObject(i);if("retired".equals(match.optString("lifecycle")))continue;
                labels.add("Existing "+match.getString("canonicalId")+" · "+match.optString("canonicalName"));
                choices.add(new JSONObject().put("mode","existing").put("canonicalId",match.getString("canonicalId")));}
            labels.add(matches.length()>0?"New distinct Character — not any listed identity":"New Character");
            choices.add(new JSONObject().put("mode","new").put("distinctFromMatches",matches.length()>0));
            choose("Select exact identity",labels,index->{try{
                JSONObject choice=choices.get(index);JSONObject witness=obj(portrait,"nativeIdentityWitness");JSONObject source=obj(portrait,"source");
                boolean seen=portrait!=null&&source.optString("sha256").equals(viewedHash);
                boolean compatible=seen&&portrait.optBoolean("identityVerified")&&witness.optBoolean("identityVerified")&&
                    ("existing".equals(choice.optString("mode"))?choice.optString("canonicalId").equals(witness.optString("identity"))&&"independent-canonical-Character".equals(witness.optString("verificationKind")):
                    "provisional-independent-reference".equals(witness.optString("verificationKind"))&&candidate.optString("key").equals(witness.optString("provisionalCandidate")));
                if(portrait!=null)choice.put("portraitSha256",source.getString("sha256"));
                if(seen)choice.put("portraitInspection",new JSONObject().put("state","owner-attested-original-preview")
                    .put("sha256",source.getString("sha256")).put("receipt",portrait.get("receipt")).put("resource",source.getJSONObject("resource")));
                if(!compatible){choice.put("acknowledgeUnverifiedPortrait",true);
                    confirm("Unresolved visual evidence","This original is not independently verified for the chosen identity, or was not available to inspect. Inclusion does not verify it.",()->select(candidate,"include",choice));}
                else confirm("Include reviewed Character",candidate.optString("name")+" · "+labels.get(index),()->select(candidate,"include",choice));
            }catch(Exception e){error(e);}});
        }catch(Exception e){error(e);}
    }
    private void placement(){
        JSONObject proposal=obj(obj(state,"proposal"),"placement"),objective=obj(state,"objective");
        JSONArray matches=rows(obj(proposal,"canonicalMatches"),"entries"),names=rows(proposal,"names");ArrayList<String> labels=new ArrayList<>();ArrayList<JSONObject> choices=new ArrayList<>();
        try{
            if("update-characters".equals(objective.optString("mode"))){labels.add("Existing "+objective.getString("seriesScope"));choices.add(new JSONObject().put("mode","existing").put("canonicalId",objective.getString("seriesScope")));}
            else {
                for(int i=0;i<matches.length();i++){JSONObject m=matches.getJSONObject(i);if("retired".equals(m.optString("lifecycle")))continue;
                    labels.add("Existing "+m.getString("canonicalId")+" · "+m.optString("canonicalName"));choices.add(new JSONObject().put("mode","existing").put("canonicalId",m.getString("canonicalId")));}
                for(int i=0;i<names.length();i++){String name=names.getString(i);
                    labels.add("New distinct franchise root: "+name);choices.add(new JSONObject().put("mode","new-root").put("name",name).put("aliases",new JSONArray()).put("distinctFromMatches",matches.length()>0));
                    labels.add("New child series: "+name);choices.add(new JSONObject().put("mode","new-child").put("name",name).put("aliases",new JSONArray()).put("distinctFromMatches",matches.length()>0));}
            }
            choose("Canonical series placement",labels,i->{JSONObject c=choices.get(i);if("new-child".equals(c.optString("mode")))childPlacement(c,proposal);else confirm("Confirm placement",labels.get(i),()->place(c));});
        }catch(Exception e){error(e);}
    }
    private void childPlacement(JSONObject choice,JSONObject proposal){
        JSONArray related=rows(obj(proposal,"relatedCanonicalMatches"),"entries"),relations=rows(proposal,"relations");
        ArrayList<String> roots=new ArrayList<>();ArrayList<String> ids=new ArrayList<>();
        for(int i=0;i<related.length();i++){JSONObject r=related.optJSONObject(i);if(r==null||"retired".equals(r.optString("lifecycle")))continue;
            String id=r.optString("franchise");if(!id.isEmpty()&&!ids.contains(id)){ids.add(id);roots.add(id+" · via "+r.optString("canonicalName"));}}
        choose("Franchise root",roots,i->{ArrayList<String> labels=new ArrayList<>();ArrayList<Integer> indices=new ArrayList<>();
            for(int j=0;j<relations.length();j++){JSONObject relation=relations.optJSONObject(j);if(relation!=null&&!relation.optBoolean("contested")){labels.add(relation.optString("role")+" · "+relation.opt("subject")+" → "+relation.opt("object"));indices.add(j);}}
            choose("Actual supporting relationship",labels,j->{try{choice.put("parentId",ids.get(i)).put("relation",indices.get(j));
                confirm("Confirm child placement",choice.optString("name")+" in "+roots.get(i),()->place(choice));}catch(Exception e){error(e);}});
        });
    }
    private void place(JSONObject choice){try{send("placement",new JSONObject().put("placement",choice));}catch(Exception e){error(e);}}
    /** Stream only the exact authorized original in small native range reads.
     * Decode bounds first and subsample before allocating a display bitmap. */
    private final class OriginalStream extends InputStream {
        final JSONObject source,handle;final long size;long position;byte[] chunk=new byte[0];int offset;
        final java.security.MessageDigest digest=java.security.MessageDigest.getInstance("SHA-256");
        OriginalStream(JSONObject source)throws Exception{this.source=source;handle=source.getJSONObject("resource");size=source.getLong("bytes");
            if(size<=0||size>32L*1024*1024||source.getLong("expires")<=System.currentTimeMillis()/1000)throw new IOException("Original exceeds the preview budget or needs renewed rights");}
        private boolean refill()throws IOException{
            if(position>=size)return false;
            try{
                if(source.getLong("expires")<=System.currentTimeMillis()/1000)throw new IOException("Original access expired");
                long end=Math.min(size,position+32768);
                JSONObject q=copy(handle).put("method","nativeResourceRead").put("id",handle.getString("object")).put("start",position).put("end",end);
                JSONObject result=new JSONObject(file.request(q.toString()));
                if(!handle.getString("namespace").equals(result.optString("namespace"))||!handle.getString("revision").equals(result.optString("revision"))||
                    !handle.getString("object").equals(result.optString("resource"))||!source.getString("sha256").equals(result.optString("sha256"))||
                    result.getLong("start")!=position||result.getLong("end")!=end)throw new IOException("E_INTEGRITY: original range changed");
                JSONArray bytes=result.getJSONArray("bytes");if(bytes.length()!=end-position)throw new IOException("E_INTEGRITY: incomplete original range");
                chunk=new byte[bytes.length()];for(int i=0;i<chunk.length;i++){int v=bytes.getInt(i);if(v<0||v>255)throw new IOException("Invalid byte");chunk[i]=(byte)v;}
                digest.update(chunk);position=end;offset=0;return true;
            }catch(IOException e){throw e;}catch(Exception e){throw new IOException("Original preview unavailable",e);}
        }
        void verifyComplete()throws IOException{
            while(position<size){if(Thread.currentThread().isInterrupted())throw new IOException("Cancelled original inspection");if(!refill())break;}
            byte[] actual=digest.digest();StringBuilder text=new StringBuilder(64);
            for(byte value:actual){int v=value&255;text.append(Character.forDigit(v>>>4,16)).append(Character.forDigit(v&15,16));}
            if(position!=size||!text.toString().equals(source.optString("sha256"))||source.optLong("expires")<=System.currentTimeMillis()/1000)
                throw new IOException("E_INTEGRITY: displayed original did not match the complete retained source under current rights");
        }
        @Override public int read()throws IOException{if(offset==chunk.length&&!refill())return -1;return chunk[offset++]&255;}
        @Override public int read(byte[] out,int start,int length)throws IOException{
            if(length==0)return 0;if(offset==chunk.length&&!refill())return -1;
            int n=Math.min(length,chunk.length-offset);System.arraycopy(chunk,offset,out,start,n);offset+=n;return n;
        }
    }
    private void preview(JSONObject portrait,ImageView target,TextView status,int generation){
        worker.execute(()->{Bitmap bitmap=null;String problem=null;String hash=null;
            try{
                JSONObject source=portrait.getJSONObject("source");hash=source.getString("sha256");
                BitmapFactory.Options options=new BitmapFactory.Options();options.inJustDecodeBounds=true;
                try(InputStream in=new OriginalStream(source)){BitmapFactory.decodeStream(in,null,options);}
                if(options.outWidth<1||options.outHeight<1)throw new IOException("Original is not a decodable image");
                options.inSampleSize=1;while(Math.max(options.outWidth,options.outHeight)/(long)options.inSampleSize>768)options.inSampleSize*=2;
                options.inJustDecodeBounds=false;options.inPreferredConfig=Bitmap.Config.ARGB_8888;
                try(OriginalStream in=new OriginalStream(source)){bitmap=BitmapFactory.decodeStream(in,null,options);in.verifyComplete();}
                if(bitmap==null||bitmap.getWidth()>1536||bitmap.getHeight()>1536)throw new IOException("Bounded original preview unavailable");
            }catch(Exception e){problem=e.getMessage();if(bitmap!=null){bitmap.recycle();bitmap=null;}}
            final Bitmap result=bitmap;final String reason=problem,actualHash=hash;
            view.post(()->{if(closed||generation!=displayGeneration||dialog==null||!dialog.isShowing()){if(result!=null)result.recycle();return;}
                previewPending=false;if(includeChoice!=null)includeChoice.setEnabled(!busy);
                if(result!=null){displayed=result;target.setImageBitmap(result);viewedHash=actualHash;status.setText("Actual original · "+actualHash);}
                else status.setText("Original unavailable for preview: "+reason);});
        });
    }
    @Override public void close(){closed=true;displayGeneration++;if(dialog!=null)dialog.dismiss();clearImage();}
}
