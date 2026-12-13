use std::{
    sync::Arc,
};

use rust_ai_agent::{
    agent::Agent, 
    constant::DEEPSEEK_FLASH,
    tool::build_toolbox,
};



#[tokio::main]
async fn main() -> anyhow::Result<()> {
    dotenvy::dotenv().ok();
    tracing_subscriber::fmt()
        .with_target(false)
        .with_max_level(tracing::Level::WARN)
        .init();

    let toolbox = Arc::new(build_toolbox().await?);

    let instructions = format!(
        r#"你是一个可以调用 expense 工具 和 wikipedia 工具的私人小助手"#
    );

    let agent = Agent::new(DEEPSEEK_FLASH, Some(instructions), toolbox);

    let result = agent.run(Some("首先帮我在 Wiki 上查一下毛主席相关介绍，然后看一下我近几个月的账单情况，两个问题的答案一起回复"), "default", None).await?;
    
    println!("模型回答：\n{:#?}",result);
    

    Ok(())
}

