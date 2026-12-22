package org.ctdozlite.mobile;

import java.util.HashMap;
import java.util.HashSet;
import java.util.ArrayList;
import java.util.List;
import java.util.Map;
import java.util.Set;
import org.json.JSONArray;
import org.json.JSONException;
import org.json.JSONObject;

/** Retains accepted local sends until the same conversation returns their server echo. */
final class RecentConversationMerge {
    private static final int MAX_THREADS = 512;
    private static final int MAX_MESSAGES = 100;

    private RecentConversationMerge() {}

    static String key(JSONObject thread) {
        return (thread.optBoolean("group") ? "g:" : "u:") + thread.optString("id");
    }

    static JSONObject find(JSONArray conversations, String key) {
        for (int i = 0; i < conversations.length(); i++) {
            JSONObject thread = conversations.optJSONObject(i);
            if (thread != null && key(thread).equals(key)) return thread;
        }
        return null;
    }

    static JSONObject appendReceipt(JSONArray conversations, JSONObject original, JSONObject message)
            throws JSONException {
        JSONObject thread = find(conversations, key(original));
        if (thread == null) {
            thread = copyHeader(original);
            append(thread, message);
            appendThread(conversations, thread);
        } else {
            append(thread, message);
        }
        return thread;
    }

    static JSONArray merge(JSONArray previous, JSONArray incoming) {
        Map<String, JSONObject> byKey = new HashMap<>();
        List<JSONObject> recovered = new ArrayList<>();
        for (int i = 0; i < incoming.length(); i++) {
            JSONObject thread = incoming.optJSONObject(i);
            if (thread != null) byKey.put(key(thread), thread);
        }
        for (int i = 0; i < previous.length(); i++) {
            JSONObject old = previous.optJSONObject(i);
            JSONArray rows = old == null ? null : old.optJSONArray("messages");
            if (rows == null) continue;
            JSONObject current = byKey.get(key(old));
            Set<String> echoed = null;
            boolean missing = current == null;
            for (int j = 0; j < rows.length(); j++) {
                JSONObject message = rows.optJSONObject(j);
                if (message == null || !message.optString("send_state").equals("accepted")) continue;
                String id = message.optString("client_id");
                if (id.isEmpty()) continue;
                if (echoed == null) {
                    echoed = outgoingClientIds(current);
                }
                if (!echoed.add(id)) continue;
                try {
                    if (current == null) {
                        current = copyHeader(old);
                    }
                    append(current, message);
                } catch (JSONException ignored) {
                    // Keep the rest of this refresh usable if a single row cannot be projected.
                }
            }
            if (missing && current != null) recovered.add(current);
        }
        for (JSONObject thread : recovered) appendThread(incoming, thread);
        return incoming;
    }

    private static Set<String> outgoingClientIds(JSONObject thread) {
        Set<String> ids = new HashSet<>();
        JSONArray rows = thread == null ? null : thread.optJSONArray("messages");
        if (rows != null) {
            for (int i = 0; i < rows.length(); i++) {
                JSONObject message = rows.optJSONObject(i);
                if (message != null && message.optBoolean("outgoing")) {
                    String id = message.optString("client_id");
                    if (!id.isEmpty()) ids.add(id);
                }
            }
        }
        return ids;
    }

    private static void appendThread(JSONArray conversations, JSONObject thread) {
        int position = conversations.length();
        if (position == MAX_THREADS) {
            JSONObject last = conversations.optJSONObject(position - 1);
            if (last != null && last.optLong("ts") > thread.optLong("ts")) return;
            conversations.remove(--position);
        }
        try {
            while (position > 0) {
                JSONObject previous = conversations.optJSONObject(position - 1);
                if (previous == null || previous.optLong("ts") >= thread.optLong("ts")) break;
                conversations.put(position, previous);
                position--;
            }
            conversations.put(position, thread);
        } catch (JSONException ignored) {
            // Positions are always non-negative.
        }
    }

    private static JSONObject copyHeader(JSONObject thread) throws JSONException {
        return new JSONObject().put("id", thread.optString("id"))
                .put("group", thread.optBoolean("group")).put("name", thread.optString("name"));
    }

    private static void append(JSONObject thread, JSONObject message) throws JSONException {
        JSONArray rows = thread.optJSONArray("messages");
        if (rows == null) {
            rows = new JSONArray();
            thread.put("messages", rows);
        }
        String id = message.optString("client_id");
        for (int i = 0; !id.isEmpty() && i < rows.length(); i++) {
            JSONObject existing = rows.optJSONObject(i);
            if (existing != null && existing.optBoolean("outgoing") && id.equals(existing.optString("client_id"))) {
                return;
            }
        }
        long time = message.optLong("ts");
        int position = rows.length();
        while (position > 0) {
            JSONObject previous = rows.optJSONObject(position - 1);
            if (previous == null || previous.optLong("ts") <= time) break;
            rows.put(position, previous);
            position--;
        }
        rows.put(position, message);
        while (rows.length() > MAX_MESSAGES) rows.remove(0);
        thread.put("ts", Math.max(thread.optLong("ts"), time));
    }
}
