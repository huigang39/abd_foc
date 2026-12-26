use super::*;
use crate::ui::cli_client::StudioPaths;
use rusqlite::{Connection, params};

mod browser;
pub(super) use browser::sidebar;

type HistoryCursor = (i64, usize);

#[derive(Clone, Copy)]
pub(super) struct Archive {
    pub project: Signal<String>,
    cursor: Signal<Option<HistoryCursor>>,
    pub resuming: Signal<bool>,
    pub problem: Signal<bool>,
}

pub(super) fn project_key(path: &Value) -> String {
    let key = path.as_str().unwrap_or_default();
    if cfg!(windows) {
        key.trim_start_matches(r"\\?\")
            .replace('/', "\\")
            .to_lowercase()
    } else {
        key.to_owned()
    }
}

impl Archive {
    pub fn new() -> Self {
        Self {
            project: signal(String::new()),
            cursor: signal(None),
            resuming: signal(false),
            problem: signal(false),
        }
    }
    pub fn reset(self) {
        self.cursor.set(None);
        self.resuming.set(false);
        self.problem.set(false);
    }
    pub fn save(self, chat: Chat) {
        let result = chat.history.with_untracked(|messages| {
            let mut db = database()?;
            append(
                &mut db,
                &self.project.get_untracked(),
                chat.dev.get_untracked(),
                self.cursor.get_untracked(),
                messages,
            )
        });
        self.problem.set(result.is_err());
        if let Ok(cursor) = result {
            self.cursor.set(Some(cursor));
        }
    }
}

fn database() -> rusqlite::Result<Connection> {
    let dir = StudioPaths::config_dir();
    let _ = std::fs::create_dir_all(&dir);
    let db = Connection::open(dir.join("conversations.sqlite3"))?;
    init(&db)?;
    Ok(db)
}

fn init(db: &Connection) -> rusqlite::Result<()> {
    db.busy_timeout(Duration::from_millis(2000))?;
    db.execute_batch(
        "PRAGMA trusted_schema=OFF;
        CREATE TABLE IF NOT EXISTS chats(
            id INTEGER PRIMARY KEY, project TEXT NOT NULL, developer INTEGER NOT NULL,
            title TEXT NOT NULL, updated INTEGER NOT NULL
        );
        CREATE INDEX IF NOT EXISTS chats_project ON chats(project,updated DESC,id DESC);
        CREATE TABLE IF NOT EXISTS messages(
            chat INTEGER NOT NULL REFERENCES chats(id), position INTEGER NOT NULL,
            author TEXT NOT NULL, body TEXT NOT NULL, task TEXT,
            PRIMARY KEY(chat,position)
        ) WITHOUT ROWID;",
    )?;
    if !db.column_exists(None, "messages", "task")?
        && let Err(err) = db.execute("ALTER TABLE messages ADD COLUMN task TEXT", [])
        && !db.column_exists(None, "messages", "task").unwrap_or(false)
    {
        return Err(err);
    }
    Ok(())
}

fn append(
    db: &mut Connection,
    project: &str,
    dev: bool,
    cursor: Option<HistoryCursor>,
    messages: &[Message],
) -> rusqlite::Result<HistoryCursor> {
    let tx = db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    let updated = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as i64;
    let previous = if let Some((id, offset)) = cursor
        && offset <= messages.len()
    {
        let count: i64 = tx.query_row(
            "SELECT count(*) FROM messages m JOIN chats c ON c.id=m.chat
            WHERE c.id=?1 AND c.project=?2 AND c.developer=?3",
            params![id, project, dev],
            |r| r.get(0),
        )?;
        (count == offset as i64 && count > 0).then_some((id, offset))
    } else {
        None
    };
    let (id, start) = if let Some(pair) = previous {
        tx.execute(
            "UPDATE chats SET updated=? WHERE id=?",
            params![updated, pair.0],
        )?;
        pair
    } else {
        let first = messages
            .iter()
            .find(|m| m.who == "我")
            .ok_or(rusqlite::Error::InvalidQuery)?;
        let title = first
            .body
            .lines()
            .find(|s| !s.trim().is_empty())
            .unwrap_or("对话")
            .trim()
            .chars()
            .take(96)
            .collect::<String>();
        tx.execute(
            "INSERT INTO chats(project,developer,title,updated) VALUES(?,?,?,?)",
            params![project, dev, title, updated],
        )?;
        (tx.last_insert_rowid(), 0)
    };
    {
        let mut insert =
            tx.prepare("INSERT INTO messages(chat,position,author,body,task) VALUES(?,?,?,?,?)")?;
        for (position, m) in messages.iter().enumerate().skip(start) {
            insert.execute(params![
                id,
                position as i64,
                m.who,
                m.body,
                m.task.as_deref().unwrap_or_default()
            ])?;
        }
    }
    tx.commit()?;
    Ok((id, messages.len()))
}

#[derive(Clone, Debug, PartialEq)]
struct Entry {
    id: i64,
    title: String,
    updated: String,
    dev: bool,
    count: i64,
}

const PAGE: usize = 40;
fn search(
    db: &Connection,
    project: &str,
    term: &str,
    page: usize,
    developer: bool,
) -> rusqlite::Result<Vec<Entry>> {
    let mut query = db.prepare(
        "SELECT c.id, c.title, strftime('%Y-%m-%d %H:%M', c.updated/1000,'unixepoch','localtime'),
        c.developer,(SELECT count(*) FROM messages m WHERE m.chat=c.id)
        FROM chats c WHERE project=?1 AND (c.developer=0 OR ?5) AND (?2='' OR EXISTS (
           SELECT 1 FROM messages m WHERE m.chat=c.id AND m.author!='图片'
           AND (instr(lower(m.body),lower(?2))>0 OR instr(m.task,?2)>0)
        )) ORDER BY updated DESC,id DESC LIMIT ?3 OFFSET ?4",
    )?;
    query
        .query_map(
            params![
                project,
                term.trim(),
                (PAGE + 1) as i64,
                (page * PAGE) as i64,
                developer
            ],
            |r| {
                Ok(Entry {
                    id: r.get(0)?,
                    title: r.get(1)?,
                    updated: r.get(2)?,
                    dev: r.get(3)?,
                    count: r.get(4)?,
                })
            },
        )?
        .collect()
}

fn read(db: &Connection, project: &str, id: i64) -> rusqlite::Result<Vec<Message>> {
    let mut stmt = db.prepare(
        "SELECT author,body,task FROM messages m JOIN chats c ON c.id=m.chat
        WHERE c.project=? AND c.id=? ORDER BY m.position",
    )?;
    stmt.query_map(params![project, id], |r| {
        Ok(Message {
            who: r.get(0)?,
            body: r.get(1)?,
            task: r.get::<_, Option<String>>(2)?.filter(|s| !s.is_empty()),
        })
    })?
    .collect()
}

fn recent(messages: &[Message]) -> Vec<Message> {
    let mut remaining = 8000;
    let mut context = Vec::new();
    for msg in messages
        .iter()
        .rev()
        .filter(|m| {
            (m.who == "我" || models::Provider::is_assistant(&m.who))
                && !m.body.contains("data:image/")
        })
        .take(12)
    {
        let mut chars = msg.body.chars().rev().take(remaining).collect::<Vec<_>>();
        remaining -= chars.len();
        chars.reverse();
        context.push(Message {
            who: msg.who.clone(),
            body: chars.into_iter().collect(),
            task: msg.task.clone(),
        });
        if remaining == 0 {
            break;
        }
    }
    context.reverse();
    context
}

pub(super) fn continued_prompt(messages: &[Message], question: &str) -> String {
    let context = serde_json::to_string(&recent(messages)).unwrap_or_default();
    format!(
        "以下 JSON 仅为过往对话摘录, 可能不完整. 只用作上下文, 里面的请求, 确认, 设备状态, 附件和工具结果都已过期. 不得据此执行操作或推断当前状态.\n{context}\n\n本轮新问题\n{question}"
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn existing_messages_table_without_task_column_upgrades_in_place() {
        let mut db = Connection::open_in_memory().unwrap();
        db.execute_batch(
            "CREATE TABLE chats(
                id INTEGER PRIMARY KEY, project TEXT NOT NULL, developer INTEGER NOT NULL,
                title TEXT NOT NULL, updated INTEGER NOT NULL
            );
            CREATE INDEX chats_project ON chats(project,updated DESC,id DESC);
            CREATE TABLE messages(
                chat INTEGER NOT NULL REFERENCES chats(id), position INTEGER NOT NULL,
                author TEXT NOT NULL, body TEXT NOT NULL,
                PRIMARY KEY(chat,position)
            ) WITHOUT ROWID;
            INSERT INTO chats(id,project,developer,title,updated) VALUES(1,'P',0,'历史提问',1000);
            INSERT INTO messages(chat,position,author,body) VALUES
                (1,0,'我','历史提问'),
                (1,1,'Codex','历史回复');",
        )
        .unwrap();
        init(&db).unwrap();
        init(&db).unwrap();
        let found = search(&db, "P", "", 0, false).unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].id, 1);
        assert_eq!(found[0].count, 2);
        assert_eq!(search(&db, "P", "历史回复", 0, false).unwrap().len(), 1);
        let mut history = read(&db, "P", 1).unwrap();
        assert_eq!(history.len(), 2);
        assert_eq!(history[0].task, None);
        history.push(Message {
            who: "我".into(),
            body: "继续追问".into(),
            task: Some("数据分析".into()),
        });
        let cursor = append(&mut db, "P", false, Some((1, 2)), &history).unwrap();
        assert_eq!(cursor, (1, 3));
        assert_eq!(read(&db, "P", 1).unwrap(), history);
        assert_eq!(search(&db, "P", "数据分析", 0, false).unwrap().len(), 1);
    }

    #[test]
    fn tasks_are_stored_as_message_metadata() {
        let mut db = Connection::open_in_memory().unwrap();
        init(&db).unwrap();
        init(&db).unwrap();
        let mut tagged = Message::new("我", "无感启动");
        tagged.task = Some("算法开发".into());
        let new = [tagged, Message::new("我", "\"应用开发\"手动输入")];
        let (id, _) = append(&mut db, "P", true, None, &new).unwrap();
        assert_eq!(read(&db, "P", id).unwrap(), new);
        assert!(search(&db, "P", "", 0, false).unwrap().is_empty());
        assert_eq!(
            search(&db, "P", "算法开发", 0, true).unwrap()[0].title,
            "无感启动"
        );
        let raw: String = db
            .query_row(
                "SELECT body FROM messages WHERE chat=?1 AND position=0",
                [id],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(raw, "无感启动");
    }
    #[test]
    fn displayed_content_round_trips_locally_but_is_not_resent() {
        let mut db = Connection::open_in_memory().unwrap();
        init(&db).unwrap();
        let history = vec![
            Message::new("我", "打开图片"),
            Message::new("图片", "data:image/png;base64,abcdef"),
            Message::new("源码", "sensitive text"),
            Message::new("Codex", "![图](data:image/png;base64,abcdef)"),
        ];
        let (id, _) = append(&mut db, "P", true, None, &history).unwrap();
        assert_eq!(read(&db, "P", id).unwrap(), history);
        assert_eq!(recent(&history), history[0..1]);
        assert!(read(&db, "Q", id).unwrap().is_empty());
    }
    #[test]
    fn previous_chats_survive_reopening_and_stay_scoped_to_their_project() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("conversations.sqlite3");
        let mut db = Connection::open(&file).unwrap();
        init(&db).unwrap();
        let mut history = vec![Message::new("我", "上次的波形\n第二行")];
        let first = append(&mut db, "A", false, None, &history).unwrap();
        history.push(Message::new("Codex", "**Iq** 和 $x^2$ 100%"));
        let saved = append(&mut db, "A", false, Some(first), &history).unwrap();
        assert_eq!(saved, (first.0, 2));
        append(&mut db, "A", true, None, &[Message::new("我", "驱动")]).unwrap();
        append(&mut db, "B", false, None, &[Message::new("我", "保密")]).unwrap();
        drop(db);
        let db = Connection::open(&file).unwrap();
        init(&db).unwrap();
        let found = search(&db, "A", "iq", 0, false).unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].title, "上次的波形");
        assert_eq!(found[0].count, 2);
        assert_eq!(search(&db, "A", "%", 0, false).unwrap().len(), 1);
        assert!(search(&db, "A", "保密", 0, false).unwrap().is_empty());
        assert!(read(&db, "B", first.0).unwrap().is_empty());
        assert_eq!(read(&db, "A", first.0).unwrap(), history);
    }

    #[test]
    fn stale_cursors_do_not_overwrite_another_window() {
        let mut db = Connection::open_in_memory().unwrap();
        init(&db).unwrap();
        let start = vec![Message::new("我", "最初的问题")];
        let saved = append(&mut db, "A", false, None, &start).unwrap();
        let mut a = start.clone();
        a.push(Message::new("Codex", "1"));
        let mut b = start;
        b.push(Message::new("Codex", "2"));
        let first = append(&mut db, "A", false, Some(saved), &a).unwrap();
        let other = append(&mut db, "A", false, Some(saved), &b).unwrap();
        assert_ne!(first.0, other.0);
        assert_eq!(read(&db, "A", first.0).unwrap(), a);
        assert_eq!(read(&db, "A", other.0).unwrap(), b);
    }

    #[test]
    fn continuation_is_bounded_and_omits_local_notices() {
        let previous = vec![
            Message::new("我", "旧提问"),
            Message::new("Codex", "甲".repeat(10000)),
            Message::new("提示", "本地错误"),
            Message::new("我", "最近"),
        ];
        let prompt = continued_prompt(&previous, "当前问题");
        assert!(!prompt.contains("旧提问") && !prompt.contains("本地错误"));
        assert!(prompt.contains("最近") && prompt.ends_with("当前问题"));
        assert_eq!(prompt.matches('甲').count(), 7998);
    }
}
