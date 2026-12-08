package org.asterion.runtime;

import android.test.AndroidTestCase;
import java.io.IOException;
import org.json.JSONObject;

/** Future receipt reconciliation fixtures; no real corpus or provider. */
public final class NexusPreparedSelectionTest extends AndroidTestCase {
    private JSONObject frontier()throws Exception{
        String sha="0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
        return new JSONObject().put("protocol","asterion.embedded-selection-frontier/1").put("complete",true)
            .put("intelligenceExecuted",false).put("stage","selection-admitted").put("snapshotId","snapshot")
            .put("inventory",new JSONObject().put("inventoryId","inventory").put("compatibleOriginalsVerified",true)
                .put("nextOrdinal",10).put("counts",new JSONObject().put("verified",3)))
            .put("admission",new JSONObject().put("inventoryId","inventory").put("snapshotId","snapshot").put("revision","revision")
                .put("count",3).put("nextObserved",10).put("digest",sha).put("complete",true).put("claimsCanonicalTruth",false));
    }
    public void testReadySelectionMustStillNameTheDurableSnapshotAndSubset()throws Exception{
        JSONObject frontier=frontier(),binding=NexusAcquisition.preparedBinding(frontier),admission=frontier.getJSONObject("admission");
        NexusAcquisition.requirePreparedSelection(binding,admission);
        admission.put("count",4);
        try{NexusAcquisition.requirePreparedSelection(binding,admission);fail("Changed selected population accepted");}
        catch(IOException expected){assertTrue(expected.getMessage().startsWith("E_STALE:"));}
    }
    public void testPendingOrRetargetedFrontierCannotBecomeNativeOpening()throws Exception{
        JSONObject pending=frontier().put("stage","selection-admission");
        try{NexusAcquisition.preparedBinding(pending);fail("Pending frontier accepted");}
        catch(IOException expected){assertTrue(expected.getMessage().startsWith("E_PENDING:"));}
        JSONObject another=frontier().put("snapshotId","another-snapshot");
        try{NexusAcquisition.preparedBinding(another);fail("Retargeted frontier accepted");}
        catch(IOException expected){assertTrue(expected.getMessage().startsWith("E_INTEGRITY:"));}
    }
}
