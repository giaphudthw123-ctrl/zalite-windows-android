# Contracts trước khi code

Phạm vi: [MVP](spec.md). Đây là thiết kế dự kiến cho các file mới; chưa phải API
đã được triển khai. Chỉ dùng Rust, không tạo REST server hoặc TypeScript layer.

## 1. Mô hình hiện có và phạm vi sở hữu

Giữ nguyên các model nguồn:

| Model | Nguồn | Trường/đơn vị phải giữ |
| --- | --- | --- |
| QuickMessage | `src/quick_messages.rs` | shortcut, content, image_path:Option<String>, group; shortcut không có `/`. |
| Product | `src/business_catalog.rs` | id:32 hex, sku, name, description, price_vnd:i64>=0, variants, stock_note, image_path, updated_at:Unix milliseconds. |
| Saved | `src/productivity.rs` | StoredMessage và note; note <=16.384 byte theo hàm hiện có. |
| Reminder | `src/productivity.rs` | id:i64, thread_id, msg_id, due_at:Unix seconds, preview. |
| Draft | `src/productivity.rs` | thread_id/text/reply/auto_mention/mentions; không thay wire/payload trong MVP. |

Mẫu tin và nhãn hiện thuộc **profile**, nằm trong `app_settings.json`. Catalog,
saved note và reminder thuộc **account**, trong history DB đang được account
manager kích hoạt. Không biến dữ liệu profile thành riêng account bằng đổi nhãn
UI. Chuyển mẫu tin sang account cần một migration/ý định nhập riêng ở mốc sau.

## 2. Storage schema chốt cho MVP

**Không tăng `PRAGMA user_version` và không thêm bảng trong MVP.** Hiện tại
MessageStore nhận version <=4; productivity nâng đến2, catalog đến4. Không
sửa các guard đó để lách migration. Có thể thêm trường JSON tương thích ngược:

```json
{
  "quick_messages_revision": 0,
  "quick_messages": [
    {"shortcut":"chao","content":"Chào {ten}","image_path":null,"group":"Chung"}
  ]
}
```

Thiếu revision =>0. Giữ placeholder hiện có `{ten}`, `{gio}`, `{ngay}`; giá trị
được thay một lượt, token không biết giữ nguyên như test `expand_local_variables`.
Trường không biết trong settings phải được giữ khi merge; không dùng deserialize
rồi serialize một tập con để làm mất cài đặt khác.

Schema hiện hữu cần kiểm tra bằng `PRAGMA table_info` trong fixture in-memory:

```sql
-- Already present; not a proposed new migration.
products(id TEXT PRIMARY KEY, sku TEXT, name TEXT, description TEXT,
         price_vnd INTEGER, variants TEXT, stock_note TEXT,
         updated_at INTEGER, image_path TEXT);
-- Unique SKU NOCASE only where sku <> ''; updated_at DESC index.
saved_items(msg_id TEXT PRIMARY KEY, thread_id TEXT NOT NULL, note TEXT NOT NULL);
message_reminders(id INTEGER PRIMARY KEY, thread_id TEXT NOT NULL,
                  msg_id TEXT NOT NULL, due_at INTEGER NOT NULL, preview TEXT NOT NULL);
-- idx_reminder_due(due_at)
drafts(thread_id TEXT PRIMARY KEY, payload TEXT NOT NULL);
```

`saved_items` chỉ tham chiếu tin đã có trong history; không tự tạo Message giả
để lưu note. Product search trả tối đa200 kết quả; kho vẫn có thể >200 sản phẩm.
SQL parameterized, keyword `%`, `_`, `\` phải là ký tự literal; không SELECT *.

Settings lỗi parse/read: hiển thị lỗi, giữ tệp gốc và khóa ghi snapshot mới vào
tệp lỗi cho đến khi có thao tác sửa/khôi phục rõ ràng. Không mặc định hóa rồi ghi
đè tệp cũ khi người dùng đổi theme. Worker ghi temp/private rồi replace atomic;
ghi lỗi giữ byte cũ. Nếu filesystem không hỗ trợ thao tác cần thiết, trả Storage.
Không xóa ảnh chỉ vì một lần ghi mẫu thất bại hoặc một editor bị đóng.

## 3. DTO dùng chung cho luồng business

Định nghĩa ở `src/business_contracts.rs`. Không chứa Session, cookie, token,
database connection hoặc raw response từ Zalo.

```rust
pub type RequestId = u64;
pub type EditorRevision = u64;

pub enum BusinessScope {
    Profile { profile_key: String },
    Account { profile_key: String, account_id: String },
}

pub struct RequestMeta {
    pub id: RequestId,
    pub scope: BusinessScope,
    pub account_epoch: u64,
    pub editor_revision: EditorRevision,
}

pub struct RecipientSnapshot {
    pub account_id: String,
    pub account_epoch: u64,
    pub thread_id: String,
    pub is_group: bool,
    pub display_name: String,
}

pub struct QuickMessagesSnapshot {
    pub revision: u64,
    pub items: Vec<crate::quick_messages::QuickMessage>,
}

pub struct ComposerPreview {
    pub recipient: RecipientSnapshot,
    pub text: String,
    pub managed_image: Option<String>,
    pub source_revision: EditorRevision,
}

pub enum BusinessCommand {
    LoadQuickMessages,
    SaveQuickMessages { expected_revision: u64, items: Vec<crate::quick_messages::QuickMessage> },
    ChooseQuickImage,
    ChooseCatalogImage,
    PreviewCatalogImage { managed_path: String },
    CatalogList { query: String },
    CatalogSave { product: crate::business_catalog::Product },
    CatalogDelete { product_id: String },
    SaveNote { thread_id: String, message_id: String, note: String },
    RemoveSaved { thread_id: String, message_id: String },
    AddReminder { thread_id: String, message_id: String, due_at_seconds: i64, preview: String },
    RemoveReminder { reminder_id: i64 },
}

pub enum BusinessData {
    QuickMessages(QuickMessagesSnapshot),
    QuickImage(Option<String>), // None = user canceled picker.
    CatalogImage(Option<String>),
    ImagePreview { managed_path: String, rgba: image::RgbaImage },
    Catalog { query: String, products: Vec<crate::business_catalog::Product>, modified: bool },
    SavedItems(Vec<crate::productivity::Saved>),
    Reminders(Vec<crate::productivity::Reminder>),
}

pub struct BusinessReply {
    pub meta: RequestMeta,
    pub result: Result<BusinessData, BusinessError>,
}
```

DTO snippet thể hiện contract trường/kiểu. Các derive Clone/Eq/Debug chỉ thêm
khi các kiểu thành phần hỗ trợ; không đổi Product/Session để ép derive. Request ID
tăng bằng checked_add; hết miền thì fail rõ, không wrap về0 và nhận nhầm callback.

IPC mới: `WorkerCmd::Business { meta, command }` và
`GuiEvent::Business(BusinessReply)`. Dùng adapter gọi domain hiện có; không thay
chữ ký transport. Legacy Productivity cho Draft/Quit/Locate/Load/Tick vẫn được
giữ; business response không được dùng toàn Snapshot để khôi phục đè composer.

Bind context bằng `WorkerCmd::SetBusinessContext { profile_key: String, account_epoch: u64 }`.
Worker tự lấy account từ Session hiện hành và profile đang mở, chỉ nhận epoch
mới hơn hoặc cùng binding; không nhận một account/path do UI chỉ định như bằng
chứng sở hữu. UI gửi bind trước request mới khi khởi tạo/đổi danh tính; request
chưa bind hoặc khác epoch bị từ chối. Scope mới được kiểm tra lại ở boundary.

## 4. Function signatures và nơi đặt

```rust
// src/business_request_state.rs: pure state machine; monotonic time injected by caller.
pub fn begin(&mut self, scope: BusinessScope, epoch: u64,
             revision: EditorRevision, kind: OperationKind,
             now: std::time::Instant) -> Result<RequestMeta, BusinessError>;
pub fn finish(&mut self, reply: &BusinessReply,
              current: &UiBusinessContext) -> ReplyDecision;
pub fn expire(&mut self, now: std::time::Instant) -> Vec<ExpiredRequest>;
pub fn invalidate_epoch(&mut self, next_epoch: u64);

// src/quick_messages.rs: pure validation/expansion, no send.
pub fn validate_items(items: &[QuickMessage]) -> Result<(), BusinessError>;
pub fn prepare_preview(item: &QuickMessage, recipient: RecipientSnapshot,
                       time: &str, date: &str, revision: EditorRevision)
                       -> Result<ComposerPreview, BusinessError>;

// src/gui/worker.rs: private helper; worker only, no network in this method.
async fn execute_business(meta: RequestMeta, command: BusinessCommand,
                          state: &mut BusinessWorkerState) -> BusinessReply;

// Existing domain APIs retained; errors mapped at the worker boundary.
pub fn save(conn: &rusqlite::Connection, product: Product, now_ms: i64)
            -> anyhow::Result<Product>; // business_catalog
pub fn list(conn: &rusqlite::Connection, query: &str)
            -> anyhow::Result<Vec<Product>>; // business_catalog
pub fn execute(store: crate::store::MessageStore, action: Action, now: i64)
               -> anyhow::Result<Update>; // productivity
```

Các hàm begin/finish/expire/invalidate_epoch là methods của RequestTracker,
không phải free functions. Auxiliary types cũng nằm trong 2 file contract/state:
OperationKind=Read|Mutation|Picker; UiBusinessContext(scope,epoch,revision);
ReplyDecision=Apply|IgnoreStale|MutationCommittedButEditorChanged;
ExpiredRequest(meta,kind,outcome_unknown). Unit tests không dùng sleep thật.

prepare_preview chỉ kiểm tra cú pháp và dựng text/snapshot, không stat/read/decode
ảnh. Worker xác minh managed path, file/hash/giới hạn và decode trước khi báo ảnh
sẵn sàng; thumbnail tối đa512x512 RGBA, không giữ ảnh full-size trong state/ledger.
Callback ảnh catalog cũng phải có RequestMeta/revision, không chỉ account+path;
cùng đường dẫn được chọn lại không được khiến callback của editor cũ được nhận.

Worker xác nhận owner từ Session hiện hành, không tin account_id UI đơn thuần.
Mutation và chuyển account phải giữ thứ tự hiện có; chứng minh bằng fault test
trước khi sửa thêm. Không mở live history sai owner, không giữ lock qua await.
Profile request chỉ sửa profile được bind; preview luôn cần account/recipient.

## 5. Lỗi và trạng thái

```rust
pub enum BusinessError {
    Validation { field: &'static str, code: &'static str },
    Conflict,
    NotFound,
    NotAuthenticated,
    AccountChanged,
    Busy,
    Timeout { outcome_unknown: bool },
    Storage,
    Unsupported,
    Canceled,
}
```

`safe_message(&self) -> &'static str` ánh xạ tiếng Việt; không gửi SQL, đường dẫn
nhạy cảm hoặc lỗi cookie lên UI. Không parse chuỗi lỗi tiếng Việt để quyết định
nhánh mới. Adapter phân loại tại nơi biết nguyên nhân, để Storage làm fallback.
BusinessError triển khai Display/std::error::Error bằng mã/thông báo an toàn.
Domain catalog có thể bọc nguyên nhân có kiểu bên trong anyhow và adapter
downcast cause; không đổi chữ ký Result cũ chỉ để đồng nhất framework lỗi.

UI state: Idle → Loading/Saving → Ready/Empty/Saved hoặc Error. Bắt đầu edit sau
Saved => Dirty. Canceled trả về trạng thái trước, không báo lỗi giả. Deadline dùng
Instant: read/save local10s; picker là thao tác người dùng, không tự hủy hộp chọn
sau10s; hết120s chỉ cho hủy/đóng editor và vô hiệu hóa kết quả muộn. Image decode
sau chọn có30s. Số này là ngân sách UX dự kiến, phải kiểm chứng rồi mới chốt release.

Đọc hết hạn có thể retry với request mới. Mutation timeout **không có nghĩa chưa
ghi**: giữ form, báo đang xác minh, reload dữ liệu/đợi ACK; không tự gửi lại Create,
Delete hoặc AddReminder. UI khóa double-click trên cùng mutation; worker không
thực thi lại request ID đang chạy/đã hoàn tất. Ledger tiến trình có trần128 entry,
không evict pending; đầy thì Busy. Sau restart luôn load storage, không replay lệnh.
Ledger chỉ giữ metadata/outcome nhỏ (ngân sách64 KiB), không cache128 bản danh
sách sản phẩm/ảnh/snapshot. Một ID chỉ có một completion gốc; lệnh trùng đang
chạy không tạo mutation hay completion thứ hai. Replay ID đã xong chỉ báo Conflict
để reload với request đọc mới, không phát lại mutation hoặc giữ result payload lớn.

## 6. Luồng chính và interleaving

**Lưu mẫu:** UI validate → Dirty snapshot/revision → Business command → worker
đọc/validate settings → kiểm tra expected_revision → merge riêng trường mẫu và
revision → atomic write → ACK → UI cập nhật saved revision. Mọi SaveAppSettings
khác giữ nguyên quick_messages/revision đã có trên đĩa, kể cả incoming revision
bằng nhau; chỉ SaveQuickMessages được thay chúng. Khi file chưa tồn tại mới tạo
defaults có revision0. Như vậy snapshot theme cũ hoặc danh sách đã sanitize không
ghi đè mẫu gốc. Parse lỗi/ghi lỗi không reset editor và không báo Saved.

**Chèn mẫu/sản phẩm:** tạo preview bằng recipient snapshot → hiển thị tên/nhóm
người nhận, nội dung, ảnh → người dùng chọn Chèn → so lại account epoch/thread/
revision → đưa vào composer hiện có. Thread/account đã đổi thì yêu cầu xem lại.
Không gọi Send từ thao tác Chèn. Nút Gửi hiện có là hành động riêng.

**Lưu catalog:** form clone → request metadata → worker account check →
spawn_blocking gọi business_catalog/save và query → commit/ACK → Apply chỉ nếu
revision khớp. Nếu người dùng đã sửa tiếp, ghi nhận bản trước đã lưu nhưng giữ
form mới Dirty; không clear form mới. Không dùng timestamp updated_at làm editor revision.

**Note/reminder:** UI chọn đúng Message → worker kiểm tra account/history →
transaction domain cũ → trả danh sách riêng note/reminder → UI update đúng vùng.
Không trả lại drafts để thay composer. Tick nhắc hẹn giữ cadence2s hiện có;
thời điểm đến hạn chỉ tạo nhắc cục bộ, không gọi scheduler gửi tin.

Chuyển account/tắt editor: invalidate epoch/revision, xóa pending UI thuộc owner
cũ; kết quả cũ bị bỏ qua. Ghi storage đã commit không rollback bằng việc đổi màn
hình. File ảnh chỉ bị xóa khi không còn tham chiếu ở template/form/composer và
không còn mutation cần nó; hủy picker không xóa ảnh cũ.

Editor Dirty khi đóng/hủy: cho chọn giữ sửa, bỏ thay đổi hoặc lưu; không coi
đóng dialog là xóa dữ liệu đã lưu. Trước thoát hẳn app phải xử lý Dirty/pending
business bằng cùng cơ chế; X chạy nền giữ state và không thêm dialog. Chỉ thêm
business dirty guard, không đổi điều kiện close-to-tray, PIN hoặc ghi Session.

## 7. Cases bắt buộc

Rỗng; Unicode tiếng Việt; duplicate shortcut không phân biệt hoa thường; group
40/41; body5000/5001; 100/101 mẫu; file lỗi/sai MIME/path traversal/symlink; ảnh
đổi sau preview; disk full/readonly; JSON lỗi; SQLite busy; 201 sản phẩm; SKU
duplicate; giá âm/overflow; `%_\\` literal; query >120; xóa sản phẩm đang mở;
cancel picker; edit sau Save trước ACK; đổi account A→B→A; trả lời đảo thứ tự;
đóng app khi save; mutation timeout rồi ACK muộn; server không nhận gửi tin;
nhắc hẹn quá khứ, đổi múi giờ, resume từ tray và restart sau hạn.

Offline vẫn dùng CRUD cục bộ. Gửi mạng lỗi giữ draft và trạng thái chưa xác nhận;
không gắn nhãn Đã gửi nếu chưa có kết quả transport. Không auto retry thao tác
gửi không có idempotency contract. Phần gửi dùng module hiện hữu, ngoài whitelist sửa.
