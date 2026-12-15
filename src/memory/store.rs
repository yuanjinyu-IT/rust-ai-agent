//! 利用 `sqlite` 数据库来存储产生的 TaskMemory
//! 
//! ## 提前说明：
//! - 这里使用 sqlite 数据库是简化实现。
//! - 以及不使用向量数据库，而是使用 sqlite 数据库表当中的一个字段来直接存储向量化后的向量数据也是简化实现
//! - 其实还有一个全表查询的操作，也是简化实现，只能适用于数据量小的情况

use rusqlite::Connection;
use std::sync::Mutex;

use crate::{memory::task_memory::TaskMemory, search::similarity::cosine_similarity};



/// 进行长期记忆存储的结构体
/// 
/// 
/// 用 Mutex 包裹 Connection：rusqlite::Connection 内部用 RefCell
/// 做单线程内部可变性，天生不满足 Sync。Tool trait 要求
/// `Send + Sync`（因为要塞进 Box<dyn Tool> 在多线程 runtime 里跑），
/// Mutex<T> 只要 T: Send 就自动是 Sync，Connection 本身是 Send 的，
/// 包一层就能满足这个约束。
/// 
/// 
/// 上面这段话还是能看懂的，只是不记得 Mutex<T> 对于 T: Send 就是 Sync 的这一点了
/// 没有记忆的那么清楚，但还是能理解的
pub struct TaskMemoryStore {
    /// 到数据库的连接
    conn: Mutex<Connection>,
}

impl TaskMemoryStore {
    
    /// 打开数据库当中的表
    /// 这样写是因为 sqlite 数据库的存储就是一个磁盘文件
    pub fn open(path: &str) -> anyhow::Result<Self> {

        // 创建连接
        let conn = Connection::open(path)?;

        // 加载表
        Self::init_schema(&conn)?;

        Ok(
            Self{
                conn: Mutex::new(conn)
            }
        )
    }


    /// 加载表格式
    /// 
    /// embedding_text 的内容是 TaskMemory.task_summary
    /// embedding 的内容是 embedding_text 向量化后的结果（只不过以字符串类型进行存储） 
    pub fn init_schema(conn: &Connection) -> anyhow::Result<()> {
        
        // .execute_batch() 能一下执行多个 sql 语句
        // embedding_text 是用来进行 类似向量化检索那样的的文本
        // 在 TaskMemory 当中说了，它是 "Task: {task_summary}"
        // embedding 就是向量化数字，只不过以文本的形式来存储了
        // 简化实现嘛
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS task_memories (
                id TEXT PRIMARY KEY,
                task_summary TEXT NOT NULL,
                approach TEXT NOT NULL,
                final_answer TEXT NOT NULL,
                is_correct INTEGER NOT NULL,
                error_analysis TEXT,
                embedding_text TEXT NOT NULL, 
                embedding TEXT NOT NULL,
                created_at INTEGER NOT NULL
            );",

        )?;

        Ok(())
    }


    /// 新增一条数据
    pub fn add(&self, id: &str, memory: &TaskMemory, embedding: &[f32]) -> anyhow::Result<()> {
        
        // 利用 serde_json 库，将其转为 string 方便后续存储
        let embedding_json = serde_json::to_string(embedding)?;

        let conn = self
            .conn
            .lock()
            .map_err(|_| anyhow::anyhow!("task memory store mutex poisoned"))?;

        // 执行 sql 语句
        // 这里的 ?number 应该是位置参数的意思
        // 通过 rusqlite::params! 来传递参数
        conn.execute(" INSERT INTO task_memories 
            (id, task_summary, approach, final_answer, is_correct, error_analysis, embedding_text, embedding, created_at)
            VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)", 

            rusqlite::params![
                id,
                memory.task_summary,
                memory.approach,
                memory.final_answer,
                memory.is_correct as i64,
                memory.error_analysis,
                memory.to_embedding_text(),
                embedding_json,
                chrono::Utc::now().timestamp(),
            ])?;
        
        Ok(())
    }


    /// 查询指定数据
    /// 
    /// 这里需要和我们想要实现的功能相关。
    /// 
    /// 我们希望的是利用 sqlite 来代替向量数据库，将 Agent 的输入和过往的历史经验进行检索匹配，得到相关的记忆可以使用
    /// 或者是我们判断新生成的记忆是否应当入库（判重）。
    /// 
    /// 在逻辑上都是类似的，利用向量来查相关数据，然后返回结果
    /// 
    /// 因此操作的理应上还是向量，只不过我们是将向量（f64切片）以 TEXT 形式存储了
    pub fn query(
        &self,
        query_embedding: &[f32],
        top_k: usize,
    ) -> anyhow::Result<Vec<(f32, TaskMemory)>> {

        // 检查一下
        if top_k == 0 {
            return Ok(Vec::new());
        }

        // 获取连接
        let conn = self
            .conn
            .lock()
            .map_err(|_| anyhow::anyhow!("task memory store mutex poisoned"))?;

        // 提前构造 sql语句
        let mut statement = conn.prepare(
            "SELECT task_summary, approach, final_answer, is_correct, error_analysis, embedding
             FROM task_memories",
        )?;

        // ====== 全量查询 ======
        // 
        // 得到全部记忆（TaskMemory, embedding）
        // 这里的 embedding 是向量数据（字符串类型存储）
        let raw_rows: Vec<(TaskMemory, String)> = statement
            // 这里的数字，也是 rusqlite 的用法
            // 查询后 map
            // 很好理解
            .query_map([], |row |{
                let is_correct: i64 = row.get(3)?;
                Ok((
                    TaskMemory{
                        task_summary: row.get(0)?,
                        approach: row.get(1)?,
                        final_answer: row.get(2)?,
                        is_correct: is_correct != 0,
                        error_analysis: row.get(4)?,
                    },
                    row.get::<_, String>(5)?,
                ))

            })?
            .collect::<Result<Vec<_>,_>>()?;

        
        // 再转为向量类型
        let rows: Vec<(TaskMemory, Vec<f32>)> = raw_rows
            .into_iter()
            // 这里又利用 serde_json 库当中的 from_str() 将字符串类型再转为 Vec<f32>（浮点数数组）
            .filter_map(|(mem,embedding_json)| {
                match serde_json::from_str::<Vec<f32>>(&embedding_json) {
                    Ok(embedding) => Some((mem,embedding)),
                    Err(e) => {
                        tracing::warn!("skipping memory weith corrupt embedding: {e}");
                        None
                    }
                }
            })
            .collect();

        // 将每个 TaskMemory 的向量和输入的向量计算相似度
        // 并收集结果
        let mut scored: Vec<(f32, TaskMemory)> = rows
            .into_iter()
            .map(|(mem,emb)| (cosine_similarity(query_embedding, &emb),mem))
            .collect();
        
        // “反向排序”
        // 我不解释了
        // 值越大，越靠前
        scored.sort_by(|a,b| b.0.total_cmp(&a.0) );
        
        // 截取结果
        scored.truncate(top_k);

        Ok(scored)
    }


}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_memory(summary: &str) -> TaskMemory {
        TaskMemory {
            task_summary: summary.to_string(),
            approach: "used calculator".to_string(),
            final_answer: "42".to_string(),
            is_correct: true,
            error_analysis: None,
        }
    }

    #[test]
    fn add_and_query_roundtrip() -> anyhow::Result<()> {
        // 这个 ":memory:" 代表的是，在内存当中开一个数据库文件
        // 执行完就没了！属于是特殊符号了
        let store = TaskMemoryStore::open("memory.db")?;

        store.add("mem-1", &sample_memory("圆的面积怎么算"), &[1.0, 0.0, 0.0])?;
        store.add("mem-2", &sample_memory("苹果有多少种"), &[0.0, 1.0, 0.0])?;

        let results = store.query(&[0.9, 0.1, 0.0], 1)?;

        assert_eq!(results.len(), 1);
        assert_eq!(results[0].1.task_summary, "圆的面积怎么算");
        Ok(())
    }

    #[test]
    fn query_on_empty_store_returns_empty() -> anyhow::Result<()> {
        let store = TaskMemoryStore::open(":memory:")?;
        let results = store.query(&[1.0, 0.0], 5)?;
        assert!(results.is_empty());
        Ok(())
    }
}