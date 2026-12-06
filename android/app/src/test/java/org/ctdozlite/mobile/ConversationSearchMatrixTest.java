package org.ctdozlite.mobile;

import java.text.Normalizer;
import java.util.ArrayList;
import java.util.List;
import java.util.Locale;
import org.junit.Test;
import org.junit.runner.RunWith;
import org.junit.runners.Parameterized;
import static org.junit.Assert.assertFalse;
import static org.junit.Assert.assertTrue;

@RunWith(Parameterized.class)
public class ConversationSearchMatrixTest {
    private final String contact;
    private final String preview;
    private final String query;
    private final String negativeQuery;

    public ConversationSearchMatrixTest(String contact, String preview, String query, String negativeQuery) {
        this.contact = contact;
        this.preview = preview;
        this.query = query;
        this.negativeQuery = negativeQuery;
    }

    @Parameterized.Parameters(name = "{index} {0}, {1}")
    public static List<Object[]> cases() {
        String[][] names = {
            {"Đặng", "dang"}, {"Thủy", "thuy"}, {"Nguyễn", "nguyen"},
            {"Phượng", "phuong"}, {"Kiều", "kieu"}
        };
        String[][] previews = {
            {"Gửi phiếu hẹn", "phieu"}, {"Đã báo giá", "gia"}, {"Chờ xác nhận", "nhan"},
            {"Ảnh sản phẩm", "anh"}, {"Lịch giao hàng", "lich"}
        };
        List<Object[]> rows = new ArrayList<>();
        for (String[] name : names) {
            String[] spellings = {name[0], name[1], name[0].toUpperCase(Locale.ROOT),
                    Normalizer.normalize(name[0], Normalizer.Form.NFD), name[1].toUpperCase(Locale.ROOT)};
            for (String[] message : previews) {
                for (String spelling : spellings) {
                    for (String gap : new String[]{" ", "   ", "\t", "\r\n"}) {
                        for (boolean reverse : new boolean[]{false, true}) {
                            String good = reverse ? message[1] + gap + spelling : spelling + gap + message[1];
                            String missing = reverse ? message[1] + gap + "東京" : spelling + gap + "東京";
                            rows.add(new Object[]{name[0], message[0], good, missing});
                        }
                    }
                }
            }
        }
        return rows;
    }

    @Test public void requiresEveryTermAcrossNameAndPreview() {
        assertTrue(ConversationSearch.matches(contact, preview, query));
        assertFalse(ConversationSearch.matches(contact, preview, negativeQuery));
        assertFalse(ConversationSearch.matches("", preview, query));
        assertFalse(ConversationSearch.matches(contact, "", query));
    }
}
