package org.asterion.runtime;

import android.content.Context;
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
    private boolean closed, pending;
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
            try {
                if (event != null) file.request(event);
                JSONObject state = new JSONObject(file.request("{\"method\":\"viewState\"}"));
                int clock = audio.advance(state.optInt("tick"), state.optBoolean("playing"));
                if (clock != state.optInt("tick")) {
                    file.request("{\"method\":\"tick\",\"tick\":"+clock+"}");
                    state.put("tick",clock);
                }
                int[] pixels = file.frame(w,h);
                Bitmap next = Bitmap.createBitmap(pixels,w,h,Bitmap.Config.ARGB_8888);
                post(() -> {
                    if (closed) return;
                    bitmap=next; pending=false; invalidate();
                    tick=state.optInt("tick");
                    setContentDescription(state.optString("selected"));
                    removeCallbacks(advance);
                    if (state.optBoolean("playing")) postDelayed(advance,50);
                });
            } catch (Exception problem) {
                post(() -> { if (!closed) { pending=false; setContentDescription(problem.toString()); invalidate(); }});
            }
        });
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
