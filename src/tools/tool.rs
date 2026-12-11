use async_openai::types::chat::{ChatCompletionTool, ChatCompletionTools, FunctionObjectArgs};
use serde_json::Value;

use crate::agent::ExecutionContext;

/// 定义统一的工具 Trait
/// 用于异步调用，必然要实现 Send 和 Sync
#[async_trait::async_trait]
pub trait Tool: Send + Sync {
    
    /// 工具名称
    fn name(&self) -> &str;

    /// 工具描述
    fn description(&self) -> &str;

    /// 工具参数
    /// 返回值为 Json 类型（serde_json 当中的 Value 类型）
    fn parameters(&self) -> Value;


    

    /// 定义工具，返回 ChatCompletionTools
    fn definition(&self) -> anyhow::Result<ChatCompletionTools> {
        let function = FunctionObjectArgs::default()
            .name(self.name())
            .description(self.description())
            .parameters(self.parameters())
            .build()
            .map_err(|e| anyhow::anyhow!("Failed to build tool definition for {} {e}",self.name()))?;

        Ok(ChatCompletionTools::Function(ChatCompletionTool{
            function
        }))
    }

    async fn execute(&self,args_json:&str,context: &ExecutionContext)->anyhow::Result<String>;


    /// 实现 HITL 相关逻辑
    /// 
    /// 工具是否需要确认
    /// 默认实现
    fn requires_confirmation(&self) -> bool {
        false
    }

    /// 实现 HITL 相关逻辑
    /// 
    /// 请求确认消息 模板
    /// 默认实现 
    fn confirmation_message_template(&self) -> &str {
        "The agent wants to execute '{name}' with arguments: '{arguments}'. Do you approve? "
    }

    /// 实现 HITL 相关逻辑
    /// 
    /// 从模板当中 获得 请求确认消息
    /// 默认实现
    fn get_confirmation_message(&self,arguments: &Value) -> String {
        self.confirmation_message_template()
            .replace("{name}", self.name())
            .replace("{arguments}", &arguments.to_string())
    } 
}
