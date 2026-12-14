//! 会话管理器

use std::{collections::HashMap, sync::Mutex};

use crate::session::model::Session;


/// 会话管理器的 trait
/// 方便扩展
#[async_trait::async_trait]
pub trait SessionManager: Send + Sync {
    /// 创建会话
    async fn create(&self, session_id: &str, user_id: Option<&str>) -> anyhow::Result<Session>;
    /// 得到会话
    /// 这里 Result<Option<T>> 很合理
    /// 如果是数据库连接的话，那么 Ok(None) 就可以代表数据库成功，但是会话不存在
    async fn get(&self, session_id: &str) -> anyhow::Result<Option<Session>>;
    /// 保存会话（新增/更新）
    async fn save(&self, session: Session) -> anyhow::Result<()>;
    /// 创建/得到 会话
    async fn get_or_create(
        &self,
        session_id: &str,
        user_id: Option<&str>,
    ) -> anyhow::Result<Session>;
}


/// 数据存到内存当中的会话管理器
pub struct InMemorySessionManager {
    pub sessions: Mutex<HashMap<String, Session>>,
}

impl InMemorySessionManager {
    pub fn new() -> Self {
        InMemorySessionManager {
            sessions: Mutex::new(HashMap::new()),
        }
    }
}

impl Default for InMemorySessionManager {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait::async_trait]
impl SessionManager for InMemorySessionManager {
    async fn create(&self, session_id: &str, user_id: Option<&str>) -> anyhow::Result<Session> {
        let mut guard = self.sessions.lock().unwrap();
        match guard.entry(session_id.to_owned()) {
            std::collections::hash_map::Entry::Occupied(_) => {
                anyhow::bail!("session already exists: {session_id}")
            }
            std::collections::hash_map::Entry::Vacant(entry) => {
                let session = Session::new(session_id.to_owned(), user_id.map(str::to_owned));
                entry.insert(session.clone());
                Ok(session)
            }
        }
    }

    async fn get(&self, session_id: &str) -> anyhow::Result<Option<Session>> {
        Ok(self.sessions.lock().unwrap().get(session_id).cloned())
    }

    async fn save(&self, session: Session) -> anyhow::Result<()> {
        let mut guard = self.sessions.lock().unwrap();
        // insert() 的逻辑是，如果没有就插入，如果有就更新
        // 符合 save 的要求
        guard.insert(session.session_id.clone(), session);
        Ok(())
    }

    async fn get_or_create(
        &self,
        session_id: &str,
        user_id: Option<&str>,
    ) -> anyhow::Result<Session> {
        let mut guard = self.sessions.lock().unwrap();
        let session = guard
            .entry(session_id.to_owned())
            .or_insert_with(|| Session::new(session_id.to_owned(), user_id.map(str::to_string)))
            .clone();
        Ok(session)
    }
}
