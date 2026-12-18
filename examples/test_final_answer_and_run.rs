//! 测试一下 final_answer 工具 和 run 函数的泛型类型是不是需要一致
//! 我觉得是需要的
//! 
//! 解释一下为什么 TestTextAnswer1 不会报错，然而 TestTextAnswer2 会报错
//! 
//! 因为在 Json 结构当中，不会存储顶层类型的名字，比如说类似 TextAnser 这样的结构体，Json 应该是这样的：
//! 
//! ```json
//! {
//!     "text":"模型回复的内容"
//! }
//! ```
//! 
//! 也就是说，是只有子类型的，没有顶层类型名
//! 
//! 那么 TestTextAnswer1 和 TextAnswer 在序列化后的 Json 结构上就是一样！
//! 
//! 这也是为什么 TestTextAnswer2 会报错的原因！

use std::{fmt::Display, sync::Arc};

use rust_ai_agent::{
    agent::model::Agent,
    constant::{DEEPSEEK_FLASH, FINAL_ANSWER_TOOL_NAME},
    llm::llm_answer::TextAnswer,
    tool::{build_toolbox, final_answer::FinalAnswerTool},
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use uuid::Uuid;



/// 这个不会导致报错
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct TestTextAnswer1 {
    pub text: String,
}

impl Display for TestTextAnswer1 {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}",self.text)
    }
}

/// 这个会导致报错
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct TestTextAnswer2 {
    pub content: String,
}

impl Display for TestTextAnswer2 {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}",self.content)
    }
}



#[tokio::main]
async fn main() -> anyhow::Result<()> {
    dotenvy::dotenv()?;

    tracing_subscriber::fmt()
        .with_target(false)
        .with_max_level(tracing::Level::INFO)
        .init();

    let mut toolbox = build_toolbox().await?;

    // ================================
    // 将 final_answer 工具加入
    // 需要指定泛型类型
    // 这里是 TextAnswer 
    // ================================
    toolbox.insert(
        FINAL_ANSWER_TOOL_NAME.to_owned(),
        Box::new(FinalAnswerTool::<TextAnswer>::new()), // 在这里用到 TextAnswer 了
    );

    // 组装 Agent
    let agent = Agent::new(
        DEEPSEEK_FLASH,
        vec!["You are a helpful study assistant for children".to_owned()],
        Arc::new(toolbox),
    )
    .with_max_steps(10);

    let session = Uuid::new_v4().to_string();

    // 这里没有处理 PendingToolCall 的逻辑
    // 因为不是这里要测试的场景
    

    // ===================================
    // 这里是 TestTextAnswer 应该会报错
    // ===================================


    let result = agent
        .run_adapt_deepseek::<TestTextAnswer1>(
            "一个圆的直径是 10 厘米,它的面积是多少?(π 取 3.14)",
            &session,
            None,
        )
        .await?;

    println!("Result1: {result}");


    let result = agent
        .run_adapt_deepseek::<TestTextAnswer1>(
            "一个圆的直径是 10 厘米,它的面积是多少?(π 取 3.14)",
            &session,
            None,
        )
        .await?;


    println!("Result2: {result}");

    Ok(())
}
