use crate::{agent::ExecutionContext, tools::tool::Tool};
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::Value;
use crate::tools::file_unzip::execute::unzip;



/// 解压缩工具需要的参数
#[derive(Debug, Deserialize, JsonSchema)]
pub struct UnzipFileArgs{
    
    /// 待解压缩文件的路径
    pub zip_path: String,

    /// 解压到的路径
    pub extract_to: Option<String>,

}


pub struct UnzipFileTool;

#[async_trait::async_trait]
impl Tool for UnzipFileTool{

    fn name(&self) -> &str{
        "unzip_file"
    }

    fn description(&self) -> &str{
        "Extract a zip archive so its contents can be explored with list_files and read_file."
    }

    fn parameters(&self) -> Value{
        // 得到参数的 JsonSchema 形式
        serde_json::to_value(schemars::schema_for!(UnzipFileArgs))
            .expect("schema is always serializable")
    }

    async fn execute(
        &self,
        args_json: &str,
        _context: &ExecutionContext
    ) -> anyhow::Result<String>{

        let args: UnzipFileArgs = serde_json::from_str(args_json)?;

        match unzip(&args.zip_path,args.extract_to.as_deref()){

            Ok(summary) => Ok(summary),
            // 还是要返回 Ok(string)
            // 避免程序走到这里的时候结束

            /*  我现在觉得，这里应该返回的是 Err 了
                    这里返回 Err 并不会导致程序结束
                    因为在 runtime.rs 当中处理这个问题了 */
            Err(err) => Ok(format!("Error:{err}"))
        }

    }

}