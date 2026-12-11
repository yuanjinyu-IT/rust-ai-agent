use schemars::schema_for;
use serde_json::Value;

use crate::{
    agent::ExecutionContext,
    tools::{
        tool::Tool,
        web_search::execute::{WebSearchArgs, search_web},
    },
};

pub struct WebSearchTool;

#[async_trait::async_trait]
impl Tool for WebSearchTool {
    fn name(&self) -> &str {
        "web_search"
    }

    fn description(&self) -> &str {
        "Search the web for current information on a given query"
    }

    fn parameters(&self) -> Value {
        serde_json::to_value(schema_for!(WebSearchArgs))
            .expect("Failed to serialize WebSearchArgs schema")
    }

    async fn execute(
        &self,
        args_json: &str,
        _context: &ExecutionContext,
    ) -> anyhow::Result<String> {
        let args: WebSearchArgs = serde_json::from_str(args_json)?;

        match search_web(args).await {
            // 返回的是 Json 结构的 Rust 中的字符串类型
            Ok(output) => Ok(serde_json::to_string_pretty(&output)?),
            // 在失败的时候还是要返回 Ok，要让 LLM 知道错误信息

            /*  我现在觉得，这里应该返回的是 Err 了
                    这里返回 Err 并不会导致程序结束
                    因为在 runtime.rs 当中处理这个问题了 */
            Err(err) => Ok(format!("Error :{err}")),
        }
    }
}
