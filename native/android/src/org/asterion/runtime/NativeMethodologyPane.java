package org.asterion.runtime;

import android.content.Context;
import android.widget.*;
import android.text.Editable;
import android.text.TextWatcher;
import android.view.View;
import org.json.*;
import java.util.*;
import java.io.IOException;

/** Selection-only projection of an actual pinned K02 profile. It emits the
 * existing produce-request roles, not a second taxonomy or a textual prompt. */
final class NativeMethodologyPane {
    private static final class Choice {
        final String id, kind, label;
        Choice(String id,String kind,String label){this.id=id;this.kind=kind;this.label=label;}
    }
    private final Context context;
    private final JSONObject descriptor;
    private final LinearLayout root, selected;
    private final Spinner picker;
    private final TextView count;
    private final EditText search;
    private final ArrayList<Choice> choices=new ArrayList<>(), visible=new ArrayList<>(), slots=new ArrayList<>();
    private final LinkedHashMap<String,Double> scores=new LinkedHashMap<>();

    NativeMethodologyPane(Context context,JSONObject descriptor,JSONObject defaults)throws Exception{
        this.context=context;this.descriptor=descriptor;
        root=new LinearLayout(context);root.setOrientation(LinearLayout.VERTICAL);
        selected=new LinearLayout(context);selected.setOrientation(LinearLayout.VERTICAL);
        JSONObject nodes=descriptor.getJSONObject("nodes"), entries=descriptor.getJSONObject("entries");
        JSONArray roots=descriptor.getJSONArray("roots");
        for(int i=0;i<roots.length();i++)walk(roots.getString(i),"",nodes,entries,new HashSet<String>());
        TextView heading=new TextView(context);heading.setText("Concept selection");root.addView(heading);
        search=new EditText(context);search.setSingleLine(true);search.setHint("Find a branch or leaf");root.addView(search);
        picker=new Spinner(context);picker.setContentDescription("Select a Methodology branch or leaf");root.addView(picker);
        Button add=new Button(context);add.setAllCaps(false);add.setText("Add selected concept or branch");root.addView(add);
        add.setOnClickListener(v->{int i=picker.getSelectedItemPosition();if(i>=0&&i<visible.size()){slots.add(visible.get(i));renderSelected();}});
        Button wildcard=new Button(context);wildcard.setAllCaps(false);wildcard.setText("Add wildcard ×");wildcard.setEnabled(!choices.isEmpty());
        wildcard.setOnClickListener(v->{slots.add(new Choice("X","wildcard","Wildcard ×"));renderSelected();});root.addView(wildcard);
        count=new TextView(context);root.addView(count);root.addView(selected);
        search.addTextChangedListener(new TextWatcher(){
            public void beforeTextChanged(CharSequence s,int start,int count,int after){}
            public void onTextChanged(CharSequence s,int start,int before,int count){filter();}
            public void afterTextChanged(Editable e){}
        });
        JSONArray existing=defaults.optJSONArray("selections");
        if(existing!=null)for(int i=0;i<existing.length();i++){
            JSONObject row=existing.getJSONObject(i);
            String kind=row.getString("kind"), id=row.getString("value");
            if("wildcard".equals(kind)){slots.add(new Choice("X","wildcard","Wildcard ×"));continue;}
            for(Choice choice:choices)if(choice.kind.equals(kind)&&choice.id.equals(id)){slots.add(choice);break;}
        }
        filter();renderSelected();
        JSONObject controls=descriptor.getJSONObject("controls"), values=defaults.optJSONObject("controls");
        for(Iterator<String> keys=controls.keys();keys.hasNext();){
            String id=keys.next();JSONObject declaration=controls.getJSONObject(id);
            String label=declaration.optString("label",id);
            TextView title=new TextView(context);root.addView(title);
            if(!declaration.isNull("description")){TextView detail=new TextView(context);detail.setText(declaration.optString("description"));root.addView(detail);}
            SeekBar slider=new SeekBar(context);slider.setMax(2000);slider.setContentDescription(label);
            double initial=values==null?0:values.optDouble(id,0);
            if(!Double.isFinite(initial)||initial< -100||initial>100)throw new IOException("The saved score is outside the signed control range.");
            // Preserve an existing fractional value exactly until a deliberate
            // slider movement. The display step is not a native constraint.
            slider.setProgress((int)Math.round((initial+100)*10));scores.put(id,initial);root.addView(slider);
            title.setText(label+" · "+initial);
            slider.setOnSeekBarChangeListener(new SeekBar.OnSeekBarChangeListener(){
                public void onProgressChanged(SeekBar bar,int progress,boolean user){if(user){double value=progress/10.0-100;scores.put(id,value);title.setText(label+" · "+value);}}
                public void onStartTrackingTouch(SeekBar bar){}
                public void onStopTrackingTouch(SeekBar bar){}
            });
        }
    }
    View view(){return root;}
    private int walk(String id,String parent,JSONObject nodes,JSONObject entries,Set<String> active)throws Exception{
        if(!active.add(id))throw new IOException("Cyclic Methodology branch");
        JSONObject node=nodes.getJSONObject(id);String path=parent+node.getString("name");
        int insertion=choices.size(), leaves=0;
        JSONArray children=node.getJSONArray("children"), direct=node.getJSONArray("leaves");
        for(int i=0;i<direct.length();i++){
            String leaf=direct.getString(i);JSONObject entry=entries.getJSONObject(leaf);
            if(entry.getBoolean("eligible")){choices.add(new Choice(leaf,"fixed",path+" / "+entry.getString("name")));leaves++;}
        }
        for(int i=0;i<children.length();i++)leaves+=walk(children.getString(i),path+" / ",nodes,entries,active);
        if(leaves>0)choices.add(insertion,new Choice(id,"constrained",path+" · any eligible concept"));
        active.remove(id);return leaves;
    }
    private void filter(){
        String query=search.getText().toString().trim().toLowerCase(Locale.ROOT);
        visible.clear();ArrayList<String> labels=new ArrayList<>();
        for(Choice choice:choices)if((choice.label+" "+choice.id).toLowerCase(Locale.ROOT).contains(query)){visible.add(choice);labels.add(choice.label);}
        picker.setAdapter(new ArrayAdapter<String>(context,android.R.layout.simple_spinner_dropdown_item,labels));
    }
    private void renderSelected(){
        selected.removeAllViews();count.setText(slots.size()+" selected concept slots");
        for(int i=0;i<slots.size();i++){
            final int index=i;Button remove=new Button(context);remove.setAllCaps(false);
            remove.setText(slots.get(i).label+" · Remove");remove.setOnClickListener(v->{slots.remove(index);renderSelected();});selected.addView(remove);
        }
    }
    void bind(JSONObject inputs)throws Exception{
        if(slots.isEmpty())throw new IOException("Select at least one concept, branch or wildcard.");
        JSONArray selections=new JSONArray();
        for(Choice choice:slots)selections.put(new JSONObject().put("kind",choice.kind).put("value",choice.id));
        JSONObject controls=new JSONObject();
        for(Map.Entry<String,Double> entry:scores.entrySet())controls.put(entry.getKey(),entry.getValue());
        inputs.put("selections",selections).put("controls",controls);
        if(!descriptor.isNull("fixedCount"))inputs.put("count",descriptor.getLong("fixedCount"));
    }
}
