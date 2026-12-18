//! 自己加入 `AfterTaskCallback` 之后的测试函数
//!
//! 当任务完成之后，调用大模型进行记忆的生成

use std::sync::Arc;

use rust_ai_agent::{
    agent::{
        callback::{
            after_task_callback::generate_memory::GenerateMemory,
            before_llm_callback::{
                context_optimizer::ContextOptimizer, memory_injection::MemoryInjectionCallback,
            },
        },
        model::Agent,
    },
    constant::{DEEPSEEK_FLASH, FINAL_ANSWER_TOOL_NAME, QWEN_3_7_TEXT_EMBEDDING},
    llm::llm_answer::TextAnswer,
    memory::memory_manager::TaskMemoryManager,
    tool::{build_toolbox, final_answer::FinalAnswerTool, memory_tool::RecallMemoryTool},
};
use uuid::Uuid;

/// sqlite 数据库文件
const DB_PATH: &str = "memory_test.db";

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    dotenvy::dotenv()?;

    tracing_subscriber::fmt()
        .with_target(false)
        .with_max_level(tracing::Level::INFO)
        .init();

    let _ = std::fs::remove_file(DB_PATH);

    let memory_manager = Arc::new(TaskMemoryManager::new(
        DB_PATH,
        DEEPSEEK_FLASH,
        QWEN_3_7_TEXT_EMBEDDING,
    )?);

    let mut toolbox = build_toolbox().await?;

    // 将 final_answer 工具加入
    // 需要指定泛型类型
    toolbox.insert(
        FINAL_ANSWER_TOOL_NAME.to_owned(),
        Box::new(FinalAnswerTool::<TextAnswer>::new()), // 在这里用到 TextAnswer 了
    );

    // 加入查询记忆工具
    toolbox.insert(
        "recall_memory".to_owned(),
        Box::new(RecallMemoryTool::new(memory_manager.clone())),
    );

    // 组装 Agent
    let agent = Agent::new(
        DEEPSEEK_FLASH,
        vec!["You are a helpful study assistant for children".to_owned()],
        Arc::new(toolbox),
    )
    .with_max_steps(10)
    // 加入记忆注入 Callback
    // 我明白了，MemoryInjection 确实应该在 ContextOptimizer 之前
    // 这样的话，模型能够看到的执行上下文是更加完整一点的上下文
    .with_before_llm_callbacks(Arc::new(MemoryInjectionCallback::new(
        memory_manager.clone(),
    )))
    .with_before_llm_callbacks(Arc::new(
        ContextOptimizer::new(DEEPSEEK_FLASH).with_token_threshold(1000),
    ))
    // 加入任务完成后的回调，来生成记忆
    .with_after_task_callbacks(Arc::new(GenerateMemory::new(memory_manager.clone())));

    // ============================================================
    // STEP 1: 会话 A,做一道题
    // ============================================================
    println!("\n========== STEP 1: 会话 A 做题 ==========\n");

    let session_a = Uuid::new_v4().to_string();

    // 这里没有处理 PendingToolCall 的逻辑
    // 因为不是这里要测试的场景

    let result = agent
        .run_adapt_deepseek::<TextAnswer>(
            "一个圆的直径是 10 厘米,它的面积是多少?(π 取 3.14)",
            &session_a,
            None,
        )
        .await?;

    println!("Result: {result}");

    // ============================================================
    // STEP 2: 新会话,问类似的题,看有没有生成记忆以及自动注入
    // ============================================================
    println!("\n========== STEP 2: 新会话问类似的题 ==========\n");

    let session_b = Uuid::new_v4().to_string();
    let result = agent
        .run_adapt_deepseek::<TextAnswer>(
            "一个圆的直径是 20 厘米,它的面积是多少?(π 取 3.14)",
            &session_b,
            None,
        )
        .await?;
    println!("Result: {result}");

    Ok(())
}
