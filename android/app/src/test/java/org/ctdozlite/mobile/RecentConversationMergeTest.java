package org.ctdozlite.mobile;

import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertNotNull;
import org.json.JSONArray;
import org.json.JSONException;
import org.json.JSONObject;
import org.junit.Test;

public final class RecentConversationMergeTest {
    private JSONObject thread(String id, boolean group, JSONObject... messages) throws JSONException {
        JSONArray rows = new JSONArray();
        for (JSONObject message : messages) rows.put(message);
        return new JSONObject().put("id", id).put("group", group).put("messages", rows);
    }

    private JSONObject message(String id, String clientId, long ts, boolean local) throws JSONException {
        JSONObject message = new JSONObject().put("id", id).put("client_id", clientId)
                .put("ts", ts).put("outgoing", true);
        if (local) message.put("send_state", "accepted");
        return message;
    }

    @Test public void staleSnapshotKeepsReceiptUntilEchoArrives() throws JSONException {
        JSONObject local = message("9", "9", 20, true);
        JSONArray previous = new JSONArray().put(thread("peer", false, local));
        JSONObject older = thread("peer", false, message("old", "8", 10, false));
        JSONArray merged = RecentConversationMerge.merge(previous, new JSONArray().put(older));
        JSONArray visible = merged.getJSONObject(0).getJSONArray("messages");
        assertEquals(2, visible.length());
        assertEquals("9", visible.getJSONObject(1).getString("client_id"));

        JSONObject echo = thread("peer", false, message("server-9", "9", 18, false));
        JSONArray reconciled = RecentConversationMerge.merge(merged, new JSONArray().put(echo))
                .getJSONObject(0).getJSONArray("messages");
        assertEquals(1, reconciled.length());
        assertEquals("server-9", reconciled.getJSONObject(0).getString("id"));
    }

    @Test public void receiptAfterRefreshUsesCurrentThreadAndMatchingConversationType() throws JSONException {
        JSONObject original = thread("17", true);
        JSONObject current = thread("17", true, message("recent", "1", 21, false));
        JSONArray snapshot = new JSONArray().put(current);
        RecentConversationMerge.appendReceipt(snapshot, original, message("7", "7", 20, true));
        JSONArray rows = current.getJSONArray("messages");
        assertEquals(2, rows.length());
        assertEquals("recent", rows.getJSONObject(1).getString("id"));

        JSONArray next = new JSONArray().put(thread("17", false, message("different", "7", 20, false)));
        JSONArray merged = RecentConversationMerge.merge(snapshot, next);
        JSONObject group = RecentConversationMerge.find(merged, "g:17");
        assertNotNull(group);
        assertEquals("7", group.getJSONArray("messages").getJSONObject(0).getString("id"));
    }
}
