package org.ctdozlite.mobile;

import android.app.Activity;
import android.graphics.Color;
import android.graphics.Typeface;
import android.graphics.drawable.GradientDrawable;
import android.view.Gravity;
import android.widget.*;

/** Mobile navigation and local draft workspace. Never represents fixture chats as live data. */
final class MobileShell {
    interface SendActions {
        void viewChanged();
        void template(String recipient,java.util.function.Consumer<String> insert);
        void gif(String recipient,java.util.function.Consumer<GifChoice> select);
        void request(String account,String target,boolean group,String name,String text,java.util.function.Consumer<org.json.JSONObject> done);
        void requestPhoto(String account,String target,boolean group,String name,String text,GifChoice photo,boolean localDemo,java.util.function.Consumer<org.json.JSONObject> done);
        void previewGif(String id,String name);
        void status(String account,String target,boolean group,java.util.function.Consumer<org.json.JSONObject> done);
    }
    private final SendActions sends;
    private final Activity activity;
    private final Runnable tools;
    private final Runnable login;
    private final Runnable refresh;
    private final java.util.function.Consumer<String> utility;
    private org.json.JSONArray conversations=new org.json.JSONArray();
    private boolean demo, limited, recentLoading, inConversation;
    private final java.util.Map<String,String> drafts=new java.util.HashMap<>();
    private final java.util.Map<String,GifChoice> gifDrafts=new java.util.HashMap<>();
    private String conversationAccount="";
    private String searchQuery="";
    private boolean directoryGroups;
    private String activeConversationKey="";
    private long composerGeneration;
    void clearRecent(){conversations=new org.json.JSONArray();drafts.clear();gifDrafts.clear();demo=false;limited=false;conversationAccount="";searchQuery="";directoryGroups=false;selected=0;if(root!=null)show();}
    void setRecentLoading(boolean loading) { recentLoading=loading;if(selected==0&&!inConversation&&body!=null)select(0); }
    void acceptRecent(org.json.JSONObject data,boolean isDemo) {
        String account=data.optString("account");
        boolean sameAccount=!isDemo&&!demo&&!account.isEmpty()&&account.equals(conversationAccount);
        if(!isDemo&&!account.equals(conversationAccount)){drafts.clear();gifDrafts.clear();conversationAccount=account;}
        org.json.JSONArray incoming=data.optJSONArray("conversations");
        if(incoming==null)incoming=new org.json.JSONArray();
        conversations=sameAccount?RecentConversationMerge.merge(conversations,incoming):incoming;
        demo=isDemo;limited=data.optBoolean("limited");
        if((selected==0||selected==1)&&!inConversation&&body!=null)select(selected);
    }
    private final int blue = Color.rgb(0, 104, 255), muted = Color.rgb(116, 126, 141);
    private final String[] labels = {"Tin nhắn", "Danh bạ", "Khám phá", "Nhật ký", "Cá nhân"};
    private LinearLayout root, body, navigation;
    private int selected;
    private String localSessionLabel = "Zalite • chưa kết nối tài khoản Zalo";
    private TextView connectionNote;
    void setLocalSessionLabel(String value) { localSessionLabel=value; if(connectionNote!=null)connectionNote.setText(value); }
    MobileShell(Activity activity, Runnable tools, Runnable login,Runnable refresh,SendActions sends,java.util.function.Consumer<String> utility) { this.activity = activity; this.tools = tools; this.login = login;this.refresh=refresh;this.sends=sends;this.utility=utility; }
    private int dp(int n) { return Math.round(n * activity.getResources().getDisplayMetrics().density); }
    private TextView text(String value, int size, int color) {
        TextView view = new TextView(activity); view.setText(value); view.setTextSize(size); view.setTextColor(color); return view;
    }
    private GradientDrawable background(int color, int radius) {
        GradientDrawable shape = new GradientDrawable(); shape.setColor(color); shape.setCornerRadius(dp(radius)); return shape;
    }
    private ImageButton icon(int kind,String description,int color,Runnable action) {
        ImageButton button=new ImageButton(activity);button.setImageDrawable(new MobileIcon(kind));button.setColorFilter(color);button.setBackgroundColor(Color.TRANSPARENT);button.setPadding(dp(12),dp(12),dp(12),dp(12));button.setContentDescription(description);button.setTooltipText(description);button.setOnClickListener(v->action.run());return button;
    }
    void show() {
        sends.viewChanged();
        composerGeneration++;
        inConversation=false;
        root = new LinearLayout(activity); root.setOrientation(LinearLayout.VERTICAL); root.setBackgroundColor(Color.WHITE);
        root.setOnApplyWindowInsetsListener((view, insets) -> {
            view.setPadding(insets.getSystemWindowInsetLeft(), insets.getSystemWindowInsetTop(), insets.getSystemWindowInsetRight(), insets.getSystemWindowInsetBottom());
            return insets;
        });
        activity.setContentView(root);
        root.requestApplyInsets();
        LinearLayout header = new LinearLayout(activity); header.setGravity(Gravity.CENTER_VERTICAL); header.setPadding(dp(16),dp(8),dp(12),dp(8)); header.setBackgroundColor(blue);
        EditText search = new EditText(activity); search.setSingleLine(true); search.setTextSize(16); search.setHint("Tìm kiếm"); search.setHintTextColor(0xffd9eaff); search.setTextColor(Color.WHITE); search.setBackgroundColor(Color.TRANSPARENT);
        search.setText(searchQuery);
        ImageView magnifier=new ImageView(activity);magnifier.setImageDrawable(new MobileIcon(5));magnifier.setColorFilter(Color.WHITE);header.addView(magnifier,new LinearLayout.LayoutParams(dp(24),dp(24)));
        header.addView(search, new LinearLayout.LayoutParams(0,dp(44),1));
        header.addView(icon(6,"Mở tiện ích cục bộ",Color.WHITE,tools),new LinearLayout.LayoutParams(dp(48),dp(48)));
        root.addView(header);
        TextView notice = text(localSessionLabel,12,0xff526479); connectionNote=notice; notice.setPadding(dp(16),dp(8),dp(16),dp(8)); notice.setBackgroundColor(0xffeef5ff); root.addView(notice);
        body = new LinearLayout(activity); body.setOrientation(LinearLayout.VERTICAL); root.addView(body,new LinearLayout.LayoutParams(-1,0,1));
        navigation = new LinearLayout(activity); navigation.setPadding(0,dp(4),0,dp(4)); root.addView(navigation,new LinearLayout.LayoutParams(-1,dp(64)));
        for(int i=0;i<labels.length;i++) {
            final int index=i;
            LinearLayout tab = new LinearLayout(activity); tab.setOrientation(LinearLayout.VERTICAL); tab.setGravity(Gravity.CENTER); tab.setContentDescription(labels[i]);
            ImageView icon = new ImageView(activity);
            icon.setImageDrawable(new MobileIcon(i)); tab.addView(icon,new LinearLayout.LayoutParams(dp(24),dp(24)));
            tab.addView(text(labels[i],10,muted)); tab.setOnClickListener(v -> select(index)); navigation.addView(tab,new LinearLayout.LayoutParams(0,-1,1));
        }
        search.addTextChangedListener(new android.text.TextWatcher(){
            public void beforeTextChanged(CharSequence s,int start,int count,int after){}
            public void onTextChanged(CharSequence s,int start,int before,int count){ searchQuery=s.toString(); select(selected==1?1:0); }
            public void afterTextChanged(android.text.Editable e){}
        });
        select(selected);
    }
    private void select(int index) {
        sends.viewChanged();
        composerGeneration++;
        inConversation=false;
        selected=index; body.removeAllViews();
        for(int i=0;i<navigation.getChildCount();i++) {
            LinearLayout tab=(LinearLayout)navigation.getChildAt(i); ((ImageView)tab.getChildAt(0)).setColorFilter(i==index?blue:muted); ((TextView)tab.getChildAt(1)).setTextColor(i==index?blue:muted);
        }
        if(index==0) {
            LinearLayout filters=new LinearLayout(activity); filters.setPadding(dp(16),dp(14),dp(16),dp(14));
            filters.setGravity(Gravity.CENTER_VERTICAL);filters.setPadding(dp(16),0,dp(4),0);
            TextView all=text("Tất cả",16,blue); all.setTypeface(null,Typeface.BOLD); filters.addView(all,new LinearLayout.LayoutParams(0,dp(48),1));all.setGravity(Gravity.CENTER_VERTICAL);
            ImageButton reload=icon(13,recentLoading?"Đang tải tin gần đây":"Tải tin gần đây",blue,refresh);reload.setEnabled(!recentLoading);filters.addView(reload,new LinearLayout.LayoutParams(dp(48),dp(48)));body.addView(filters);
            if(conversations.length()>0)renderConversations();
            else {
                empty("Tin nhắn của bạn", "Kết nối tài khoản bằng mã QR thiết bị đồng hành.", "Đăng nhập bằng QR", login);
                if(BuildConfig.DEBUG){Button examples=new Button(activity);examples.setAllCaps(false);examples.setText("Xem hội thoại mẫu • dữ liệu thử");examples.setOnClickListener(v->loadExamples());body.addView(examples);}
            }
        } else if(index==1) renderDirectory();
        else if(index==2) utilities(false);
        else if(index==3) empty("Nhật ký", "Chưa có kết nối dữ liệu Nhật ký Zalo.", "Về tin nhắn", () -> select(0));
        else utilities(true);
    }
    private void renderDirectory() {
        LinearLayout tabs = new LinearLayout(activity);
        body.addView(tabs);
        for (boolean groups : new boolean[]{false, true}) {
            boolean active = groups == directoryGroups;
            TextView tab = text(groups ? "Nhóm" : "Cá nhân", 16, active ? blue : muted);
            tab.setGravity(Gravity.CENTER);
            tab.setSelected(active);
            tab.setFocusable(true);
            if (active) tab.setTypeface(null, Typeface.BOLD);
            tab.setOnClickListener(v -> { directoryGroups = groups; select(1); });
            LinearLayout column = new LinearLayout(activity);
            column.setOrientation(LinearLayout.VERTICAL);
            column.addView(tab, new LinearLayout.LayoutParams(-1, dp(48)));
            android.view.View underline = new android.view.View(activity);
            underline.setBackgroundColor(active ? blue : 0xffeef1f5);
            column.addView(underline, new LinearLayout.LayoutParams(-1, dp(2)));
            tabs.addView(column, new LinearLayout.LayoutParams(0, -2, 1));
        }
        if (conversations.length() == 0) {
            empty("Chưa có liên hệ gần đây", "Liên hệ sẽ xuất hiện khi có hội thoại trên máy.", "Về tin nhắn", () -> select(0));
            return;
        }
        TextView scope = text(demo ? "Liên hệ từ hội thoại mẫu" : "Liên hệ từ hội thoại đã tải", 13, muted);
        scope.setPadding(dp(16), dp(12), dp(16), dp(8));
        body.addView(scope);
        java.util.List<org.json.JSONObject> matches = new java.util.ArrayList<>();
        java.util.Set<String> seen = new java.util.HashSet<>();
        for (int index = 0; index < conversations.length(); index++) {
            org.json.JSONObject entry = conversations.optJSONObject(index);
            if (entry == null || entry.optBoolean("group") != directoryGroups) continue;
            String id = entry.optString("id");
            if (id.isEmpty() || !ConversationSearch.matches(entry.optString("name"), "", searchQuery)) continue;
            if (seen.add(id)) matches.add(entry);
        }
        java.text.Collator order = java.text.Collator.getInstance(java.util.Locale.forLanguageTag("vi"));
        matches.sort((a, b) -> order.compare(a.optString("name"), b.optString("name")));
        if (matches.isEmpty()) {
            TextView none = text(searchQuery.isEmpty() ? "Chưa có mục nào trong danh sách này." : "Không tìm thấy tên phù hợp.", 15, muted);
            none.setPadding(dp(16), dp(24), dp(16), 0);
            body.addView(none);
            return;
        }
        ListView list = new ListView(activity);
        list.setAdapter(new BaseAdapter() {
            public int getCount() { return matches.size(); }
            public org.json.JSONObject getItem(int position) { return matches.get(position); }
            public long getItemId(int position) { return position; }
            public android.view.View getView(int position, android.view.View recycled, android.view.ViewGroup parent) {
                LinearLayout row = (LinearLayout) recycled;
                if (row == null) {
                    row = new LinearLayout(activity);
                    row.setGravity(Gravity.CENTER_VERTICAL);
                    row.setPadding(dp(16), dp(8), dp(16), dp(8));
                    TextView avatar = text("", 20, blue);
                    avatar.setGravity(Gravity.CENTER);
                    row.addView(avatar, new LinearLayout.LayoutParams(dp(44), dp(44)));
                    TextView label = text("", 16, 0xff172334);
                    label.setPadding(dp(14), 0, 0, 0);
                    label.setSingleLine(true);
                    label.setEllipsize(android.text.TextUtils.TruncateAt.END);
                    row.addView(label, new LinearLayout.LayoutParams(0, -2, 1));
                }
                String name = getItem(position).optString("name");
                if (name.isEmpty()) name = directoryGroups ? "Nhóm" : "Liên hệ";
                TextView avatar = (TextView) row.getChildAt(0);
                avatar.setBackground(background(directoryGroups ? 0xffe8e3fc : 0xffe2efff, 22));
                avatar.setText(name.substring(0, name.offsetByCodePoints(0, 1)).toUpperCase(java.util.Locale.ROOT));
                ((TextView) row.getChildAt(1)).setText(name);
                return row;
            }
        });
        list.setOnItemClickListener((parent, row, position, id) -> openConversation(matches.get(position)));
        body.addView(list, new LinearLayout.LayoutParams(-1, 0, 1));
    }
    private void utilities(boolean personal) {
        ScrollView scroll=new ScrollView(activity);LinearLayout list=new LinearLayout(activity);list.setOrientation(LinearLayout.VERTICAL);list.setPadding(0,dp(8),0,dp(16));list.setBackgroundColor(0xfff3f5f8);scroll.addView(list);body.addView(scroll,new LinearLayout.LayoutParams(-1,0,1));
        if(personal) {
            LinearLayout identity=new LinearLayout(activity);identity.setGravity(Gravity.CENTER_VERTICAL);identity.setPadding(dp(16),dp(20),dp(16),dp(20));identity.setBackgroundColor(Color.WHITE);
            ImageView avatar=new ImageView(activity);avatar.setImageDrawable(new MobileIcon(4));avatar.setColorFilter(blue);avatar.setPadding(dp(12),dp(12),dp(12),dp(12));avatar.setBackground(background(0xffe3efff,28));identity.addView(avatar,new LinearLayout.LayoutParams(dp(56),dp(56)));
            LinearLayout details=new LinearLayout(activity);details.setOrientation(LinearLayout.VERTICAL);details.setPadding(dp(14),0,0,0);TextView name=text("Zalite của bạn",20,0xff172334);name.setTypeface(null,Typeface.BOLD);details.addView(name);details.addView(text("Tiện ích riêng trên thiết bị",13,muted));identity.addView(details,new LinearLayout.LayoutParams(0,-2,1));identity.setOnClickListener(v->utility.accept("privacy"));identity.setContentDescription("Zalite của bạn, mở bảo mật cục bộ");list.addView(identity);
        }
        TextView heading=text(personal?"TIỆN ÍCH CÁ NHÂN":"TIỆN ÍCH TRÊN THIẾT BỊ",12,muted);heading.setPadding(dp(16),dp(20),dp(16),dp(10));list.addView(heading);
        utilityRow(list,15,"GIF và sticker","Nhập, tìm kiếm và quản lý thư viện",0xffa463dd,()->utility.accept("gif"));
        utilityRow(list,14,"Mẫu tin nhanh","Tạo, sửa và tìm mẫu đã mã hóa",blue,()->utility.accept("templates"));
        utilityRow(list,0,"Bản nháp của tôi","Lưu riêng trên máy, chưa gửi Zalo",0xff18a69b,this::draft);
        TextView settings=text("CÀI ĐẶT",12,muted);settings.setPadding(dp(16),dp(20),dp(16),dp(10));list.addView(settings);
        utilityRow(list,16,"Bảo mật và riêng tư","Hạn chế chụp màn hình ứng dụng",0xffea9b29,()->utility.accept("privacy"));
        utilityRow(list,13,"Cập nhật ứng dụng","Xem kênh GitHub và bản cập nhật",0xff5485df,()->utility.accept("updates"));
        TextView note=text("Đây là tiện ích của Zalite, không phải hồ sơ hay quyền zBusiness chính thức.",12,muted);note.setPadding(dp(16),dp(16),dp(16),0);list.addView(note);
    }
    private void utilityRow(LinearLayout list,int kind,String title,String subtitle,int tint,Runnable action) {
        LinearLayout row=new LinearLayout(activity);row.setGravity(Gravity.CENTER_VERTICAL);row.setPadding(dp(16),dp(14),dp(16),dp(14));row.setBackgroundColor(Color.WHITE);row.setMinimumHeight(dp(76));
        ImageView glyph=new ImageView(activity);glyph.setImageDrawable(new MobileIcon(kind));glyph.setColorFilter(tint);glyph.setPadding(dp(8),dp(8),dp(8),dp(8));glyph.setBackground(background(0xfff1f5fa,12));row.addView(glyph,new LinearLayout.LayoutParams(dp(40),dp(40)));
        LinearLayout copy=new LinearLayout(activity);copy.setOrientation(LinearLayout.VERTICAL);copy.setPadding(dp(14),0,dp(8),0);copy.addView(text(title,16,0xff172334));TextView description=text(subtitle,12,muted);description.setPadding(0,dp(3),0,0);copy.addView(description);row.addView(copy,new LinearLayout.LayoutParams(0,-2,1));row.addView(text("›",24,muted));row.setContentDescription(title+", "+subtitle);row.setFocusable(true);row.setOnClickListener(v->action.run());list.addView(row,new LinearLayout.LayoutParams(-1,-2));
        android.view.View divider=new android.view.View(activity);divider.setBackgroundColor(0xffedf0f4);list.addView(divider,new LinearLayout.LayoutParams(-1,dp(1)));
    }
    private void renderConversations() {
        TextView banner=text(demo?"DỮ LIỆU THỬ • không phải tài khoản thật":limited?"Tin gần đây đã giới hạn; chưa phải toàn bộ lịch sử":"Tin gần đây • chưa phải toàn bộ lịch sử",12,muted);banner.setPadding(dp(16),dp(8),dp(16),dp(8));body.addView(banner);
        ScrollView scroll=new ScrollView(activity);LinearLayout rows=new LinearLayout(activity);rows.setOrientation(LinearLayout.VERTICAL);scroll.addView(rows);body.addView(scroll,new LinearLayout.LayoutParams(-1,0,1));
        for(int i=0;i<conversations.length();i++){
            org.json.JSONObject entry=conversations.optJSONObject(i);if(entry==null)continue;
            String name=entry.optString("name","Liên hệ");org.json.JSONArray messages=entry.optJSONArray("messages");org.json.JSONObject last=messages==null||messages.length()==0?null:messages.optJSONObject(messages.length()-1);
            if(!ConversationSearch.matches(name,last==null?"":last.optString("text"),searchQuery))continue;
            LinearLayout row=new LinearLayout(activity);row.setGravity(Gravity.CENTER_VERTICAL);row.setPadding(dp(16),dp(12),dp(16),dp(12));
            TextView avatar=text(name.isEmpty()?"?":name.substring(0,name.offsetByCodePoints(0,1)).toUpperCase(java.util.Locale.ROOT),20,blue);avatar.setGravity(Gravity.CENTER);avatar.setBackground(background(0xffe3efff,24));row.addView(avatar,new LinearLayout.LayoutParams(dp(48),dp(48)));
            LinearLayout details=new LinearLayout(activity);details.setOrientation(LinearLayout.VERTICAL);details.setPadding(dp(12),0,dp(8),0);TextView title=text(name,16,0xff172334);title.setTypeface(null,Typeface.BOLD);title.setSingleLine(true);title.setEllipsize(android.text.TextUtils.TruncateAt.END);details.addView(title);
            TextView preview=text(last==null?"":last.optString("text"),13,muted);preview.setMaxLines(1);preview.setEllipsize(android.text.TextUtils.TruncateAt.END);details.addView(preview);row.addView(details,new LinearLayout.LayoutParams(0,-2,1));
            row.addView(text(time(entry.optLong("ts")),11,muted));row.setOnClickListener(v->openConversation(entry));rows.addView(row,new LinearLayout.LayoutParams(-1,-2));
            android.view.View divider=new android.view.View(activity);divider.setBackgroundColor(0xfff0f2f5);rows.addView(divider,new LinearLayout.LayoutParams(-1,dp(1)));
        }
        if(rows.getChildCount()==0){TextView none=text("Không tìm thấy trong hội thoại đã tải trên máy.",14,muted);none.setPadding(dp(16),dp(24),dp(16),dp(24));rows.addView(none);}
    }
    private String time(long ts){return ts<=0?"":new java.text.SimpleDateFormat("HH:mm",java.util.Locale.ROOT).format(new java.util.Date(ts));}
    private void openConversation(org.json.JSONObject entry){
        sends.viewChanged();
        final long composition=++composerGeneration;
        inConversation=true;activeConversationKey=(entry.optBoolean("group")?"g:":"u:")+entry.optString("id");root.removeAllViews();
        LinearLayout header=new LinearLayout(activity);header.setGravity(Gravity.CENTER_VERTICAL);header.setPadding(dp(8),dp(8),dp(12),dp(8));header.setBackgroundColor(blue);
        header.addView(icon(7,selected==1?"Về danh bạ":"Về danh sách tin nhắn",Color.WHITE,this::show),new LinearLayout.LayoutParams(dp(48),dp(48)));
        LinearLayout title=new LinearLayout(activity);title.setOrientation(LinearLayout.VERTICAL);title.addView(text(entry.optString("name"),18,Color.WHITE));title.addView(text(demo?"Dữ liệu thử • không kết nối Zalo":"Gửi thử nghiệm • cần xác nhận mỗi tin",11,0xffdbeaff));header.addView(title,new LinearLayout.LayoutParams(0,-2,1));root.addView(header);
        ScrollView scroll=new ScrollView(activity);scroll.setBackgroundColor(0xffeaf0f6);LinearLayout messages=new LinearLayout(activity);messages.setOrientation(LinearLayout.VERTICAL);messages.setPadding(dp(12),dp(16),dp(12),dp(16));scroll.addView(messages);root.addView(scroll,new LinearLayout.LayoutParams(-1,0,1));
        org.json.JSONArray rows=entry.optJSONArray("messages");if(rows!=null)for(int i=0;i<rows.length();i++){
            org.json.JSONObject message=rows.optJSONObject(i);if(message==null)continue;boolean outgoing=message.optBoolean("outgoing");
            LinearLayout line=new LinearLayout(activity);line.setGravity(outgoing?Gravity.RIGHT:Gravity.LEFT);line.setPadding(0,0,0,dp(10));
            LinearLayout bubble=new LinearLayout(activity);bubble.setOrientation(LinearLayout.VERTICAL);bubble.setPadding(dp(12),dp(9),dp(12),dp(7));bubble.setBackground(background(outgoing?0xffd9eaff:Color.WHITE,12));
            TextView content=text(message.optString("text"),16,0xff172334);content.setMaxWidth(activity.getResources().getDisplayMetrics().widthPixels-dp(80));bubble.addView(content);bubble.addView(text(time(message.optLong("ts")),10,muted));line.addView(bubble);messages.addView(line);
            if(message.has("send_state"))bubble.addView(text(SendStatus.describe(message.optString("send_state")),10,muted));
            if(message.has("gif_id")){Button preview=new Button(activity);preview.setAllCaps(false);preview.setText("GIF • Xem ảnh động");preview.setOnClickListener(v->sends.previewGif(message.optString("gif_id"),message.optString("gif_name","GIF")));bubble.addView(preview);}
        }
        scroll.post(()->scroll.fullScroll(android.view.View.FOCUS_DOWN));
        LinearLayout toolbar=new LinearLayout(activity);toolbar.setGravity(Gravity.CENTER_VERTICAL);toolbar.setPadding(dp(4),0,dp(4),0);toolbar.setBackgroundColor(0xfff7f9fc);
        ImageButton gif=icon(15,"GIF và sticker cá nhân",blue,()->utility.accept("gif"));toolbar.addView(gif,new LinearLayout.LayoutParams(dp(48),dp(48)));
        ImageButton quick=icon(14,"Mẫu tin nhanh",blue,tools);toolbar.addView(quick,new LinearLayout.LayoutParams(dp(48),dp(48)));root.addView(toolbar);
        String key=(entry.optBoolean("group")?"g:":"u:")+entry.optString("id");
        final boolean demoChat=demo;final String account=conversationAccount;
        LinearLayout attachment=new LinearLayout(activity);attachment.setGravity(Gravity.CENTER_VERTICAL);attachment.setPadding(dp(12),0,dp(8),0);attachment.setBackgroundColor(0xffeef4fc);TextView attachmentLabel=text("",13,0xff526479);attachment.addView(attachmentLabel,new LinearLayout.LayoutParams(0,-2,1));TextView removeGif=text("×",26,blue);removeGif.setGravity(Gravity.CENTER);removeGif.setContentDescription("Bỏ GIF khỏi bản nháp");attachment.addView(removeGif,new LinearLayout.LayoutParams(dp(48),dp(48)));root.addView(attachment);
        Runnable renderAttachment=()->{GifChoice choice=gifDrafts.get(key);attachment.setVisibility(choice==null?android.view.View.GONE:android.view.View.VISIBLE);if(choice!=null)attachmentLabel.setText("GIF: "+choice.name+" • "+choice.width+"×"+choice.height+"\nCần xác nhận trước khi gửi");};renderAttachment.run();
        LinearLayout composer=new LinearLayout(activity);composer.setGravity(Gravity.CENTER_VERTICAL);composer.setPadding(dp(4),dp(4),dp(4),dp(4));
        EditText input=new EditText(activity);input.setTextSize(16);input.setPadding(dp(12),dp(10),dp(12),dp(10));input.setBackground(background(0xfff1f4f8,20));input.setMinLines(2);input.setMaxLines(5);input.setFilters(new android.text.InputFilter[]{new android.text.InputFilter.LengthFilter(4000)});input.setHint(demoChat?"Nhập tin thử…":"Tin nhắn");input.setText(drafts.getOrDefault(key,""));composer.addView(input,new LinearLayout.LayoutParams(0,-2,1));
        ImageButton send=icon(12,demoChat?"Gửi tin thử trên máy":"Gửi tin nhắn",blue,()->{});composer.addView(send,new LinearLayout.LayoutParams(dp(48),dp(48)));root.addView(composer);
        toolbar.addView(icon(9,"Chèn biểu cảm",muted,()->new CaptureProtection.Builder(activity).setTitle("Biểu cảm").setItems(new String[]{"😊","❤️","👍","😂","🎉","🙏"},(dialog,which)->{String value=new String[]{"😊","❤️","👍","😂","🎉","🙏"}[which];int start=Math.max(0,input.getSelectionStart()),end=Math.max(start,input.getSelectionEnd());input.getText().replace(start,end,value);}).setNegativeButton("Đóng",null).show()),new LinearLayout.LayoutParams(dp(48),dp(48)));
        TextView result=text(demoChat?SendStatus.describe("local_demo"):"Gửi thử nghiệm chưa được kiểm chứng bằng tài khoản thật",11,muted);result.setPadding(dp(12),dp(4),dp(12),dp(6));root.addView(result);
        removeGif.setOnClickListener(v->{gifDrafts.remove(key);renderAttachment.run();result.setText("Đã bỏ GIF. Bản nháp tin chữ được giữ.");});
        gif.setOnClickListener(v->sends.gif(entry.optString("name"),choice->{
            if(!inConversation||composition!=composerGeneration||!activeConversationKey.equals(key)||!conversationAccount.equals(account)||demo!=demoChat)return;
            if(!gifDrafts.containsKey(key)&&gifDrafts.size()>=32){result.setText("Đã có 32 bản nháp GIF; hãy bỏ bớt trước khi chọn thêm.");return;}
            gifDrafts.put(key,choice);renderAttachment.run();result.setText("GIF đã chọn • bấm gửi để xem trước và xác nhận.");
        }));
        quick.setOnClickListener(v->{
            String expected=input.getText().toString();int start=Math.max(0,input.getSelectionStart()),end=Math.max(start,input.getSelectionEnd());
            sends.template(entry.optString("name"),expanded->{
                if(!inConversation||composition!=composerGeneration||!activeConversationKey.equals(key)||!conversationAccount.equals(account)||demo!=demoChat)return;
                try{String merged=TemplateComposer.insert(input.getText().toString(),expected,expanded,start,end);input.setText(merged);input.setSelection(start+expanded.length());result.setText("Đã chèn mẫu vào bản nháp • chưa gửi");}catch(IllegalArgumentException error){result.setText(error.getMessage());}
            });
        });
        ImageButton check=icon(8,"Trạng thái lượt gửi",muted,()->{});toolbar.addView(check,new LinearLayout.LayoutParams(dp(48),dp(48)));
        check.setOnClickListener(v->{if(demoChat)result.setText(SendStatus.describe("local_demo"));else sends.status(account,entry.optString("id"),entry.optBoolean("group"),value->{String phase=value.optString("phase");result.setText(value.optString("message",SendStatus.describe(phase)));send.setEnabled(!phase.equals("sending"));GifChoice current=gifDrafts.get(key);boolean matches=current==null?value.optString("kind").equals("text"):value.optString("kind").equals("gif")&&SendStatus.canApplyGifReceipt(current.id,current.sendTicket,value.optString("photo_hash"),value.optString("ticket"),phase);if(matches&&SendStatus.canClearDraft(input.getText().toString(),value.optString("text"),phase)){drafts.remove(key);input.setText("");}if(current!=null&&matches&&SendStatus.canClearGif(current.id,value.optString("photo_hash"),phase)){gifDrafts.remove(key);renderAttachment.run();}});});
        input.addTextChangedListener(new android.text.TextWatcher(){public void beforeTextChanged(CharSequence s,int st,int c,int a){}public void onTextChanged(CharSequence s,int st,int b,int c){drafts.put(key,s.toString());}public void afterTextChanged(android.text.Editable e){}});
        send.setOnClickListener(v->{
            final GifChoice selectedGif=gifDrafts.get(key);
            String content=input.getText().toString();if(content.trim().isEmpty()&&selectedGif==null)return;send.setEnabled(false);gif.setEnabled(false);quick.setEnabled(false);removeGif.setEnabled(false);
            java.util.function.Consumer<org.json.JSONObject> completed=value->{
                send.setEnabled(true);gif.setEnabled(true);quick.setEnabled(true);removeGif.setEnabled(true);String phase=value.optString("phase");result.setText(value.optString("message",SendStatus.describe(phase)));
                boolean samePhoto=selectedGif==null||value.optString("kind").equals("gif")&&selectedGif.id.equals(value.optString("photo_hash"));
                if((phase.equals("accepted")||phase.equals("local_demo"))&&demo==demoChat&&conversationAccount.equals(account)&&samePhoto){
                    try {
                        String ticket=value.optString("ticket");
                        org.json.JSONObject message=new org.json.JSONObject()
                                .put("id",ticket).put("client_id",ticket).put("text",content)
                                .put("ts",System.currentTimeMillis()).put("outgoing",true)
                                .put("send_state",phase);
                        if (selectedGif!=null) {
                            message.put("gif_id",selectedGif.id).put("gif_name",selectedGif.name);
                            if (gifDrafts.get(key)==selectedGif) gifDrafts.remove(key);
                        }
                        org.json.JSONObject current=RecentConversationMerge.find(conversations,key);
                        org.json.JSONArray previous=current==null?null:current.optJSONArray("messages");
                        if (previous!=null && previous.length()>=100) limited=true;
                        current=RecentConversationMerge.appendReceipt(conversations,entry,message);
                        if (drafts.getOrDefault(key,"").equals(content)
                                && (gifDrafts.get(key)==null||gifDrafts.get(key)==selectedGif)) {
                            drafts.remove(key);
                            if (composition==composerGeneration) input.setText("");
                        }
                        if (inConversation&&activeConversationKey.equals(key)) openConversation(current);
                    } catch (org.json.JSONException error) {
                        result.setText("Đã nhận kết quả nhưng không cập nhật được phần xem trước.");
                    }
                }
            };
            if(selectedGif!=null)sends.requestPhoto(account,entry.optString("id"),entry.optBoolean("group"),entry.optString("name"),content,selectedGif,demoChat,completed);
            else if(demoChat){new CaptureProtection.Builder(activity).setTitle("Gửi trong bản xem thử").setMessage("Người nhận: "+SendStatus.previewName(entry.optString("name"))+"\n\n"+content+"\n\nChỉ thêm dữ liệu mẫu trên máy, không gửi qua Zalo.").setPositiveButton("Thêm tin thử",(dialog,which)->{org.json.JSONObject value=new org.json.JSONObject();try{value.put("phase","local_demo");}catch(org.json.JSONException error){throw new IllegalStateException(error);}completed.accept(value);}).setNegativeButton("Hủy",(dialog,which)->{send.setEnabled(true);gif.setEnabled(true);quick.setEnabled(true);removeGif.setEnabled(true);result.setText("Đã hủy • bản nháp được giữ.");}).setOnCancelListener(dialog->{send.setEnabled(true);gif.setEnabled(true);quick.setEnabled(true);removeGif.setEnabled(true);result.setText("Đã hủy • bản nháp được giữ.");}).show();}
            else sends.request(account,entry.optString("id"),entry.optBoolean("group"),entry.optString("name"),content,completed);
        });
    }
    private void loadExamples(){
        try{
            long now=System.currentTimeMillis();org.json.JSONArray rows=new org.json.JSONArray();
            String[] names={"Khách hàng mẫu","Nhóm kinh doanh mẫu","Gia đình mẫu"};
            for(int i=0;i<names.length;i++){
                org.json.JSONArray messages=new org.json.JSONArray();messages.put(new org.json.JSONObject().put("text","Chào bạn, đây là nội dung thử để kiểm tra bố cục hội thoại.").put("outgoing",false).put("ts",now-60000));messages.put(new org.json.JSONObject().put("text","Mình đã nhận thông tin. Đây là bản xem thử, chưa gửi qua Zalo.").put("outgoing",true).put("ts",now));
                rows.put(new org.json.JSONObject().put("id","fixture-"+i).put("name",names[i]).put("group",i==1).put("ts",now).put("messages",messages));
            }
            acceptRecent(new org.json.JSONObject().put("conversations",rows),true);
        }catch(org.json.JSONException error){throw new IllegalStateException(error);}
    }
    private void empty(String title,String description,String action,Runnable click) {
        LinearLayout space=new LinearLayout(activity); space.setOrientation(LinearLayout.VERTICAL); space.setGravity(Gravity.CENTER); space.setPadding(dp(28),dp(24),dp(28),dp(24));
        TextView heading=text(title,22,0xff172334); heading.setTypeface(null,Typeface.BOLD); heading.setGravity(Gravity.CENTER); space.addView(heading);
        TextView detail=text(description,14,muted); detail.setGravity(Gravity.CENTER); detail.setLineSpacing(dp(4),1); detail.setPadding(0,dp(14),0,dp(24)); space.addView(detail);
        Button button=new Button(activity); button.setText(action); button.setAllCaps(false); button.setTextColor(blue); button.setBackground(background(0xffe9f2ff,22)); button.setPadding(dp(24),0,dp(24),0); button.setOnClickListener(v->click.run()); space.addView(button,new LinearLayout.LayoutParams(-2,dp(48))); body.addView(space,new LinearLayout.LayoutParams(-1,0,1));
    }
    private void draft() {
        sends.viewChanged();
        root.removeAllViews();
        LinearLayout header=new LinearLayout(activity); header.setGravity(Gravity.CENTER_VERTICAL); header.setBackgroundColor(blue); header.setPadding(dp(12),dp(8),dp(12),dp(8));
        Button back=new Button(activity); back.setText("‹"); back.setOnClickListener(v->show()); header.addView(back,new LinearLayout.LayoutParams(dp(48),dp(48)));
        LinearLayout identity=new LinearLayout(activity); identity.setOrientation(LinearLayout.VERTICAL); identity.addView(text("Bản nháp của tôi",18,Color.WHITE)); identity.addView(text("Chỉ lưu trên thiết bị",12,0xffd9eaff)); header.addView(identity); root.addView(header);
        TextView canvas=text("Nội dung ở đây chưa được gửi qua Zalo.",13,muted); canvas.setGravity(Gravity.CENTER); canvas.setBackgroundColor(0xffeaf0f6); root.addView(canvas,new LinearLayout.LayoutParams(-1,0,1));
        LinearLayout toolbar=new LinearLayout(activity); toolbar.setPadding(dp(12),dp(4),dp(12),dp(4));
        Button gif=new Button(activity); gif.setText("GIF / Sticker"); gif.setOnClickListener(v->utility.accept("gif")); toolbar.addView(gif);
        Button templates=new Button(activity); templates.setText("Mẫu tin nhanh"); templates.setOnClickListener(v->utility.accept("templates")); toolbar.addView(templates); root.addView(toolbar);
        EditText input=new EditText(activity); input.setHint("Nhập nội dung bản nháp…"); input.setMinLines(2); input.setMaxLines(6); input.setPadding(dp(16),dp(12),dp(16),dp(12)); root.addView(input);
        PrivateDraft.bind(activity,input,canvas);
    }
}
