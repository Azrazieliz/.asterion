package org.asterion.runtime;

import java.util.Arrays;
import org.json.JSONArray;
import org.json.JSONObject;

/** Future Android source fixture for the actual result pane's bound A/B selection. */
public final class ExactAnimationComparisonTest {
    private static final String RASTER_SHA="0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

    private static JSONObject rasterCorrection(boolean sparse)throws Exception{
        JSONObject raw=output("raw-image","pinned-owner","pinned-revision")
            .put("construction","raw-construction").put("resource","raw-png")
            .put("sha256",RASTER_SHA).put("replacement","not-authorized");
        JSONObject receipt=new JSONObject().put("source","raw-image")
            .put("construction","raw-construction").put("resource","raw-png")
            .put("point",new JSONArray().put(13.5).put(27.5)).put("radius",4.0)
            .put("scope",sparse?"native-sparse-image-region-correction":"raster-samples")
            .put("outsideRegion",sparse?"protected-exact-source-samples":"protected-decoded-source-samples")
            .put("rawBaseline",raw).put("canonicalPublication",false);
        if(sparse)receipt.put("selectionDigest",RASTER_SHA).put("preserveSourceAlphaRequested",true)
            .put("localization","explicit").put("acquiredFeature",JSONObject.NULL);
        return receipt;
    }
    private static void rejectRasterReceipt(JSONObject receipt,String reason){
        if(NativeResultPane.rasterRestoration(receipt))throw new AssertionError(reason);
    }
    private static void verifyRasterCorrectionReceipts()throws Exception{
        for(boolean sparse:new boolean[]{true,false}){
            JSONObject actual=rasterCorrection(sparse);
            if(!NativeResultPane.rasterRestoration(actual))
                throw new AssertionError("Both native raster producers must reach the retained-comparison pane");

            rejectRasterReceipt(rasterCorrection(sparse).put("outsideRegion",
                sparse?"protected-decoded-source-samples":"protected-exact-source-samples"),
                "A preservation scope from the other producer must not qualify");
            rejectRasterReceipt(rasterCorrection(sparse).put("canonicalPublication",true),
                "A canonical write cannot masquerade as a retained comparison");
            for(String field:new String[]{"source","construction","resource"})
                rejectRasterReceipt(rasterCorrection(sparse).put(field,"unrelated-"+field),
                    "A different retained "+field+" must not qualify");
            for(String field:new String[]{"object","namespace","revision","construction","resource","sha256","replacement"}){
                JSONObject missing=rasterCorrection(sparse);
                missing.getJSONObject("rawBaseline").remove(field);
                rejectRasterReceipt(missing,"The raw result must carry its exact "+field);
            }
            JSONObject wrongAuthority=rasterCorrection(sparse);
            wrongAuthority.getJSONObject("rawBaseline").put("replacement","authorized");
            rejectRasterReceipt(wrongAuthority,"The original is never replaceable through comparison");
        }
    }
    private static JSONObject output(String object,String namespace,String revision)throws Exception{
        return new JSONObject().put("object",object).put("namespace",namespace).put("revision",revision);
    }
    private static JSONObject selection(JSONObject member)throws Exception{
        return output(member.getString("object"),member.getString("namespace"),member.getString("revision"));
    }
    private static JSONObject retainedRaster(String id)throws Exception{
        return output(id,"pinned-owner","pinned-revision").put("construction",id+"-construction").put("resource",id+"-png").put("sha256",RASTER_SHA);
    }
    private static JSONObject cohortReceipt(JSONObject raw,JSONObject a,JSONObject b,JSONObject selected,boolean winner)throws Exception{
        return new JSONObject().put("schema","asterion.retained-raster-refinement-set-selection/1")
            .put("canonicalPublication",false).put("rawBaseline",raw).put("candidateSelected",winner)
            .put("reason",winner?"unique-best-measured-fidelity":"tied-best-immutable-raw-fallback")
            .put("alternatives",new JSONArray().put(new JSONObject().put("candidate",a).put("individuallyAdmissible",true))
                .put(new JSONObject().put("candidate",b).put("individuallyAdmissible",true)))
            .put("selected",selected).put("selection",selection(selected));
    }
    private static void rejectsSelection(JSONObject reply,JSONObject raw,java.util.Map<String,JSONObject> candidates)throws Exception{
        try{NativeResultPane.verifiedRefinementMember(reply,raw,candidates,true);}
        catch(java.io.IOException rejected){return;}
        throw new AssertionError("A mismatched or unadmitted retained cohort selection was accepted");
    }
    // Wire-admission fixture only; it proves no perceptual quality or signed
    // ranking outcome. The actual rank and cryptographic verification are native.
    private static void verifyRestorationCohortSelection()throws Exception{
        JSONObject raw=rasterCorrection(true).getJSONObject("rawBaseline");
        JSONObject a=retainedRaster("first-restoration"),b=retainedRaster("second-restoration");
        java.util.Map<String,JSONObject> known=new java.util.LinkedHashMap<>();
        known.put(a.getString("object"),selection(a));known.put(b.getString("object"),selection(b));
        if(!"second-restoration".equals(NativeResultPane.verifiedRefinementMember(cohortReceipt(raw,a,b,b,true),raw,known,true).getString("object")))
            throw new AssertionError("The exact independently selected alternative must be selectable");
        if(!"raw-image".equals(NativeResultPane.verifiedRefinementMember(cohortReceipt(raw,a,b,raw,false),raw,known,true).getString("object")))
            throw new AssertionError("An independently co-ranked fallback must remain the immutable raw");
        rejectsSelection(cohortReceipt(raw,a,a,a,true),raw,known);
        rejectsSelection(cohortReceipt(raw,a,retainedRaster("unexpected"),a,true),raw,known);
        rejectsSelection(cohortReceipt(raw,a,b,retainedRaster("second-restoration").put("resource","switched-png"),true),raw,known);
        JSONObject unadmitted=cohortReceipt(raw,a,b,b,true);
        unadmitted.getJSONArray("alternatives").getJSONObject(1).put("individuallyAdmissible",false);
        rejectsSelection(unadmitted,raw,known);
    }
    public static void verify()throws Exception{
        verifyRasterCorrectionReceipts();
        verifyRestorationCohortSelection();
        JSONObject unrelated=output("unrelated","owner","exact");
        JSONObject original=output("before","owner","exact");
        JSONObject candidate=output("after","owner","exact");
        JSONObject previous=new JSONObject().put("outputs",new JSONArray().put(unrelated).put(original));
        JSONObject edit=new JSONObject().put("source",output("construction","owner","exact"));
        JSONObject correction=new JSONObject().put("schema","asterion.retained-spatial-animation-correction/1")
            .put("canonicalPublication",false).put("source","before").put("edit",edit);
        JSONObject current=new JSONObject().put("correction",correction).put("outputs",new JSONArray().put(candidate));
        int[] pair=NativeResultPane.animationCorrectionPair(previous,current,Arrays.asList(unrelated,candidate,original));
        if(!Arrays.equals(pair,new int[]{2,1}))throw new AssertionError("Exact source and candidate must win over collection ordinals");
        if(NativeResultPane.animationCorrectionPair(previous,current,Arrays.asList(unrelated,candidate))!=null)
            throw new AssertionError("Unrelated object cannot substitute for the original");
        candidate.put("revision","other");
        if(NativeResultPane.animationCorrectionPair(previous,current,Arrays.asList(unrelated,candidate,original))!=null)
            throw new AssertionError("Foreign revision cannot substitute for the candidate");
    }
}
