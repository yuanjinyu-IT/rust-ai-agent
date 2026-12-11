use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::Value;


use crate::{agent::ExecutionContext, tools::tool::Tool};
use crate::tools::read_image::execute::analyze_image;


/// 读图片工具需要的参数
#[derive(Debug, Deserialize, JsonSchema)]
pub struct ReadImageArgs{

    /// 图片路径
    pub file_path: String,

    /// 提问的问题
    pub query: String,
}


/// 读图工具的结构体
pub struct ReadImageTool{

    /// 指定使用的视觉模型
    model: String,
}

impl ReadImageTool{
    
    // 依旧使用 impl Into<String>
    // 方便进行类型转换
    pub fn new(model: impl Into<String>) -> Self{
        Self{
            model: model.into()
        }
    }
}


#[async_trait::async_trait]
impl Tool for ReadImageTool {
fn name(&self) -> &str {
        "read_image"
    }

    fn description(&self) -> &str {
        "Analyze an image file with a vision model to answer a question about what it shows."
    }

    fn parameters(&self) -> Value {
        serde_json::to_value(schemars::schema_for!(ReadImageArgs)).expect("schema is always serializable")
    }

    async fn execute(&self, args_json: &str, _context: &ExecutionContext) -> anyhow::Result<String> {
        let args: ReadImageArgs = serde_json::from_str(args_json)?;
        match analyze_image(&args.file_path, &args.query, &self.model).await {
            Ok(answer) => Ok(answer),
            /*  我现在觉得，这里应该返回的是 Err 了
                    这里返回 Err 并不会导致程序结束
                    因为在 runtime.rs 当中处理这个问题了 */
            Err(err) => Ok(format!("Error: {err}")),
        }
    }
}
