package org.asterion.runtime;

import android.app.AlertDialog;
import android.content.Context;
import android.graphics.Bitmap;
import android.graphics.BitmapFactory;
import android.view.View;
import android.widget.*;
import java.io.Closeable;
import java.io.File;
import java.io.FileOutputStream;
import java.io.IOException;
import java.security.MessageDigest;
import java.util.ArrayList;
import java.util.Locale;
import java.util.UUID;
import java.util.concurrent.ExecutorService;
import java.util.function.Consumer;
import org.json.JSONArray;
import org.json.JSONObject;

/** Contextual E09 workspace. The durable native report is the only proposal,
 * selection and admission authority. UI preferences cannot assign CH/SE IDs. */
final class NativeResearchPane implements Closeable {
    private static final String PROTOCOL="asterion.native-research/1";
    private static final int PAGE=8;
    private static final long PREVIEW_BYTES=32L*1024*1024;
    private final View view;
    private final NativePackage file;
    private final ExecutorService worker;
    private final Consumer<Exception> failure;
    private volatile boolean closed;
    private AlertDialog launch;
    private Panel current;
    NativeResearchPane(View view,NativePackage file,ExecutorService worker,Consumer<Exception> failure){
        this.view=view;this.file=file;this.worker=worker;this.failure=failure;
    }
    private Context context(){return view.getContext();}
    private LinearLayout column(){LinearLayout layout=new LinearLayout(context());layout.setOrientation(1);return layout;}
    private TextView text(LinearLayout layout,String value){
        TextView t=new TextView(context());t.setText(value);t.setTextIsSelectable(true);layout.addView(t);return t;
    }
    private Button button(LinearLayout layout,String title,Runnable run){
        Button b=new Button(context());b.setAllCaps(false);b.setText(title);b.setOnClickListener(v->run.run());layout.addView(b);return b;
    }
    private EditText field(LinearLayout layout,String label,String initial){
        text(layout,label);EditText e=new EditText(context());e.setSingleLine(true);e.setText(initial);e.setContentDescription(label);layout.addView(e);return e;
    }
    private CheckBox checkbox(LinearLayout layout,String label,boolean checked){
        CheckBox b=new CheckBox(context());b.setText(label);b.setChecked(checked);layout.addView(b);return b;
    }
    private Spinner spinner(LinearLayout layout,String label,ArrayList<String> labels){
        text(layout,label);Spinner s=new Spinner(context());ArrayAdapter<String> a=new ArrayAdapter<>(context(),android.R.layout.simple_spinner_item,labels);
        a.setDropDownViewResource(android.R.layout.simple_spinner_dropdown_item);s.setAdapter(a);s.setContentDescription(label);layout.addView(s);return s;
    }
    private static JSONArray rows(JSONObject value,String name){JSONArray a=value==null?null:value.optJSONArray(name);return a==null?new JSONArray():a;}
    private static JSONObject object(JSONObject value,String name){JSONObject a=value==null?null:value.optJSONObject(name);return a==null?new JSONObject():a;}
    private static JSONObject copy(JSONObject value)throws Exception{return new JSONObject(value.toString());}
    private static String hex(byte[] bytes){StringBuilder s=new StringBuilder(bytes.length*2);for(byte b:bytes)s.append(String.format(Locale.ROOT,"%02x",b&255));return s.toString();}
    private void error(Exception e){if(!closed)failure.accept(e);}
    private JSONObject request(JSONObject scope,String run,String operation,JSONObject fields)throws Exception{
        JSONObject q=new JSONObject().put("method","nativeResearch").put("operation",operation).put("run",run)
            .put("namespace",scope.getString("namespace")).put("consumerRevision",scope.getString("revision"));
        if(fields!=null)for(java.util.Iterator<String> it=fields.keys();it.hasNext();){String key=it.next();q.put(key,fields.get(key));}
        JSONObject result=new JSONObject(file.request(q.toString()));
        if(!PROTOCOL.equals(result.optString("protocol"))||!run.equals(result.optString("run"))||result.optLong("sequence",-1)<0)
            throw new IOException("E_INTEGRITY: actual research checkpoint identity");
        return result;
    }
    void open(JSONObject scope){
        if(closed)return;
        try{
            if(!"asterion.research-view/1".equals(scope.optString("protocol"))||!scope.optBoolean("available"))throw new IOException("Actual E09 research capability is unavailable.");
            if(launch!=null)launch.dismiss();if(current!=null)current.dialog.dismiss();
            final JSONObject pinned=copy(scope);
            LinearLayout content=column();ArrayList<String> modes=new ArrayList<>();modes.add("Investigate a new series");modes.add("Update characters in an existing SE");
            Spinner mode=spinner(content,"Research objective",modes);
            EditText reference=field(content,"Series title or exact existing SE identifier","");
            EditText locale=field(content,"Evidence language",Locale.getDefault().toLanguageTag());
            EditText previous=field(content,"Resume existing research run (optional)","");
            TextView detail=text(content,"Research suggestions are not owner decisions. Canonical admission is a separate authorized operation.");
            ScrollView scroll=new ScrollView(context());scroll.addView(content);
            AlertDialog dialog=new AlertDialog.Builder(context()).setTitle("Series and character research").setView(scroll).setNegativeButton("Close",null).setPositiveButton("Open research",null).create();
            launch=dialog;
            dialog.setOnDismissListener(d->{if(launch==dialog)launch=null;});
            dialog.setOnShowListener(d->dialog.getButton(AlertDialog.BUTTON_POSITIVE).setOnClickListener(v->{
                String resume=previous.getText().toString().trim(),value=reference.getText().toString().trim(),language=locale.getText().toString().trim();
                boolean update=mode.getSelectedItemPosition()==1;
                if(resume.isEmpty()&&(value.isEmpty()||language.isEmpty())){detail.setText("Enter the actual series reference and evidence language.");return;}
                String run=resume.isEmpty()?"research-"+UUID.randomUUID():resume;
                dialog.getButton(AlertDialog.BUTTON_POSITIVE).setEnabled(false);
                worker.execute(()->{try{
                    JSONObject fields=new JSONObject();
                    if(resume.isEmpty()){fields.put("mode",update?"update-characters":"add-series").put("reference",value).put("locale",language);
                        if(update)fields.put("series",value);}
                    JSONObject result=request(pinned,run,resume.isEmpty()?"start":"inspect",fields);
                    view.post(()->{if(closed||launch!=dialog)return;dialog.dismiss();show(pinned,result);});
                }catch(Exception e){view.post(()->{if(!closed&&launch==dialog){dialog.getButton(AlertDialog.BUTTON_POSITIVE).setEnabled(true);detail.setText(String.valueOf(e.getMessage()));}});}});
            }));dialog.show();
        }catch(Exception e){error(e);}
    }
    void show(JSONObject scope,JSONObject report){
        if(closed)return;
        try{if(current!=null)current.dialog.dismiss();current=new Panel(copy(scope),report);current.dialog.show();}
        catch(Exception e){error(e);}
    }
    @Override public void close(){closed=true;if(launch!=null)launch.dismiss();if(current!=null){current.dialog.dismiss();current=null;}}
    private final class Panel {
        final JSONObject scope;
        final String run;
        final AlertDialog dialog;
        final LinearLayout body,controls,placement,roster;
        final TextView status,detail;
        JSONObject report;
        int offset=0;
        volatile long generation=0;
        volatile boolean active=true;
        boolean busy=false;
        Panel(JSONObject scope,JSONObject actual)throws Exception{
            this.scope=scope;this.run=actual.getString("run");this.report=actual;
            body=column();status=text(body,"");detail=text(body,"");controls=column();body.addView(controls);
            placement=column();body.addView(placement);roster=column();body.addView(roster);
            ScrollView scroll=new ScrollView(context());scroll.addView(body);
            dialog=new AlertDialog.Builder(context()).setTitle("Series and character research").setView(scroll).setNegativeButton("Close",null).create();
            dialog.setOnDismissListener(d->{active=false;generation++;if(current==this)current=null;});draw();
        }
        boolean live(){return active&&!closed;}
        void change(String op,JSONObject fields){
            if(!live()||busy)return;
            try{
                JSONObject pinned=fields==null?new JSONObject():copy(fields);
                if(!"inspect".equals(op))pinned.put("expectedSequence",report.getLong("sequence"));
                if("select".equals(op)||"placement".equals(op)||"submit".equals(op))pinned.put("proposalDigest",report.getString("proposalDigest"));
                busy=true;setControls(false);detail.setText("Applying the selected native research operation.");
                worker.execute(()->{try{
                    JSONObject next=request(scope,run,op,pinned);
                    view.post(()->{if(!live())return;busy=false;report=next;try{draw();}catch(Exception e){error(e);}});
                }catch(Exception e){view.post(()->{if(live()){busy=false;redraw();detail.setText(String.valueOf(e.getMessage()));}});}});
            }catch(Exception e){error(e);}
        }
        void setControls(boolean enabled){enableTree(controls,enabled);enableTree(placement,enabled);enableTree(roster,enabled);}
        void enableTree(LinearLayout layout,boolean enabled){
            for(int i=0;i<layout.getChildCount();i++){View v=layout.getChildAt(i);if(v instanceof LinearLayout)enableTree((LinearLayout)v,enabled);else if(v instanceof Button||v instanceof Spinner||v instanceof CheckBox)v.setEnabled(enabled);}
        }
        void draw()throws Exception{
            if(!live())return;generation++;controls.removeAllViews();placement.removeAllViews();roster.removeAllViews();
            String phase=report.optString("phase");JSONObject objective=object(report,"objective"),proposal=object(report,"proposal");
            status.setText(objective.optString("reference")+" · "+phase+"\nRun: "+run+" · checkpoint "+report.getLong("sequence"));
            String message=report.optBoolean("knowledgeOperationallyAdmitted")?"Native report records operational Knowledge admission.":"Research and owner decisions do not themselves establish operational Knowledge.";
            if(report.optBoolean("boundedFrontierExhausted"))message+="\nThe bounded investigation frontier is exhausted, not a proof of complete research.";
            if(!report.isNull("boundedStop"))message+="\n"+report.opt("boundedStop");
            if("awaiting-host".equals(phase))message+="\nWaiting for the opening host's authenticated discovery/acquisition receipt.";
            JSONObject admission=object(report,"admission");if(!admission.isNull("blocked"))message+="\nCanonical admission: "+admission.opt("blocked");
            if(report.optBoolean("recoveryRequiresReplan"))message+="\nOriginal-source recovery requires replanning before owner review.";
            if(report.optBoolean("constructionQueueRenewalRequired"))message+="\nConstruction queue source authority must be renewed.";
            detail.setText(message);
            if(rows(report,"sourceRecovery").length()>0)text(placement,"Retained source recovery: "+rows(report,"sourceRecovery").toString());
            if(rows(report,"withdrawnSelections").length()>0)text(placement,"Withdrawn selections: "+rows(report,"withdrawnSelections").toString());
            button(controls,"Refresh retained checkpoint",()->change("inspect",null));
            if("investigating".equals(phase)){button(controls,"Investigate next native step",()->change("advance",null));
                if(!report.isNull("proposal")&&!report.optBoolean("recoveryRequiresReplan"))button(controls,"Review current evidence",()->change("review",null));}
            if("review".equals(phase)){
                button(controls,"Continue investigating",()->change("continueResearch",null));
                if(scope.optBoolean("ownerSubmission")){
                    Button submit=button(controls,"Authorize reviewed series and roster",()->new AlertDialog.Builder(context()).setTitle("Submit owner decisions")
                        .setMessage("Authorize only the retained inclusion and exclusion decisions and the selected series placement. Unreviewed candidates remain undecided. Canonical admission is separate.")
                        .setNegativeButton("Back",null).setPositiveButton("Authorize",(d,w)->change("submit",null)).show());
                    submit.setEnabled(!report.isNull("placementDecision")&&rows(report,"staleSelections").length()==0&&!report.optBoolean("recoveryRequiresReplan"));
                }
            }
            if("submitted".equals(phase))button(controls,"Record authorized selection and learn preferences",()->change("advance",null));
            if(("approved".equals(phase)||"admitting".equals(phase))&&scope.optBoolean("canonicalAdmission"))
                button(controls,"Continue authorized canonical admission",()->change("admit",null));
            if("investigating".equals(phase)||"review".equals(phase)||"awaiting-host".equals(phase))
                button(controls,"Cancel investigation",()->new AlertDialog.Builder(context()).setTitle("Cancel investigation?").setMessage("Retained evidence and previous decisions are not silently replaced.")
                    .setNegativeButton("Back",null).setPositiveButton("Cancel investigation",(d,w)->change("cancel",null)).show());
            if(!report.isNull("admission")){
                text(placement,"Canonical outcome · Local canonical write: "+report.optBoolean("canonicalWrite")+" · External canonical write: "+report.optBoolean("externalCanonicalWrite"));
                JSONObject series=admission.optJSONObject("series");if(series!=null)text(placement,series.optString("canonicalId")+" · "+series.optString("canonicalName"));
                JSONObject characters=object(admission,"characters");text(placement,characters.length()+" actual Character admission records");
                text(placement,"Operational Character construction remains separate from the canonical roster.");
            }
            if(!report.isNull("proposal")){
                JSONObject series=object(proposal,"placement");text(placement,"Series placement");
                if(!report.isNull("placementDecision"))text(placement,report.optJSONObject("placementDecision").toString());
                if("review".equals(phase)&&scope.optBoolean("ownerSubmission")&&!report.optBoolean("recoveryRequiresReplan"))button(placement,"Choose investigated series placement",()->choosePlacement(series));
                JSONArray candidates=rows(proposal,"candidates"),stale=rows(report,"staleSelections");
                text(roster,candidates.length()+" investigated candidates · "+stale.length()+" selections require renewed review");
                if(stale.length()>0&&"review".equals(phase)&&scope.optBoolean("ownerSubmission")&&!report.optBoolean("recoveryRequiresReplan")){
                    for(int i=0;i<Math.min(stale.length(),PAGE);i++){final String key=stale.optString(i);
                        if(find(candidates,key)==null)button(roster,"Withdraw disappeared selection "+key,()->decide(key,"undecided",null));}
                }
                offset=Math.min(offset,Math.max(0,((candidates.length()-1)/PAGE)*PAGE));
                final long captured=generation;
                for(int i=offset;i<Math.min(candidates.length(),offset+PAGE);i++)candidate(candidates.getJSONObject(i),phase,captured);
                if(offset>0)button(roster,"Previous candidates",()->{offset=Math.max(0,offset-PAGE);redraw();});
                if(offset+PAGE<candidates.length())button(roster,"Next candidates",()->{offset+=PAGE;redraw();});
            }
        }
        void redraw(){try{draw();}catch(Exception e){error(e);}}
        JSONObject find(JSONArray list,String key){for(int i=0;i<list.length();i++){JSONObject row=list.optJSONObject(i);if(row!=null&&key.equals(row.optString("key")))return row;}return null;}
        void candidate(JSONObject row,String phase,long captured)throws Exception{
            LinearLayout card=column();int pad=Math.round(12*context().getResources().getDisplayMetrics().density);card.setPadding(pad,pad,pad,pad);roster.addView(card);
            JSONArray portraits=rows(row,"portraits");JSONObject first=null;
            for(int i=0;i<portraits.length();i++){JSONObject item=portraits.getJSONObject(i);if(first==null||item.optBoolean("identityVerified"))first=item;if(item.optBoolean("identityVerified"))break;}
            if(first!=null){ImageView image=new ImageView(context());image.setAdjustViewBounds(true);image.setMaxHeight(Math.round(230*context().getResources().getDisplayMetrics().density));image.setScaleType(ImageView.ScaleType.FIT_CENTER);image.setContentDescription("Retained original portrait for "+row.optString("name"));card.addView(image);
                final JSONObject selected=first;TextView caption=text(card,"Loading actual retained portrait · "+row.optString("visualConfidence"));
                worker.execute(()->{try{if(!live()||captured!=generation)return;Bitmap bitmap=portrait(selected);view.post(()->{if(live()&&captured==generation){image.setImageBitmap(bitmap);caption.setText(selected.optBoolean("identityVerified")?"Native identity observation recorded; owner review remains separate.":"Unverified original portrait.");}else bitmap.recycle();});}
                    catch(Exception e){view.post(()->{if(live()&&captured==generation)caption.setText("Original portrait unavailable under current read grant: "+e.getMessage());});}});
            }else text(card,"No retained original portrait.");
            String key=row.getString("key");text(card,row.optString("name")+" · "+row.optString("classification","Unresolved")+"\n"+row.optString("identityConfidence")+" · "+row.optString("visualConfidence"));
            text(card,"Affiliation: "+rows(row,"affiliations")+"\nContinuity: "+rows(row,"continuity"));
            text(card,"Owner decision: "+object(report,"decisions").optString(key,"undecided")+" · Suggestion: "+object(row,"recommendation").optString("suggestion","undecided"));
            button(card,"Inspect candidate evidence and portrait alternatives",()->inspectCandidate(row));
            if("review".equals(phase)&&scope.optBoolean("ownerSubmission")&&!report.optBoolean("recoveryRequiresReplan")){
                button(card,"Include with explicit identity and portrait review",()->chooseIdentity(row));
                button(card,"Exclude",()->decide(key,"exclude",null));
                button(card,"Leave undecided",()->decide(key,"undecided",null));
            }
        }
        void inspectCandidate(JSONObject row){
            LinearLayout pane=column();text(pane,row.optString("name"));
            for(String key:new String[]{"aliases","affiliations","classificationAlternatives","continuity","transformations","identityAlternatives","canonicalMatches","evidence","unresolved","portraitAttributions","portraitAttributionConflicts"})
                if(!row.isNull(key))text(pane,key+": "+row.opt(key));
            JSONArray originals=rows(row,"portraits");for(int i=0;i<originals.length();i++){
                final JSONObject item=originals.optJSONObject(i);if(item==null)continue;JSONObject source=object(item,"source");
                button(pane,"Inspect original "+(i+1)+" · "+(item.optBoolean("identityVerified")?"native observation":"unverified"),()->preview(item));
                text(pane,source.optString("sha256")+" · "+source.optString("sourceGroup"));
            }
            ScrollView scroll=new ScrollView(context());scroll.addView(pane);new AlertDialog.Builder(context()).setTitle("Candidate evidence").setView(scroll).setPositiveButton("Close",null).show();
        }
        void preview(JSONObject row){
            LinearLayout pane=column();ImageView image=new ImageView(context());image.setAdjustViewBounds(true);pane.addView(image);TextView note=text(pane,"Loading the actual original.");
            AlertDialog dialog=new AlertDialog.Builder(context()).setTitle("Retained original portrait").setView(pane).setPositiveButton("Close",null).create();
            dialog.show();worker.execute(()->{try{Bitmap bmp=portrait(row);view.post(()->{if(dialog.isShowing()&&live()){image.setImageBitmap(bmp);note.setText(row.optBoolean("identityVerified")?"Native identity observation recorded.":"Unverified portrait.");}else bmp.recycle();});}
                catch(Exception e){view.post(()->{if(dialog.isShowing())note.setText(String.valueOf(e.getMessage()));});}});
        }
        void decide(String key,String decision,JSONObject choice){
            try{
                JSONObject fields=new JSONObject().put("keys",new JSONArray().put(key)).put("decision",decision);
                if(choice!=null)fields.put("identityChoices",new JSONObject().put(key,choice));change("select",fields);
            }catch(Exception e){error(e);}
        }
        void chooseIdentity(JSONObject row){
            if(busy)return;try{
                LinearLayout pane=column();ArrayList<String> labels=new ArrayList<>(),ids=new ArrayList<>();labels.add("Distinct new identity");ids.add("");
                JSONArray matches=rows(object(row,"canonicalMatches"),"entries");
                for(int i=0;i<matches.length();i++){JSONObject match=matches.getJSONObject(i);if("retired".equals(match.optString("lifecycle")))continue;ids.add(match.getString("canonicalId"));labels.add(match.getString("canonicalId")+" · "+match.optString("canonicalName"));}
                Spinner identity=spinner(pane,"Choose the investigated identity",labels);CheckBox distinct=checkbox(pane,"Confirm distinct identity despite existing matches",false);
                JSONArray portraits=rows(row,"portraits");ArrayList<String> plabels=new ArrayList<>(),hashes=new ArrayList<>();plabels.add("Let the native witness choose a compatible verified original");hashes.add("");
                for(int i=0;i<portraits.length();i++){JSONObject item=portraits.getJSONObject(i);JSONObject source=object(item,"source");hashes.add(source.getString("sha256"));plabels.add("Original "+(i+1)+" · "+(item.optBoolean("identityVerified")?"native observation":"unverified"));}
                Spinner portrait=spinner(pane,"Original portrait for reviewed identity",plabels);
                button(pane,"View selected original",()->{int i=portrait.getSelectedItemPosition()-1;if(i>=0)preview(portraits.optJSONObject(i));});
                CheckBox unresolved=checkbox(pane,"I explicitly acknowledge unavailable or unresolved visual evidence if no compatible verified portrait exists",false);
                ScrollView scroll=new ScrollView(context());scroll.addView(pane);
                AlertDialog dialog=new AlertDialog.Builder(context()).setTitle("Include "+row.optString("name")).setView(scroll).setNegativeButton("Back",null).setPositiveButton("Record inclusion",null).create();
                dialog.setOnShowListener(d->dialog.getButton(AlertDialog.BUTTON_POSITIVE).setOnClickListener(v->{try{
                    String id=ids.get(identity.getSelectedItemPosition()),hash=hashes.get(portrait.getSelectedItemPosition());
                    if(id.isEmpty()&&matches.length()>0&&!distinct.isChecked()){distinct.setError("Explicitly resolve the existing alternatives.");return;}
                    JSONObject choice=new JSONObject().put("mode",id.isEmpty()?"new":"existing").put("acknowledgeUnverifiedPortrait",unresolved.isChecked());
                    if(id.isEmpty())choice.put("distinctFromMatches",distinct.isChecked());else choice.put("canonicalId",id);
                    if(!hash.isEmpty())choice.put("portraitSha256",hash);
                    dialog.dismiss();decide(row.getString("key"),"include",choice);
                }catch(Exception e){error(e);}}));dialog.show();
            }catch(Exception e){error(e);}
        }
        void choosePlacement(JSONObject actual){
            if(busy)return;
            try{
                LinearLayout pane=column();ArrayList<String> labels=new ArrayList<>();ArrayList<JSONObject> choices=new ArrayList<>();
                JSONArray matches=rows(object(actual,"canonicalMatches"),"entries");
                for(int i=0;i<matches.length();i++){JSONObject entry=matches.getJSONObject(i);if("retired".equals(entry.optString("lifecycle")))continue;labels.add("Existing "+entry.optString("canonicalId")+" · "+entry.optString("canonicalName"));choices.add(new JSONObject().put("mode","existing").put("canonicalId",entry.getString("canonicalId")));}
                boolean add="add-series".equals(object(report,"objective").optString("mode"));
                JSONArray names=rows(actual,"names"),relations=rows(actual,"relations"),related=rows(object(actual,"relatedCanonicalMatches"),"entries");
                if(add)for(int i=0;i<names.length();i++){String name=names.getString(i);labels.add("New independent series · "+name);choices.add(new JSONObject().put("mode","new-root").put("name",name));
                    for(int j=0;j<related.length();j++){JSONObject root=related.getJSONObject(j);String parent=root.optString("franchise",root.optString("canonicalId"));if(parent.isEmpty()||"retired".equals(root.optString("lifecycle")))continue;
                        // The native authority validates whether the selected source relation really supports this root.
                        for(int k=0;k<relations.length();k++){JSONObject relation=relations.getJSONObject(k);if(relation.optBoolean("contested"))continue;
                            if(choices.size()>=256)break;labels.add("New child "+name+" · "+parent+" · "+relation.optString("role"));choices.add(new JSONObject().put("mode","new-child").put("name",name).put("parentId",parent).put("relation",k));}}}
                if(choices.isEmpty()){text(pane,"No currently investigated placement is available.");new AlertDialog.Builder(context()).setView(pane).setPositiveButton("Close",null).show();return;}
                Spinner select=spinner(pane,"Actual investigated series choices",labels);
                CheckBox distinct=checkbox(pane,"Confirm a distinct series despite existing alternatives",false);
                ArrayList<CheckBox> aliases=new ArrayList<>();for(int i=0;i<names.length();i++)aliases.add(checkbox(pane,"Admit investigated alias: "+names.getString(i),false));
                text(pane,"Investigated relationships: "+relations);
                ScrollView scroll=new ScrollView(context());scroll.addView(pane);
                new AlertDialog.Builder(context()).setTitle("Choose series placement").setView(scroll).setNegativeButton("Back",null)
                    .setPositiveButton("Record placement",(d,w)->{try{
                        JSONObject choice=copy(choices.get(select.getSelectedItemPosition()));if(!"existing".equals(choice.optString("mode"))){
                            JSONArray chosen=new JSONArray();for(int i=0;i<aliases.size();i++)if(aliases.get(i).isChecked())chosen.put(names.getString(i));
                            choice.put("aliases",chosen).put("distinctFromMatches",distinct.isChecked());}
                        change("placement",new JSONObject().put("placement",choice));
                    }catch(Exception e){error(e);}}).show();
            }catch(Exception e){error(e);}
        }
    }
    /** Actual native byte-range read. The image preview is not a new
     * independent identity observation and never changes the signed report. */
    private Bitmap portrait(JSONObject row)throws Exception{
        JSONObject source=row.getJSONObject("source"),handle=copy(source.getJSONObject("resource"));
        String id=handle.getString("object"),digest=source.getString("sha256"),mime=source.getString("mime");
        long count=source.getLong("bytes");
        if(!mime.startsWith("image/")||!digest.matches("[0-9a-f]{64}")||count<=0||count>PREVIEW_BYTES)
            throw new IOException("Actual image preview exceeds its bounded read grant.");
        JSONObject query=copy(handle).put("method","nativeQuery").put("operation","resourceInfo").put("id",id);
        JSONObject info=new JSONObject(file.request(query.toString())).getJSONObject("info");
        if(!digest.equals(info.optString("sha256"))||count!=info.optLong("size")||!mime.equals(info.optString("mime")))throw new IOException("E_INTEGRITY: retained original descriptor changed");
        File temp=File.createTempFile("asterion-portrait-",".original",context().getCacheDir());
        try{
            MessageDigest hash=MessageDigest.getInstance("SHA-256");
            try(FileOutputStream output=new FileOutputStream(temp)){
                for(long offset=0;offset<count;){
                    long end=Math.min(count,offset+32768);
                    JSONObject q=copy(handle).put("method","nativeResourceRead").put("id",id).put("start",offset).put("end",end);
                    JSONObject reply=new JSONObject(file.request(q.toString()));
                    JSONArray bytes=reply.getJSONArray("bytes");
                    if(bytes.length()!=end-offset)throw new IOException("E_INTEGRITY: incomplete retained portrait range");
                    byte[] data=new byte[bytes.length()];for(int i=0;i<data.length;i++){int b=bytes.getInt(i);if(b<0||b>255)throw new IOException("E_INTEGRITY: native byte range");data[i]=(byte)b;}
                    hash.update(data);output.write(data);offset=end;
                }
            }
            if(!digest.equals(hex(hash.digest())))throw new IOException("E_INTEGRITY: retained original digest changed");
            BitmapFactory.Options bounds=new BitmapFactory.Options();bounds.inJustDecodeBounds=true;BitmapFactory.decodeFile(temp.getPath(),bounds);
            if(bounds.outWidth<=0||bounds.outHeight<=0)throw new IOException("Unsupported original image preview");
            BitmapFactory.Options options=new BitmapFactory.Options();options.inSampleSize=1;
            while((long)Math.max(bounds.outWidth,bounds.outHeight)>512L*options.inSampleSize)options.inSampleSize*=2;
            Bitmap bitmap=BitmapFactory.decodeFile(temp.getPath(),options);if(bitmap==null)throw new IOException("Actual original could not be decoded");return bitmap;
        }finally{if(!temp.delete())temp.deleteOnExit();}
    }
}
