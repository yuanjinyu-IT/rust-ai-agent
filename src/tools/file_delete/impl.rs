use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::Value;

use crate::{agent::ExecutionContext, tools::tool::Tool};

/// 删除文件工具的参数
#[derive(Debug, Deserialize, JsonSchema)]
pub struct DeleteFileArgs {
    /// 待文件路径
    pub file_path: String,
}


pub struct DeleteFileTool;

#[async_trait::async_trait]
impl Tool for DeleteFileTool {
    fn name(&self) -> &str {
        "delete_file"
    }

    fn description(&self) -> &str {
        "Deletes a file. This action cannot be undone."
    }

    fn parameters(&self) -> Value {
        serde_json::to_value(schemars::schema_for!(DeleteFileArgs)).expect("schema is always serializable")
    }

    async fn execute(
        &self,
        args_json: &str,
        _context: &ExecutionContext,
    ) -> anyhow::Result<String> {
        let args: DeleteFileArgs = serde_json::from_str(args_json)?;
        tracing::info!("🗑️  Attempting to delete: {}", args.file_path);
        // 使用标准库 fs 模块当中的函数来删除文件
        match std::fs::remove_file(&args.file_path) {
            Ok(()) => {
                tracing::info!("✅ Deleted: {}", args.file_path);
                Ok(format!("File {} has been deleted.", args.file_path))
            },
            Err(e) => {
                tracing::error!("❌ Failed to delete {}: {e}", args.file_path);
                /*  我现在觉得，这里应该返回的是 Err 了
                    这里返回 Err 并不会导致程序结束
                    因为在 runtime.rs 当中处理这个问题了 */
                Err(anyhow::anyhow!("Failed to delete {}: {e}", args.file_path))
            }
        }
    }
}
