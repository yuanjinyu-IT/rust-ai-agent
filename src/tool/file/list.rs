//! list_files 工具


use std::{fs, path::Path};

use schemars::JsonSchema;
use serde::Deserialize;

use crate::{agent::ExecutionContext, tool::Tool};


/// list files 工具的参数
#[derive(Debug, Deserialize, JsonSchema)]
#[schemars(description = "Arguments for the list_files tool.")]
pub struct ListFilesArgs {
    /// 文件夹路径
    #[serde(default = "default_path")]
    #[schemars(description = "The directory path to list. Defaults to the current directory '.'.")]
    pub path: String,
}


fn default_path() -> String {
    ".".to_string()
}

/// list files 工具
pub struct ListFilesTool;


/// list files 函数
pub fn list_files(path: &str) -> anyhow::Result<String> {
    
    let path = Path::new(path);

    // 防御编程    
    // 若不存在则报错
    if !path.exists() {
        anyhow::bail!("Path does not exist: {}", path.display());
    }

    // 不是目录也报错
    if !path.is_dir() {
        anyhow::bail!("Path is not a directory: {}", path.display());
    }

    let mut items = Vec::new();
    let mut file_items = Vec::new();

    // 遍历目录当中的每个条目
    // 标准库的使用！
    for entry in fs::read_dir(path)? {
        
        // 看一下官方文档，就知道为什么这里需要这样写了
        let entry = entry?;
        // 获取路径
        let item_path = entry.path();        


        // 将 . 开头的文件忽略
        if item_path
            .file_name()
            .and_then(|n|n.to_str()) // 将 &OsStr 转为 &str（将 操作系统/平台 相关的字符串转化无关的字符串）
            .is_some_and(|name|name.starts_with(".")) // is_some_and() 将 Option<T> 转化为 bool，并对 Some(T) 进行操作
        {
            continue;
        }

        if item_path.is_dir() {
            // 收集目录结果
            items.push(format!("{}/",item_path.display()));

        } else {
            // 收集文件结果
            file_items.push(item_path.display().to_string());
        }

    }

    // 各自结果排序并融合
    items.sort();
    file_items.sort();
    items.extend(file_items);

    let mut result = format!("Directory: {}\n",path.display());
    for item in items {
            result.push_str(&format!("\t{}\n",item));
    }

    Ok(result)

}


#[async_trait::async_trait]
impl Tool for ListFilesTool {
    fn name(&self) -> &str {
        "list_files"
    }

    fn description(&self) -> &str {
        "List files and directories at a given path. Directories are listed first. Entries starting with '.' (hidden files) are omitted."
    }

    fn parameters(&self) -> serde_json::Value {
        serde_json::to_value(schemars::schema_for!(ListFilesArgs))
            .expect("schema is always serializable")
    }

    fn requires_confirmation(&self) -> bool {
        false
    }

    async fn execute(
        &self,
        args_json: &str,
        _context: &ExecutionContext,
    ) -> anyhow::Result<String> {
        let args: ListFilesArgs = serde_json::from_str(args_json)?;
        match list_files(&args.path) {
            Ok(listing) => Ok(listing),
            // 和 delete_file 一样
            Err(err) => Err(anyhow::anyhow!("Error: {err}")),
        }
    }
}


#[cfg(test)]
mod tests {
    use crate::tool::file::list::list_files;




    #[test]
    fn test_list_files() {
        
        let path = r#"D:\XuStudyRust\rust-ai-agent"#;        
        let result = list_files(path).unwrap();
        println!("{}",result);

    }
    
}