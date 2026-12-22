//! Local message and thread store backed by SQLite (rusqlite bundled).
//!
//! Persists every message seen via polling or group history so chat history accumulates locally.

use anyhow::Result;
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};

use crate::chat::{ChatMessage, Thread};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct StoredMessage {
    pub msg_id: String,
    pub thread_id: String,
    pub sender_id: String,
    pub sender_name: String,
    pub text: String,
    pub msg_type: String,
    pub ts: i64,
    pub is_outgoing: bool,
    pub raw_json: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct StoredThread {
    pub thread_id: String,
    pub name: String,
    pub is_group: bool,
    pub last_ts: i64,
    #[serde(default)]
    pub last_read_msg_id: String,
}

pub struct MessageStore {
    pub conn: Connection,
}
/// Database of the active (logged-in) account.
///
/// Always the live `zalo_history.db`: `accounts/<uin>_history.db` only parks accounts that are
/// not active (see `account_manager::activate_account_data`). Returning the parked copy here
/// split history in two: messages were written to the live DB but read back from the stale
/// parked copy, and phone sync wrote to the parked copy, which the next snapshot overwrote.
pub fn db_path_for_account(_uin: &str) -> String {
    "zalo_history.db".to_string()
}

impl MessageStore {
    /// Messages per thread loaded at startup / on refresh. The list only needs the newest one
    /// for ordering and preview; opening a thread reads deeper (`LoadGroupHistory`).
    pub const PRELOAD_MSGS: usize = 20;

    /// Open SQLite database at `path` and initialize table schemas and indices if absent.
    pub fn open(path: &str) -> Result<Self> {
        let conn = if path == ":memory:" {
            Connection::open_in_memory()?
        } else {
            let db_path = std::path::Path::new(path);
            let parent = db_path
                .parent()
                .filter(|p| !p.as_os_str().is_empty())
                .unwrap_or_else(|| std::path::Path::new("."));
            if parent != std::env::temp_dir() {
                crate::data_dir::ensure_private_dir(parent)?;
            }
            let mut options = std::fs::OpenOptions::new();
            options.read(true).write(true).create(true);
            #[cfg(unix)]
            {
                use std::os::unix::fs::OpenOptionsExt;
                options.mode(0o600);
            }
            drop(options.open(db_path)?);
            enforce_sqlite_file_permissions(db_path)?;
            Connection::open(path)?
        };

        let schema_version: i64 = conn.query_row("PRAGMA user_version", [], |row| row.get(0))?;
        anyhow::ensure!(
            schema_version <= 4,
            "Dữ liệu được tạo bởi phiên bản ứng dụng mới hơn"
        );

        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS messages (
                msg_id TEXT PRIMARY KEY,
                thread_id TEXT NOT NULL,
                sender_id TEXT,
                sender_name TEXT,
                text TEXT,
                msg_type TEXT,
                ts INTEGER,
                is_outgoing INTEGER,
                raw_json TEXT
            );
            CREATE INDEX IF NOT EXISTS idx_thread_ts ON messages(thread_id, ts);
            CREATE TABLE IF NOT EXISTS threads (
                thread_id TEXT PRIMARY KEY,
                name TEXT,
                is_group INTEGER,
                last_ts INTEGER,
                last_read_msg_id TEXT NOT NULL DEFAULT ''
            );",
        )?;

        // Ensure `last_read_msg_id` column exists for databases created before this migration (#119).
        let cols = conn
            .prepare("PRAGMA table_info(threads)")?
            .query_map([], |r| r.get::<_, String>(1))?
            .filter_map(std::result::Result::ok)
            .collect::<Vec<_>>();
        if !cols.iter().any(|c| c == "last_read_msg_id") {
            let _ = conn.execute(
                "ALTER TABLE threads ADD COLUMN last_read_msg_id TEXT NOT NULL DEFAULT ''",
                [],
            );
        }

        // Migration 1: one-time cleanup of placeholder rows. This DELETE used to run (a full
        // table scan) on every hydrate; new rows are filtered in `persist_threads` instead.
        if conn.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))? < 1 {
            conn.execute_batch(
                "BEGIN;
                 DELETE FROM messages WHERE text = 'sendBubbleMessage';
                 PRAGMA user_version = 1;
                 COMMIT;",
            )?;
        }

        crate::productivity::init_schema(&conn)?;
        crate::business_catalog::init_schema(&conn)?;
        if path != ":memory:" {
            enforce_sqlite_file_permissions(std::path::Path::new(path))?;
        }

        Ok(Self { conn })
    }

    /// Insert a message. Returns `true` if a new row was inserted, `false` if already existed.
    pub fn upsert_message(&mut self, msg: &StoredMessage) -> Result<bool> {
        let rows = self.conn.prepare_cached(
            "INSERT OR IGNORE INTO messages (msg_id, thread_id, sender_id, sender_name, text, msg_type, ts, is_outgoing, raw_json)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
        )?.execute(params![
                msg.msg_id,
                msg.thread_id,
                msg.sender_id,
                msg.sender_name,
                msg.text,
                msg.msg_type,
                msg.ts,
                if msg.is_outgoing { 1 } else { 0 },
                msg.raw_json,
        ])?;
        if rows == 0 && !msg.raw_json.is_empty() {
            self.conn.prepare_cached(
                "UPDATE messages SET raw_json = ?1, msg_type = ?2, text = ?4,
                     ts = CASE WHEN ?5 > 0 THEN ?5 ELSE ts END
                 WHERE msg_id = ?3 AND thread_id = ?6
                 AND (raw_json IS NOT ?1 OR msg_type IS NOT ?2 OR text IS NOT ?4
                      OR (?5 > 0 AND ts IS NOT ?5))",
            )?.execute(params![msg.raw_json, msg.msg_type, msg.msg_id, msg.text, msg.ts, msg.thread_id])?;
        }
        Ok(rows > 0)
    }

    /// Delete a message from local SQLite store when user selects "Xóa chỉ ở phía tôi".
    pub fn delete_message(&mut self, thread_id: &str, msg_id: &str, ts: i64) -> Result<()> {
        if !msg_id.is_empty() {
            let _ = self
                .conn
                .execute("DELETE FROM messages WHERE msg_id = ?1", params![msg_id]);
        }
        if ts > 0 && !thread_id.is_empty() {
            let _ = self.conn.execute(
                "DELETE FROM messages WHERE thread_id = ?1 AND ts = ?2",
                params![thread_id, ts],
            );
        }
        Ok(())
    }

    /// Delete an entire conversation and all its messages from local SQLite store (#24).
    pub fn delete_thread(&mut self, thread_id: &str) -> Result<()> {
        if thread_id.is_empty() {
            return Ok(());
        }
        self.conn.execute(
            "DELETE FROM messages WHERE thread_id = ?1",
            params![thread_id],
        )?;
        self.conn.execute(
            "DELETE FROM threads WHERE thread_id = ?1",
            params![thread_id],
        )?;
        Ok(())
    }

    /// Search messages across all threads by keyword (case-insensitive substring match) (#35).
    pub fn search_messages(&self, query: &str, limit: usize) -> Result<Vec<StoredMessage>> {
        let q = query.trim();
        if q.is_empty() {
            return Ok(Vec::new());
        }
        let pattern = format!("%{}%", q.replace('%', "\\%").replace('_', "\\_"));
        let mut stmt = self.conn.prepare(
            "SELECT msg_id, thread_id, sender_id, sender_name, text, msg_type, ts, is_outgoing, raw_json
             FROM messages
             WHERE LOWER(text) LIKE LOWER(?1) ESCAPE '\\'
                OR LOWER(sender_name) LIKE LOWER(?1) ESCAPE '\\'
             ORDER BY ts DESC
             LIMIT ?2",
        )?;
        let rows = stmt.query_map(params![pattern, limit as i64], |row| {
            let is_outgoing_num: i64 = row.get(7)?;
            Ok(StoredMessage {
                msg_id: row.get(0)?,
                thread_id: row.get(1)?,
                sender_id: row.get(2).unwrap_or_default(),
                sender_name: row.get(3).unwrap_or_default(),
                text: row.get(4).unwrap_or_default(),
                msg_type: row.get(5).unwrap_or_default(),
                ts: row.get(6)?,
                is_outgoing: is_outgoing_num != 0,
                raw_json: row.get(8).unwrap_or_default(),
            })
        })?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    /// Insert or update thread metadata.
    pub fn upsert_thread(&mut self, t: &StoredThread) -> Result<()> {
        self.conn.execute(
            "INSERT INTO threads (thread_id, name, is_group, last_ts, last_read_msg_id)
             VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(thread_id) DO UPDATE SET
                 name = CASE
                     WHEN excluded.name IS NOT NULL AND excluded.name != ''
                          AND excluded.name NOT LIKE 'Người dùng %'
                          AND excluded.name NOT LIKE 'Nhóm %'
                          AND (threads.name IS NULL OR threads.name = '' OR threads.name LIKE 'Người dùng %' OR threads.name LIKE 'Nhóm %')
                     THEN excluded.name
                     ELSE COALESCE(NULLIF(threads.name, ''), excluded.name)
                 END,
                 is_group = excluded.is_group,
                 last_ts = MAX(COALESCE(last_ts, 0), excluded.last_ts),
                 last_read_msg_id = CASE
                     WHEN excluded.last_read_msg_id IS NOT NULL AND excluded.last_read_msg_id != ''
                         AND (
                             threads.last_read_msg_id IS NULL OR threads.last_read_msg_id = ''
                             OR threads.last_read_msg_id GLOB '*[^0-9]*'
                             OR excluded.last_read_msg_id GLOB '*[^0-9]*'
                             OR (length(ltrim(excluded.last_read_msg_id, '0')), ltrim(excluded.last_read_msg_id, '0'))
                                >= (length(ltrim(threads.last_read_msg_id, '0')), ltrim(threads.last_read_msg_id, '0'))
                         )
                     THEN excluded.last_read_msg_id
                     ELSE threads.last_read_msg_id
                 END",
            params![
                t.thread_id,
                t.name,
                if t.is_group { 1 } else { 0 },
                t.last_ts,
                t.last_read_msg_id,
            ],
        )?;
        Ok(())
    }

    /// Persist the read-point (last read message ID) of a thread (#119).
    /// Upserts safely even if the thread does not have a row yet.
    pub fn set_thread_read(&mut self, thread_id: &str, last_msg_id: &str) -> Result<()> {
        self.conn.execute(
            "INSERT INTO threads (thread_id, last_read_msg_id)
             VALUES (?1, ?2)
             ON CONFLICT(thread_id) DO UPDATE SET last_read_msg_id = excluded.last_read_msg_id
             WHERE excluded.last_read_msg_id != '' AND (
                 threads.last_read_msg_id IS NULL OR threads.last_read_msg_id = ''
                 OR threads.last_read_msg_id GLOB '*[^0-9]*'
                 OR excluded.last_read_msg_id GLOB '*[^0-9]*'
                 OR (length(ltrim(excluded.last_read_msg_id, '0')), ltrim(excluded.last_read_msg_id, '0'))
                    >= (length(ltrim(threads.last_read_msg_id, '0')), ltrim(threads.last_read_msg_id, '0'))
             )",
            params![thread_id, last_msg_id],
        )?;
        Ok(())
    }

    /// Id of the oldest stored server message in a thread, where a history sync resumes from.
    /// Local ids (`out_*`, `{thread}_{ts}`) are skipped: the server rejects them as cursors.
    pub fn oldest_msg_id(&self, thread_id: &str) -> Option<String> {
        self.conn
            .query_row(
                "SELECT msg_id FROM messages
                 WHERE thread_id = ?1 AND msg_id <> '' AND msg_id NOT GLOB '*[^0-9]*'
                 ORDER BY ts ASC LIMIT 1",
                params![thread_id],
                |row| row.get(0),
            )
            .ok()
    }

    /// Retrieve the newest `limit` messages for a thread, ordered by timestamp ascending.
    pub fn messages_for(&self, thread_id: &str, limit: usize) -> Result<Vec<StoredMessage>> {
        self.message_rows_for(thread_id, None, None, limit)
    }

    /// Read one chat for history backfill without hydrating the rest of the account.
    pub(crate) fn history_for_chat(&self, id: &str, limit: usize) -> Result<Thread> {
        use rusqlite::OptionalExtension;
        let mut thread = Thread { id: id.to_owned(), ..Default::default() };
        let metadata = self.conn.query_row(
            "SELECT name, COALESCE(is_group, 0), last_read_msg_id FROM threads WHERE thread_id = ?1",
            params![id],
            |row| Ok((row.get::<_, Option<String>>(0)?, row.get::<_, bool>(1)?,
                      row.get::<_, Option<String>>(2)?)),
        ).optional()?;
        if let Some((name, group, read)) = metadata {
            thread.name = name.filter(|s| !crate::chat::is_generic_thread_name(s)).unwrap_or_default();
            thread.is_group = group;
            thread.unread.last_seen_id = read.filter(|id| !id.is_empty());
        }
        thread.messages = self.timeline_page(id, None, limit)?;
        if let Some(last) = thread.messages.last() {
            thread.preview = last.text.replace('\n', " ");
            thread.time = last.time.clone();
        }
        Ok(thread)
    }

    pub(crate) fn timeline_page(
        &self,
        thread_id: &str,
        before: Option<(i64, &str)>,
        limit: usize,
    ) -> Result<Vec<ChatMessage>> {
        Ok(self.message_rows_for(thread_id, before, None, limit)?
            .into_iter().map(StoredMessage::into_chat_message).collect())
    }

    pub(crate) fn timeline_since(&self, thread_id: &str, from: i64) -> Result<Vec<ChatMessage>> {
        Ok(self.message_rows_for(thread_id, None, Some(from), isize::MAX as usize)?
            .into_iter().map(StoredMessage::into_chat_message).collect())
    }

    pub(crate) fn search_released_timeline(
        &self,
        earliest: &std::collections::HashMap<String, i64>,
        mut matches: impl FnMut(&str) -> bool,
    ) -> Result<Vec<(String, String, String, i64)>> {
        let Some(minimum) = earliest.values().min() else { return Ok(Vec::new()); };
        let mut stmt = self.conn.prepare(
            "SELECT thread_id, msg_id, text, ts FROM messages
             WHERE ts >= ?1 ORDER BY ts DESC, msg_id DESC",
        )?;
        let mut rows = stmt.query(params![minimum])?;
        let mut hits = Vec::new();
        while let Some(row) = rows.next()? {
            let ts: i64 = row.get(3)?;
            let thread_id: String = row.get(0)?;
            if earliest.get(&thread_id).is_none_or(|&from| ts < from) {
                continue;
            }
            let text: String = row.get(2)?;
            if matches(&text) {
                hits.push((thread_id, row.get(1)?, text, ts));
                if hits.len() == 25 {
                    break;
                }
            }
        }
        Ok(hits)
    }

    fn message_rows_for(
        &self,
        thread_id: &str,
        before: Option<(i64, &str)>,
        from: Option<i64>,
        limit: usize,
    ) -> Result<Vec<StoredMessage>> {
        let boundary = match (before, from) {
            (Some(_), _) => " AND (ts, msg_id) < (?3, ?4)",
            (None, Some(_)) => " AND ts >= ?3",
            (None, None) => "",
        };
        let sql = format!(
            "SELECT msg_id, thread_id, sender_id, sender_name, text, msg_type, ts, is_outgoing, raw_json
             FROM messages WHERE thread_id = ?1{boundary}
             ORDER BY ts DESC, msg_id DESC LIMIT ?2",
        );
        let mut stmt = self.conn.prepare(&sql)?;

        let read_row = StoredMessage::read_row;
        let mut list = match (before, from) {
            (Some((ts, id)), _) => stmt.query_map(params![thread_id, limit as i64, ts, id], read_row)?
                .collect::<rusqlite::Result<Vec<_>>>()?,
            (None, Some(ts)) => stmt.query_map(params![thread_id, limit as i64, ts], read_row)?
                .collect::<rusqlite::Result<Vec<_>>>()?,
            (None, None) => stmt.query_map(params![thread_id, limit as i64], read_row)?
                .collect::<rusqlite::Result<Vec<_>>>()?,
        };
        list.reverse();
        Ok(list)
    }

    /// Retrieve all persisted thread metadata ordered by `last_ts` descending.
    pub fn all_threads(&self) -> Result<Vec<StoredThread>> {
        let has_read_col = self
            .conn
            .prepare("PRAGMA table_info(threads)")
            .ok()
            .and_then(|mut s| {
                s.query_map([], |r| r.get::<_, String>(1))
                    .ok()
                    .map(|rows| rows.flatten().any(|c| c == "last_read_msg_id"))
            })
            .unwrap_or(false);

        let sql = if has_read_col {
            "SELECT thread_id, name, is_group, last_ts, last_read_msg_id
             FROM threads
             ORDER BY last_ts DESC"
        } else {
            "SELECT thread_id, name, is_group, last_ts, ''
             FROM threads
             ORDER BY last_ts DESC"
        };

        let mut stmt = self.conn.prepare(sql)?;
        let rows = stmt.query_map([], |row| {
            let is_group_num: i64 = row.get(2).unwrap_or(0);
            Ok(StoredThread {
                thread_id: row.get(0)?,
                name: row.get(1).unwrap_or_default(),
                is_group: is_group_num != 0,
                last_ts: row.get(3).unwrap_or(0),
                last_read_msg_id: row.get(4).unwrap_or_default(),
            })
        })?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    /// Hydrate `threads` with persisted threads and message history from SQLite.
    /// Returns the total number of messages loaded into `threads`.
    pub fn hydrate_threads(
        &self,
        threads: &mut Vec<Thread>,
        limit_per_thread: usize,
    ) -> Result<usize> {
        crate::chat::deduplicate_threads(threads, None);

        let stored_threads = self.all_threads().unwrap_or_default();
        for st in stored_threads {
            if st.thread_id.is_empty() || st.thread_id == "0" {
                continue;
            }
            if let Some(existing) = threads.iter_mut().find(|t| t.id == st.thread_id) {
                if !st.name.is_empty() && !crate::chat::is_generic_thread_name(&st.name) {
                    existing.name = st.name;
                }
                existing.is_group = existing.is_group || st.is_group;
                // Restore persisted read-point (#119) so read messages are not recounted as unread.
                if !st.last_read_msg_id.is_empty() {
                    existing.unread.last_seen_id = Some(st.last_read_msg_id.clone());
                }
            } else if !st.is_group
                && st.name.contains("Cloud của tôi")
                && threads
                    .iter()
                    .any(|t| !t.is_group && t.name.contains("Cloud của tôi"))
            {
                // Migrate stale session-scoped `send2me_id` ("Cloud của tôi") in SQLite to the active session's `id`.
                // Normal contacts/groups must NEVER be merged by display name alone (#63).
                if let Some(live_id) = threads
                    .iter()
                    .find(|t| !t.is_group && t.name.contains("Cloud của tôi"))
                    .map(|t| t.id.clone())
                {
                    let _ = self.conn.execute(
                        "UPDATE messages SET thread_id = ?1 WHERE thread_id = ?2",
                        params![live_id, st.thread_id],
                    );
                    let _ = self.conn.execute(
                        "DELETE FROM threads WHERE thread_id = ?1",
                        params![st.thread_id],
                    );
                }
            } else {
                let mut unread = crate::unread::UnreadState::default();
                if !st.last_read_msg_id.is_empty() {
                    unread.last_seen_id = Some(st.last_read_msg_id.clone());
                }
                threads.push(Thread {
                    presentation: Default::default(),
                    unread,
                    id: st.thread_id.clone(),
                    name: if st.name.is_empty() {
                        format!("Người dùng {}", st.thread_id)
                    } else {
                        st.name
                    },
                    preview: String::new(),
                    time: String::new(),
                    avatar: None,
                    is_group: st.is_group,
                    messages: Vec::new(),
                });
            }
        }

        // Primary-key lookups for the messages actually in memory. This used to load every
        // (msg_id, thread_id) row in the database into a HashMap on each call. One transaction
        // around them: in autocommit every SELECT takes and drops the file lock, ~50 µs on
        // Windows, which made 62k lookups cost 3 s.
        let tx = self.conn.unchecked_transaction()?;
        let mut owner_of = self
            .conn
            .prepare("SELECT thread_id FROM messages WHERE msg_id = ?1")?;

        let mut loaded_count = 0;
        for t in threads.iter_mut() {
            let before = t.messages.len();
            let tid = t.id.clone();
            t.messages.retain(|m| {
                owner_of
                    .query_row(params![m.id], |r| r.get::<_, String>(0))
                    .map_or(true, |owner| owner == tid)
            });
            if t.messages.len() != before && t.messages.is_empty() {
                t.preview.clear();
                t.time.clear();
                let _ = self.conn.execute(
                    "UPDATE threads SET last_ts = 0 WHERE thread_id = ?1",
                    params![t.id],
                );
            }
            let saved_msgs = self.messages_for(&t.id, limit_per_thread)?;
            let has_provisional = t.messages.iter().any(|m| m.id.starts_with("out_"));
            for sm in saved_msgs {
                let mut cm = sm.into_chat_message();
                // The startup cache can still contain a provisional send after SQLite
                // committed its echo. Repeated text and nearby clocks are not identities.
                if let Some(client) = has_provisional.then(|| crate::chat::confirmed_client_id(&cm)).flatten() {
                    t.messages.retain(|m| {
                        let superseded = m.is_outgoing && m.id.strip_prefix("out_") == Some(client.as_str())
                            && m.client_message_id == client;
                        if superseded {
                            cm.restore_missing_text(m);
                        }
                        !superseded
                    });
                }
                if let Some(existing) = t.messages.iter_mut().find(|m| !cm.id.is_empty() && m.id == cm.id) {
                    existing.restore_missing_text(&cm);
                    crate::chat::poll::restore_confirmation(existing, &cm);
                    if cm.is_outgoing && existing.is_outgoing && cm.ts > 0 && existing.ts != cm.ts {
                        existing.ts = cm.ts;
                        existing.time = cm.time.clone();
                    }
                    if existing.sticker_id.is_none() && cm.sticker_id.is_some() {
                        existing.sticker_id = cm.sticker_id;
                        existing.sticker_cate_id = cm.sticker_cate_id;
                        existing.sticker_type = cm.sticker_type;
                    }
                    if existing.reply_to_text.is_none() && cm.reply_to_text.is_some() {
                        existing.reply_to_id = cm.reply_to_id;
                        existing.reply_to_sender = cm.reply_to_sender;
                        existing.reply_to_text = cm.reply_to_text;
                    }
                    if existing.link_url.is_none() && cm.link_url.is_some() {
                        existing.link_url = cm.link_url;
                        existing.link_title = cm.link_title;
                        existing.link_desc = cm.link_desc;
                        existing.link_thumb = cm.link_thumb;
                        existing.link_src = cm.link_src;
                        if !cm.text.is_empty() {
                            existing.text = cm.text;
                        }
                    }
                    if existing.reactions.is_empty() && !cm.reactions.is_empty() {
                        existing.reactions = cm.reactions;
                    }
                    if existing.reaction_summaries.is_empty() && !cm.reaction_summaries.is_empty() {
                        crate::reactions::trace_count_change(
                            "store:load_from_db",
                            &existing.id,
                            0,
                            crate::reactions::total_count(&cm.reaction_summaries),
                        );
                        existing.reaction_summaries = cm.reaction_summaries;
                    }
                    existing.is_pinned = existing.is_pinned || cm.is_pinned;
                    existing.is_starred = existing.is_starred || cm.is_starred;
                } else {
                    t.messages.push(cm);
                    loaded_count += 1;
                }
            }
            if !t.messages.is_empty() {
                t.messages.sort_by_key(|m| m.ts);
                if let Some(newest) = t.messages.last() {
                    if !newest.text.is_empty() {
                        t.preview = newest.text.replace('\n', " ");
                        t.time = newest.time.clone();
                    }
                }
            }
        }
        drop(owner_of);
        tx.commit()?;
        crate::chat::deduplicate_threads(threads, None);
        Ok(loaded_count)
    }
}

fn enforce_sqlite_file_permissions(path: &std::path::Path) -> Result<()> {
    crate::data_dir::ensure_private_file(path)?;
    for suffix in ["-wal", "-shm"] {
        let sidecar = std::path::PathBuf::from(format!("{}{suffix}", path.display()));
        if sidecar.exists() {
            crate::data_dir::ensure_private_file(&sidecar)?;
        }
    }
    Ok(())
}

impl StoredMessage {
    fn read_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<Self> {
        Ok(Self {
            msg_id: row.get(0)?,
            thread_id: row.get(1)?,
            sender_id: row.get(2).unwrap_or_default(),
            sender_name: row.get(3).unwrap_or_default(),
            text: row.get(4).unwrap_or_default(),
            msg_type: row.get(5).unwrap_or_default(),
            ts: row.get(6)?,
            is_outgoing: row.get::<_, i64>(7)? != 0,
            raw_json: row.get(8).unwrap_or_default(),
        })
    }

    fn into_chat_message(self) -> ChatMessage {
        let sm = self;
        let raw = serde_json::from_str::<serde_json::Value>(&sm.raw_json).ok();
        if let Some(serde_json::Value::Object(mut replay)) =
            raw.as_ref().and_then(|raw| raw.get("zalite_replay")).cloned()
        {
            replay.extend([
                ("id".into(), serde_json::json!(sm.msg_id)),
                ("sender".into(), serde_json::json!(if sm.sender_name.is_empty() { &sm.sender_id } else { &sm.sender_name })),
                ("text".into(), serde_json::json!(sm.text)),
                ("time".into(), serde_json::json!(crate::clock::message_time(sm.ts))),
                ("ts".into(), serde_json::json!(sm.ts)),
                ("is_outgoing".into(), serde_json::json!(sm.is_outgoing)),
            ]);
            if let Ok(message) = serde_json::from_value(serde_json::Value::Object(replay)) {
                return message;
            }
        }
        let time = if sm.ts > 0 {
            crate::clock::message_time(sm.ts)
        } else {
            crate::ui::clock()
        };
        let mut sticker_id = None;
        let mut sticker_cate_id = None;
        let mut sticker_type = None;
        let mut reply_to_id = None;
        let mut reply_to_sender = None;
        let mut reply_to_text = None;
        let mut reactions = Vec::new();
        let mut reaction_summaries = Vec::new();
        let mut is_pinned = false;
        let mut is_starred = false;
        let mut link_url = None;
        let mut link_title = None;
        let mut link_desc = None;
        let mut link_thumb = None;
        let mut link_src = None;
        if let Some(val) = raw {
            sticker_id = val
                .get("stickerId")
                .or_else(|| val.get("id"))
                .and_then(|v| v.as_u64());
            sticker_cate_id = val
                .get("cateId")
                .or_else(|| val.get("catId"))
                .and_then(|v| v.as_u64());
            sticker_type = val.get("type").and_then(|v| v.as_u64()).map(|n| n as u32);
            reply_to_id = val
                .get("reply_to_id")
                .and_then(|v| v.as_str())
                .map(str::to_string);
            reply_to_sender = val
                .get("reply_to_sender")
                .and_then(|v| v.as_str())
                .map(str::to_string);
            reply_to_text = val
                .get("reply_to_text")
                .and_then(|v| v.as_str())
                .map(str::to_string);
            if let Some(arr) = val.get("reactions").and_then(|v| v.as_array()) {
                reactions = arr
                    .iter()
                    .filter_map(|v| v.as_str().map(str::to_string))
                    .collect();
            }
            if let Some(sums) = val.get("reaction_summaries") {
                if let Ok(parsed_sums) = serde_json::from_value::<
                    Vec<crate::reactions::ReactionSummary>,
                >(sums.clone())
                {
                    reaction_summaries = parsed_sums;
                }
            }
            if reaction_summaries.is_empty() && !reactions.is_empty() {
                reaction_summaries = reactions
                    .iter()
                    .map(|e| crate::reactions::ReactionSummary {
                        emoji: e.clone(),
                        count: 1,
                        ..Default::default()
                    })
                    .collect();
            }
            is_pinned = val
                .get("is_pinned")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            is_starred = val
                .get("is_starred")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            link_url = val
                .get("link_url")
                .and_then(|v| v.as_str())
                .map(str::to_string);
            link_title = val
                .get("link_title")
                .and_then(|v| v.as_str())
                .map(str::to_string);
            link_desc = val
                .get("link_desc")
                .and_then(|v| v.as_str())
                .map(str::to_string);
            link_thumb = val
                .get("link_thumb")
                .and_then(|v| v.as_str())
                .map(str::to_string);
            link_src = val
                .get("link_src")
                .and_then(|v| v.as_str())
                .map(str::to_string);
        }
        ChatMessage {
            id: sm.msg_id,
            sender: if !sm.sender_name.is_empty() {
                sm.sender_name
            } else {
                sm.sender_id
            },
            text: sm.text,
            time,
            is_outgoing: sm.is_outgoing,
            ts: sm.ts,
            sticker_id,
            sticker_cate_id,
            sticker_type,
            reply_to_id,
            reply_to_sender,
            reply_to_text,
            reactions,
            reaction_summaries,
            is_pinned,
            is_starred,
            link_url,
            link_title,
            link_desc,
            link_thumb,
            link_src,

            ..Default::default()
        }
    }
}

impl From<&ChatMessage> for StoredMessage {
    fn from(m: &ChatMessage) -> Self {
        let mut meta = serde_json::Map::new();
        let msg_type = if let Some(sid) = m.sticker_id {
            let cid = m.sticker_cate_id.unwrap_or(0);
            let st = m.sticker_type.unwrap_or(7);
            meta.insert("stickerId".into(), serde_json::json!(sid));
            meta.insert("cateId".into(), serde_json::json!(cid));
            meta.insert("type".into(), serde_json::json!(st));
            "chat.sticker".to_string()
        } else {
            "chat.text".to_string()
        };
        if let Some(ref rid) = m.reply_to_id {
            meta.insert("reply_to_id".into(), serde_json::json!(rid));
        }
        if let Some(ref rsender) = m.reply_to_sender {
            meta.insert("reply_to_sender".into(), serde_json::json!(rsender));
        }
        if let Some(ref rtext) = m.reply_to_text {
            meta.insert("reply_to_text".into(), serde_json::json!(rtext));
        }
        if !m.reactions.is_empty() {
            meta.insert("reactions".into(), serde_json::json!(m.reactions));
        }
        if !m.reaction_summaries.is_empty() {
            meta.insert(
                "reaction_summaries".into(),
                serde_json::json!(m.reaction_summaries),
            );
        }
        if m.is_pinned {
            meta.insert("is_pinned".into(), serde_json::json!(true));
        }
        if m.is_starred {
            meta.insert("is_starred".into(), serde_json::json!(true));
        }
        if let Some(lurl) = &m.link_url {
            meta.insert("link_url".into(), serde_json::json!(lurl));
        }
        if let Some(ltitle) = &m.link_title {
            meta.insert("link_title".into(), serde_json::json!(ltitle));
        }
        if let Some(ldesc) = &m.link_desc {
            meta.insert("link_desc".into(), serde_json::json!(ldesc));
        }
        if let Some(lthumb) = &m.link_thumb {
            meta.insert("link_thumb".into(), serde_json::json!(lthumb));
        }
        if let Some(lsrc) = &m.link_src {
            meta.insert("link_src".into(), serde_json::json!(lsrc));
        }
        // Keep replay-only fields alongside legacy metadata so paging round-trips
        // message identity, typed cards and reaction state without a schema migration.
        if let Ok(serde_json::Value::Object(mut replay)) = serde_json::to_value(m) {
            for key in ["id", "sender", "text", "time", "ts", "is_outgoing"] {
                replay.remove(key);
            }
            meta.insert("zalite_replay".into(), serde_json::Value::Object(replay));
        }
        let raw_json = if meta.is_empty() {
            String::new()
        } else {
            serde_json::Value::Object(meta).to_string()
        };
        Self {
            msg_id: if !m.id.is_empty() {
                m.id.clone()
            } else {
                format!("msg_{}", m.ts)
            },
            thread_id: String::new(),
            sender_id: if m.is_outgoing {
                "0".into()
            } else {
                m.sender.clone()
            },
            sender_name: m.sender.clone(),
            text: m.text.clone(),
            msg_type,
            ts: m.ts,
            is_outgoing: m.is_outgoing,
            raw_json,
        }
    }
}

/// Persist threads and their messages to SQLite store, returning the count of newly inserted messages.
pub fn persist_threads(store: &mut MessageStore, threads: &[Thread]) -> Result<usize> {
    // One transaction for the whole snapshot: in autocommit every row was its own fsync.
    store.conn.execute_batch("BEGIN")?;
    let res = persist_threads_inner(store, threads);
    store
        .conn
        .execute_batch(if res.is_ok() { "COMMIT" } else { "ROLLBACK" })?;
    res
}

fn persist_threads_inner(store: &mut MessageStore, threads: &[Thread]) -> Result<usize> {
    let mut new_count = 0;
    for t in threads {
        let last_ts = t.messages.iter().map(|m| m.ts).max().unwrap_or(0);
        let st = StoredThread {
            thread_id: t.id.clone(),
            name: t.name.clone(),
            is_group: t.is_group,
            last_ts,
            last_read_msg_id: t.unread.last_seen_id.clone().unwrap_or_default(),
        };
        store.upsert_thread(&st)?;

        for m in t.messages.iter().filter(|m| m.text != "sendBubbleMessage") {
            // History sync can write a stale notice directly, bypassing the UI merge.
            let mut repaired_poll = None;
            if t.is_group && !matches!(m.id.trim(), "" | "0")
                && crate::chat::poll::parse_poll_from_message(m).is_some()
            {
                use rusqlite::OptionalExtension;
                let prior = store.conn.prepare_cached(
                    "SELECT msg_id, thread_id, sender_id, sender_name, text, msg_type, ts, is_outgoing, raw_json
                     FROM messages WHERE msg_id = ?1 AND thread_id = ?2",
                )?.query_row(params![m.id, t.id], StoredMessage::read_row).optional()?;
                if let Some(saved) = prior {
                    let mut updated = m.clone();
                    if crate::chat::poll::restore_confirmation(&mut updated, &saved.into_chat_message()) {
                        repaired_poll = Some(updated);
                    }
                }
            }
            let mut sm = StoredMessage::from(repaired_poll.as_ref().unwrap_or(m));
            sm.thread_id = t.id.clone();
            // A late ID-only echo must not erase the only copy on disk. Check
            // the indexed server key and, for confirmed sends, its exact local key.
            if m.text.trim().is_empty() && !matches!(m.id.trim(), "" | "0") && m.plain_text_record() {
                use rusqlite::OptionalExtension;
                let mut lookup = store.conn.prepare_cached(
                    "SELECT msg_id, thread_id, sender_id, sender_name, text, msg_type, ts, is_outgoing, raw_json
                     FROM messages WHERE msg_id = ?1 AND thread_id = ?2 AND text <> ''",
                )?;
                let local = crate::chat::confirmed_client_id(m).map(|id| format!("out_{id}"));
                for key in std::iter::once(&m.id).chain(local.as_ref()) {
                    if let Some(saved) = lookup.query_row(params![key, t.id], StoredMessage::read_row).optional()? {
                        let mut repaired = m.clone();
                        if repaired.restore_missing_text(&saved.into_chat_message()) {
                            sm.text = repaired.text;
                            break;
                        }
                    }
                }
            }
            if sm.msg_id.is_empty() {
                sm.msg_id = format!("{}_{}", t.id, sm.ts);
            }
            if store.upsert_message(&sm)? {
                new_count += 1;
            }
            // A local ACK and its server echo use different primary keys. Remove
            // only our exact provisional row after the definitive row is present.
            if let Some(client) = crate::chat::confirmed_client_id(m) {
                store.conn.prepare_cached(
                    "DELETE FROM messages
                     WHERE msg_id = ?1 AND thread_id = ?2 AND is_outgoing = 1
                       AND CASE WHEN json_valid(raw_json)
                           THEN json_extract(raw_json, '$.zalite_replay.client_message_id') END = ?3
                       AND EXISTS (SELECT 1 FROM messages WHERE msg_id = ?4
                                   AND thread_id = ?2 AND is_outgoing = 1)",
                )?.execute(params![format!("out_{client}"), t.id, client, m.id])?;
            }
        }
    }
    Ok(new_count)
}

/// Convenience helper: open `zalo_history.db` (or `path`) and hydrate `threads` with saved history.
pub fn load_history_into_threads(path: &str, threads: &mut Vec<Thread>, limit_per_thread: usize) {
    if let Ok(store) = MessageStore::open(path) {
        let _ = store.hydrate_threads(threads, limit_per_thread);
    }
}

/// Summary returned after migrating/importing history from an external file or directory (#9).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImportReport {
    pub threads_imported: usize,
    pub messages_imported: usize,
    pub sources_read: Vec<String>,
}

/// Import / migrate message history from an existing SQLite database (`.db`/`.sqlite`),
/// a JSON backup (`threads_cache.json` or export JSON), or a directory containing them (#9).
pub fn import_history_from_path(src: &std::path::Path, dst_db_path: &str) -> Result<ImportReport> {
    if !src.exists() {
        anyhow::bail!("Đường dẫn nguồn không tồn tại: {}", src.display());
    }
    let mut dst = MessageStore::open(dst_db_path)?;
    let mut report = ImportReport::default();

    let mut files_to_import = Vec::new();
    if src.is_dir() {
        for candidate in [
            "zalo_history.db",
            "ctdozlite_history.db",
            "threads_cache.json",
            "export.json",
        ] {
            let p = src.join(candidate);
            if p.is_file() {
                files_to_import.push(p);
            }
        }
        if let Ok(entries) = std::fs::read_dir(src) {
            for entry in entries.flatten() {
                let p = entry.path();
                if p.is_file() && !files_to_import.contains(&p) {
                    if let Some(ext) = p.extension().and_then(|e| e.to_str()) {
                        if matches!(
                            ext.to_ascii_lowercase().as_str(),
                            "db" | "sqlite" | "sqlite3" | "json"
                        ) {
                            files_to_import.push(p);
                        }
                    }
                }
            }
        }
    } else {
        files_to_import.push(src.to_path_buf());
    }

    if files_to_import.is_empty() {
        anyhow::bail!(
            "Không tìm thấy tệp dữ liệu lịch sử (.db, .sqlite, .json) trong {}",
            src.display()
        );
    }

    for file_path in files_to_import {
        if let Ok(canon_src) = std::fs::canonicalize(&file_path) {
            if let Ok(canon_dst) = std::fs::canonicalize(dst_db_path) {
                if canon_src == canon_dst {
                    continue;
                }
            }
        }
        let bytes = std::fs::read(&file_path)?;
        if bytes.starts_with(b"SQLite format 3") {
            let src_store = MessageStore::open(file_path.to_string_lossy().as_ref())?;
            let src_threads = src_store.all_threads().unwrap_or_default();
            dst.conn.execute_batch("BEGIN")?;
            let step = (|| -> Result<(usize, usize)> {
                let mut t_cnt = 0;
                let mut m_cnt = 0;
                for st in &src_threads {
                    dst.upsert_thread(st)?;
                    t_cnt += 1;
                }
                let mut stmt = src_store.conn.prepare(
                    "SELECT msg_id, thread_id, sender_id, sender_name, text, msg_type, ts, is_outgoing, raw_json
                     FROM messages ORDER BY ts ASC",
                )?;
                let rows = stmt.query_map([], |row| {
                    let is_out: i64 = row.get(7).unwrap_or(0);
                    Ok(StoredMessage {
                        msg_id: row.get(0)?,
                        thread_id: row.get(1)?,
                        sender_id: row.get(2).unwrap_or_default(),
                        sender_name: row.get(3).unwrap_or_default(),
                        text: row.get(4).unwrap_or_default(),
                        msg_type: row.get(5).unwrap_or_default(),
                        ts: row.get(6).unwrap_or(0),
                        is_outgoing: is_out != 0,
                        raw_json: row.get(8).unwrap_or_default(),
                    })
                })?;
                for r in rows {
                    let sm = r?;
                    if dst.upsert_message(&sm)? {
                        m_cnt += 1;
                    }
                }
                Ok((t_cnt, m_cnt))
            })();
            match step {
                Ok((tc, mc)) => {
                    dst.conn.execute_batch("COMMIT")?;
                    report.threads_imported += tc;
                    report.messages_imported += mc;
                    report.sources_read.push(
                        file_path
                            .file_name()
                            .unwrap_or_default()
                            .to_string_lossy()
                            .into(),
                    );
                }
                Err(e) => {
                    let _ = dst.conn.execute_batch("ROLLBACK");
                    return Err(e);
                }
            }
        } else if let Ok(text) = std::str::from_utf8(&bytes) {
            if let Ok(threads) = serde_json::from_str::<Vec<Thread>>(text) {
                let added = persist_threads(&mut dst, &threads)?;
                report.threads_imported += threads.len();
                report.messages_imported += added;
                report.sources_read.push(
                    file_path
                        .file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .into(),
                );
            } else if let Ok(val) = serde_json::from_str::<serde_json::Value>(text) {
                if let Some(arr) = val.get("threads").and_then(|v| v.as_array()) {
                    let threads: Vec<Thread> = arr
                        .iter()
                        .filter_map(|item| serde_json::from_value(item.clone()).ok())
                        .collect();
                    if !threads.is_empty() {
                        let added = persist_threads(&mut dst, &threads)?;
                        report.threads_imported += threads.len();
                        report.messages_imported += added;
                        report.sources_read.push(
                            file_path
                                .file_name()
                                .unwrap_or_default()
                                .to_string_lossy()
                                .into(),
                        );
                    }
                }
            }
        } else if bytes.len() >= 4096 {
            if let Some(decrypted_bytes) = try_decrypt_zalo_pc_database(&bytes) {
                let tmp_dir = crate::data_dir::PrivateTempDir::new("ctdozlite-import")?;
                let tmp_path = tmp_dir.path().join("decrypted.db");
                if crate::data_dir::write_private_file(&tmp_path, &decrypted_bytes).is_ok() {
                    if let Ok(src_conn) = Connection::open(&tmp_path) {
                        let _ = import_official_zalo_pc_db(
                            &src_conn,
                            &mut dst,
                            &file_path,
                            &mut report,
                        );
                    }
                    let _ = std::fs::remove_file(&tmp_path);
                }
            }
        }
    }

    if src.is_dir() {
        let _ = scan_and_import_zalo_data_dir(src, &mut dst, &mut report);
    }

    Ok(report)
}

/// Scan a directory for Zalo PC's `Core/Message` database folder and `Index.db`, decrypting and importing them.
fn scan_and_import_zalo_data_dir(
    root: &std::path::Path,
    dst: &mut MessageStore,
    report: &mut ImportReport,
) -> Result<()> {
    let temp_dir = crate::data_dir::PrivateTempDir::new("ctdozlite-zalo-import")?;
    // 1. Recover the 32-char XOR key from Local Storage LevelDB if present
    let mut cipher_key = recover_zalo_localstorage_key(root);
    if cipher_key.is_empty() {
        cipher_key = "de039414865b856ea650d3305b1f387f".to_string();
    }

    // 2. Discover user folders under Database/_production
    let mut message_dirs = Vec::new();
    let mut index_files = Vec::new();

    let search_roots = vec![root.to_path_buf()];

    for s_root in search_roots {
        let prod = s_root.join("Database").join("_production");
        if let Ok(entries) = std::fs::read_dir(&prod) {
            for entry in entries.flatten() {
                let p = entry.path();
                if p.is_dir() {
                    let msg_dir = p.join("Core").join("Message");
                    if msg_dir.is_dir() {
                        message_dirs.push(msg_dir);
                    }
                    let idx_file = p.join("Core").join("Index.db");
                    if idx_file.is_file() {
                        index_files.push(idx_file);
                    }
                }
            }
        }
    }

    // 3. Build contact/group name dictionary from Index.db
    let mut id_to_name: std::collections::HashMap<String, (String, bool)> =
        std::collections::HashMap::new();
    for idx_path in index_files {
        if let Ok(bytes) = std::fs::read(&idx_path) {
            if let Some(dec) = decrypt_sqlcipher_bytes(&bytes, cipher_key.as_bytes()) {
                let tmp_p = temp_dir.path().join("index.db");
                if crate::data_dir::write_private_file(&tmp_p, &dec).is_ok() {
                    if let Ok(conn) = Connection::open(&tmp_p) {
                        let _ = query_names_from_index_db(&conn, &mut id_to_name);
                    }
                    let _ = std::fs::remove_file(&tmp_p);
                }
            }
        }
    }

    // 4. Import all message databases in Core/Message
    for msg_dir in message_dirs {
        if let Ok(entries) = std::fs::read_dir(msg_dir) {
            for entry in entries.flatten() {
                let p = entry.path();
                if p.extension().and_then(|e| e.to_str()) == Some("db") {
                    let stem = p
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .unwrap_or_default()
                        .to_string();
                    if let Ok(bytes) = std::fs::read(&p) {
                        if let Some(dec) = decrypt_sqlcipher_bytes(&bytes, cipher_key.as_bytes()) {
                            let tmp_p = temp_dir.path().join(format!("message_{stem}.db"));
                            if crate::data_dir::write_private_file(&tmp_p, &dec).is_ok() {
                                if let Ok(conn) = Connection::open(&tmp_p) {
                                    let thread_id = stem.clone();
                                    let (t_name, is_group) =
                                        id_to_name.get(&thread_id).cloned().unwrap_or_else(|| {
                                            (
                                                format!("Người dùng {thread_id}"),
                                                thread_id.starts_with('g'),
                                            )
                                        });
                                    let _ = import_message_table(
                                        &conn,
                                        dst,
                                        &thread_id,
                                        &t_name,
                                        is_group,
                                        &cipher_key,
                                        report,
                                    );
                                }
                                let _ = std::fs::remove_file(&tmp_p);
                            }
                        }
                    }
                }
            }
        }
    }

    Ok(())
}

/// Attempt to query contact & group display names from a decrypted `Index.db`.
fn query_names_from_index_db(
    conn: &Connection,
    out: &mut std::collections::HashMap<String, (String, bool)>,
) -> Result<()> {
    if let Ok(mut stmt) = conn.prepare("SELECT userId, displayName, zaloName FROM friends_info") {
        let rows = stmt.query_map([], |r| {
            let uid: String = r.get(0)?;
            let dname: String = r.get(1).unwrap_or_default();
            let zname: String = r.get(2).unwrap_or_default();
            let name = if !zname.is_empty() { zname } else { dname };
            Ok((uid, name))
        })?;
        for r in rows.flatten() {
            if !r.0.is_empty() && !r.1.is_empty() {
                out.insert(r.0, (r.1, false));
            }
        }
    }
    if let Ok(mut stmt) = conn.prepare("SELECT userId, displayName, zaloName FROM friend") {
        let rows = stmt.query_map([], |r| {
            let uid: String = r.get(0)?;
            let dname: String = r.get(1).unwrap_or_default();
            let zname: String = r.get(2).unwrap_or_default();
            let name = if !zname.is_empty() { zname } else { dname };
            Ok((uid, name))
        })?;
        for r in rows.flatten() {
            if !r.0.is_empty() && !r.1.is_empty() {
                out.insert(r.0, (r.1, false));
            }
        }
    }
    if let Ok(mut stmt) = conn.prepare("SELECT userId, displayName FROM [group]") {
        let rows = stmt.query_map([], |r| {
            let uid: String = r.get(0)?;
            let dname: String = r.get(1).unwrap_or_default();
            Ok((uid, dname))
        })?;
        for r in rows.flatten() {
            if !r.0.is_empty() && !r.1.is_empty() {
                let mut gid = r.0.clone();
                out.insert(gid.clone(), (r.1.clone(), true));
                if !gid.starts_with('g') {
                    gid.insert(0, 'g');
                    out.insert(gid, (r.1, true));
                }
            }
        }
    }
    Ok(())
}

/// Import a decrypted official Zalo PC `message` table into `dst`.
fn import_message_table(
    src_conn: &Connection,
    dst: &mut MessageStore,
    thread_id: &str,
    thread_name: &str,
    is_group: bool,
    cipher_key: &str,
    report: &mut ImportReport,
) -> Result<()> {
    let mut stmt = match src_conn.prepare(
        "SELECT msgId, cliMsgId, fromUid, toUid, dName, msgType, sendDttm, message, quote
         FROM message ORDER BY CAST(sendDttm AS INTEGER) ASC",
    ) {
        Ok(s) => s,
        Err(_) => return Ok(()),
    };

    let mut msgs = Vec::new();
    let rows = stmt.query_map([], |row| {
        Ok((
            row.get::<_, String>(0).unwrap_or_default(),
            row.get::<_, String>(1).unwrap_or_default(),
            row.get::<_, String>(2).unwrap_or_default(),
            row.get::<_, String>(3).unwrap_or_default(),
            row.get::<_, String>(4).unwrap_or_default(),
            row.get::<_, i64>(5).unwrap_or(1),
            row.get::<_, String>(6).unwrap_or_default(),
            row.get::<_, String>(7).unwrap_or_default(),
            row.get::<_, Option<String>>(8).unwrap_or_default(),
        ))
    })?;

    for r in rows.flatten() {
        let (msg_id, cli_msg_id, from_uid, _to_uid, dname, mtype, send_dttm, raw_msg, quote_str) =
            r;
        let ts: i64 = send_dttm.parse().unwrap_or(0);
        let is_outgoing = from_uid == "0" || from_uid.is_empty();
        let (text, mut meta) = decode_zalo_cipher_payload_with_meta(&raw_msg, cipher_key, mtype);
        if let Some(q) = quote_str {
            if !q.is_empty() {
                meta.insert("quote".into(), serde_json::Value::String(q));
            }
        }
        let msg_type_str = match mtype {
            1 => "chat.text",
            2 => "chat.photo",
            4 => "chat.sticker",
            6 => "chat.link",
            18 => "chat.video",
            19 => "chat.file",
            _ => "chat.text",
        };
        msgs.push(StoredMessage {
            msg_id: if !msg_id.is_empty() {
                msg_id
            } else {
                cli_msg_id
            },
            thread_id: thread_id.to_string(),
            sender_id: from_uid,
            sender_name: if !dname.is_empty() {
                dname
            } else {
                if is_outgoing {
                    "Tôi".into()
                } else {
                    thread_name.into()
                }
            },
            text,
            msg_type: msg_type_str.to_string(),
            ts,
            is_outgoing,
            raw_json: if meta.is_empty() {
                String::new()
            } else {
                serde_json::Value::Object(meta).to_string()
            },
        });
    }

    if msgs.is_empty() {
        return Ok(());
    }

    let last_ts = msgs.iter().map(|m| m.ts).max().unwrap_or(0);
    dst.upsert_thread(&StoredThread {
        thread_id: thread_id.to_string(),
        name: thread_name.to_string(),
        is_group,
        last_ts,
        last_read_msg_id: String::new(),
    })?;

    dst.conn.execute_batch("BEGIN")?;
    let mut added = 0;
    for m in &msgs {
        if dst.upsert_message(m)? {
            added += 1;
        }
    }
    dst.conn.execute_batch("COMMIT")?;

    report.threads_imported += 1;
    report.messages_imported += added;
    report
        .sources_read
        .push(format!("ZaloPC: {thread_name} ({thread_id})"));
    Ok(())
}

/// Recover the 32-character XOR key from LevelDB in `Partitions/zalo/Local Storage/leveldb`.
pub fn recover_zalo_localstorage_key(base_dir: &std::path::Path) -> String {
    let cand_dirs = vec![base_dir
        .join("Partitions")
        .join("zalo")
        .join("Local Storage")
        .join("leveldb")];

    let mut key = vec![None; 32];
    let u_pat = "z_ecrp_"
        .encode_utf16()
        .flat_map(|u| u.to_le_bytes())
        .collect::<Vec<u8>>();

    for ldb_dir in cand_dirs {
        let Ok(entries) = std::fs::read_dir(ldb_dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let p = entry.path();
            let ext = p.extension().and_then(|e| e.to_str()).unwrap_or_default();
            if ext != "ldb" && ext != "log" {
                continue;
            }
            let Ok(b) = std::fs::read(&p) else {
                continue;
            };
            let mut pos = 0;
            while let Some(rel) = b[pos..]
                .windows(u_pat.len())
                .position(|w| w == u_pat.as_slice())
            {
                let idx = pos + rel + u_pat.len();
                pos = idx;
                let mut chars = Vec::new();
                for i in (0..64).step_by(2) {
                    if idx + i + 1 < b.len() {
                        chars.push((b[idx + i] as u16 | ((b[idx + i + 1] as u16) << 8)) as u32);
                    }
                }
                if chars.len() >= 32 {
                    let prefix = b"{\"version\":";
                    let cand: Vec<u32> = chars
                        .iter()
                        .take(prefix.len())
                        .zip(prefix.iter())
                        .map(|(c, p)| c ^ (*p as u32))
                        .collect();
                    if cand.iter().all(|x| (*x as u8 as char).is_ascii_hexdigit()) {
                        for (i, v) in cand.iter().enumerate() {
                            key[i] = Some(*v as u8 as char);
                        }
                        let suffix = b",\"list_recent\":[{\"";
                        if chars.len() >= 14 + suffix.len() {
                            let cand2: Vec<u32> = chars[14..14 + suffix.len()]
                                .iter()
                                .zip(suffix.iter())
                                .map(|(c, p)| c ^ (*p as u32))
                                .collect();
                            if cand2.iter().all(|x| (*x as u8 as char).is_ascii_hexdigit()) {
                                for (i, v) in cand2.iter().enumerate() {
                                    key[14 + i] = Some(*v as u8 as char);
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    let mut full_key = String::new();
    for k in key {
        match k {
            Some(c) => full_key.push(c),
            None => return "de039414865b856ea650d3305b1f387f".to_string(),
        }
    }
    full_key
}

/// Decrypt single official Zalo PC database bytes using PBKDF2-HMAC-SHA512 + AES-256-CBC (SQLCipher v4 profile).
pub fn try_decrypt_zalo_pc_database(bytes: &[u8]) -> Option<Vec<u8>> {
    let key = "de039414865b856ea650d3305b1f387f";
    decrypt_sqlcipher_bytes(bytes, key.as_bytes())
}

/// Decrypt SQLCipher v4 database pages with 80-byte reserve, 4096 page size, SHA-512 256k iterations.
pub fn decrypt_sqlcipher_bytes(bytes: &[u8], passphrase: &[u8]) -> Option<Vec<u8>> {
    use aes::cipher::{block_padding::NoPadding, BlockDecryptMut, KeyIvInit};

    type Aes256CbcDec = cbc::Decryptor<aes::Aes256>;

    if bytes.len() < 4096 {
        return None;
    }
    if bytes.starts_with(b"SQLite format 3\x00") {
        return Some(bytes.to_vec());
    }

    let salt = &bytes[0..16];
    // PBKDF2-HMAC-SHA512 256000 iterations -> 32-byte key
    let mut derived_key = [0u8; 32];
    pbkdf2_hmac_sha512(passphrase, salt, 256000, &mut derived_key);

    let page_size = 4096;
    let reserve = 80;
    let num_pages = bytes.len() / page_size;
    if num_pages == 0 {
        return None;
    }

    let mut out = Vec::with_capacity(bytes.len());
    for p in 0..num_pages {
        let page = &bytes[p * page_size..(p + 1) * page_size];
        let iv = &page[page_size - reserve..page_size - reserve + 16];
        let mut dec_buf;
        if p == 0 {
            dec_buf = page[16..page_size - reserve].to_vec();
            let decryptor = Aes256CbcDec::new((&derived_key).into(), iv.into());
            if decryptor
                .decrypt_padded_mut::<NoPadding>(&mut dec_buf)
                .is_err()
            {
                return None;
            }
            // Check SQLite magic page size (offset 0..2 in decrypted buffer)
            if dec_buf.len() < 16 || dec_buf[0] != 0x10 || dec_buf[1] != 0x00 {
                return None;
            }
            out.extend_from_slice(b"SQLite format 3\x00");
            out.extend_from_slice(&dec_buf);
            out.extend(std::iter::repeat(0u8).take(reserve));
        } else {
            dec_buf = page[0..page_size - reserve].to_vec();
            let decryptor = Aes256CbcDec::new((&derived_key).into(), iv.into());
            if decryptor
                .decrypt_padded_mut::<NoPadding>(&mut dec_buf)
                .is_err()
            {
                return None;
            }
            out.extend_from_slice(&dec_buf);
            out.extend(std::iter::repeat(0u8).take(reserve));
        }
    }
    Some(out)
}

fn pbkdf2_hmac_sha512(password: &[u8], salt: &[u8], iterations: u32, output: &mut [u8]) {
    use sha2::{Digest, Sha512};
    let mut k = [0u8; 128];
    if password.len() > 128 {
        let h = Sha512::digest(password);
        k[..64].copy_from_slice(&h);
    } else {
        k[..password.len()].copy_from_slice(password);
    }
    let mut i_pad = [0x36u8; 128];
    let mut o_pad = [0x5cu8; 128];
    for i in 0..128 {
        i_pad[i] ^= k[i];
        o_pad[i] ^= k[i];
    }
    let mut base_inner = Sha512::new();
    base_inner.update(&i_pad);
    let mut base_outer = Sha512::new();
    base_outer.update(&o_pad);

    let hmac = |data: &[u8]| -> [u8; 64] {
        let mut inner = base_inner.clone();
        inner.update(data);
        let inner_hash = inner.finalize();

        let mut outer = base_outer.clone();
        outer.update(&inner_hash);
        let mut res = [0u8; 64];
        res.copy_from_slice(&outer.finalize());
        res
    };

    let mut salt_and_i = Vec::with_capacity(salt.len() + 4);
    salt_and_i.extend_from_slice(salt);
    salt_and_i.extend_from_slice(&1u32.to_be_bytes());

    let mut u = hmac(&salt_and_i);
    let mut t = u;

    for _ in 1..iterations {
        u = hmac(&u);
        for j in 0..64 {
            t[j] ^= u[j];
        }
    }
    let len = output.len().min(64);
    output[..len].copy_from_slice(&t[..len]);
}

/// Decrypt message payload string using the 32-character XOR key.
pub fn decode_zalo_cipher_payload(raw: &str, key: &str) -> String {
    if raw.is_empty() || key.is_empty() {
        return raw.to_string();
    }
    let s = if let Ok(val) = serde_json::from_str::<serde_json::Value>(raw) {
        if let Some(st) = val.as_str() {
            st.to_string()
        } else {
            raw.to_string()
        }
    } else {
        raw.to_string()
    };

    let key_chars: Vec<char> = key.chars().collect();
    let k_len = key_chars.len();
    let xored: String = s
        .chars()
        .enumerate()
        .map(|(i, c)| {
            let k = key_chars[i % k_len] as u32;
            let code = c as u32 ^ k;
            char::from_u32(code).unwrap_or(c)
        })
        .collect();

    let (text, _meta) = extract_zalo_message_text_and_meta(&xored, 1);
    text
}

fn decode_zalo_cipher_payload_with_meta(
    raw: &str,
    key: &str,
    mtype: i64,
) -> (String, serde_json::Map<String, serde_json::Value>) {
    if raw.is_empty() || key.is_empty() {
        return (raw.to_string(), serde_json::Map::new());
    }
    let s = if let Ok(val) = serde_json::from_str::<serde_json::Value>(raw) {
        if let Some(st) = val.as_str() {
            st.to_string()
        } else {
            raw.to_string()
        }
    } else {
        raw.to_string()
    };
    let key_chars: Vec<char> = key.chars().collect();
    let k_len = key_chars.len();
    let xored: String = s
        .chars()
        .enumerate()
        .map(|(i, c)| {
            let k = key_chars[i % k_len] as u32;
            let code = c as u32 ^ k;
            char::from_u32(code).unwrap_or(c)
        })
        .collect();
    extract_zalo_message_text_and_meta(&xored, mtype)
}

/// Convert Zalo `.jxl` URLs (`/jxl/` ... `.jxl?jxlstatus=1`) to standard JPEG URLs (`/jpg/` ... `.jpg`)
/// matching `QWlH.toJPGUrl` in `compact-app-pc.js:8396800`.
pub fn jxl_to_jpg_url(url: &str) -> String {
    if !url.contains("/jxl/") || !url.contains(".jxl") {
        return url.to_string();
    }
    let without_flag = url
        .replace("?jxlstatus=1&", "?")
        .replace("&jxlstatus=1", "")
        .replace("?jxlstatus=1", "");
    if without_flag.contains("e2esession=") {
        return without_flag;
    }
    without_flag
        .replace("/jxl/", "/jpg/")
        .replace(".jxl", ".jpg")
}

fn extract_zalo_message_text_and_meta(
    xored: &str,
    mtype: i64,
) -> (String, serde_json::Map<String, serde_json::Value>) {
    let mut meta = serde_json::Map::new();
    if let Ok(val) = serde_json::from_str::<serde_json::Value>(xored) {
        if let Some(inner) = val.as_str() {
            return (inner.to_string(), meta);
        }
        if let Some(arr) = val.as_array() {
            for item in arr {
                let title = item
                    .get("title")
                    .and_then(|v| v.as_str())
                    .filter(|s| !s.is_empty())
                    .unwrap_or_default();
                let desc = item
                    .get("description")
                    .and_then(|v| v.as_str())
                    .filter(|s| !s.is_empty())
                    .unwrap_or_default();
                let href = item
                    .get("href")
                    .and_then(|v| v.as_str())
                    .filter(|s| !s.is_empty())
                    .unwrap_or_default();
                let thumb = item
                    .get("thumb")
                    .and_then(|v| v.as_str())
                    .filter(|s| !s.is_empty())
                    .unwrap_or_default();
                if !title.is_empty() || !desc.is_empty() {
                    if !href.is_empty() {
                        meta.insert("link_url".into(), serde_json::json!(href));
                    }
                    if !title.is_empty() {
                        meta.insert("link_title".into(), serde_json::json!(title));
                    }
                    if !desc.is_empty() {
                        meta.insert("link_desc".into(), serde_json::json!(desc));
                    }
                    if !thumb.is_empty() {
                        meta.insert("link_thumb".into(), serde_json::json!(thumb));
                    }
                    let txt = if !title.is_empty() { title } else { desc };
                    return (txt.to_string(), meta);
                }
            }
        }
        if mtype == 4 || val.get("catId").is_some() {
            if let Some(sid) = val
                .get("id")
                .and_then(|v| v.as_u64().or_else(|| v.as_str()?.parse().ok()))
            {
                let cid = val
                    .get("catId")
                    .and_then(|v| v.as_u64().or_else(|| v.as_str()?.parse().ok()))
                    .unwrap_or(0);
                let st = val
                    .get("type")
                    .and_then(|v| v.as_u64().or_else(|| v.as_str()?.parse().ok()))
                    .unwrap_or(7);
                meta.insert("stickerId".into(), serde_json::json!(sid));
                meta.insert("cateId".into(), serde_json::json!(cid));
                meta.insert("type".into(), serde_json::json!(st));
                return ("[Nhãn dán]".to_string(), meta);
            }
        }
        // Photo (msgType == 2)
        if mtype == 2 || val.get("oriUrl").is_some() || val.get("thumbUrl").is_some() {
            let ori = jxl_to_jpg_url(
                val.get("oriUrl")
                    .or_else(|| val.get("normalUrl"))
                    .and_then(|v| v.as_str())
                    .unwrap_or_default(),
            );
            let thumb = jxl_to_jpg_url(
                val.get("thumbUrl")
                    .or_else(|| val.get("oriUrl"))
                    .and_then(|v| v.as_str())
                    .unwrap_or_default(),
            );
            let title = val
                .get("title")
                .and_then(|v| v.as_str())
                .filter(|s| !s.is_empty())
                .unwrap_or("[Hình ảnh]");
            if !ori.is_empty() {
                meta.insert("link_url".into(), serde_json::json!(ori));
            }
            if !thumb.is_empty() {
                meta.insert("link_thumb".into(), serde_json::json!(thumb));
            }
            meta.insert("link_title".into(), serde_json::json!(title));
            meta.insert("link_src".into(), serde_json::json!("Hình ảnh Zalo"));
            return (title.to_string(), meta);
        }
        // Call bubble or link/file (msgType == 6, 18, 19)
        if let Some(action) = val.get("action").and_then(|v| v.as_str()) {
            if action == "recommened.calltime" {
                return ("📞 Cuộc gọi thoại/video".to_string(), meta);
            } else if action == "recommened.misscall" {
                return ("📞 Cuộc gọi nhỡ".to_string(), meta);
            }
        }
        let href = val.get("href").and_then(|v| v.as_str()).unwrap_or_default();
        let title = val
            .get("title")
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty() && *s != "sendBubbleMessage")
            .unwrap_or_default();
        let desc = val
            .get("description")
            .or_else(|| val.get("desc"))
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty() && *s != "Cuộc gọi")
            .unwrap_or_default();
        let thumb = val
            .get("thumb")
            .and_then(|v| v.as_str())
            .unwrap_or_default();
        if !href.is_empty() {
            meta.insert("link_url".into(), serde_json::json!(href));
        }
        if !title.is_empty() {
            meta.insert("link_title".into(), serde_json::json!(title));
        }
        if !desc.is_empty() {
            meta.insert("link_desc".into(), serde_json::json!(desc));
        }
        if !thumb.is_empty() {
            meta.insert("link_thumb".into(), serde_json::json!(thumb));
        }
        if !title.is_empty() {
            return (title.to_string(), meta);
        }
        if !desc.is_empty() {
            return (desc.to_string(), meta);
        }
        if !href.is_empty() {
            return (href.to_string(), meta);
        }
        if val.get("params").is_some() && val.get("childnumber").is_some() {
            return ("📢 Thông báo hệ thống Zalo".to_string(), meta);
        }
    }
    (xored.to_string(), meta)
}

fn import_official_zalo_pc_db(
    src_conn: &Connection,
    dst: &mut MessageStore,
    file_path: &std::path::Path,
    report: &mut ImportReport,
) -> Result<()> {
    let stem = file_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("import_pc");
    let cipher_key = "de039414865b856ea650d3305b1f387f";
    import_message_table(
        src_conn,
        dst,
        stem,
        stem,
        stem.starts_with('g'),
        cipher_key,
        report,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    #[test]
    fn opening_database_enforces_private_directory_and_file_modes() {
        use std::os::unix::fs::PermissionsExt;
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("ctdozlite-store-mode-{nonce}"));
        std::fs::create_dir(&dir).unwrap();
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o777)).unwrap();
        let path = dir.join("zalo_history.db");
        let store = MessageStore::open(path.to_str().unwrap()).unwrap();
        drop(store);
        assert_eq!(
            std::fs::metadata(&dir).unwrap().permissions().mode() & 0o777,
            0o700
        );
        assert_eq!(
            std::fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o600
        );
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn local_time_when_hydrating_seconds_and_milliseconds() {
        let mut store = MessageStore::open(":memory:").unwrap();
        store
            .upsert_thread(&StoredThread {
                thread_id: "thread-1".into(),
                name: "Example".into(),
                is_group: false,
                last_ts: 1793467800000,
                last_read_msg_id: String::new(),
            })
            .unwrap();
        for (id, ts) in [("msg-0001", 1793467800), ("msg-0002", 1793467800000)] {
            store
                .upsert_message(&StoredMessage {
                    msg_id: id.into(),
                    thread_id: "thread-1".into(),
                    sender_id: "user-1".into(),
                    sender_name: "Example".into(),
                    text: "hello".into(),
                    msg_type: "chat.text".into(),
                    ts,
                    is_outgoing: false,
                    raw_json: String::new(),
                })
                .unwrap();
        }
        let mut threads = Vec::new();
        assert_eq!(store.hydrate_threads(&mut threads, 10).unwrap(), 2);
        let expected = crate::clock::message_time(1793467800000);
        assert_eq!(threads[0].time, expected);
        for message in &threads[0].messages {
            assert_eq!(message.time, expected);
        }
        assert_eq!(
            store.messages_for("thread-1", 10).unwrap()[0].ts,
            1793467800
        );
    }

    #[test]
    fn test_insert_twice_returns_false() {
        let mut store = MessageStore::open(":memory:").unwrap();
        let msg = StoredMessage {
            msg_id: "m_1001".into(),
            thread_id: "thread_1".into(),
            sender_id: "u_1".into(),
            sender_name: "Alice".into(),
            text: "Xin chao".into(),
            msg_type: "chat.text".into(),
            ts: 1729500000000,
            is_outgoing: false,
            raw_json: "".into(),
        };

        assert!(store.upsert_message(&msg).unwrap());
        assert!(!store.upsert_message(&msg).unwrap());
    }

    #[test]
    fn test_messages_for_returns_ordered_rows() {
        let mut store = MessageStore::open(":memory:").unwrap();
        let thread_id = "thread_order_test";

        let m1 = StoredMessage {
            msg_id: "m1".into(),
            thread_id: thread_id.into(),
            sender_id: "u1".into(),
            sender_name: "User".into(),
            text: "Msg 200".into(),
            msg_type: "chat.text".into(),
            ts: 200,
            is_outgoing: false,
            raw_json: "".into(),
        };
        let m2 = StoredMessage {
            msg_id: "m2".into(),
            thread_id: thread_id.into(),
            sender_id: "u1".into(),
            sender_name: "User".into(),
            text: "Msg 100".into(),
            msg_type: "chat.text".into(),
            ts: 100,
            is_outgoing: false,
            raw_json: "".into(),
        };
        let m3 = StoredMessage {
            msg_id: "m3".into(),
            thread_id: thread_id.into(),
            sender_id: "u1".into(),
            sender_name: "User".into(),
            text: "Msg 300".into(),
            msg_type: "chat.text".into(),
            ts: 300,
            is_outgoing: false,
            raw_json: "".into(),
        };

        store.upsert_message(&m1).unwrap();
        store.upsert_message(&m2).unwrap();
        store.upsert_message(&m3).unwrap();

        let msgs = store.messages_for(thread_id, 10).unwrap();
        assert_eq!(msgs.len(), 3);
        assert_eq!(msgs[0].ts, 100);
        assert_eq!(msgs[0].msg_id, "m2");
        assert_eq!(msgs[1].ts, 200);
        assert_eq!(msgs[1].msg_id, "m1");
        assert_eq!(msgs[2].ts, 300);
        assert_eq!(msgs[2].msg_id, "m3");

        // A limit keeps the *newest* rows, still returned oldest-first.
        let newest = store.messages_for(thread_id, 2).unwrap();
        assert_eq!(
            newest.iter().map(|m| m.ts).collect::<Vec<_>>(),
            vec![200, 300]
        );
    }

    #[test]
    fn oldest_msg_id_skips_local_ids_and_last_ts_never_goes_back() {
        let mut store = MessageStore::open(":memory:").unwrap();
        for (id, ts) in [("out_1", 50), ("g1_60", 60), ("1002", 100), ("1003", 300)] {
            store
                .upsert_message(&StoredMessage {
                    msg_id: id.into(),
                    thread_id: "g1".into(),
                    sender_id: "u1".into(),
                    sender_name: "User".into(),
                    text: id.into(),
                    msg_type: "chat.text".into(),
                    ts,
                    is_outgoing: false,
                    raw_json: "".into(),
                })
                .unwrap();
        }
        assert_eq!(store.oldest_msg_id("g1").as_deref(), Some("1002"));
        assert_eq!(store.oldest_msg_id("missing"), None);

        // Persisting a page of older history must not move the thread down the list.
        let st = |last_ts| StoredThread {
            thread_id: "g1".into(),
            name: "Nhóm".into(),
            is_group: true,
            last_ts,
            last_read_msg_id: String::new(),
        };
        store.upsert_thread(&st(300)).unwrap();
        store.upsert_thread(&st(100)).unwrap();
        assert_eq!(store.all_threads().unwrap()[0].last_ts, 300);
    }

    #[test]
    fn test_persist_threads_and_upsert_thread() {
        let mut store = MessageStore::open(":memory:").unwrap();
        let thread = Thread {
            presentation: Default::default(),
            unread: Default::default(),
            id: "t_test".into(),
            name: "Test Thread".into(),
            preview: "Preview".into(),
            time: "10:00".into(),
            avatar: None,
            is_group: false,
            messages: vec![
                ChatMessage {
                    id: "pt_m1".into(),
                    sender: "Alice".into(),
                    text: "Hello".into(),
                    time: "10:00".into(),
                    is_outgoing: false,
                    ts: 1000,
                    ..Default::default()
                },
                ChatMessage {
                    id: "pt_m2".into(),
                    sender: "Tôi".into(),
                    text: "Hi Alice".into(),
                    time: "10:01".into(),
                    is_outgoing: true,
                    ts: 2000,
                    ..Default::default()
                },
            ],
        };

        let count1 = persist_threads(&mut store, &[thread.clone()]).unwrap();
        assert_eq!(count1, 2);

        // Second persist returns 0 newly inserted
        let count2 = persist_threads(&mut store, &[thread]).unwrap();
        assert_eq!(count2, 0);

        let msgs = store.messages_for("t_test", 10).unwrap();
        assert_eq!(msgs.len(), 2);
        assert_eq!(msgs[0].text, "Hello");
        assert_eq!(msgs[1].text, "Hi Alice");

        // Hydrate into an empty thread list
        let mut hydrated: Vec<Thread> = Vec::new();
        let loaded = store.hydrate_threads(&mut hydrated, 50).unwrap();
        assert_eq!(loaded, 2);
        assert_eq!(hydrated.len(), 1);
        assert_eq!(hydrated[0].id, "t_test");
        assert_eq!(hydrated[0].name, "Test Thread");
        assert_eq!(hydrated[0].messages.len(), 2);
        assert_eq!(hydrated[0].preview, "Hi Alice");
    }

    #[test]
    fn thread_read_point_roundtrips_and_survives_reupsert() {
        let mut store = MessageStore::open(":memory:").unwrap();
        store.set_thread_read("t1", "msg-100").unwrap();
        let got = store.all_threads().unwrap();
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].last_read_msg_id, "msg-100");

        // Re-upserting without read-point preserves existing read-point (#119).
        store
            .upsert_thread(&StoredThread {
                thread_id: "t1".into(),
                name: "A".into(),
                is_group: false,
                last_ts: 1,
                last_read_msg_id: String::new(),
            })
            .unwrap();
        assert_eq!(store.all_threads().unwrap()[0].last_read_msg_id, "msg-100");

        // Explicit new read-point updates.
        store.set_thread_read("t1", "msg-200").unwrap();
        assert_eq!(store.all_threads().unwrap()[0].last_read_msg_id, "msg-200");
    }

    #[test]
    fn cloud_text_survives_blank_replay_hydration_and_provisional_replacement() -> Result<()> {
        let mut store = MessageStore::open(":memory:")?;
        let mut thread = Thread {
            id: "cloud".into(),
            name: "Cloud của tôi".into(),
            messages: vec![ChatMessage {
                id: "out_10".into(), client_message_id: "10".into(),
                is_outgoing: true, text: "Ghi chú".into(), ts: 123,
                ..Default::default()
            }],
            ..Default::default()
        };
        persist_threads(&mut store, std::slice::from_ref(&thread))?;
        thread.messages[0].id = "20".into();
        thread.messages[0].text.clear();
        for _ in 0..2 {
            persist_threads(&mut store, std::slice::from_ref(&thread))?;
            let rows = store.messages_for("cloud", 5)?;
            assert_eq!(rows.len(), 1);
            assert_eq!(rows[0].text, "Ghi chú");
        }
        let mut cache = vec![thread.clone()];
        store.hydrate_threads(&mut cache, 5)?;
        assert_eq!(cache[0].messages.len(), 1);
        assert_eq!(cache[0].messages[0].text, "Ghi chú");
        thread.messages[0].kind = crate::message_model::MessageKind::Recall;
        persist_threads(&mut store, &[thread])?;
        assert!(store.messages_for("cloud", 5)?[0].text.is_empty());
        Ok(())
    }

    #[test]
    fn repeated_persistence_does_not_update_an_identical_message() {
        let mut store = MessageStore::open(":memory:").unwrap();
        let mut message = StoredMessage {
            msg_id: "id".into(),
            thread_id: "room".into(),
            msg_type: "chat.text".into(),
            text: "fixture".into(),
            raw_json: "{\"reaction\":1}".into(),
            sender_id: "fixture".into(),
            sender_name: "Fixture".into(),
            ts: 1,
            is_outgoing: false,
        };
        assert!(store.upsert_message(&message).unwrap());
        store.conn.execute_batch(
            "CREATE TABLE test_message_updates (id TEXT);
             CREATE TRIGGER test_message_update AFTER UPDATE ON messages
             BEGIN INSERT INTO test_message_updates VALUES (new.msg_id); END;",
        ).unwrap();
        assert!(!store.upsert_message(&message).unwrap());
        message.raw_json = "{\"reaction\":2}".into();
        assert!(!store.upsert_message(&message).unwrap());
        assert!(!store.upsert_message(&message).unwrap());
        let writes: i64 = store.conn.query_row("SELECT COUNT(*) FROM test_message_updates", [], |r| r.get(0)).unwrap();
        assert_eq!(writes, 1);
        assert_eq!(store.messages_for("room", 1).unwrap()[0].raw_json, message.raw_json);
    }

    #[test]
    fn confirmation_reconciles_a_stale_cache_only_for_its_own_chat() -> Result<()> {
        let mut store = MessageStore::open(":memory:")?;
        let mut original = Thread {
            id: "group_A".into(),
            name: "Alpha".into(),
            is_group: true,
            messages: vec![ChatMessage {
                id: "out_10".into(),
                client_message_id: "10".into(),
                is_outgoing: true,
                text: "same".into(),
                ts: 200,
                ..Default::default()
            }],
            ..Default::default()
        };
        persist_threads(&mut store, std::slice::from_ref(&original))?;
        let mut stale = vec![original.clone()];
        let mut other = original.clone();
        other.id = "group_B".into();
        other.name = "Beta".into();
        other.messages[0].id = "21".into();
        persist_threads(&mut store, &[other])?;
        assert_eq!(store.messages_for("group_A", 5)?[0].msg_id, "out_10");
        original.messages[0].id = "20".into();
        original.messages[0].ts = 100;
        persist_threads(&mut store, &[original])?;
        store.hydrate_threads(&mut stale, 5)?;
        let chat = stale.iter().find(|t| t.id == "group_A").unwrap();
        assert_eq!(chat.messages.len(), 1);
        assert_eq!(chat.messages[0].id, "20");
        assert_eq!(chat.messages[0].ts, 100);
        assert_eq!(store.messages_for("group_B", 5)?[0].msg_id, "21");
        Ok(())
    }

    #[test]
    fn history_pages_preserve_tied_times_and_typed_message_metadata() {
        use crate::message_model::{DeliveryState, MessageKind, WireMessageRef};
        let mut store = MessageStore::open(":memory:").unwrap();
        let thread = Thread {
            id: "room".into(),
            messages: ["20", "21", "22"].into_iter().map(|id| ChatMessage {
                id: id.into(),
                ts: 1_760_000_000_000,
                text: format!("row {id}"),
                client_message_id: "request-1".into(),
                kind: MessageKind::Photo,
                wire_ref: WireMessageRef::from_raw(&serde_json::json!({"msgId": id, "poll": 10})),
                delivery: DeliveryState::ServerAccepted,
                ..Default::default()
            }).collect(),
            ..Default::default()
        };
        persist_threads(&mut store, &[thread]).unwrap();
        let recent = store.timeline_page("room", None, 2).unwrap();
        assert_eq!(recent.iter().map(|m| m.id.as_str()).collect::<Vec<_>>(), ["21", "22"]);
        let older = store.timeline_page("room", Some((recent[0].ts, &recent[0].id)), 2).unwrap();
        assert_eq!(older.len(), 1);
        assert_eq!(older[0].id, "20");
        assert_eq!(older[0].kind, MessageKind::Photo);
        assert_eq!(older[0].delivery, DeliveryState::ServerAccepted);
        assert_eq!(older[0].client_message_id, "request-1");
        assert_eq!(older[0].wire_ref.fields.get("poll"), Some(&serde_json::json!(10)));
    }

    #[test]
    fn numeric_read_point_survives_out_of_order_writes() {
        let mut store = MessageStore::open(":memory:").unwrap();
        let newest = "99999999999999999999999";
        store.set_thread_read("t1", newest).unwrap();
        store.set_thread_read("t1", "0009").unwrap();
        store.upsert_thread(&StoredThread {
            thread_id: "t1".into(),
            name: "Group".into(),
            is_group: true,
            last_ts: 1,
            last_read_msg_id: "99999999999999999999998".into(),
        }).unwrap();
        assert_eq!(store.all_threads().unwrap()[0].last_read_msg_id, newest);
    }

    #[test]
    fn delete_thread_and_search_messages_work() {
        let mut store = MessageStore::open(":memory:").unwrap();
        store
            .upsert_thread(&StoredThread {
                thread_id: "t1".into(),
                name: "Nhóm Kỹ Thuật".into(),
                is_group: true,
                last_ts: 500,
                last_read_msg_id: String::new(),
            })
            .unwrap();
        store
            .upsert_message(&StoredMessage {
                msg_id: "m_search_1".into(),
                thread_id: "t1".into(),
                sender_id: "u1".into(),
                sender_name: "Minh".into(),
                text: "Triển khai bản cập nhật ctdozlite".into(),
                msg_type: "chat.text".into(),
                ts: 500,
                is_outgoing: false,
                raw_json: String::new(),
            })
            .unwrap();

        let hits = store.search_messages("ctdozlite", 10).unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].msg_id, "m_search_1");

        store.delete_thread("t1").unwrap();
        assert!(store.messages_for("t1", 10).unwrap().is_empty());
        assert!(store.all_threads().unwrap().is_empty());
    }

    #[test]
    fn import_history_from_path_migrates_sqlite_and_json_directory() {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("ctdozlite-import-test-{nonce}"));
        std::fs::create_dir_all(&dir).unwrap();
        let src_db = dir.join("zalo_history.db");
        {
            let mut src_store = MessageStore::open(src_db.to_str().unwrap()).unwrap();
            src_store
                .upsert_thread(&StoredThread {
                    thread_id: "g_mig".into(),
                    name: "Migrated Group".into(),
                    is_group: true,
                    last_ts: 999,
                    last_read_msg_id: String::new(),
                })
                .unwrap();
            src_store
                .upsert_message(&StoredMessage {
                    msg_id: "mig_1".into(),
                    thread_id: "g_mig".into(),
                    sender_id: "u1".into(),
                    sender_name: "Alice".into(),
                    text: "Tin nhắn cũ đã migrate".into(),
                    msg_type: "chat.text".into(),
                    ts: 999,
                    is_outgoing: false,
                    raw_json: String::new(),
                })
                .unwrap();
        }
        let dst_db = dir.join("dest.db");
        let rep = import_history_from_path(&src_db, dst_db.to_str().unwrap()).unwrap();
        assert_eq!(rep.threads_imported, 1);
        assert_eq!(rep.messages_imported, 1);

        let dst_store = MessageStore::open(dst_db.to_str().unwrap()).unwrap();
        let msgs = dst_store.messages_for("g_mig", 10).unwrap();
        assert_eq!(msgs.len(), 1);
        assert_eq!(msgs[0].text, "Tin nhắn cũ đã migrate");
        drop(dst_store);
        std::fs::remove_dir_all(&dir).expect("remove history import fixture");
    }

    #[test]
    fn jxl_to_jpg_url_and_decode_zalo_cipher_payload_work() {
        let jxl = "https://photo-stal-17.zdn.vn/no/jxl/ba5262149ded4eb317fc/2aOboR74hO3nF0sTxZSJAzpYZhLbEB780ODEOKsS.jxl?jxlstatus=1";
        assert_eq!(
            jxl_to_jpg_url(jxl),
            "https://photo-stal-17.zdn.vn/no/jpg/ba5262149ded4eb317fc/2aOboR74hO3nF0sTxZSJAzpYZhLbEB780ODEOKsS.jpg"
        );
        let key = "de039414865b856ea650d3305b1f387f";
        let plain = "\"Này bố kiểm tra mail xem ạ\"";
        let key_chars: Vec<char> = key.chars().collect();
        let enc: String = plain
            .chars()
            .enumerate()
            .map(|(i, c)| {
                char::from_u32((c as u32) ^ (key_chars[i % key_chars.len()] as u32)).unwrap()
            })
            .collect();
        assert_eq!(
            decode_zalo_cipher_payload(&enc, key),
            "Này bố kiểm tra mail xem ạ"
        );
    }
}
