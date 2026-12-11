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
        final boolean literal;
        Choice(String id,String kind,String label){this(id,kind,label,false);}
        Choice(String id,String kind,String label,boolean literal){this.id=id;this.kind=kind;this.label=label;this.literal=literal;}
    }
    private final Context context;
    private final JSONObject descriptor,fixed;
    private final boolean fixedSelections,fixedControls;
    private final LinearLayout root, selected;
    private final Spinner picker;
    private final TextView count;
    private final EditText search;
    private final ArrayList<Choice> choices=new ArrayList<>(), visible=new ArrayList<>(), slots=new ArrayList<>();
    private final LinkedHashMap<String,Double> scores=new LinkedHashMap<>();
    private final Set<String> autonomous=new HashSet<>();

    NativeMethodologyPane(Context context,JSONObject descriptor,JSONObject defaults,JSONObject fixedInputs)throws Exception{
        this.context=context;this.descriptor=descriptor;
        fixed=fixedInputs==null?new JSONObject():new JSONObject(fixedInputs.toString());
        fixedSelections=fixed.has("selections");fixedControls=fixed.has("controls");
        root=new LinearLayout(context);root.setOrientation(LinearLayout.VERTICAL);
        selected=new LinearLayout(context);selected.setOrientation(LinearLayout.VERTICAL);
        JSONObject nodes=descriptor.getJSONObject("nodes"), entries=descriptor.getJSONObject("entries");
        JSONArray roots=descriptor.getJSONArray("roots");
        for(int i=0;i<roots.length();i++)walk(roots.getString(i),"",nodes,entries,new HashSet<String>());
        TextView heading=new TextView(context);heading.setText("Concept selection");root.addView(heading);
        search=new EditText(context);search.setSingleLine(true);search.setHint("Find a branch or leaf");
        picker=new Spinner(context);picker.setContentDescription("Select a Methodology branch or leaf");
        Button add=new Button(context);add.setAllCaps(false);add.setText("Add selected concept or branch");
        add.setOnClickListener(v->{int i=picker.getSelectedItemPosition();if(i>=0&&i<visible.size()){slots.add(visible.get(i));renderSelected();}});
        Button wildcard=new Button(context);wildcard.setAllCaps(false);wildcard.setText("Add wildcard ×");wildcard.setEnabled(!choices.isEmpty());
        wildcard.setOnClickListener(v->{slots.add(new Choice("X","wildcard","Wildcard ×"));renderSelected();});
        if(!fixedSelections){
            root.addView(search);root.addView(picker);root.addView(add);root.addView(wildcard);
            if(descriptor.optBoolean("openLiteral",false)){
                search.setHint("Find a branch or type a fixed concept");
                Button literal=new Button(context);literal.setAllCaps(false);literal.setText("Add typed fixed concept");
                literal.setOnClickListener(v->{
                    String term=search.getText().toString().trim();
                    if(term.isEmpty()){search.setError("Type the fixed concept first.");return;}
                    slots.add(new Choice(term,"fixed",term+" · fixed input",true));renderSelected();
                });root.addView(literal);
            }
        }
        count=new TextView(context);root.addView(count);root.addView(selected);
        search.addTextChangedListener(new TextWatcher(){
            public void beforeTextChanged(CharSequence s,int start,int count,int after){}
            public void onTextChanged(CharSequence s,int start,int before,int count){filter();}
            public void afterTextChanged(Editable e){}
        });
        JSONObject initial=fixedSelections?fixed:defaults;
        JSONArray existing=initial.isNull("selections")?null:initial.getJSONArray("selections");
        if(existing!=null)for(int i=0;i<existing.length();i++){
            JSONObject row=existing.getJSONObject(i);
            String kind=row.getString("kind"), id=row.getString("value");
            if("wildcard".equals(kind)&&"X".equals(id)){slots.add(new Choice(id,kind,"Wildcard ×"));continue;}
            // A disappeared canonical ID must not turn into a new literal.
            if("fixed".equals(kind)&&descriptor.optBoolean("openLiteral",false)&&row.optBoolean("openLiteral",false)&&!id.trim().isEmpty()){
                slots.add(new Choice(id,kind,id+" · fixed input",true));continue;
            }
            Choice retained=null;
            for(Choice choice:choices)if(choice.kind.equals(kind)&&choice.id.equals(id)){retained=choice;break;}
            if(retained==null){
                if(!fixedSelections)throw new IOException("A retained Methodology slot is unavailable at this exact revision: "+id);
                retained=new Choice(id,kind,id+" · "+kind);
            }
            slots.add(retained);
        }
        if(!fixedSelections)filter();renderSelected();
        JSONObject controls=descriptor.getJSONObject("controls");
        JSONObject scoreInputs=fixedControls?fixed:defaults;
        JSONObject values=scoreInputs.isNull("controls")?null:scoreInputs.getJSONObject("controls");
        if(fixedControls){TextView note=new TextView(context);note.setText("Scores bound by this operation");root.addView(note);}
        for(Iterator<String> keys=controls.keys();keys.hasNext();){
            String id=keys.next();JSONObject declaration=controls.getJSONObject(id);
            String label=declaration.optString("label",id);
            if(fixedControls&&(values==null||!values.has(id)))continue;
            TextView title=new TextView(context);root.addView(title);
            if(fixedControls){title.setText(label+" · "+values.get(id));continue;}
            if(!declaration.isNull("description")){TextView detail=new TextView(context);detail.setText(declaration.optString("description"));root.addView(detail);}
            SeekBar slider=new SeekBar(context);slider.setMax(2000);slider.setContentDescription(label);
            boolean open=declaration.optBoolean("autonomous",false);
            Object supplied=values!=null&&!values.isNull(id)?values.get(id):declaration.get("default");
            boolean free=open&&"X".equals(supplied);
            double initialScore=free?0.0:initialScore(declaration,values,id);
            if(open){
                if(free)autonomous.add(id);
                CheckBox automate=new CheckBox(context);automate.setText("X · let the specialist decide");
                automate.setChecked(free);slider.setEnabled(!free);
                automate.setOnCheckedChangeListener((button,checked)->{
                    if(checked)autonomous.add(id);else autonomous.remove(id);
                    slider.setEnabled(!checked);title.setText(label+" · "+(checked?"X":String.valueOf(scores.get(id))));
                });
                root.addView(automate);
            }
            // Preserve an existing fractional value exactly until a deliberate
            // slider movement. The display step is not a native constraint.
            slider.setProgress((int)Math.round((initialScore+100)*10));scores.put(id,initialScore);root.addView(slider);
            title.setText(label+" · "+(free?"X":String.valueOf(initialScore)));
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
        selected.removeAllViews();count.setText(slots.size()+(fixedSelections?" concept slots bound by this operation":" selected concept slots"));
        for(int i=0;i<slots.size();i++){
            if(fixedSelections){TextView row=new TextView(context);row.setText(slots.get(i).label);selected.addView(row);continue;}
            final int index=i;Button remove=new Button(context);remove.setAllCaps(false);
            remove.setText(slots.get(i).label+" · Remove");remove.setOnClickListener(v->{slots.remove(index);renderSelected();});selected.addView(remove);
        }
    }
    static double initialScore(JSONObject declaration,JSONObject existing,String id)throws Exception{
        Object value=existing!=null&&!existing.isNull(id)?existing.get(id):declaration.get("default");
        if(!(value instanceof Number))throw new IOException("The saved score is not a native numeric control.");
        double score=((Number)value).doubleValue();
        if(!Double.isFinite(score)||score< -100||score>100)throw new IOException("The saved score is outside the signed control range.");
        return score;
    }
    static void bindFields(JSONObject inputs,JSONObject fixed,JSONArray editedSelections,JSONObject editedControls,Long count)throws Exception{
        bindFields(inputs,fixed,editedSelections,editedControls,count,1);
    }
    private static void bindFields(JSONObject inputs,JSONObject fixed,JSONArray editedSelections,JSONObject editedControls,Long count,int minimum)throws Exception{
        if(!fixed.has("selections")&&editedSelections.length()<minimum)throw new IOException("Select at least "+minimum+" concept slots, including any wildcards.");
        inputs.put("selections",fixed.has("selections")?fixed.get("selections"):editedSelections);
        inputs.put("controls",fixed.has("controls")?fixed.get("controls"):editedControls);
        if(fixed.has("count"))inputs.put("count",fixed.get("count"));
        else if(count!=null)inputs.put("count",count);
    }
    void bind(JSONObject inputs)throws Exception{
        JSONArray selections=new JSONArray();
        if(!fixedSelections){
            for(Choice choice:slots){
                JSONObject slot=new JSONObject().put("kind",choice.kind).put("value",choice.id);
                if(choice.literal)slot.put("openLiteral",true);
                selections.put(slot);
            }
        }
        JSONObject controls=new JSONObject();
        if(!fixedControls)for(Map.Entry<String,Double> entry:scores.entrySet()){
            if(autonomous.contains(entry.getKey()))controls.put(entry.getKey(),"X");
            else controls.put(entry.getKey(),entry.getValue());
        }
        bindFields(inputs,fixed,selections,controls,descriptor.isNull("fixedCount")?null:descriptor.getLong("fixedCount"),descriptor.optInt("minimumTerms",1));
    }
}
