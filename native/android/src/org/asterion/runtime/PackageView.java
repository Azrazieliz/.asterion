package org.asterion.runtime;

import android.content.Context;
import android.app.AlertDialog;
import android.widget.EditText;
import android.widget.Toast;
import android.graphics.Bitmap;
import android.graphics.Canvas;
import android.graphics.Paint;
import android.graphics.Rect;
import android.view.KeyEvent;
import android.view.accessibility.AccessibilityEvent;
import android.view.accessibility.AccessibilityManager;
import android.view.accessibility.AccessibilityNodeInfo;
import android.view.accessibility.AccessibilityNodeProvider;
import android.os.Bundle;
import org.json.JSONArray;
import android.view.MotionEvent;
import android.view.View;
import java.io.IOException;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import org.json.JSONObject;

/** Embeddable native view. The host owns and closes the package after releasing this view. */
public final class PackageView extends View implements AutoCloseable {
    public interface InputSelection { void selected(java.util.List<android.net.Uri> originals); }
    public interface InputPicker { void choose(String[] mimeTypes, boolean multiple, InputSelection selection); }
    /** Observation of the real drawn view, for the embedding host's inspection
     * and separately authorized device acceptance. It grants no native action. */
    public interface FrameObserver {
        void drawn(long generation,String nativeState,String nativeTree,String audioState,int width,int height);
        void failed(String reason);
    }
    private final NativePackage file;
    private final ExecutorService worker = Executors.newSingleThreadExecutor();
    private final Paint paint = new Paint(Paint.FILTER_BITMAP_FLAG);
    private final AudioTransport audio;
    private final NativeTextPane textPane;
    private final NativeCollectionPane collectionPane;
    private Bitmap bitmap;
    private volatile boolean closed;
    private boolean pending;
    private JSONObject accessibilityTree=new JSONObject();
    private int focused=-1,keyboardFocus=-1,hovered=-1;
    private int appliedScale=-1;
    private final Nodes nodes=new Nodes();
    private int tick, fromX, fromY;
    private String audioSignature="";
    private InputPicker inputPicker;
    private FrameObserver frameObserver;
    private long frameGeneration,reportedFrame;
    private String frameState="{}",frameTree="{}",frameAudio="{}";
    public void setInputPicker(InputPicker picker){inputPicker=picker;}
    public void setFrameObserver(FrameObserver observer){
        if(android.os.Looper.myLooper()!=android.os.Looper.getMainLooper())throw new IllegalStateException("Frame observation belongs to the view thread");
        frameObserver=observer;reportedFrame=0;invalidate();
    }
    private final Runnable advance = () -> render("{\"method\":\"tick\",\"tick\":" + (++tick) + "}");
    public PackageView(Context context, NativePackage file) {
        super(context);
        this.file = file;
        this.audio = new AudioTransport(file);
        this.textPane = new NativeTextPane(this,file,worker,this::editCommand);
        this.collectionPane = new NativeCollectionPane(this,file,worker,this::taskError,this::openCreatedFile);
        worker.execute(()->{try{NativeAcceleration.initialize(getContext());}
            catch(IOException error){post(()->{if(!closed)taskError(error);});}});
        setFocusable(true);
        setFocusableInTouchMode(true);
        setImportantForAccessibility(IMPORTANT_FOR_ACCESSIBILITY_YES);
        setContentDescription("Asterion representation");
    }
    public void refresh() { render(null); }
    private void render(String event) {
        if (closed || getWidth() <= 0 || getHeight() <= 0) return;
        removeCallbacks(advance);
        if (pending && event == null) return;
        pending = true;
        float scale = Math.min(1f, 960f / Math.max(getWidth(), getHeight()));
        int w = Math.max(260, Math.round(getWidth()*scale)), h = Math.max(200, Math.round(getHeight()*scale));
        final int textScale=Math.max(75,Math.min(200,Math.round(getResources().getConfiguration().fontScale*100)));
        worker.execute(() -> {
            if(closed)return;
            try {
                // The first size/scale frame initializes layout before events are accepted.
                if(appliedScale!=textScale&&event==null){
                    file.request("{\"method\":\"textScale\",\"percent\":"+textScale+"}");
                    appliedScale=textScale;
                }
                JSONObject selection=null,prompt=null,editor=null,conversation=null,nativeMenu=null,nativeSearch=null,taskPrompt=null,taskReply=null,creatorReply=null,collectionReply=null,textReply=null;
                if (event != null) {
                    String response=file.request(event);
                    if(response.startsWith("{")){
                        JSONObject reply=new JSONObject(response);
                        // A native selection exposes operational context for
                        // exploration. It is not a request for scalar editing.
                        if(!(reply.has("selection")&&reply.has("content")))selection=reply.optJSONObject("context");
                        prompt=reply.optJSONObject("commandPrompt");
                        editor=reply.optJSONObject("editorPrompt");
                        if(reply.has("resolution")||(("committed".equals(reply.optString("status"))||"awaiting-joint-publication".equals(reply.optString("status")))&&reply.has("contextId")))conversation=reply;
                        nativeMenu=reply.optJSONObject("nativeMenu");nativeSearch=reply.optJSONObject("nativeSearchPrompt");
                        taskPrompt=reply.optJSONObject("taskPrompt");if(taskPrompt==null)taskPrompt=reply.optJSONObject("actionPrompt");
                        if("asterion.action-task/1".equals(reply.optString("protocol")))taskReply=reply;
                        if("asterion.native-creator/1".equals(reply.optString("protocol")))creatorReply=reply;
                        if("asterion.native-collection/1".equals(reply.optString("protocol")))collectionReply=reply;
                        if("asterion.native-text/1".equals(reply.optString("protocol"))&&reply.optBoolean("open")&&
                            ("read".equals(reply.optString("operation"))||"compare".equals(reply.optString("operation"))))textReply=reply;
                    }
                }
                final JSONObject selectedContext=selection,commandContext=prompt,editorContext=editor,conversationReply=conversation,menuContext=nativeMenu,searchContext=nativeSearch;
                final JSONObject productionPrompt=taskPrompt,productionTask=taskReply;
                final JSONObject constructionJob=creatorReply;
                final JSONObject collectionWork=collectionReply;
                final JSONObject authoredText=textReply;
                if(closed)return;
                JSONObject state = new JSONObject(file.request("{\"method\":\"viewState\"}"));
                String signature=state.optString("media")+"@"+state.optLong("mediaGeneration");
                if(!signature.equals(audioSignature)){audio.close();audioSignature=signature;}
                int clock = audio.advance(state.optInt("tick"), state.optBoolean("playing"),!state.has("media")||state.optBoolean("mediaLoop"),
                    state.optLong("timeMs",(long)state.optInt("tick")*50),state.optJSONObject("mediaRange"));
                if(audio.finished()&&state.has("media")){
                    file.request(new JSONObject().put("method","mediaSelect").put("object",state.getString("media")).put("playing",false).toString());
                    state.put("playing",false);
                }
                if (clock != state.optInt("tick")) {
                    file.request("{\"method\":\"tick\",\"tick\":"+clock+"}");
                    state.put("tick",clock);
                }
                if(closed)return;
                final Bitmap next;
                long bitmapBytes=ForeignMemory.frameBitmapBytes(w,h);
                try(ForeignMemory.Lease transfer=ForeignMemory.reserve(ForeignMemory.frameArrayBytes(w,h))){
                    ForeignMemory.Lease retained=ForeignMemory.reserve(bitmapBytes);
                    try {
                        int[] pixels=file.frame(w,h);
                        Bitmap candidate=Bitmap.createBitmap(pixels,w,h,Bitmap.Config.ARGB_8888);
                        if((long)candidate.getAllocationByteCount()>bitmapBytes){
                            // Never submitted to a Canvas: safe to discard immediately.
                            candidate.recycle();
                            throw new IOException("E_RESOURCE_EXHAUSTED: Android bitmap exceeds its admitted extent");
                        }
                        ForeignMemory.track(candidate,retained);retained=null;
                        next=candidate;
                    } finally {if(retained!=null)retained.close();}
                }
                JSONObject tree=new JSONObject(file.request("{\"method\":\"accessibilityTree\"}"));
                String actualState=state.toString(),actualTree=tree.toString(),actualAudio=audio.observation().toString();
                post(() -> {
                    if (closed) return;
                    boolean changed=!String.valueOf(tree.optJSONArray("nodes")).equals(String.valueOf(accessibilityTree.optJSONArray("nodes")));
                    bitmap=next; accessibilityTree=tree;pending=false; invalidate();
                    frameGeneration++;frameState=actualState;frameTree=actualTree;frameAudio=actualAudio;
                    if(changed){
                        if(focused>=nodeCount())focused=-1;
                        if(keyboardFocus>=nodeCount())keyboardFocus=-1;
                        sendAccessibilityEvent(AccessibilityEvent.TYPE_WINDOW_CONTENT_CHANGED);
                    }
                    tick=state.optInt("tick");
                    setContentDescription(state.optBoolean("reading")?state.optString("presentationTitle","Asterion document"):state.optString("selected"));
                    if(selectedContext!=null)editContext(selectedContext);
                    if(commandContext!=null)editCommand(commandContext);
                    if(editorContext!=null)editForm(editorContext);
                    if(conversationReply!=null)showConversation(conversationReply);
                    if(menuContext!=null)showNativeMenu(menuContext);
                    if(searchContext!=null)searchNativeKnowledge(searchContext);
                    if(productionPrompt!=null)editTask(productionPrompt);
                    if(productionTask!=null)showTask(productionTask,true);
                    if(constructionJob!=null)showCreator(constructionJob,true);
                    if(collectionWork!=null)collectionPane.show(collectionWork,true);
                    if(authoredText!=null)textPane.show(authoredText);
                    removeCallbacks(advance);
                    if (state.optBoolean("playing")) postDelayed(advance,50);
                });
            } catch (Exception problem) {
                post(() -> { if (!closed) { pending=false; setContentDescription("Asterion view: action unavailable");
                    if(frameObserver!=null)frameObserver.failed(String.valueOf(problem.getMessage()));
                    Toast.makeText(getContext(),String.valueOf(problem.getMessage()),Toast.LENGTH_LONG).show();invalidate(); }});
            }
        });
    }
    private void editTask(JSONObject descriptor){
        if(closed)return;
        try{
            final boolean single="single".equals(descriptor.optString("execution"));
            android.widget.LinearLayout form=new android.widget.LinearLayout(getContext());form.setOrientation(1);
            android.widget.ScrollView scroll=new android.widget.ScrollView(getContext());scroll.addView(form);
            EditText instruction=new EditText(getContext());instruction.setMinLines(3);instruction.setContentDescription("Production request");
            instruction.setHint(descriptor.optString("instructionPlaceholder","Describe the result you want."));form.addView(instruction);
            if(descriptor.optBoolean("hideInstruction"))instruction.setVisibility(View.GONE);
            JSONObject inputs=descriptor.optJSONObject("inputDefaults")==null?new JSONObject():new JSONObject(descriptor.getJSONObject("inputDefaults").toString());
            if(inputs.has("instruction")&&!inputs.isNull("instruction"))instruction.setText(inputs.getString("instruction"));
            JSONObject originals=new JSONObject();JSONArray slots=descriptor.optJSONArray("inputSlots");
            if(slots!=null)for(int i=0;i<slots.length();i++){
                final JSONObject slot=slots.getJSONObject(i);final String id=slot.getString("id");final android.widget.TextView selection=new android.widget.TextView(getContext());
                android.widget.Button pick=new android.widget.Button(getContext());pick.setAllCaps(false);pick.setText("Choose "+slot.optString("label",id));
                pick.setOnClickListener(v->{
                    if(inputPicker==null){Toast.makeText(getContext(),"The opening host has not connected its granted document picker.",Toast.LENGTH_LONG).show();return;}
                    JSONArray allowed=slot.optJSONArray("acceptedMimeTypes");if(allowed==null)allowed=slot.optJSONArray("mimeTypes");
                    String[] types=new String[allowed==null?0:allowed.length()];for(int j=0;j<types.length;j++)types[j]=allowed.optString(j);
                    inputPicker.choose(types,slot.optBoolean("multiple"),uris->{
                        pick.setEnabled(false);selection.setText("Capturing the selected original…");
                        worker.execute(()->{try{
                            JSONArray handles=new JSONArray();long maximum=slot.getLong("maxBytes");
                            for(android.net.Uri uri:uris){if(closed)return;String mime=getContext().getContentResolver().getType(uri);boolean admitted=types.length==0;
                                for(String type:types)if(type.equals(mime)||(type.endsWith("/*")&&mime!=null&&mime.startsWith(type.substring(0,type.length()-1))))admitted=true;
                                if(!admitted)throw new IOException("E_TYPE: the selected original does not match this native input slot");
                                handles.put(new JSONObject(file.importGrantedUri(getContext(),uri,maximum)));
                            }
                            post(()->{if(!closed)try{originals.put(id,handles);selection.setText(handles.length()+" original input(s) selected");pick.setEnabled(true);}catch(Exception e){taskError(e);}});
                        }catch(Exception e){post(()->{if(!closed){pick.setEnabled(true);selection.setText("Original selection was not completed");taskError(e);}});}});
                    });
                });form.addView(pick);form.addView(selection);
            }
            JSONArray parameters=descriptor.optJSONArray("parameterControls");java.util.LinkedHashMap<String,View> controls=new java.util.LinkedHashMap<>();
            if(parameters!=null)for(int i=0;i<parameters.length();i++){
                JSONObject field=parameters.getJSONObject(i);String id=field.getString("id");android.widget.TextView label=new android.widget.TextView(getContext());label.setText(field.optString("label",id));form.addView(label);
                View control;
                if("choice".equals(field.optString("type"))){android.widget.Spinner choices=new android.widget.Spinner(getContext());JSONArray options=field.getJSONArray("options");java.util.ArrayList<String> labels=new java.util.ArrayList<>();int chosen=0;
                    for(int j=0;j<options.length();j++){JSONObject option=options.getJSONObject(j);labels.add(option.optString("label",String.valueOf(option.get("value"))));if(option.get("value").equals(field.opt("default")))chosen=j;}
                    choices.setAdapter(new android.widget.ArrayAdapter<String>(getContext(),android.R.layout.simple_spinner_dropdown_item,labels));choices.setSelection(chosen);control=choices;
                }else if("boolean".equals(field.optString("type"))){android.widget.CheckBox value=new android.widget.CheckBox(getContext());value.setChecked(field.optBoolean("default"));control=value;
                }else{EditText value=new EditText(getContext());value.setSingleLine(true);value.setText(field.has("default")?String.valueOf(field.opt("default")):"");
                    if("number".equals(field.optString("type"))||"integer".equals(field.optString("type")))value.setInputType(android.text.InputType.TYPE_CLASS_NUMBER|android.text.InputType.TYPE_NUMBER_FLAG_SIGNED|android.text.InputType.TYPE_NUMBER_FLAG_DECIMAL);
                    control=value;}
                control.setContentDescription(field.optString("label",id));controls.put(id,control);form.addView(control);
            }
            JSONArray offers=descriptor.optJSONArray("producers");android.widget.Spinner producers=new android.widget.Spinner(getContext());
            if(descriptor.has("producerRole")&&!descriptor.isNull("producerRole")){
                java.util.ArrayList<String> labels=new java.util.ArrayList<>();if(offers!=null)for(int i=0;i<offers.length();i++){JSONObject offer=offers.getJSONObject(i);labels.add(offer.optString("profile","Executable")+" · "+offer.getString("operation"));}
                if(labels.isEmpty())labels.add("Attach a compatible executable to this file");
                producers.setAdapter(new android.widget.ArrayAdapter<String>(getContext(),android.R.layout.simple_spinner_dropdown_item,labels));producers.setContentDescription("Actual native construction executable");form.addView(producers);
            }
            JSONArray cooperation=descriptor.optJSONArray("cooperationSlots");
            java.util.LinkedHashMap<String,java.util.ArrayList<android.widget.CheckBox>> cooperationControls=new java.util.LinkedHashMap<>();
            java.util.LinkedHashMap<String,java.util.ArrayList<android.widget.Spinner[]>> drawingControls=new java.util.LinkedHashMap<>();
            if(cooperation!=null)for(int i=0;i<cooperation.length();i++){
                JSONObject slot=cooperation.getJSONObject(i);String id=slot.getString("id");
                android.widget.TextView heading=new android.widget.TextView(getContext());heading.setText(slot.optString("label",id));form.addView(heading);
                JSONArray compatible=slot.getJSONArray("offers");java.util.ArrayList<android.widget.CheckBox> choices=new java.util.ArrayList<>();
                java.util.ArrayList<android.widget.Spinner[]> drawingChoices=new java.util.ArrayList<>();
                if(slot.optBoolean("nativeVectorResultChoice")||slot.optBoolean("nativeRetainedSceneChoice"))drawingControls.put(id,drawingChoices);
                for(int j=0;j<compatible.length();j++){
                    JSONObject offer=compatible.getJSONObject(j);android.widget.CheckBox choice=new android.widget.CheckBox(getContext());
                    String title=offer.isNull("title")?"":offer.optString("title");
                    if(title.isEmpty())title=offer.optString("profile","Knowledge")+" · "+offer.getString("namespace");
                    choice.setText(title);choice.setContentDescription(title);choices.add(choice);form.addView(choice);
                    if(slot.optBoolean("nativeVectorResultChoice")){
                        JSONArray drawings=offer.optJSONArray("vectorDrawingOptions");if(drawings==null)drawings=new JSONArray();
                        final JSONArray available=drawings;
                        android.widget.Spinner drawing=new android.widget.Spinner(getContext()),layer=new android.widget.Spinner(getContext());
                        drawing.setContentDescription("Saved drawing");layer.setContentDescription("Layer to animate");
                        java.util.ArrayList<String> titles=new java.util.ArrayList<>();
                        for(int r=0;r<available.length();r++)titles.add(available.getJSONObject(r).getString("title"));
                        if(titles.isEmpty())titles.add("No compatible saved drawing");
                        drawing.setAdapter(new android.widget.ArrayAdapter<>(getContext(),android.R.layout.simple_spinner_dropdown_item,titles));
                        drawing.setVisibility(View.GONE);layer.setVisibility(View.GONE);form.addView(drawing);form.addView(layer);
                        drawingChoices.add(new android.widget.Spinner[]{drawing,layer});
                        drawing.setOnItemSelectedListener(new android.widget.AdapterView.OnItemSelectedListener(){
                            public void onNothingSelected(android.widget.AdapterView<?> parent){}
                            public void onItemSelected(android.widget.AdapterView<?> parent,View value,int index,long key){
                                JSONObject selected=available.optJSONObject(index);
                                JSONArray layers=selected==null?null:selected.optJSONArray("layers");
                                java.util.ArrayList<String> names=new java.util.ArrayList<>();
                                if(layers!=null)for(int k=0;k<layers.length();k++)names.add(layers.optJSONObject(k).optString("label"));
                                layer.setAdapter(new android.widget.ArrayAdapter<>(getContext(),android.R.layout.simple_spinner_dropdown_item,names));
                            }
                        });
                        choice.setEnabled(available.length()>0);
                        if(!choice.isEnabled()){
                            android.widget.TextView note=new android.widget.TextView(getContext());note.setText("No compatible saved editable drawing found.");form.addView(note);
                        }
                        choice.setOnCheckedChangeListener((button,checked)->{
                            drawing.setVisibility(checked?View.VISIBLE:View.GONE);layer.setVisibility(checked?View.VISIBLE:View.GONE);
                            if(checked)for(android.widget.CheckBox other:choices)if(other!=choice)other.setChecked(false);
                        });
                    }else if(slot.optBoolean("nativeRetainedSceneChoice")){
                        JSONArray scenes=offer.optJSONArray("retainedSceneOptions");if(scenes==null)scenes=new JSONArray();
                        android.widget.Spinner scene=new android.widget.Spinner(getContext());
                        scene.setContentDescription("Saved editable 3D scene");scene.setVisibility(View.GONE);
                        java.util.ArrayList<String> names=new java.util.ArrayList<>();
                        for(int k=0;k<scenes.length();k++)names.add(scenes.getJSONObject(k).getString("title"));
                        if(names.isEmpty())names.add("No saved editable 3D scene");
                        scene.setAdapter(new android.widget.ArrayAdapter<>(getContext(),android.R.layout.simple_spinner_dropdown_item,names));
                        drawingChoices.add(new android.widget.Spinner[]{scene});form.addView(scene);
                        choice.setEnabled(scenes.length()>0);
                        if(!choice.isEnabled()){android.widget.TextView note=new android.widget.TextView(getContext());
                            note.setText("No saved editable 3D scene found in this clip.");form.addView(note);}
                        choice.setOnCheckedChangeListener((button,checked)->{scene.setVisibility(checked?View.VISIBLE:View.GONE);
                            if(checked)for(android.widget.CheckBox other:choices)if(other!=choice)other.setChecked(false);});
                    }else if(!slot.optBoolean("multiple"))choice.setOnCheckedChangeListener((button,checked)->{if(checked)for(android.widget.CheckBox other:choices)if(other!=choice)other.setChecked(false);});
                }
                if(compatible.length()==0){android.widget.TextView note=new android.widget.TextView(getContext());note.setText("Attach a compatible Knowledge file to make a selection.");form.addView(note);}
                cooperationControls.put(id,choices);
            }
            AlertDialog.Builder builder=new AlertDialog.Builder(getContext()).setTitle(descriptor.optString("title","Production request")).setView(scroll)
                .setNegativeButton("Close",null).setPositiveButton("Start",null);
            if(!single)builder.setNeutralButton("Retained tasks",(d,w)->showRetainedTasks(descriptor.optString("object",null),null));
            AlertDialog dialog=builder.create();
            dialog.setOnShowListener(d->dialog.getButton(AlertDialog.BUTTON_POSITIVE).setOnClickListener(v->{try{
                if(slots!=null)for(int i=0;i<slots.length();i++){JSONObject slot=slots.getJSONObject(i);if(slot.optBoolean("required")&&(originals.optJSONArray(slot.getString("id"))==null||originals.getJSONArray(slot.getString("id")).length()==0))throw new IOException("Choose "+slot.optString("label",slot.getString("id")));}
                if(parameters!=null)for(int i=0;i<parameters.length();i++){JSONObject field=parameters.getJSONObject(i);String id=field.getString("id"),type=field.optString("type");View control=controls.get(id);Object value;
                    if(control instanceof android.widget.Spinner)value=field.getJSONArray("options").getJSONObject(((android.widget.Spinner)control).getSelectedItemPosition()).get("value");
                    else if(control instanceof android.widget.CheckBox)value=((android.widget.CheckBox)control).isChecked();
                    else{String text=((EditText)control).getText().toString();if("integer".equals(type))value=Long.parseLong(text.trim());else if("number".equals(type))value=Double.parseDouble(text.trim());else value=text;
                        if(value instanceof Number){double number=((Number)value).doubleValue();if(!Double.isFinite(number)||field.has("minimum")&&number<field.getDouble("minimum")||field.has("maximum")&&number>field.getDouble("maximum"))throw new IOException(field.optString("label",id)+": outside the native control range");}}
                    inputs.put(id,value);
                }
                inputs.put("instruction",instruction.getText().toString());
                if(!"nativeCollection".equals(descriptor.optString("hostOperation")))inputs.put("nativeInputs",originals);
                if(descriptor.has("producerRole")&&!descriptor.isNull("producerRole")){
                    if(offers==null||offers.length()==0)throw new IOException("Attach a compatible native executable before construction.");
                    JSONObject offer=offers.getJSONObject(producers.getSelectedItemPosition()),producer=new JSONObject(),values=new JSONObject();
                    for(String key:new String[]{"namespace","revision","operation","constructionRole","lease","lease_epoch","generation","binding"})if(offer.has(key))producer.put(key,offer.get(key));
                    JSONObject roles=offer.getJSONObject("contract").getJSONObject("inputs"),defaults=offer.optJSONObject("inputs");
                    for(java.util.Iterator<String> names=roles.keys();names.hasNext();){String name=names.next();if(name.equals(offer.getString("constructionRole"))||name.equals("instruction")||name.equals("seed")||name.equals("revision"))continue;
                        if(name.equals("nativeInputs"))values.put(name,originals);else if(inputs.has(name))values.put(name,inputs.get(name));else if(defaults!=null&&defaults.has(name))values.put(name,defaults.get(name));else values.put(name,JSONObject.NULL);}
                    producer.put("inputs",values);inputs.put("producer",producer);
                }
                if(cooperation!=null)for(int i=0;i<cooperation.length();i++){
                    JSONObject slot=cooperation.getJSONObject(i);String id=slot.getString("id");JSONArray selected=new JSONArray(),compatible=slot.getJSONArray("offers");
                    java.util.ArrayList<android.widget.CheckBox> choices=cooperationControls.get(id);
                    for(int j=0;j<choices.size();j++)if(choices.get(j).isChecked()){
                        JSONObject offer=compatible.getJSONObject(j),handle=new JSONObject();
                        for(String key:new String[]{"namespace","revision","operation","lease","lease_epoch","generation","selector","binding"})if(offer.has(key))handle.put(key,offer.get(key));
                        JSONObject related=slot.optJSONObject("requiredRelatedContracts");if(related!=null)for(java.util.Iterator<String> keys=related.keys();keys.hasNext();){String key=keys.next();handle.put(key,offer.getJSONObject(key));}
                        if(slot.optBoolean("nativeVectorResultChoice")){
                            android.widget.Spinner[] pickers=drawingControls.get(id).get(j);
                            JSONObject drawing=offer.getJSONArray("vectorDrawingOptions").getJSONObject(pickers[0].getSelectedItemPosition());
                            JSONObject paintLayer=drawing.getJSONArray("layers").getJSONObject(pickers[1].getSelectedItemPosition());
                            inputs.put("drawingObject",drawing.getString("object"));inputs.put("vectorLayer",paintLayer.getInt("value"));
                        }else if(slot.optBoolean("nativeRetainedSceneChoice")){
                            android.widget.Spinner picker=drawingControls.get(id).get(j)[0];
                            JSONObject scene=offer.getJSONArray("retainedSceneOptions").getJSONObject(picker.getSelectedItemPosition());
                            inputs.put("retainedSceneObject",scene.getString("object"));
                        }
                        selected.put(handle);
                    }
                    if(slot.optBoolean("required")&&selected.length()==0)throw new IOException("Choose "+slot.optString("label",id));
                    if(!slot.optBoolean("multiple")&&selected.length()>1||slot.has("maximumSelections")&&selected.length()>slot.getInt("maximumSelections"))throw new IOException("Too many files selected for "+slot.optString("label",id));
                    inputs.put(id,slot.optBoolean("multiple")?selected:selected.length()==0?JSONObject.NULL:selected.get(0));
                }
                JSONObject request=new JSONObject().put("method",single?"derivativeAction":"derivativeTask").put("operation",single?"invoke":"start").put("namespace",descriptor.getString("namespace"))
                    .put("revision",descriptor.getString("revision")).put("expected",descriptor.getString("revision")).put("object",descriptor.getString("object")).put("action",descriptor.getString("action"))
                    .put("selection",descriptor.opt("selection")).put("inputs",inputs);
                dialog.dismiss();if(single)runAction(request);else render(request.toString());
            }catch(Exception e){taskError(e);}}));dialog.show();
        }catch(Exception e){taskError(e);}
    }
    private void runAction(JSONObject request){
        if(closed)return;
        AlertDialog progress=new AlertDialog.Builder(getContext()).setTitle("Creating native output")
            .setMessage("The selected file is carrying out its production request.").setCancelable(false)
            .setNegativeButton("Cancel",(dialog,which)->file.cancel()).create();progress.show();
        worker.execute(()->{try{
            JSONObject output=new JSONObject(file.request(request.toString()));
            post(()->{progress.dismiss();if(closed)return;
                if("asterion.native-creator/1".equals(output.optString("protocol"))){showCreator(output,true);return;}
                if("asterion.native-collection/1".equals(output.optString("protocol"))){collectionPane.show(output,true);return;}
                JSONArray produced=output.optJSONArray("outputs");
                if(produced!=null&&produced.length()>0)showTaskOutputs(output);
                else{Toast.makeText(getContext(),"Native action completed.",Toast.LENGTH_SHORT).show();refresh();}
            });
        }catch(Exception error){post(()->{progress.dismiss();if(!closed){taskError(error);refresh();}});}});
    }
    private void taskError(Exception error){if(!closed)Toast.makeText(getContext(),String.valueOf(error.getMessage()),Toast.LENGTH_LONG).show();}
    private void showCreator(JSONObject value,boolean run){
        if(closed)return;try{new CreatorPanel(value).open(run);}catch(Exception error){taskError(error);}
    }
    private final class CreatorPanel{
        final String id,sourceRevision;final android.widget.TextView status;final AlertDialog dialog;
        final android.widget.Button proceed,pause,cancel,inspect;
        volatile boolean continuing=false,active=true,running=false;JSONObject latest;
        CreatorPanel(JSONObject value)throws Exception{
            id=value.getString("job");sourceRevision=value.getString("producerRevision");latest=value;
            android.widget.LinearLayout layout=new android.widget.LinearLayout(getContext());layout.setOrientation(1);
            status=conversationText("");layout.addView(status);proceed=control("Continue",layout);pause=control("Pause",layout);
            cancel=control("Cancel construction",layout);inspect=control("Open created file",layout);
            dialog=new AlertDialog.Builder(getContext()).setTitle("File construction").setView(layout).setNegativeButton("Close",null).create();
            dialog.setOnDismissListener(d->{active=false;continuing=false;});
            proceed.setOnClickListener(v->advance());pause.setOnClickListener(v->interrupt(false));cancel.setOnClickListener(v->interrupt(true));
            inspect.setOnClickListener(v->{JSONObject target=latest.optJSONObject("targetFile");if(target!=null)openCreatedFile(target);});update(value);
        }
        android.widget.Button control(String name,android.widget.LinearLayout layout){android.widget.Button button=new android.widget.Button(getContext());button.setAllCaps(false);button.setText(name);layout.addView(button);return button;}
        boolean terminal(JSONObject value){String phase=value.optString("phase");return phase.equals("complete")||phase.equals("rejected")||phase.equals("cancelled");}
        JSONObject request(String operation)throws Exception{return new JSONObject(file.request(new JSONObject().put("method","nativeCreator").put("operation",operation)
            .put("job",id).put("consumerRevision",sourceRevision).toString()));}
        void open(boolean run){dialog.show();if(run)advance();}
        void update(JSONObject value){
            latest=value;if(closed||!active)return;
            String phase=value.optString("phase","pending"),message=phase.replace('_',' ')+" · "+value.optString("derivative")+" · checkpoint "+value.optLong("sequence");
            if(value.has("pending")&&!value.isNull("pending"))message+="\n"+String.valueOf(value.opt("pending"));
            if(value.optBoolean("published"))message+="\nThe independently reviewed file has been published.";
            status.setText(message);proceed.setEnabled(!running&&!terminal(value));pause.setEnabled(!terminal(value));cancel.setEnabled(!terminal(value));
            inspect.setEnabled(phase.equals("complete")&&value.optJSONObject("targetFile")!=null);
        }
        void advance(){
            if(running||closed||!active)return;running=true;continuing=true;proceed.setEnabled(false);
            worker.execute(()->{try{
                JSONObject value=request("inspect");
                while(active&&!closed&&continuing&&!terminal(value)){
                    value=request("advance");final JSONObject current=value;post(()->update(current));
                }
            }catch(Exception error){post(()->{if(active&&!closed)taskError(error);});}
            finally{running=false;try{final JSONObject current=request("inspect");post(()->{update(current);if(active&&!closed&&current.optString("phase").equals("complete"))openCreatedFile(current.optJSONObject("targetFile"));});}
                catch(Exception error){post(()->{if(active&&!closed)taskError(error);});}}
            });
        }
        void interrupt(boolean stop){
            continuing=false;if(running)file.cancel();
            worker.execute(()->{try{final JSONObject value=request(stop?"cancel":"inspect");post(()->{update(value);if(!stop&&active&&!closed)status.append("\nPaused at the last durable checkpoint. Continue preserves the exact sources and independent plan.");});}
                catch(Exception error){post(()->taskError(error));}});
        }
    }
    private void openCreatedFile(JSONObject target){
        if(closed||target==null)return;
        worker.execute(()->{NativePackage created=null;try{
            JSONObject capability=new JSONObject(file.request(new JSONObject().put("method","nativeConstructedView").put("namespace",target.getString("namespace"))
                .put("revision",target.getString("revision")).toString()));
            if("K07".equals(capability.optString("profile"))){post(()->{if(!closed)Toast.makeText(getContext(),"The Identification Taxonomy is available to authorized native queries.",Toast.LENGTH_LONG).show();});return;}
            created=new NativePackage(new java.io.File(capability.getString("path")),capability.getJSONObject("hostOptions").toString());
            final NativePackage independent=created;post(()->{
                if(closed){independent.close();return;}
                PackageView viewer=new PackageView(getContext(),independent);viewer.setInputPicker(inputPicker);viewer.setFrameObserver(frameObserver);
                android.widget.FrameLayout layout=new android.widget.FrameLayout(getContext());layout.addView(viewer,new android.widget.FrameLayout.LayoutParams(-1,-1));
                AlertDialog dialog=new AlertDialog.Builder(getContext()).setTitle("Created "+capability.optString("profile","file")).setView(layout).setNegativeButton("Close",null).create();
                dialog.setOnDismissListener(d->{viewer.close();independent.close();});dialog.show();
                if(dialog.getWindow()!=null)dialog.getWindow().setLayout(android.view.ViewGroup.LayoutParams.MATCH_PARENT,android.view.ViewGroup.LayoutParams.MATCH_PARENT);
                viewer.refresh();
            });
        }catch(Exception error){if(created!=null)created.close();post(()->taskError(error));}});
    }
    public void showRetainedTasks(){showRetainedTasks(null,null);}
    private void showRetainedTasks(String object,Long after){
        worker.execute(()->{try{
            JSONObject request=new JSONObject().put("method","derivativeTask").put("operation","list").put("limit",16);
            if(object!=null)request.put("object",object);if(after!=null)request.put("after",after);
            JSONObject page=new JSONObject(file.request(request.toString()));post(()->{if(closed)return;try{
                JSONArray tasks=page.getJSONArray("tasks");String[] names=new String[tasks.length()];for(int i=0;i<names.length;i++){JSONObject row=tasks.getJSONObject(i);names[i]=row.optString("instruction",row.optString("action","Production"))+" · "+row.getJSONObject("task").getString("status");}
                AlertDialog.Builder dialog=new AlertDialog.Builder(getContext()).setTitle("Retained tasks").setItems(names,(d,index)->worker.execute(()->{try{
                    String id=tasks.getJSONObject(index).getJSONObject("task").getString("id");JSONObject actual=taskRequest(id,"state");post(()->showTask(actual,false));
                }catch(Exception e){post(()->taskError(e));}})).setNegativeButton("Close",null);
                if(!page.optBoolean("complete")&&!page.isNull("after"))dialog.setNeutralButton("More",(d,w)->showRetainedTasks(object,page.optLong("after")));
                dialog.show();
            }catch(Exception e){taskError(e);}});
        }catch(Exception e){post(()->taskError(e));}});
    }
    private JSONObject taskRequest(String id,String operation)throws Exception{
        return new JSONObject(file.request(new JSONObject().put("method","derivativeTask").put("task",id).put("operation",operation).toString()));
    }
    private void showTask(JSONObject reply,boolean run){
        if(closed)return;try{new TaskPanel(reply).open(run);}catch(Exception e){taskError(e);}
    }
    private final class TaskPanel{
        final String id;final android.widget.TextView text;final AlertDialog dialog;final android.widget.Button proceed,pause,cancel;
        volatile boolean continuing=false,active=true,running=false;String rendered="";
        TaskPanel(JSONObject initial)throws Exception{
            id=initial.getJSONObject("task").getString("id");android.widget.LinearLayout layout=new android.widget.LinearLayout(getContext());layout.setOrientation(1);
            text=conversationText("");layout.addView(text);proceed=taskButton("Continue",layout);pause=taskButton("Pause",layout);cancel=taskButton("Cancel task",layout);
            dialog=new AlertDialog.Builder(getContext()).setTitle("Retained production task").setView(layout).setNegativeButton("Close",null).create();
            dialog.setOnDismissListener(d->{active=false;continuing=false;});
            proceed.setOnClickListener(v->advance(true));pause.setOnClickListener(v->interrupt("pause"));cancel.setOnClickListener(v->interrupt("cancel"));update(initial);
        }
        android.widget.Button taskButton(String label,android.widget.LinearLayout layout){android.widget.Button button=new android.widget.Button(getContext());button.setAllCaps(false);button.setText(label);layout.addView(button);return button;}
        void open(boolean run){dialog.show();if(run)advance(true);}
        void update(JSONObject value){if(closed||!active)return;JSONObject task=value.optJSONObject("task"),checkpoint=value.optJSONObject("checkpoint");if(task==null)return;
            String state=task.optString("status");text.setText(state+" · retained stage "+task.optLong("stage")+(checkpoint==null?"":"\n"+checkpoint.optString("phase")));
            boolean terminal=state.equals("completed")||state.equals("cancelled")||state.equals("invalidated")||state.equals("failed");
            proceed.setEnabled(!running&&!terminal);pause.setEnabled(!terminal);cancel.setEnabled(!terminal);
            if(state.equals("completed")&&!rendered.equals(task.optString("checkpoint"))){rendered=task.optString("checkpoint");worker.execute(()->{try{JSONObject output=taskRequest(id,"result");post(()->showTaskOutputs(output));}catch(Exception e){post(()->taskError(e));}});}
        }
        void advance(boolean resume){if(running||closed||!active)return;continuing=true;running=true;proceed.setEnabled(false);
            worker.execute(()->{try{
                JSONObject value=resume?taskRequest(id,"recover"):taskRequest(id,"state");
                if(resume&&value.getJSONObject("task").optString("status").equals("paused"))value=taskRequest(id,"resume");
                while(active&&!closed&&continuing&&value.getJSONObject("task").optString("status").equals("queued")){
                    JSONObject stage=taskRequest(id,"run");value=taskRequest(id,"state");final JSONObject current=value;post(()->update(current));
                    if(!stage.optBoolean("stageExecuted"))break;
                }
                final JSONObject current=value;post(()->{running=false;update(current);});
            }catch(Exception e){post(()->{running=false;taskError(e);proceed.setEnabled(true);});}});
        }
        void interrupt(String operation){continuing=false;if(running)file.cancel();worker.execute(()->{try{JSONObject value=taskRequest(id,operation);post(()->update(value));}catch(Exception e){post(()->taskError(e));}});}
    }
    private void showTaskOutputs(JSONObject output){
        if(closed)return;try{JSONArray options=new JSONArray();collectTaskOutputs(output,options);if(options.length()==0){taskError(new IOException("The completed task has no retained native output to inspect."));return;}
            showNativeMenu(new JSONObject().put("title","Completed native outputs").put("options",options));refresh();
        }catch(Exception e){taskError(e);}
    }
    private void collectTaskOutputs(JSONObject output,JSONArray options)throws Exception{
        JSONObject offer=output.optJSONObject("nativeSceneSaveOffer");
        if(offer!=null)options.put(new JSONObject().put("label","Save editable scene").put("request",
            new JSONObject().put("method","nativeSaveE03Scene").put("operation","prepare")
                .put("object",offer.getString("object")).put("namespace",offer.getString("namespace"))
                .put("revision",offer.getString("revision")).put("expected",offer.getString("revision"))));
        JSONArray values=output.optJSONArray("outputs");if(values==null||values.length()==0)values=output.optJSONArray("objects");if(values==null)return;
        for(int i=0;i<values.length();i++){JSONObject value=values.optJSONObject(i);if(value==null)continue;if(value.has("production")){collectTaskOutputs(value.getJSONObject("production"),options);continue;}
            if(!value.has("object"))continue;JSONObject request=new JSONObject().put("method","viewSelect").put("object",value.getString("object"));
            for(String key:new String[]{"namespace","revision","outputView","hostView"})if(value.has(key))request.put(key,value.get(key));
            if(value.has("revision"))request.put("expected",value.getString("revision"));
            options.put(new JSONObject().put("label",value.optString("title","Inspect output "+(options.length()+1))).put("request",request));
        }
    }
    private void editForm(JSONObject descriptor){
        if(closed)return;
        try{
            android.widget.LinearLayout form=new android.widget.LinearLayout(getContext());form.setOrientation(1);
            int pad=Math.round(16*getResources().getDisplayMetrics().density);form.setPadding(pad,0,pad,0);
            android.widget.ScrollView scroll=new android.widget.ScrollView(getContext());scroll.addView(form);
            JSONArray fields=descriptor.getJSONArray("fields");
            java.util.ArrayList<android.view.View> controls=new java.util.ArrayList<>();
            for(int i=0;i<fields.length();i++){
                JSONObject field=fields.getJSONObject(i);
                String label=field.getString("label"),kind=field.getString("kind");
                android.widget.TextView heading=new android.widget.TextView(getContext());heading.setText(label);form.addView(heading);
                android.view.View control;
                if(kind.equals("boolean")){
                    android.widget.CheckBox box=new android.widget.CheckBox(getContext());box.setChecked(field.getBoolean("value"));control=box;
                }else if(kind.equals("choice")){
                    android.widget.Spinner choices=new android.widget.Spinner(getContext());JSONArray options=field.getJSONArray("choices");
                    java.util.ArrayList<String> labels=new java.util.ArrayList<>();
                    for(int j=0;j<options.length();j++)labels.add(options.getString(j));
                    choices.setAdapter(new android.widget.ArrayAdapter<String>(getContext(),android.R.layout.simple_spinner_dropdown_item,labels));
                    choices.setSelection(labels.indexOf(field.getString("value")));control=choices;
                }else{
                    EditText input=new EditText(getContext());input.setText(String.valueOf(field.get("value")));
                    if(kind.equals("integer")){
                        input.setInputType(android.text.InputType.TYPE_CLASS_NUMBER|android.text.InputType.TYPE_NUMBER_FLAG_SIGNED);
                        heading.setText(label+" ("+field.getLong("min")+" to "+field.getLong("max")+")");
                    }
                    control=input;
                }
                control.setContentDescription(label);controls.add(control);form.addView(control);
            }
            AlertDialog dialog=new AlertDialog.Builder(getContext()).setTitle(descriptor.getString("title")).setView(scroll)
                .setNegativeButton("Cancel",null).setPositiveButton("Apply",null).create();
            dialog.setOnShowListener(d->{
                dialog.getButton(AlertDialog.BUTTON_POSITIVE).setAllCaps(false);
                dialog.getButton(AlertDialog.BUTTON_POSITIVE).setOnClickListener(v->{
                    try{
                        JSONObject values=new JSONObject();
                        for(int i=0;i<fields.length();i++){
                            JSONObject field=fields.getJSONObject(i);android.view.View control=controls.get(i);Object value;
                            if(control instanceof android.widget.CheckBox)value=((android.widget.CheckBox)control).isChecked();
                            else if(control instanceof android.widget.Spinner)value=String.valueOf(((android.widget.Spinner)control).getSelectedItem());
                            else{
                                String raw=((EditText)control).getText().toString();
                                if(field.getString("kind").equals("integer")){
                                    long number=Long.parseLong(raw.trim());
                                    if(number<field.getLong("min")||number>field.getLong("max"))throw new IllegalArgumentException(field.getString("label")+": outside bounds");
                                    value=number;
                                }else value=raw;
                            }
                            values.put(field.getString("name"),value);
                        }
                        JSONObject request=new JSONObject().put("method",descriptor.has("node")?"workspaceEditorApply":"editorApply")
                            .put("expected",descriptor.getString("revision")).put("values",values);
                        if(descriptor.has("node"))request.put("node",descriptor.getString("node"));
                        else request.put("block",descriptor.getInt("block"));
                        dialog.dismiss();render(request.toString());
                    }catch(Exception e){Toast.makeText(getContext(),String.valueOf(e.getMessage()),Toast.LENGTH_LONG).show();}
                });
            });dialog.show();
        }catch(Exception e){Toast.makeText(getContext(),String.valueOf(e.getMessage()),Toast.LENGTH_LONG).show();}
    }
    private void editCommand(JSONObject prompt){
        if(closed)return;
        final boolean nativeRequest=prompt.optBoolean("native");
        EditText input=new EditText(getContext());input.setContentDescription(nativeRequest?"Question or requested change":"Modification request");
        input.setHint(nativeRequest?"Ask about the selection, or describe a precise change":"increase Rate of motion by 2");input.setMinLines(2);
        AlertDialog dialog=new AlertDialog.Builder(getContext()).setTitle(nativeRequest?"Ask or change":"Request a modification")
            .setMessage(prompt.optString("hint")).setView(input).setNegativeButton("Cancel",null)
            .setPositiveButton(nativeRequest?"Continue":"Apply",null).create();
        dialog.setOnShowListener(d->dialog.getButton(AlertDialog.BUTTON_POSITIVE).setOnClickListener(v->{
            try{
                JSONObject request=new JSONObject().put("method","contextCommand")
                    .put("expected",prompt.getString("revision")).put("text",input.getText().toString());
                if(nativeRequest){
                    request.put("selection",prompt.opt("selection"));
                    request.put("context",new JSONObject().put("version",prompt.opt("version")));
                }
                dialog.dismiss();render(request.toString());
            }catch(Exception e){input.setError(String.valueOf(e.getMessage()));}
        }));
        dialog.show();
    }
    /** Grounded answers, exact recorded alternatives and staged patch approval
     * share the native resolver. No UI-side paraphrase becomes an operation. */
    private void showConversation(JSONObject reply){
        if(closed)return;
        try{
            if("committed".equals(reply.optString("status"))){
                Toast.makeText(getContext(),"Change recorded in the new revision",Toast.LENGTH_LONG).show();return;
            }
            if("awaiting-joint-publication".equals(reply.optString("status"))){
                new AlertDialog.Builder(getContext()).setTitle("Candidate awaiting joint publication")
                    .setMessage("Current revision: "+reply.optString("revision")+"\nCandidate: "+reply.optString("candidateRevision")+
                        "\nThe common publication decision must authorize this candidate before it becomes current.")
                    .setPositiveButton("Keep current revision",null).show();return;
            }
            String state=reply.optString("state");
            if("constructing".equals(state)){
                JSONObject result=reply.getJSONObject("result");
                if("asterion.native-collection/1".equals(result.optString("protocol"))){collectionPane.show(result,true);return;}
                if(!"asterion.native-creator/1".equals(result.optString("protocol")))throw new IOException("E_CONTEXT: actual construction job response");
                showCreator(result,true);return;
            }
            if("ambiguous".equals(state)){
                JSONArray alternatives=reply.getJSONArray("alternatives");
                if(alternatives.length()==0)throw new IOException("E_CONTEXT: no recorded clarification choices");
                if(alternatives.length()>1024)throw new IOException("E_LIMIT: clarification choices");
                String[] labels=new String[alternatives.length()];
                for(int i=0;i<labels.length;i++)labels[i]=nativeChoiceLabel(alternatives.getJSONObject(i),i);
                new AlertDialog.Builder(getContext()).setTitle("Clarify the request")
                    .setMessage(reply.optString("question","Choose the intended target and operation"))
                    .setItems(labels,(dialog,index)->{
                        try{
                            JSONObject choice=alternatives.getJSONObject(index);
                            JSONObject request=new JSONObject().put("method","contextCommand")
                                .put("expected",reply.getString("revision"))
                                .put("context",reply.getJSONObject("record").getJSONObject("context"))
                                .put("clarification",new JSONObject().put("resolution",reply.getString("resolution")).put("choice",choice.getString("id")));
                            render(request.toString());
                        }catch(Exception e){Toast.makeText(getContext(),String.valueOf(e.getMessage()),Toast.LENGTH_LONG).show();}
                    }).setNegativeButton("Cancel",null).show();return;
            }
            String text="";JSONObject answer=reply.optJSONObject("answer");
            if(answer!=null)text=answer.optString("text");
            if("awaiting-authorization".equals(state)){
                JSONObject patch=reply.getJSONObject("patch");StringBuilder details=new StringBuilder(text);
                JSONArray targets=patch.getJSONArray("targets");
                for(int i=0;i<targets.length();i++){
                    JSONObject change=targets.getJSONObject(i);
                    details.append("\n\n").append(change.optString("label",change.getString("pointer")));
                    details.append("\n").append(nativeDisplay(change.opt("expected"))).append(" → ").append(nativeDisplay(change.opt("replacement")));
                }
                android.widget.TextView content=conversationText(details.toString());
                android.widget.ScrollView scroll=new android.widget.ScrollView(getContext());scroll.addView(content);
                new AlertDialog.Builder(getContext()).setTitle("Review the requested change").setView(scroll)
                    .setNegativeButton("Keep current revision",null).setPositiveButton("Apply recorded change",(dialog,which)->{
                        try{
                            JSONObject request=new JSONObject().put("method","conversationCommit")
                                .put("expected",reply.getString("revision")).put("resolution",reply.getString("resolution"))
                                .put("patch",patch);
                            render(request.toString());
                        }catch(Exception e){Toast.makeText(getContext(),String.valueOf(e.getMessage()),Toast.LENGTH_LONG).show();}
                    }).show();return;
            }
            if("produced".equals(state)){
                JSONObject result=reply.optJSONObject("result");
                if(result!=null&&result.has("object")){
                    render(new JSONObject().put("method","viewSelect").put("expected",reply.getString("revision"))
                        .put("object",result.getString("object")).toString());return;
                }
                text="The native operation returned its recorded result. "+(result==null?"":result.optString("message"));
            }
            if(text.isEmpty())text=reply.optString("question",nativeDisplay(reply.opt("reason")));
            if(text.isEmpty())text="The file returned no supported answer in the selected scope.";
            android.widget.ScrollView scroll=new android.widget.ScrollView(getContext());scroll.addView(conversationText(text));
            new AlertDialog.Builder(getContext()).setTitle("answered".equals(state)?"Answer":"Request status")
                .setView(scroll).setPositiveButton("Close",null).show();
        }catch(Exception e){Toast.makeText(getContext(),String.valueOf(e.getMessage()),Toast.LENGTH_LONG).show();}
    }
    private android.widget.TextView conversationText(String text){
        android.widget.TextView content=new android.widget.TextView(getContext());content.setText(text);content.setTextIsSelectable(true);
        content.setTextSize(16);int pad=Math.round(20*getResources().getDisplayMetrics().density);content.setPadding(pad,pad,pad,pad);
        content.setContentDescription(text);return content;
    }
    private static String nativeDisplay(Object value){
        if(value==null||JSONObject.NULL.equals(value))return "Unknown";
        if(value instanceof String||value instanceof Number||value instanceof Boolean)return String.valueOf(value);
        if(value instanceof JSONObject){JSONObject object=(JSONObject)value;
            for(String key:new String[]{"title","name","label","text","description"})if(object.has(key))return object.optString(key);
            return object.toString();
        }
        return String.valueOf(value);
    }
    private static String nativeChoiceLabel(JSONObject choice,int index){
        if(choice.has("label"))return choice.optString("label");
        JSONObject intent=choice.optJSONObject("intent");if(intent==null)return "Recorded interpretation "+(index+1);
        JSONObject patch=intent.optJSONObject("patch");if(patch!=null)return patch.optString("interpreted_intent","Recorded change "+(index+1));
        JSONObject query=intent.optJSONObject("query");if(query!=null)return "Read "+query.optString("path",query.optString("id","the recorded target"));
        return "Invoke "+intent.optString("operation","the recorded operation");
    }
    private void showNativeMenu(JSONObject menu){
        if(closed)return;
        try{
            JSONArray options=menu.getJSONArray("options");if(options.length()>2048)throw new IOException("E_LIMIT: representation menu");
            String[] labels=new String[options.length()];for(int i=0;i<labels.length;i++)labels[i]=options.getJSONObject(i).getString("label");
            new AlertDialog.Builder(getContext()).setTitle(menu.getString("title")).setItems(labels,(dialog,index)->{
                try{
                    JSONObject request=options.getJSONObject(index).getJSONObject("request");
                    if("nativeSaveE03Scene".equals(request.optString("method"))&&"prepare".equals(request.optString("operation")))prepareNativeSceneSave(request);
                    else render(request.toString());
                }catch(Exception e){Toast.makeText(getContext(),String.valueOf(e.getMessage()),Toast.LENGTH_LONG).show();}
            }).setNegativeButton("Close",null).show();
        }catch(Exception e){Toast.makeText(getContext(),String.valueOf(e.getMessage()),Toast.LENGTH_LONG).show();}
    }
    private void prepareNativeSceneSave(JSONObject request){
        if(closed)return;
        worker.execute(()->{try{
            JSONObject staged=new JSONObject(file.request(request.toString()));
            if(!"staged".equals(staged.optString("status"))||staged.optBoolean("published")||!staged.has("candidateRevision"))
                throw new IOException("No exact unpublished scene revision is ready.");
            post(()->{if(closed)return;new AlertDialog.Builder(getContext()).setTitle("Save editable scene")
                .setMessage(staged.optBoolean("nativeOnly")?
                    "Save the editable scene and its measured material to this Asterion file. No GLB will be created.":
                    "Save this scene and its GLB to the current Asterion file.")
                .setNegativeButton("Cancel",null).setPositiveButton("Save to this file",(dialog,which)->worker.execute(()->{try{
                    JSONObject commit=new JSONObject(request.toString()).put("operation","commit")
                        .put("candidateRevision",staged.getString("candidateRevision")).put("publicationGrant",true);
                    JSONObject saved=new JSONObject(file.request(commit.toString()));
                    String status=saved.optString("status");
                    if(!"committed".equals(status)&&!"awaiting-joint-publication".equals(status))
                        throw new IOException("The scene has not been saved.");
                    post(()->{if(closed)return;
                        boolean pending="awaiting-joint-publication".equals(status);
                        boolean reopen="reopen-required".equals(saved.optString("sessionState"));
                        String message=pending?"Save is pending the required joint publication.":
                            reopen?"Scene saved. Reopen this file to use the new revision.":"Editable scene saved.";
                        Toast.makeText(getContext(),message,Toast.LENGTH_LONG).show();
                        if(!reopen)refresh();
                    });
                }catch(Exception failure){post(()->taskError(failure));}})).show();});
        }catch(Exception failure){post(()->taskError(failure));}});
    }
    private void searchNativeKnowledge(JSONObject prompt){
        if(closed)return;
        EditText search=new EditText(getContext());search.setSingleLine(true);search.setContentDescription("Search this file's native taxonomy");search.setText(prompt.optString("value",""));
        new AlertDialog.Builder(getContext()).setTitle(prompt.optString("title","Find native knowledge")).setView(search)
            .setNegativeButton("Cancel",null).setPositiveButton("Find",(dialog,which)->{
                try{render(new JSONObject().put("method","viewGraph").put("expected",prompt.getString("revision"))
                    .put("object",prompt.getString("object")).put("search",search.getText().toString()).put("offset",0).put("focus",JSONObject.NULL).toString());}
                catch(Exception e){Toast.makeText(getContext(),String.valueOf(e.getMessage()),Toast.LENGTH_LONG).show();}
            }).show();
    }
    /** Scalar contextual editing uses the exact selected revision and native semantic validation. */
    private void editContext(JSONObject selection){
        if(closed)return;
        Object old=selection.opt("value");
        EditText input=new EditText(getContext());
        input.setText(String.valueOf(old));
        input.setContentDescription(selection.optString("label","Edit selected value"));
        if(old instanceof Number)input.setInputType(android.text.InputType.TYPE_CLASS_NUMBER|android.text.InputType.TYPE_NUMBER_FLAG_SIGNED);
        else if(selection.optBoolean("prose")){input.setSingleLine(false);input.setMinLines(3);input.setMaxLines(12);input.setGravity(android.view.Gravity.TOP|android.view.Gravity.START);}
        AlertDialog dialog=new AlertDialog.Builder(getContext()).setTitle(selection.optString("label","Edit selected value"))
            .setView(input).setNegativeButton("Cancel",null).setPositiveButton("Save",null).create();
        dialog.setOnShowListener(d->dialog.getButton(AlertDialog.BUTTON_POSITIVE).setOnClickListener(v->{
            try{
                String text=input.getText().toString();
                Object value=text;
                if(old instanceof Number)value=Long.parseLong(text.trim());
                else if(old instanceof Boolean){
                    if(!"true".equals(text)&&!"false".equals(text))throw new IllegalArgumentException("Enter true or false");
                    value=Boolean.valueOf(text);
                }
                JSONObject request=new JSONObject().put("method","contextModify").put("expected",selection.getString("revision")).put("value",value);
                dialog.dismiss();render(request.toString());
            }catch(Exception e){input.setError(String.valueOf(e.getMessage()));}
        }));
        dialog.show();
    }
    @Override protected void onSizeChanged(int w,int h,int oldW,int oldH) { render(null); }
    @Override protected void onDraw(Canvas canvas) {
        if (bitmap != null) canvas.drawBitmap(bitmap,null,new Rect(0,0,getWidth(),getHeight()),paint);
        int focus=focused>=0?focused:keyboardFocus;
        if(focus>=0){Rect rect=bounds(focus);Paint outline=new Paint(Paint.ANTI_ALIAS_FLAG);
            outline.setColor(0xffbf812e);outline.setStyle(Paint.Style.STROKE);outline.setStrokeWidth(3*getResources().getDisplayMetrics().density);
            canvas.drawRect(rect,outline);}
        if(bitmap!=null&&frameObserver!=null&&reportedFrame!=frameGeneration){
            reportedFrame=frameGeneration;frameObserver.drawn(frameGeneration,frameState,frameTree,frameAudio,getWidth(),getHeight());
        }
    }
    @Override public boolean onTouchEvent(MotionEvent event) {
        if(pending)return true;
        if (event.getActionMasked()==MotionEvent.ACTION_DOWN && bitmap!=null) {
            fromX=(int)(event.getX()*bitmap.getWidth()/getWidth());fromY=(int)(event.getY()*bitmap.getHeight()/getHeight());
        }
        if (event.getActionMasked()==MotionEvent.ACTION_UP && bitmap!=null) {
            performClick();
            int x=(int)(event.getX()*bitmap.getWidth()/getWidth()), y=(int)(event.getY()*bitmap.getHeight()/getHeight());
            render("{\"method\":\"pointer\",\"x\":"+x+",\"y\":"+y+",\"fromX\":"+fromX+",\"fromY\":"+fromY+"}");
        }
        return true;
    }
    private JSONArray entries(){JSONArray a=accessibilityTree.optJSONArray("nodes");return a==null?new JSONArray():a;}
    private int nodeCount(){return entries().length();}
    private Rect bounds(int i){
        JSONObject node=entries().optJSONObject(i);JSONArray r=node==null?null:node.optJSONArray("rect");
        if(r==null||bitmap==null)return new Rect();
        float sx=(float)getWidth()/bitmap.getWidth(),sy=(float)getHeight()/bitmap.getHeight();
        return new Rect(Math.round(r.optInt(0)*sx),Math.round(r.optInt(1)*sy),
            Math.round((r.optInt(0)+r.optInt(2))*sx),Math.round((r.optInt(1)+r.optInt(3))*sy));
    }
    private boolean actionable(int i){JSONObject n=entries().optJSONObject(i);return n!=null&&n.optBoolean("actionable");}
    private void activateNode(int i){
        if(!actionable(i)||pending)return;
        try{render(new JSONObject().put("method","accessibilityAction")
            .put("frame",accessibilityTree.getLong("frame")).put("index",i).toString());}
        catch(Exception e){Toast.makeText(getContext(),"Control unavailable",Toast.LENGTH_SHORT).show();}
    }
    private void notifyNode(int i,int eventType){
        if(i<0||i>=nodeCount())return;
        AccessibilityManager manager=(AccessibilityManager)getContext().getSystemService(Context.ACCESSIBILITY_SERVICE);
        if(manager==null||!manager.isEnabled()||getParent()==null)return;
        AccessibilityEvent e=AccessibilityEvent.obtain(eventType);
        e.setPackageName(getContext().getPackageName());e.setClassName("android.view.View");
        e.setSource(this,i+1);e.getText().add(entries().optJSONObject(i).optString("label"));
        getParent().requestSendAccessibilityEvent(this,e);
    }
    @Override public AccessibilityNodeProvider getAccessibilityNodeProvider(){return nodes;}
    private final class Nodes extends AccessibilityNodeProvider{
        @Override public AccessibilityNodeInfo createAccessibilityNodeInfo(int id){
            if(id==View.NO_ID){
                AccessibilityNodeInfo host=AccessibilityNodeInfo.obtain(PackageView.this);
                onInitializeAccessibilityNodeInfo(host);
                for(int i=0;i<nodeCount();i++)host.addChild(PackageView.this,i+1);
                return host;
            }
            int i=id-1;JSONObject data=entries().optJSONObject(i);if(data==null)return null;
            AccessibilityNodeInfo n=AccessibilityNodeInfo.obtain();
            n.setSource(PackageView.this,id);n.setParent(PackageView.this);
            n.setPackageName(getContext().getPackageName());n.setEnabled(true);n.setVisibleToUser(isShown());
            n.setText(data.optString("label"));n.setFocusable(true);n.setAccessibilityFocused(focused==i);
            String role=data.optString("role");n.setClassName(actionable(i)?"android.widget.Button":role.equals("image")?"android.widget.ImageView":"android.widget.TextView");
            if(android.os.Build.VERSION.SDK_INT>=28&&role.equals("heading"))n.setHeading(true);
            Rect r=bounds(i);n.setBoundsInParent(r);int[] offset=new int[2];getLocationOnScreen(offset);
            r.offset(offset[0],offset[1]);n.setBoundsInScreen(r);
            n.addAction(focused==i?AccessibilityNodeInfo.ACTION_CLEAR_ACCESSIBILITY_FOCUS:AccessibilityNodeInfo.ACTION_ACCESSIBILITY_FOCUS);
            if(actionable(i)){n.setClickable(true);n.addAction(AccessibilityNodeInfo.ACTION_CLICK);}
            return n;
        }
        @Override public AccessibilityNodeInfo findFocus(int type){
            return focused<0?null:createAccessibilityNodeInfo(focused+1);
        }
        @Override public boolean performAction(int id,int action,Bundle args){
            int i=id-1;if(i<0||i>=nodeCount())return false;
            if(action==AccessibilityNodeInfo.ACTION_ACCESSIBILITY_FOCUS){
                if(focused==i)return false;
                int old=focused;focused=i;invalidate();
                if(old>=0)notifyNode(old,AccessibilityEvent.TYPE_VIEW_ACCESSIBILITY_FOCUS_CLEARED);
                notifyNode(i,AccessibilityEvent.TYPE_VIEW_ACCESSIBILITY_FOCUSED);return true;
            }
            if(action==AccessibilityNodeInfo.ACTION_CLEAR_ACCESSIBILITY_FOCUS&&focused==i){
                focused=-1;invalidate();notifyNode(i,AccessibilityEvent.TYPE_VIEW_ACCESSIBILITY_FOCUS_CLEARED);return true;
            }
            if(action==AccessibilityNodeInfo.ACTION_CLICK&&actionable(i)){activateNode(i);return true;}
            return false;
        }
    }
    @Override public boolean dispatchHoverEvent(MotionEvent event){
        AccessibilityManager manager=(AccessibilityManager)getContext().getSystemService(Context.ACCESSIBILITY_SERVICE);
        if(manager!=null&&manager.isTouchExplorationEnabled()){
            int next=-1;
            if(event.getActionMasked()!=MotionEvent.ACTION_HOVER_EXIT)
                for(int i=nodeCount()-1;i>=0;i--)if(bounds(i).contains((int)event.getX(),(int)event.getY())){next=i;break;}
            if(next!=hovered){int old=hovered;hovered=next;
                if(old>=0)notifyNode(old,AccessibilityEvent.TYPE_VIEW_HOVER_EXIT);
                if(next>=0)notifyNode(next,AccessibilityEvent.TYPE_VIEW_HOVER_ENTER);}
            return true;
        }
        return super.dispatchHoverEvent(event);
    }
    @Override public boolean onKeyDown(int key,KeyEvent e){
        if(key==KeyEvent.KEYCODE_TAB||key==KeyEvent.KEYCODE_DPAD_DOWN||key==KeyEvent.KEYCODE_DPAD_UP){
            int n=nodeCount(),step=e.isShiftPressed()||key==KeyEvent.KEYCODE_DPAD_UP?-1:1;
            if(n>0)for(int j=0;j<n;j++){
                keyboardFocus=(keyboardFocus+step+n)%n;
                if(actionable(keyboardFocus)){invalidate();notifyNode(keyboardFocus,AccessibilityEvent.TYPE_VIEW_FOCUSED);return true;}
            }
        }
        if((key==KeyEvent.KEYCODE_ENTER||key==KeyEvent.KEYCODE_DPAD_CENTER)&&keyboardFocus>=0){activateNode(keyboardFocus);return true;}
        return super.onKeyDown(key,e);
    }
    @Override public boolean performClick() { super.performClick(); return true; }
    @Override public void close() {
        closed=true;
        if(android.os.Looper.myLooper()==android.os.Looper.getMainLooper())bitmap=null;
        else post(()->bitmap=null);
        ForeignMemory.collect();frameObserver=null;textPane.close();collectionPane.close(); removeCallbacks(advance); file.cancel(); worker.execute(audio::close); worker.shutdown();
    }
}
