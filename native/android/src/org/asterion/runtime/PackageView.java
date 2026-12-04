package org.asterion.runtime;

import android.content.Context;
import android.app.AlertDialog;
import android.widget.EditText;
import android.widget.Toast;
import android.graphics.Bitmap;
import android.graphics.Canvas;
import android.graphics.Paint;
import android.graphics.Rect;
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
    private int tick, fromX, fromY;
    private final Runnable advance = () -> render("{\"method\":\"tick\",\"tick\":" + (++tick) + "}");
    public PackageView(Context context, NativePackage file) {
        super(context);
        this.file = file;
        this.audio = new AudioTransport(file);
        setFocusable(true);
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
        worker.execute(() -> {
            if(closed)return;
            try {
                JSONObject selection=null,prompt=null;
                if (event != null) {
                    String response=file.request(event);
                    if(response.startsWith("{")){
                        JSONObject reply=new JSONObject(response);
                        selection=reply.optJSONObject("context");
                        prompt=reply.optJSONObject("commandPrompt");
                    }
                }
                final JSONObject selectedContext=selection,commandContext=prompt;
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
                post(() -> {
                    if (closed) return;
                    bitmap=next; pending=false; invalidate();
                    tick=state.optInt("tick");
                    setContentDescription(state.optBoolean("reading")?state.optString("presentationTitle","Asterion document"):state.optString("selected"));
                    if(selectedContext!=null)editContext(selectedContext);
                    if(commandContext!=null)editCommand(commandContext);
                    removeCallbacks(advance);
                    if (state.optBoolean("playing")) postDelayed(advance,50);
                });
            } catch (Exception problem) {
                post(() -> { if (!closed) { pending=false; setContentDescription("Asterion view: action unavailable");
                    Toast.makeText(getContext(),String.valueOf(problem.getMessage()),Toast.LENGTH_LONG).show();invalidate(); }});
            }
        });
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
    }
    @Override public boolean onTouchEvent(MotionEvent event) {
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
    @Override public boolean performClick() { super.performClick(); return true; }
    @Override public void close() {
        closed=true; removeCallbacks(advance); file.cancel(); worker.execute(audio::close); worker.shutdown();
    }
}
