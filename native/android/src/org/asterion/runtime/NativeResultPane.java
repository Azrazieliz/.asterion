package org.asterion.runtime;

import android.app.AlertDialog;
import android.content.Context;
import android.graphics.Bitmap;
import android.net.Uri;
import android.os.Handler;
import android.os.Looper;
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

    NativeResultPane(Context context,NativePackage file,ExecutorService worker,Failure failure,PackageView.OutputPicker picker){
        this.context=context;this.file=file;this.worker=worker;this.failure=failure;this.picker=picker;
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
        if((rows==null||rows.length()==0)&&extra!=null)for(int i=0;i<extra.length();i++){
            JSONObject row=extra.getJSONObject(i);if(row.has("object")&&objectKeys.add(key(row,"object")))objects.add(row);
        }
        JSONArray exports=output.optJSONArray("artifacts");
        if(exports!=null)for(int i=0;i<exports.length();i++){
            JSONObject row=exports.getJSONObject(i);if(artifactKeys.add(key(row,"resource")))artifacts.add(row);
        }
    }
    private Button action(String title,Runnable run){Button b=new Button(context);b.setAllCaps(false);b.setText(title);b.setOnClickListener(v->run.run());return b;}
    void open(JSONObject output)throws Exception{
        collect(output);
        if(objects.isEmpty()&&artifacts.isEmpty())throw new IOException("No actual native result is available.");
        LinearLayout form=new LinearLayout(context);form.setOrientation(1);
        ScrollView scroll=new ScrollView(context);scroll.addView(form);
        if(!objects.isEmpty()){
            form.addView(new Slot("Result A",0).root);
            if(objects.size()>1){
                LinearLayout secondary=new LinearLayout(context);secondary.setOrientation(1);
                CheckBox compare=new CheckBox(context);compare.setText("Compare another retained result");form.addView(compare);form.addView(secondary);
                compare.setOnCheckedChangeListener((b,checked)->{
                    if(checked){if(secondary.getChildCount()==0)secondary.addView(new Slot("Result B",1).root);secondary.setVisibility(View.VISIBLE);}
                    else secondary.setVisibility(View.GONE);
                });
            }
        }
        for(JSONObject artifact:artifacts){
            form.addView(action("Export "+artifact.optString("filename",artifact.optString("mime","native artifact")),()->prepareExport(artifact)));
        }
        AlertDialog dialog=new AlertDialog.Builder(context).setTitle("Retained native production").setView(scroll).setPositiveButton("Close",null).create();
        dialog.setOnDismissListener(d->open=false);dialog.show();
    }
    private final class Slot{
        final LinearLayout root=new LinearLayout(context);
        final Spinner selection=new Spinner(context);
        final ImageView view=new ImageView(context);
        final TextView detail=new TextView(context);
        double yaw=0,pitch=0,zoom=1;
        int generation=0;
        Slot(String title,int index){
            root.setOrientation(1);TextView label=new TextView(context);label.setText(title);root.addView(label);
            ArrayList<String> names=new ArrayList<>();
            for(int i=0;i<objects.size();i++)names.add(objects.get(i).optString("title","Output "+(i+1)));
            selection.setAdapter(new ArrayAdapter<String>(context,android.R.layout.simple_spinner_dropdown_item,names));
            selection.setSelection(index);root.addView(selection);
            view.setScaleType(ImageView.ScaleType.FIT_CENTER);view.setContentDescription("Actual retained native object");
            root.addView(view,new LinearLayout.LayoutParams(-1,Math.round(230*context.getResources().getDisplayMetrics().density)));
            root.addView(detail);
            LinearLayout controls=new LinearLayout(context);
            controls.addView(action("Rotate left",()->{yaw-=20;draw();}));controls.addView(action("Rotate right",()->{yaw+=20;draw();}));
            controls.addView(action("Zoom +",()->{zoom=Math.min(8,zoom*1.25);draw();}));controls.addView(action("Reset",()->{yaw=0;pitch=0;zoom=1;draw();}));
            root.addView(controls);
            selection.setOnItemSelectedListener(new android.widget.AdapterView.OnItemSelectedListener(){
                public void onItemSelected(AdapterView<?> parent,View item,int position,long id){yaw=0;pitch=0;zoom=1;draw();}
                public void onNothingSelected(AdapterView<?> parent){}
            });
        }
        void draw(){
            int i=selection.getSelectedItemPosition();if(i<0||i>=objects.size()||!open)return;
            JSONObject handle=objects.get(i);final int current=++generation;final double y=yaw,p=pitch,z=zoom;
            view.setImageDrawable(null);detail.setText("Opening retained object…");
            worker.execute(()->{try{
                JSONObject q=pin(handle,"derivativeSelect").put("object",handle.getString("object"));
                JSONObject content=new JSONObject(file.request(q.toString())).getJSONObject("content");
                String medium=content.optString("medium","");
                q.put("yaw",y).put("pitch",p).put("zoom",z);
                final int w=480,h=320;int[] pixels=file.objectFrame(q.toString(),w,h);
                Bitmap bitmap=Bitmap.createBitmap(pixels,w,h,Bitmap.Config.ARGB_8888);
                ui.post(()->{if(open&&current==generation){view.setImageBitmap(bitmap);detail.setText(content.optString("title","Retained result")+" · "+medium);}else bitmap.recycle();});
            }catch(Exception error){ui.post(()->{if(open&&current==generation)detail.setText(error.getMessage());});}});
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
