//! 删除文件工具

use schemars::JsonSchema;
use serde::Deserialize;

use crate::{agent::ExecutionContext, tool::Tool};



/// 删除文件工具的参数
#[derive(Debug, Deserialize, JsonSchema)]
#[schemars(description = "Arguments for the delete_file tool")]
pub struct DeleteFileArgs {
    #[schemars(description = "The file path of file to delete")]
    pub file_path: String,
}

/// 删除文件工具结构体
pub struct DeleteFileTool;


#[async_trait::async_trait]
impl Tool for DeleteFileTool {
    
    fn name(&self) -> &str {
        "delete_file"
    }

    fn description(&self) -> &str {
        "Deletes a file. This action cannot be undone."
    }

    fn parameters(&self) -> serde_json::Value {
        serde_json::to_value(schemars::schema_for!(DeleteFileArgs))
            .expect("schema is always serializable")
    }

    /// 使用 `HITL` 逻辑来判定是否执行
    /// 应该是不用 Callback 逻辑了
    fn requires_confirmation(&self) -> bool {
        true
    }

    fn get_confirmation_message(&self, arguments: &serde_json::Value) -> String {
        // 得到文件路径
        // 先转为定义好的结构体，然后处理 Result
        // 我觉得直接处理 Value 应该也可以
        let file_path = serde_json::from_value::<DeleteFileArgs>(arguments.clone())
            .map(|r|r.file_path)
            .unwrap_or_else(|_|arguments.to_string());

        format!(
            "The agent wants to delete '{file_path}'. \
            This action cannot be undone. Do you approve?"
        )
    }

    async fn execute(
        &self,
        args_json: &str,
        _context: &ExecutionContext,
    ) -> anyhow::Result<String> {
        let args: DeleteFileArgs = serde_json::from_str(args_json)?;
        tracing::info!("🗑️  Attempting to delete: {}", args.file_path);
        
        // 直接使用标准库当中的方法即可
        match std::fs::remove_file(&args.file_path) {
            Ok(()) => {
                tracing::info!("✅ Deleted: {}", args.file_path);
                Ok(format!("File {} has been deleted.", args.file_path))
            },
            Err(e) => {
                tracing::error!("❌ Failed to delete {}: {e}", args.file_path);
                // 我觉得应该这样写，利用 anyhow::anyhow!() 直接抛出错误即可
                // 这样下游才能知道成功了没有！
                Err(anyhow::anyhow!("Failed to delete {}: {e}", args.file_path))
            }
        }
    }
    
}