//! 杨旭老师的测试 memory 的代码
//!
//! 手动存储记忆

use std::sync::Arc;

use rust_ai_agent::{
    agent::{
        callback::before_llm_callback::{
            context_optimizer::ContextOptimizer, memory_injection::MemoryInjectionCallback,
        },
        event::{AgentEvent, ContentItem, Message},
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
    // 加载环境变量
    dotenvy::dotenv()?;

    // 初始化日志系统
    tracing_subscriber::fmt()
        .with_target(false)
        .with_max_level(tracing::Level::INFO)
        .init();

    // 每次从空库开始，确保结果才可重复
    let _ = std::fs::remove_file(DB_PATH);

    // 创建长期记忆管理器
    let memory_manager = Arc::new(TaskMemoryManager::new(
        DB_PATH,
        DEEPSEEK_FLASH,
        QWEN_3_7_TEXT_EMBEDDING,
    )?);

    // 构建工具箱
    let mut toolbox = build_toolbox().await?;

    // 将 final_answer 工具加入
    // 需要指定泛型类型
    toolbox.insert(
        FINAL_ANSWER_TOOL_NAME.to_owned(),
        Box::new(FinalAnswerTool::<TextAnswer>::new()), // 在这里用到 TextAnswer 了
    );

    // 将召回记忆工具加入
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
    // 记忆注入在 ContextOptimizer 之前
    // （我觉得是一个逻辑流程上的安排，即便在之后的话，也不会产生什么影响的，两者的作用范围互不干扰）
    .with_before_llm_callbacks(Arc::new(MemoryInjectionCallback::new(
        memory_manager.clone(),
    )))
    .with_before_llm_callbacks(Arc::new(
        ContextOptimizer::new(DEEPSEEK_FLASH).with_token_threshold(1000),
    ));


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
    
    // 看看执行上下文吧
    tracing::info!("\n\n======\n检查一下执行上下文：\n{:#?}",result.context);

    // ============================================================
    // STEP 2: 追加对错反馈,保存记忆
    // 因为没有生成逻辑，所以需要主动保存
    // ============================================================

    println!("\n========== STEP 2: 保存记忆 ==========\n");

    let mut events = result.context.session.events.clone();
    events.push(AgentEvent::new(
        result.context.execution_id.clone(),
        "user",
        vec![ContentItem::Message(Message::new(
            "user".to_string(),
            "[家长反馈] 答对了,正确答案是 78.5 平方厘米,方法是先把直径除以 2 得到半径,再用 π r²。"
                .to_string(),
                None,
        ))],
    ));

    // 保存

    let saved = memory_manager.save(&events).await?;
    println!("第一次 save: {saved:?}   (期望 Some(id))");

    let saved_again = memory_manager.save(&events).await?;
    println!("第二次 save: {saved_again:?}   (期望 None,被查重跳过)");

    // ============================================================
    // STEP 3: 直接检索,验证记忆确实存进去了
    // ============================================================
    println!("\n========== STEP 3: 直接检索 ==========\n");

    let found = memory_manager
        .search("半径是 3 厘米的圆,面积多少?", 3)
        .await?;
    println!("检索到 {} 条", found.len());
    for mem in &found {
        println!("{mem:#?}");
    }

    // ============================================================
    // STEP 4: 新会话,问类似的题,看有没有自动注入
    // ============================================================
    println!("\n========== STEP 4: 新会话问类似的题 ==========\n");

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
