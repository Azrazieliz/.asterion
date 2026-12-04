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
    private final NativePackage file;
    private final ExecutorService worker = Executors.newSingleThreadExecutor();
    private final Paint paint = new Paint(Paint.FILTER_BITMAP_FLAG);
    private final AudioTransport audio;
    private Bitmap bitmap;
    private volatile boolean closed;
    private boolean pending;
    private JSONObject accessibilityTree=new JSONObject();
    private int focused=-1,keyboardFocus=-1,hovered=-1;
    private int appliedScale=-1;
    private final Nodes nodes=new Nodes();
    private int tick, fromX, fromY;
    private final Runnable advance = () -> render("{\"method\":\"tick\",\"tick\":" + (++tick) + "}");
    public PackageView(Context context, NativePackage file) {
        super(context);
        this.file = file;
        this.audio = new AudioTransport(file);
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
                JSONObject selection=null,prompt=null,editor=null;
                if (event != null) {
                    String response=file.request(event);
                    if(response.startsWith("{")){
                        JSONObject reply=new JSONObject(response);
                        selection=reply.optJSONObject("context");
                        prompt=reply.optJSONObject("commandPrompt");
                        editor=reply.optJSONObject("editorPrompt");
                    }
                }
                final JSONObject selectedContext=selection,commandContext=prompt,editorContext=editor;
                if(closed)return;
                JSONObject state = new JSONObject(file.request("{\"method\":\"viewState\"}"));
                int clock = audio.advance(state.optInt("tick"), state.optBoolean("playing"));
                if (clock != state.optInt("tick")) {
                    file.request("{\"method\":\"tick\",\"tick\":"+clock+"}");
                    state.put("tick",clock);
                }
                if(closed)return;
                int[] pixels = file.frame(w,h);
                Bitmap next = Bitmap.createBitmap(pixels,w,h,Bitmap.Config.ARGB_8888);
                JSONObject tree=new JSONObject(file.request("{\"method\":\"accessibilityTree\"}"));
                post(() -> {
                    if (closed) return;
                    boolean changed=!String.valueOf(tree.optJSONArray("nodes")).equals(String.valueOf(accessibilityTree.optJSONArray("nodes")));
                    bitmap=next; accessibilityTree=tree;pending=false; invalidate();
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
                    removeCallbacks(advance);
                    if (state.optBoolean("playing")) postDelayed(advance,50);
                });
            } catch (Exception problem) {
                post(() -> { if (!closed) { pending=false; setContentDescription("Asterion view: action unavailable");
                    Toast.makeText(getContext(),String.valueOf(problem.getMessage()),Toast.LENGTH_LONG).show();invalidate(); }});
            }
        });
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
        EditText input=new EditText(getContext());input.setContentDescription("Modification request");
        input.setHint("increase Rate of motion by 2");input.setMinLines(2);
        AlertDialog dialog=new AlertDialog.Builder(getContext()).setTitle("Request a modification")
            .setMessage(prompt.optString("hint")).setView(input).setNegativeButton("Cancel",null)
            .setPositiveButton("Apply",null).create();
        dialog.setOnShowListener(d->dialog.getButton(AlertDialog.BUTTON_POSITIVE).setOnClickListener(v->{
            try{
                JSONObject request=new JSONObject().put("method","contextCommand")
                    .put("expected",prompt.getString("revision")).put("text",input.getText().toString());
                dialog.dismiss();render(request.toString());
            }catch(Exception e){input.setError(String.valueOf(e.getMessage()));}
        }));
        dialog.show();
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
        closed=true; removeCallbacks(advance); file.cancel(); worker.execute(audio::close); worker.shutdown();
    }
}
