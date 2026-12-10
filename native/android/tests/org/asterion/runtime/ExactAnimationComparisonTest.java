package org.asterion.runtime;

import java.util.Arrays;
import org.json.JSONArray;
import org.json.JSONObject;

/** Future Android source fixture for the actual result pane's bound A/B selection. */
public final class ExactAnimationComparisonTest {
    private static JSONObject output(String object,String namespace,String revision)throws Exception{
        return new JSONObject().put("object",object).put("namespace",namespace).put("revision",revision);
    }
    public static void verify()throws Exception{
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
