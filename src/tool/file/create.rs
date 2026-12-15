//! `create_file` 创建文件的工具
//!
//! 添加这个工具是因为在 执行上下文瘦身--压缩 当中有这个工具的压缩规则
//! 因此自己补充一下

use std::{fs, io::Write, path::Path};

use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::Value;

use crate::{agent::ExecutionContext, tool::Tool};



const DEFAULT_PREFIX: &'static str = r#"D:\..RUST_AI_AGENT_CREATE\"#;


/// create file 工具的参数
#[derive(Debug, Deserialize, JsonSchema)]
#[schemars(description = "Arguments for the create_file tool.")]
pub struct CreateFileArgs {
    #[schemars(
        description = "Name of the file to create, including the extension (e.g. 'notes.txt'). \
            Must be a plain file name — not a path. It will be joined with a fixed prefix directory."
    )]
    pub file_name: String,

    // 加上 #[serde(default)]
    // 即使不传，也有值 ""
    #[serde(default)]
    #[schemars(
        description = "Text content to write into the new file. If omitted, an empty file is created."
    )]
    pub content: String,
}

pub struct CreateFileTool;


/// 创建文件函数
pub fn create_file(file_name: &str, content: &str) -> anyhow::Result<String> {


    let file_path = Path::new(file_name);
    
    // 先防御一下，传入的只可以是文件名，不能是任何的路径
    // （防御相对路径 和 带目录的相对路径） || 防御绝对路径
    // && 的优先级比 || 高 
    if file_path.is_absolute()  
        ||  ( file_path.is_relative() && file_path.components().count() != 1 ) {
        anyhow::bail!(
            "file_name must be a plain file name without any directory components, got: {file_name}"
        );
    }

    // 拼接文件路径
    let file_path = Path::new(DEFAULT_PREFIX).join(file_path);

    // 递归创建父目录
    if let Some(parent) = file_path.parent() {
        fs::create_dir_all(parent).ok();
    }

    // 创建文件并写入
    let mut file = fs::File::create_new(&file_path)?;
    file.write_all(content.as_bytes())?;

    // 构造返回值
    if !content.is_empty() {
        Ok(format!("File created at {}",file_path.display())) // 确实都应该返回 Ok() 的
    } else {    
        Ok(format!("File created (empty) at {}",file_path.display())) // 确实都应该返回 Ok() 的
    }


}



#[async_trait::async_trait]
impl Tool for CreateFileTool {
    fn name(&self) -> &str {
        "create_file"
    }

    fn description(&self) -> &str {
        "Create a new file with the given content. \
            The file name must include its extension; the file is placed under a fixed prefix directory. \
            Fails if a file with the same name already exists."
    }

    fn parameters(&self) -> Value {
        serde_json::to_value(schemars::schema_for!(CreateFileArgs))
            .expect("schema is always serializable")
    }

    fn requires_confirmation(&self) -> bool {
        true
    }

    async fn execute(&self, args_json: &str, _context: &ExecutionContext) -> anyhow::Result<String> {
        let args: CreateFileArgs = serde_json::from_str(args_json)?;
        match create_file(&args.file_name, &args.content) {
            Ok(result) => Ok(result),
            // 依旧和 delete_file 一样
            Err(err) => Err(anyhow::anyhow!("Error: {err}")),
        }   
    }
}




#[cfg(test)]
mod tests {
    use crate::tool::file::create::create_file;


    #[test]
    fn test_create_file () -> anyhow::Result<()> {

        let file_name = "test.rs";
        let content = r#"fn main() {
            println("Hello,World!");
        }"#;

        let result = create_file(file_name, content)?;

        println!("结果：{result}");

        Ok(())

    }

}