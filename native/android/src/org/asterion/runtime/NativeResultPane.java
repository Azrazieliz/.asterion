package org.asterion.runtime;

import android.app.AlertDialog;
import android.content.Context;
import android.graphics.Bitmap;
import android.net.Uri;
import android.os.Handler;
import android.os.Looper;
import android.os.SystemClock;
import android.view.View;
import android.widget.*;
import org.json.*;
import java.io.*;
import java.security.MessageDigest;
import java.util.*;
import java.util.concurrent.ExecutorService;

/** Direct inspection of the retained native handles returned by real
 * production. A preview is disposable; the original object and resource
 * identities remain the only authorities. */
final class NativeResultPane {
    interface Failure { void report(Exception error); }
    private final Context context;
    private final NativePackage file;
    private final ExecutorService worker;
    private final Failure failure;
    private final PackageView.OutputPicker picker;
    private final Handler ui=new Handler(Looper.getMainLooper());
    private final ArrayList<JSONObject> objects=new ArrayList<>(), artifacts=new ArrayList<>();
    private final Set<String> objectKeys=new HashSet<>(), artifactKeys=new HashSet<>();
    private boolean open=true;
    private AlertDialog dialog;
    private final Runnable dismissed;
    private final java.util.function.Consumer<JSONObject> openText;
    private final java.util.function.BiConsumer<JSONObject,JSONObject> startVariation;
    private final java.util.function.Consumer<JSONObject> openCorrection;
    private JSONObject currentOutput;
    private final ArrayList<Slot> slots=new ArrayList<>();
    private Slot playing;
    private CheckBox linked;
    private boolean compareVisible=false;

    NativeResultPane(Context context,NativePackage file,ExecutorService worker,Failure failure,PackageView.OutputPicker picker,Runnable dismissed,java.util.function.Consumer<JSONObject> openText,
                     java.util.function.BiConsumer<JSONObject,JSONObject> startVariation,java.util.function.Consumer<JSONObject> openCorrection){
        this.context=context;this.file=file;this.worker=worker;this.failure=failure;this.picker=picker;this.dismissed=dismissed;this.openText=openText;this.startVariation=startVariation;this.openCorrection=openCorrection;
    }
    private static JSONObject pin(JSONObject h,String method)throws Exception{
        JSONObject q=new JSONObject().put("method",method).put("namespace",h.getString("namespace"))
            .put("revision",h.getString("revision")).put("expected",h.getString("revision"));
        for(String key:new String[]{"outputView","hostView"})if(h.has(key))q.put(key,h.get(key));
        return q;
    }
    private static String key(JSONObject h,String id)throws Exception{
        return h.getString("namespace")+":"+h.getString("revision")+":"+h.getString(id);
    }
    private void collect(JSONObject output)throws Exception{
        JSONArray rows=output.optJSONArray("outputs");
        if(rows!=null)for(int i=0;i<rows.length();i++){
            JSONObject row=rows.optJSONObject(i);if(row==null)continue;
            if(row.has("production"))collect(row.getJSONObject("production"));
            else if(row.has("object")&&objectKeys.add(key(row,"object")))objects.add(row);
        }
        JSONArray extra=output.optJSONArray("objects");
        if(extra!=null)for(int i=0;i<extra.length();i++){
            JSONObject row=extra.getJSONObject(i);if(row.has("object")&&objectKeys.add(key(row,"object")))objects.add(row);
        }
        JSONArray exports=output.optJSONArray("artifacts");
        if(exports!=null)for(int i=0;i<exports.length();i++){
            JSONObject row=exports.getJSONObject(i);if(artifactKeys.add(key(row,"resource")))artifacts.add(row);
        }
    }
    private Button action(String title,Runnable run){Button b=new Button(context);b.setAllCaps(false);b.setText(title);b.setOnClickListener(v->run.run());return b;}
    void open(JSONObject output)throws Exception{
        JSONObject previous=output.optJSONObject("previousResult"),latest=output.optJSONObject("currentResult");
        final JSONObject current=latest==null?output:latest;currentOutput=current;
        if(previous!=null)collect(previous);
        collect(current);
        if(objects.isEmpty()&&artifacts.isEmpty())throw new IOException("No actual native result is available.");
        LinearLayout form=new LinearLayout(context);form.setOrientation(1);
        ScrollView scroll=new ScrollView(context);scroll.addView(form);
        if(!objects.isEmpty()){
            Slot first=new Slot("Result A",0);slots.add(first);form.addView(first.root);
            if(objects.size()>1){
                LinearLayout secondary=new LinearLayout(context);secondary.setOrientation(1);
                CheckBox compare=new CheckBox(context);compare.setText("Compare another retained result");form.addView(compare);
                linked=new CheckBox(context);linked.setText("Link elapsed time · listen to one result at a time");linked.setVisibility(View.GONE);form.addView(linked);form.addView(secondary);
                compare.setOnCheckedChangeListener((b,checked)->{
                    compareVisible=checked;
                    if(checked){if(secondary.getChildCount()==0){Slot second=new Slot("Result B",1);slots.add(second);secondary.addView(second.root);}secondary.setVisibility(View.VISIBLE);linked.setVisibility(View.VISIBLE);}
                    else{if(slots.size()>1)slots.get(1).pause();secondary.setVisibility(View.GONE);linked.setVisibility(View.GONE);linked.setChecked(false);}
                });
                linked.setOnCheckedChangeListener((b,checked)->{if(checked&&slots.size()>1)syncPeer(playing==null?first:playing,()->{});});
            }
        }
        for(JSONObject artifact:artifacts){
            form.addView(action("Export "+artifact.optString("filename",artifact.optString("mime","native artifact")),()->prepareExport(artifact)));
        }
        JSONObject variation=current.optJSONObject("variation");
        if(variation!=null&&"same-native-request-fresh-seed".equals(variation.optString("scope"))){
            Button again=new Button(context);again.setAllCaps(false);again.setText("Generate another variation from the same inputs");form.addView(again);
            again.setOnClickListener(v->{
                if(!open)return;again.setEnabled(false);if(playing!=null)playing.pause();
                worker.execute(()->{try{
                    JSONObject q=pin(variation,"derivativeTask").put("operation","variation").put("task",variation.getString("task"));
                    JSONObject submitted=new JSONObject(file.request(q.toString()));
                    if(!"asterion.action-task/1".equals(submitted.optString("protocol"))||submitted.optJSONObject("task")==null)throw new IOException("No actual variation task was admitted.");
                    ui.post(()->{if(open){close();startVariation.accept(submitted,current);}});
                }catch(Exception e){ui.post(()->{if(open){again.setEnabled(true);failure.report(e);}});}});
            });
        }
        dialog=new AlertDialog.Builder(context).setTitle("Retained native production").setView(scroll).setPositiveButton("Close",null).create();
        dialog.setOnDismissListener(d->close());dialog.show();
    }
    void close(){
        if(!open)return;
        open=false;
        for(Slot slot:slots){slot.pause();slot.clearFrame();}
        if(dialog!=null&&dialog.isShowing())dialog.dismiss();
        dismissed.run();
    }
    // Both representations are sampled on the same elapsed clock, without
    // pretending different-duration results have corresponding phases.
    private void syncPeer(Slot source,Runnable done){
        if(!open||!compareVisible||linked==null||!linked.isChecked()||slots.size()!=2||!source.playable){done.run();return;}
        Slot peer=slots.get(0)==source?slots.get(1):slots.get(0);
        if(peer.presentation==null||!peer.playable||peer.duration<=0||peer==playing){done.run();return;}
        peer.position=Math.max(0,Math.min(peer.duration-1,source.position));peer.updateClock();
        if(peer.audible){done.run();return;}
        peer.draw(false,done);
    }
    private final class Slot{
        static final int W=480,H=320;
        final LinearLayout root=new LinearLayout(context), orbit=new LinearLayout(context), media=new LinearLayout(context);
        final Spinner selection=new Spinner(context), clip=new Spinner(context), modeChoice=new Spinner(context), isolateChoice=new Spinner(context), uvChoice=new Spinner(context), axisChoice=new Spinner(context);
        final SeekBar sectionDepth=new SeekBar(context);
        final LinearLayout sliceControls=new LinearLayout(context);
        final ArrayList<String> modes=new ArrayList<>();
        final ArrayList<JSONObject> components=new ArrayList<>();
        final ArrayList<Integer> uvSets=new ArrayList<>();
        String mode="surface",sectionAxis="y";
        int uvSet=0;
        double sectionPosition=.5;
        JSONArray isolation=new JSONArray();
        boolean configuringMesh=false;
        final ImageView view=new ImageView(context);
        final TextView detail=new TextView(context), clock=new TextView(context), selectedTarget=new TextView(context);
        final SeekBar seek=new SeekBar(context);
        final CheckBox loop=new CheckBox(context);
        final Button play=action("Play",()->toggle());
        final Button read=action("Read actual written work",()->readText());
        final Button correct=action("Correct selected image region",()->correctRegion());
        JSONObject correction;
        final Runnable next=()->pump();
        double yaw=0,pitch=0,zoom=1,clipStart=0;
        long duration=0,position=0,anchorTime,anchorPosition;
        int generation=0,animation=-1;
        boolean mesh,playable,audible,dragging;
        JSONObject currentHandle,presentation,displayedRequest;
        long displayedTime;
        JSONObject nativeTarget;
        AudioTransport transport;
        Bitmap frame;
        Slot(String title,int index){
            root.setOrientation(1);media.setOrientation(1);
            TextView label=new TextView(context);label.setText(title);root.addView(label);
            ArrayList<String> names=new ArrayList<>();
            for(int i=0;i<objects.size();i++)names.add(objects.get(i).optString("title","Output "+(i+1)));
            selection.setAdapter(new ArrayAdapter<String>(context,android.R.layout.simple_spinner_dropdown_item,names));
            selection.setSelection(index);root.addView(selection);
            view.setScaleType(ImageView.ScaleType.FIT_CENTER);view.setContentDescription("Actual retained native object");
            root.addView(view,new LinearLayout.LayoutParams(-1,Math.round(230*context.getResources().getDisplayMetrics().density)));
            root.addView(detail);root.addView(selectedTarget);read.setVisibility(View.GONE);root.addView(read);
            correct.setVisibility(View.GONE);correct.setEnabled(false);root.addView(correct);
            orbit.setOrientation(1);
            LinearLayout rotation=new LinearLayout(context), tilt=new LinearLayout(context), magnify=new LinearLayout(context);
            rotation.addView(action("Rotate left",()->{yaw-=.35;draw();}));rotation.addView(action("Rotate right",()->{yaw+=.35;draw();}));
            tilt.addView(action("Tilt up",()->{pitch=Math.min(1.55,pitch+.22);draw();}));tilt.addView(action("Tilt down",()->{pitch=Math.max(-1.55,pitch-.22);draw();}));
            magnify.addView(action("Zoom +",()->{zoom=Math.min(8,zoom*1.25);draw();}));magnify.addView(action("Zoom −",()->{zoom=Math.max(.1,zoom/1.25);draw();}));
            magnify.addView(action("Reset",()->{yaw=.35;pitch=.15;zoom=1;draw();}));
            orbit.addView(rotation);orbit.addView(tilt);orbit.addView(magnify);
            modeChoice.setContentDescription("Native mesh inspection mode");orbit.addView(modeChoice);
            isolateChoice.setContentDescription("Isolate actual mesh component");orbit.addView(isolateChoice);
            uvChoice.setContentDescription("Authored UV set");orbit.addView(uvChoice);uvChoice.setVisibility(View.GONE);
            sliceControls.setOrientation(1);axisChoice.setContentDescription("Cross-section axis");
            axisChoice.setAdapter(new ArrayAdapter<String>(context,android.R.layout.simple_spinner_dropdown_item,Arrays.asList("X","Y","Z")));axisChoice.setSelection(1);
            sectionDepth.setContentDescription("Cross-section position");sectionDepth.setMax(1000);sectionDepth.setProgress(500);
            sliceControls.addView(axisChoice);sliceControls.addView(sectionDepth);orbit.addView(sliceControls);sliceControls.setVisibility(View.GONE);
            modeChoice.setOnItemSelectedListener(new AdapterView.OnItemSelectedListener(){
                public void onItemSelected(AdapterView<?> parent,View item,int index,long id){
                    if(configuringMesh||index<0||index>=modes.size())return;
                    mode=modes.get(index);updateMeshControls();draw();
                }
                public void onNothingSelected(AdapterView<?> parent){}
            });
            isolateChoice.setOnItemSelectedListener(new AdapterView.OnItemSelectedListener(){
                public void onItemSelected(AdapterView<?> parent,View item,int index,long id){
                    if(configuringMesh||index<0||index>components.size())return;
                    isolation=new JSONArray();if(index>0)isolation.put(components.get(index-1).optJSONObject("id"));draw();
                }
                public void onNothingSelected(AdapterView<?> parent){}
            });
            uvChoice.setOnItemSelectedListener(new AdapterView.OnItemSelectedListener(){
                public void onItemSelected(AdapterView<?> parent,View item,int index,long id){if(!configuringMesh&&index>=0&&index<uvSets.size()){uvSet=uvSets.get(index);draw();}}
                public void onNothingSelected(AdapterView<?> parent){}
            });
            axisChoice.setOnItemSelectedListener(new AdapterView.OnItemSelectedListener(){
                public void onItemSelected(AdapterView<?> parent,View item,int index,long id){if(!configuringMesh&&index>=0&&index<3){sectionAxis=Arrays.asList("x","y","z").get(index);if("cross-section".equals(mode))draw();}}
                public void onNothingSelected(AdapterView<?> parent){}
            });
            sectionDepth.setOnSeekBarChangeListener(new SeekBar.OnSeekBarChangeListener(){
                public void onProgressChanged(SeekBar bar,int progress,boolean user){if(user)sectionPosition=progress/1000.;}
                public void onStartTrackingTouch(SeekBar bar){pause();}
                public void onStopTrackingTouch(SeekBar bar){if("cross-section".equals(mode))draw();}
            });
            view.setOnTouchListener((v,event)->{
                if(event.getAction()==android.view.MotionEvent.ACTION_UP){pick(event.getX(),event.getY());return true;}
                return event.getAction()==android.view.MotionEvent.ACTION_DOWN;
            });
            root.addView(orbit);orbit.setVisibility(View.GONE);
            loop.setText("Loop");media.addView(clip);media.addView(play);media.addView(loop);
            seek.setMax(10000);media.addView(seek);media.addView(clock);root.addView(media);media.setVisibility(View.GONE);
            clip.setVisibility(View.GONE);
            selection.setOnItemSelectedListener(new AdapterView.OnItemSelectedListener(){
                public void onItemSelected(AdapterView<?> parent,View item,int position,long id){load(position);}
                public void onNothingSelected(AdapterView<?> parent){}
            });
            seek.setOnSeekBarChangeListener(new SeekBar.OnSeekBarChangeListener(){
                public void onProgressChanged(SeekBar bar,int progress,boolean user){if(user&&duration>0){position=Math.min(duration-1,Math.round((double)duration*progress/10000));updateClock();}}
                public void onStartTrackingTouch(SeekBar bar){dragging=true;pause();}
                public void onStopTrackingTouch(SeekBar bar){dragging=false;draw();}
            });
            loop.setOnCheckedChangeListener((b,checked)->{if(playing==this){pause();toggle();}});
            clip.setOnItemSelectedListener(new AdapterView.OnItemSelectedListener(){
                public void onItemSelected(AdapterView<?> parent,View item,int index,long id){
                    JSONArray clips=presentation==null?null:presentation.optJSONArray("clips");
                    if(clips==null||index==animation)return;
                    JSONObject chosen=clips.optJSONObject(index);if(chosen==null)return;
                    pause();animation=index;clipStart=chosen.optDouble("start",0);
                    duration=(long)Math.ceil((chosen.optDouble("end",clipStart)-clipStart)*1000);
                    position=0;updateClock();draw();
                }
                public void onNothingSelected(AdapterView<?> parent){}
            });
        }
        void configureMesh(JSONObject info){
            configuringMesh=true;
            try{
                modes.clear();components.clear();uvSets.clear();isolation=new JSONArray();mode="surface";sectionAxis="y";sectionPosition=.5;uvSet=0;
                ArrayList<String> labels=new ArrayList<>(),componentLabels=new ArrayList<>(),uvLabels=new ArrayList<>();
                componentLabels.add("Complete asset");
                JSONArray declared=info.optJSONArray("viewerModes");
                if(declared!=null)for(int i=0;i<declared.length();i++){
                    String value=declared.optString(i);
                    if(!Arrays.asList("surface","topology","uv","cross-section").contains(value)||modes.contains(value))continue;
                    modes.add(value);labels.add("surface".equals(value)?"Surface and materials":"topology".equals(value)?"Triangle topology":"uv".equals(value)?"Texture coordinates":"Cross-section");
                }
                JSONArray parts=info.optJSONArray("components");TreeSet<Integer> sets=new TreeSet<>();
                if(parts!=null)for(int i=0;i<parts.length();i++){
                    JSONObject part=parts.optJSONObject(i);if(part==null||part.optJSONObject("id")==null)continue;
                    components.add(part);componentLabels.add(part.optString("label","Component")+" · "+part.optInt("node")+" / "+part.optInt("primitive"));
                    JSONArray authored=part.optJSONArray("uvSets");if(authored!=null)for(int k=0;k<authored.length();k++)if(authored.optInt(k,-1)>=0)sets.add(authored.optInt(k));
                }
                uvSets.addAll(sets);for(int value:uvSets)uvLabels.add("UV "+value);if(!uvSets.isEmpty())uvSet=uvSets.get(0);
                if(!modes.isEmpty())mode=modes.contains("surface")?"surface":modes.get(0);
                modeChoice.setAdapter(new ArrayAdapter<String>(context,android.R.layout.simple_spinner_dropdown_item,labels));if(!modes.isEmpty())modeChoice.setSelection(modes.indexOf(mode));
                isolateChoice.setAdapter(new ArrayAdapter<String>(context,android.R.layout.simple_spinner_dropdown_item,componentLabels));isolateChoice.setSelection(0);
                uvChoice.setAdapter(new ArrayAdapter<String>(context,android.R.layout.simple_spinner_dropdown_item,uvLabels));axisChoice.setSelection(1);sectionDepth.setProgress(500);
                updateMeshControls();
            }finally{configuringMesh=false;}
        }
        void updateMeshControls(){
            sliceControls.setVisibility("cross-section".equals(mode)?View.VISIBLE:View.GONE);
            uvChoice.setVisibility("uv".equals(mode)&&!uvSets.isEmpty()?View.VISIBLE:View.GONE);
        }
        void clearFrame(){view.setImageDrawable(null);displayedRequest=null;if(frame!=null){frame.recycle();frame=null;}}
        void pause(){
            ui.removeCallbacks(next);
            if(playing==this){playing=null;play.setText("Play");generation++;}
            AudioTransport old=transport;transport=null;if(old!=null)worker.execute(old::close);
        }
        void updateClock(){
            if(!dragging)seek.setProgress(duration==0?0:(int)Math.min(10000,Math.round((double)position*10000/duration)));
            clock.setText(String.format(Locale.ROOT,"%.2f / %.2f s",position/1000.,duration/1000.));
        }
        void load(int i){
            if(!open||i<0||i>=objects.size())return;
            pause();clearFrame();presentation=null;currentHandle=objects.get(i);duration=0;position=0;read.setVisibility(View.GONE);
            yaw=.35;pitch=.15;zoom=1;animation=-1;nativeTarget=null;selectedTarget.setText("");orbit.setVisibility(View.GONE);media.setVisibility(View.GONE);
            correction=null;correct.setVisibility(View.GONE);correct.setEnabled(false);
            final JSONObject handle=currentHandle;final int g=++generation;detail.setText("Opening retained object…");
            worker.execute(()->{try{
                JSONObject info=new JSONObject(file.request(pin(handle,"resultPresentation").put("object",handle.getString("object")).toString()));
                if(!handle.getString("object").equals(info.getString("object"))||!handle.getString("namespace").equals(info.getString("namespace"))||!handle.getString("revision").equals(info.getString("revision")))throw new IOException("E_INTEGRITY: presentation identity changed");
                final JSONObject available=info.optBoolean("image")&&!handle.optBoolean("hostView")&&!handle.optBoolean("outputView")?
                    new JSONObject(file.request(pin(handle,"nativeResultCorrection").put("operation","prepare").put("object",handle.getString("object")).toString())):null;
                ui.post(()->{if(!open||g!=generation)return;
                    correction=available;correct.setVisibility(available!=null&&available.optBoolean("available")?View.VISIBLE:View.GONE);
                    presentation=info;mesh=info.optBoolean("mesh");playable=info.optBoolean("playable");audible="audio".equals(info.optString("medium"));
                    duration=info.optLong("durationMs",0);animation=info.optInt("animation",-1);clipStart=info.optDouble("startSeconds",0);
                    detail.setText(info.optString("title","Retained result")+" · "+info.optString("medium","native"));
                    if(mesh)configureMesh(info);orbit.setVisibility(mesh?View.VISIBLE:View.GONE);media.setVisibility(playable&&duration>0?View.VISIBLE:View.GONE);
                    read.setVisibility(info.optBoolean("text")?View.VISIBLE:View.GONE);
                    JSONArray clips=info.optJSONArray("clips");
                    if(clips!=null&&clips.length()>1){ArrayList<String> labels=new ArrayList<>();for(int k=0;k<clips.length();k++){JSONObject c=clips.optJSONObject(k);labels.add(c==null?"Clip "+(k+1):c.optString("name","Clip "+(k+1)));}
                        clip.setAdapter(new ArrayAdapter<String>(context,android.R.layout.simple_spinner_dropdown_item,labels));clip.setSelection(Math.max(0,animation));clip.setVisibility(View.VISIBLE);
                    }else clip.setVisibility(View.GONE);
                    updateClock();draw();
                });
            }catch(Exception error){ui.post(()->{if(open&&g==generation)detail.setText(String.valueOf(error.getMessage()));});}});
        }
        void toggle(){
            if(!open||!playable||duration<=0)return;
            if(playing==this){pause();return;}
            if(playing!=null)playing.pause();
            if(position>=duration-1)position=0;
            playing=this;play.setText("Pause");anchorTime=SystemClock.elapsedRealtime();anchorPosition=position;
            if(audible)transport=new AudioTransport(file,currentHandle);
            pump();
        }
        void pump(){
            if(!open||playing!=this)return;
            if(!audible){
                long elapsed=anchorPosition+Math.max(0,SystemClock.elapsedRealtime()-anchorTime);
                boolean end=!loop.isChecked()&&elapsed>=duration;
                position=loop.isChecked()?elapsed%duration:Math.min(duration-1,elapsed);
                updateClock();if(end)pause();draw();return;
            }
            final int g=generation;final AudioTransport audio=transport;final long at=position;final boolean repeat=loop.isChecked();
            worker.execute(()->{try{
                int tick=audio.advance((int)Math.min(Integer.MAX_VALUE,at/50),true,repeat,at);
                boolean finished=audio.finished();
                ui.post(()->{if(!open||playing!=this||g!=generation)return;
                    position=finished?duration-1:Math.min(duration-1,Math.max(0,(long)tick*50));updateClock();
                    if(finished){pause();syncPeer(this,()->{});return;}
                    syncPeer(this,()->{if(open&&playing==this&&g==generation)ui.postDelayed(next,30);});
                });
            }catch(Exception error){ui.post(()->{if(open&&playing==this&&g==generation){pause();failure.report(error);}});}});
        }
        void pick(float x,float y){
            if(!open||displayedRequest==null||presentation==null||!(mesh||presentation.optBoolean("image")))return;
            float scale=Math.min((float)view.getWidth()/W,(float)view.getHeight()/H);
            if(scale<=0)return;double nx=(x-(view.getWidth()-W*scale)*.5)/scale,ny=(y-(view.getHeight()-H*scale)*.5)/scale;
            if(nx<0||nx>=W||ny<0||ny>=H)return;
            pause();position=displayedTime;updateClock();
            final JSONObject exact=displayedRequest;final int g=++generation;final boolean timed=playable&&!audible&&!mesh;
            final long at=displayedTime;
            worker.execute(()->{try{
                JSONObject request=new JSONObject(exact.toString()).put("method","resultPick").put("width",W).put("height",H).put("x",nx).put("y",ny);
                if(timed)file.request(pin(exact,"mediaSeek").put("object",exact.getString("object")).put("milliseconds",at).toString());
                JSONObject response=new JSONObject(file.request(request.toString()));
                JSONObject target=response.optJSONObject("target");
                ui.post(()->{if(!open||g!=generation)return;
                    nativeTarget=target;
                    correct.setEnabled(correction!=null&&correction.optBoolean("available")&&target!=null&&target.optJSONArray("point")!=null);
                    if(target==null){selectedTarget.setText("No native feature at this point.");return;}
                    JSONArray candidates=response.optJSONArray("matches");
                    if(candidates!=null&&candidates.length()>1){
                        // Preserve the actual point and the ambiguity. Do not
                        // invent a choice among overlapping feature bindings.
                        StringBuilder labels=new StringBuilder("Overlapping native features:");
                        for(int k=0;k<candidates.length();k++){JSONObject candidate=candidates.optJSONObject(k);if(candidate!=null)labels.append("\n").append(candidate.optString("feature"));}
                        selectedTarget.setText(labels.toString());
                    }else if(!target.isNull("feature")&&target.has("feature"))selectedTarget.setText("Native feature: "+target.optString("feature"));
                    else if(target.has("triangle"))selectedTarget.setText("Native mesh node "+target.optString("node")+", primitive "+target.optString("primitive")+", triangle "+target.optString("triangle"));
                    else if(target.has("point"))selectedTarget.setText("Native image point "+target.optJSONArray("point"));
                    else selectedTarget.setText("Selected native object "+target.optString("object"));
                    draw();
                });
            }catch(Exception e){ui.post(()->{if(open&&g==generation)failure.report(e);});}});
        }
        void correctRegion(){
            if(!open||correction==null||!correction.optBoolean("available")||nativeTarget==null||nativeTarget.optJSONArray("point")==null)return;
            pause();
            final JSONObject descriptor=correction,handle=currentHandle;
            final JSONArray point=nativeTarget.optJSONArray("point");
            JSONArray choices=descriptor.optJSONArray("choices");if(choices==null||choices.length()==0)return;
            LinearLayout panel=new LinearLayout(context);panel.setOrientation(1);
            TextView guidance=new TextView(context);guidance.setText("Choose the correction radius. The enrolled visual intelligence can modify only selected native image samples; the original result remains unchanged.");panel.addView(guidance);
            Spinner producer=new Spinner(context);ArrayList<String> labels=new ArrayList<>();
            for(int i=0;i<choices.length();i++)labels.add(choices.optJSONObject(i).optString("title","Image producer"));
            producer.setAdapter(new ArrayAdapter<String>(context,android.R.layout.simple_spinner_dropdown_item,labels));panel.addView(producer);
            TextView amount=new TextView(context);panel.addView(amount);SeekBar radius=new SeekBar(context);radius.setMax(99);radius.setProgress(9);panel.addView(radius);
            final double extent=Math.min(descriptor.optLong("width"),descriptor.optLong("height"));
            Runnable update=()->amount.setText("Radius: "+(radius.getProgress()+1)+"% of the shorter image edge");
            radius.setOnSeekBarChangeListener(new SeekBar.OnSeekBarChangeListener(){
                public void onProgressChanged(SeekBar bar,int progress,boolean user){update.run();}
                public void onStartTrackingTouch(SeekBar bar){}
                public void onStopTrackingTouch(SeekBar bar){}
            });update.run();
            EditText instruction=new EditText(context);instruction.setHint("Precise change to the selected region");instruction.setMinLines(2);panel.addView(instruction);
            AlertDialog edit=new AlertDialog.Builder(context).setTitle("Localized correction").setView(panel).setNegativeButton("Cancel",null).setPositiveButton("Correct",null).create();
            edit.setOnShowListener(d->edit.getButton(AlertDialog.BUTTON_POSITIVE).setOnClickListener(v->{
                String requested=instruction.getText().toString().trim();if(requested.isEmpty()){instruction.setError("Specify the precise change");return;}
                JSONObject choice=choices.optJSONObject(producer.getSelectedItemPosition());
                final double pixels=Math.max(1.,extent*(radius.getProgress()+1)/100.);
                edit.getButton(AlertDialog.BUTTON_POSITIVE).setEnabled(false);
                worker.execute(()->{try{
                    JSONObject request=pin(handle,"nativeResultCorrection").put("operation","invoke").put("object",handle.getString("object"))
                        .put("productionObject",choice.getString("object")).put("action",choice.getString("action"))
                        .put("point",point).put("radius",pixels).put("instruction",requested);
                    JSONObject result=new JSONObject(file.request(request.toString()));
                    if(result.optJSONObject("correction")==null)throw new IOException("The native operation did not return a correction result.");
                    JSONObject comparison=new JSONObject().put("previousResult",currentOutput).put("currentResult",result);
                    ui.post(()->{edit.dismiss();if(open){close();openCorrection.accept(comparison);}});
                }catch(Exception e){ui.post(()->{if(open&&edit.isShowing()){edit.getButton(AlertDialog.BUTTON_POSITIVE).setEnabled(true);failure.report(e);}});}});
            }));edit.show();
        }
        void readText(){
            if(!open||presentation==null||!presentation.optBoolean("text")||currentHandle==null)return;
            pause();final JSONObject handle=currentHandle;final int g=++generation;
            worker.execute(()->{try{
                JSONObject q=pin(handle,"nativeText").put("operation","read").put("object",handle.getString("object")).put("open",true).put("maximumCharacters",8192);
                JSONObject text=new JSONObject(file.request(q.toString()));
                if(!"asterion.native-text/1".equals(text.optString("protocol"))||!handle.getString("object").equals(text.getString("object"))||
                    !handle.getString("namespace").equals(text.getString("namespace"))||!handle.getString("revision").equals(text.getString("revision")))throw new IOException("E_INTEGRITY: written result identity");
                for(String key:new String[]{"outputView","hostView"})if(handle.has(key))text.put(key,handle.get(key));
                ui.post(()->{if(open&&g==generation){close();openText.accept(text);}});
            }catch(Exception e){ui.post(()->{if(open&&g==generation)failure.report(e);});}});
        }
        void draw(){draw(true,()->{});}
        void draw(boolean primary,Runnable completed){
            if(!open||currentHandle==null||presentation==null){completed.run();return;}
            final JSONObject handle=currentHandle;final int g=++generation;final double y=yaw,p=pitch,z=zoom,start=clipStart;
            final int anim=animation;final long at=position;final boolean timed=playable&&!audible&&!mesh, isMesh=mesh;
            final JSONObject target=nativeTarget;final JSONArray selectedParts=isolation;final String displayMode=mode,axis=sectionAxis;
            final double depth=sectionPosition;final int texture=uvSet;final boolean looping=loop.isChecked();
            worker.execute(()->{try{
                JSONObject q=pin(handle,"derivativeSelect").put("object",handle.getString("object")).put("yaw",y).put("pitch",p).put("zoom",z);
                q.put("animation",isMesh&&anim>=0?anim:JSONObject.NULL);
                if(isMesh){
                    q.put("mode",displayMode).put("isolation",selectedParts).put("uvSet",texture).put("sectionAxis",axis).put("sectionPosition",depth)
                     .put("time",anim>=0?start+at/1000.:0.).put("loopAnimation",looping);
                    q.put("feature",target!=null&&!target.isNull("feature")&&target.has("feature")?target.get("feature"):JSONObject.NULL);
                }
                if(timed)file.request(pin(handle,"mediaSeek").put("object",handle.getString("object")).put("milliseconds",at).toString());
                int[] pixels=file.objectFrame(q.toString(),W,H);
                Bitmap bitmap=Bitmap.createBitmap(pixels,W,H,Bitmap.Config.ARGB_8888);
                ui.post(()->{
                    if(open&&g==generation){
                        clearFrame();frame=bitmap;displayedRequest=q;displayedTime=at;view.setImageBitmap(bitmap);
                        Runnable finish=()->{if(primary&&open&&g==generation&&playing==this&&!audible)ui.postDelayed(next,30);completed.run();};
                        if(primary)syncPeer(this,finish);else finish.run();
                    }else{bitmap.recycle();completed.run();}
                });
            }catch(Exception error){ui.post(()->{if(open&&g==generation){pause();detail.setText(String.valueOf(error.getMessage()));}completed.run();});}});
        }
    }
    private void prepareExport(JSONObject handle){
        worker.execute(()->{try{
            JSONObject q=pin(handle,"nativeExport").put("object",handle.getString("resource")).put("format","retained-artifact");
            JSONObject admitted=new JSONObject(file.request(q.toString()));
            for(String field:new String[]{"resource","namespace","revision","sha256","mime"})if(!handle.getString(field).equals(admitted.getString(field)))throw new IOException("E_INTEGRITY: retained export "+field+" differs");
            if(handle.getLong("size")!=admitted.getLong("size"))throw new IOException("E_INTEGRITY: retained export extent differs");
            ui.post(()->{if(open)picker.choose(admitted.optString("mime","application/octet-stream"),admitted.optString("filename","native-output"),uri->worker.execute(()->copyExport(handle,admitted,uri)));});
        }catch(Exception error){ui.post(()->failure.report(error));}});
    }
    private void copyExport(JSONObject handle,JSONObject admitted,Uri uri){
        try{
            if(uri==null||!"content".equals(uri.getScheme()))throw new IOException("E_PERMISSION: a granted output destination is required");
            long size=admitted.getLong("size");String expected=admitted.getString("sha256"),resource=admitted.getString("resource");
            MessageDigest digest=MessageDigest.getInstance("SHA-256");
            try(OutputStream out=context.getContentResolver().openOutputStream(uri,"wt")){
                if(out==null)throw new IOException("Destination unavailable");
                for(long start=0;start<size;){
                    long end=start+Math.min(32768,size-start);
                    JSONObject packet=new JSONObject(file.request(pin(handle,"nativeResourceRead").put("id",resource)
                        .put("retention","export").put("start",start).put("end",end).toString()));
                    if(!resource.equals(packet.getString("resource"))||!expected.equals(packet.getString("sha256"))||
                        !handle.getString("namespace").equals(packet.getString("namespace"))||!handle.getString("revision").equals(packet.getString("revision"))||
                        packet.getLong("start")!=start||packet.getLong("end")!=end)throw new IOException("E_INTEGRITY: exact export window changed");
                    JSONArray bytes=packet.getJSONArray("bytes");if(bytes.length()!=end-start)throw new IOException("E_INTEGRITY: export window extent");
                    byte[] data=new byte[bytes.length()];for(int i=0;i<data.length;i++){int b=bytes.getInt(i);if(b<0||b>255)throw new IOException("E_INTEGRITY: export octet");data[i]=(byte)b;}
                    digest.update(data);out.write(data);start=end;
                }
            }
            if(!expected.equals(hex(digest.digest())))throw new IOException("E_INTEGRITY: retained export digest");
            digest.reset();
            try(InputStream in=context.getContentResolver().openInputStream(uri)){
                if(in==null)throw new IOException("Cannot verify destination");
                byte[] block=new byte[32768];long total=0;int n;
                while((n=in.read(block))!=-1){if(n==0)continue;total+=n;if(total>size)throw new IOException("E_INTEGRITY: destination extent");digest.update(block,0,n);}
                if(total!=size||!expected.equals(hex(digest.digest())))throw new IOException("E_INTEGRITY: destination bytes differ");
            }
            ui.post(()->Toast.makeText(context,"Exported verified native artifact",Toast.LENGTH_SHORT).show());
        }catch(Exception error){ui.post(()->failure.report(error));}
    }
    private static String hex(byte[] bytes){StringBuilder s=new StringBuilder();for(byte b:bytes)s.append(String.format(Locale.ROOT,"%02x",b&255));return s.toString();}
}
