package org.ctdozlite.mobile;

import android.app.Activity;
import android.content.SharedPreferences;
import android.text.Editable;
import android.text.TextWatcher;
import android.widget.EditText;
import android.widget.TextView;
import java.io.IOException;
import java.nio.charset.StandardCharsets;
import java.util.Arrays;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import java.util.concurrent.atomic.AtomicLong;

final class PrivateDraft {
    private static final ExecutorService IO = Executors.newSingleThreadExecutor();
    private static final String LEGACY = "local_chat_draft";
    private static final AtomicLong REVISION = new AtomicLong();

    private static byte[] encode(String text) {
        return ("1" + text).getBytes(StandardCharsets.UTF_8);
    }

    private static void migrate(SessionVault vault, SharedPreferences prefs) throws Exception {
        if (!prefs.contains(LEGACY)) return;
        byte[] original = encode(prefs.getString(LEGACY, ""));
        if (!vault.exists()) vault.save(original);
        if (!Arrays.equals(original, vault.read())) throw new IOException("Draft migration mismatch");
        if (!prefs.edit().remove(LEGACY).commit()) throw new IOException("Draft migration incomplete");
    }

    static void migrateOnStart(Activity activity) {
        SharedPreferences prefs = activity.getPreferences(0);
        android.content.Context context = activity.getApplicationContext();
        IO.execute(() -> {
            try { if (prefs.contains(LEGACY)) migrate(SessionVault.draft(context), prefs); }
            catch (Exception ignored) { /* Opening the editor retries and reports the failure. */ }
        });
    }

    static void bind(Activity activity, EditText editor, TextView status) {
        editor.setEnabled(false);
        editor.setSaveEnabled(false);
        SharedPreferences prefs = activity.getPreferences(0);
        IO.execute(() -> {
            try {
                SessionVault vault = SessionVault.draft(activity.getApplicationContext());
                migrate(vault, prefs);
                String saved = vault.exists() ? new String(vault.read(), StandardCharsets.UTF_8) : "1";
                if (!saved.startsWith("1")) throw new IOException("Unknown draft format");
                activity.runOnUiThread(() -> {
                    if (!editor.isAttachedToWindow()) return;
                    editor.setText(saved.substring(1));
                    editor.setEnabled(true);
                    editor.addTextChangedListener(new TextWatcher() {
                        public void beforeTextChanged(CharSequence s, int start, int count, int after) {}
                        public void afterTextChanged(Editable s) {}
                        public void onTextChanged(CharSequence s, int start, int before, int count) {
                            long revision = REVISION.incrementAndGet();
                            String text = s.toString();
                            status.setText("Đang lưu…");
                            IO.execute(() -> {
                                if (revision != REVISION.get()) return;
                                boolean success;
                                try { vault.save(encode(text)); success = true; }
                                catch (Exception error) { success = false; }
                                String message = success ? "Đã lưu bản nháp có mã hóa trên máy." : "Chưa lưu được bản nháp. Hãy giữ nội dung đang soạn.";
                                activity.runOnUiThread(() -> {
                                    if (editor.isAttachedToWindow() && revision == REVISION.get()) status.setText(message);
                                });
                            });
                        }
                    });
                });
            } catch (Exception error) {
                activity.runOnUiThread(() -> status.setText("Không mở được bản nháp. Hãy thử mở lại."));
            }
        });
    }
}
