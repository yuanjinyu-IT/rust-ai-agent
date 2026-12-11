use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::Value;
use crate::agent::ExecutionContext;

use crate::tools::file_list::execute::list;
use crate::tools::tool::Tool;



/// file_list 工具的参数
#[derive(Debug, Deserialize, JsonSchema)]
pub struct ListFilesArgs{
    /// 指定路径
    /// 默认为 "." 代表当前路径
    #[serde(default="default_path")]
    pub path: String,
}


fn default_path()->String{
    ".".to_string()
}


pub struct ListFileTool;


#[async_trait::async_trait]
impl Tool for ListFileTool {
    fn name(&self) -> &str {
        "list_files"
    }

    fn description(&self) -> &str {
        "List files and directories at a given path, directories listed first."
    }

    fn parameters(&self) -> Value {
        serde_json::to_value(schemars::schema_for!(ListFilesArgs)).expect("schema is always serializable")
    }

    async fn execute(&self, args_json: &str, _context: &ExecutionContext) -> anyhow::Result<String> {
        let args: ListFilesArgs = serde_json::from_str(args_json)?;
        match list(&args.path) {
            Ok(listing) => Ok(listing),
            /*  我现在觉得，这里应该返回的是 Err 了
                    这里返回 Err 并不会导致程序结束
                    因为在 runtime.rs 当中处理这个问题了 */
            Err(err) => Ok(format!("Error: {err}")),
        }
    }
}