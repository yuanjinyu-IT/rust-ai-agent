//! 将文件解压缩的工具

use std::{
    fs, io,
    path::{Path, PathBuf},
};

use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::Value;

use crate::{agent::ExecutionContext, tool::Tool};



/// 解压缩工具
pub struct UnzipFileTool;


/// 解压缩工具需要的参数
#[derive(Debug, Deserialize, JsonSchema)]
#[schemars(description = "Arguments for the unzip_file tool.")]
pub struct UnzipFileArgs {
    /// zip 文件路径
    #[schemars(
        description = "Path to the .zip archive to extract. The file must exist and be readable."
    )]
    pub zip_path: String,

    /// 解压到的地方
    #[serde(default)]
    #[schemars(
        description = "Directory to extract into. If omitted, extracts next to the zip file using the zip path with its extension stripped (e.g. 'foo.zip' -> 'foo/'). Directories are created if missing."
    )]
    pub extract_to: Option<String>,
}

/// 解压缩函数实现
pub fn unzip(zip_file_path: &str, extract_to: Option<&str>) -> anyhow::Result<String> {
    // 判断 zip 文件路径是否存在
    let zip_file_path = Path::new(zip_file_path);
    if !zip_file_path.exists() {
        anyhow::bail!("File not found: {}", zip_file_path.display());
    }

    // 获取解压到的文件路径
    // 若不存在，就使用当前路径
    // 使用 PathBuf 代表拥有所有权的路径
    let extract_to: PathBuf = match extract_to {
        Some(dir) => PathBuf::from(dir),
        // with_extension("") 使得 Path -> PathBuf
        None => zip_file_path.with_extension(""),
    };

    // 递归创建目标路径的所有父目录
    fs::create_dir_all(&extract_to)?;

    let file = fs::File::open(zip_file_path)?;
    // zip 库当中的 zip 文件读取器
    let mut archive = zip::ZipArchive::new(file)?;
    
    // 用于收集结果
    let mut names = Vec::with_capacity(archive.len());


    for i in 0..archive.len() {
        // 获取 zip 文件当中的每个条目
        let mut entry = archive.by_index(i)?;
        
        // ========================================
        // 修复一下 Zip Slip
        // 核心就是为了避免 zip 文件当中的条目，其文件名是一个绝对路径！如果是一个绝对路径的话，那么直接使用 join() 就会导致覆盖掉原来的前缀！
        // 导致发生穿越！
        // 
        // 解决思路就是，文件名不能是绝对路径，也不能带有相对路径表示法当中指向父级目录的组件（比如 ./ 或者是 ../）
        // 核心目的就是为了防止通过文件名的形式穿越
        // ========================================
        
        let name = entry.name();
        let rel = Path::new(name);
        if rel.is_absolute()
            || rel.components().any(|c| matches!(
                c,
                std::path::Component::ParentDir
                | std::path::Component::Prefix(_)
                | std::path::Component::RootDir
            ))
        {
            anyhow::bail!("Refusing unsafe path in zip: {name}");
        }


        // 获得输出路径
        // （此时就可以安全 join 了）
        let out_path = extract_to.join(entry.name());
        
        names.push(name.to_string());

        if entry.is_dir() {
            // 若当前条目为目录
            
            // 递归创建所有目录（包括父目录）
            fs::create_dir_all(out_path)?;
        } else {
            // 若为文件

            // 条目自身可能嵌套多层，父目录不存在时 create 会失败
            // 因此先检查这个条目是否有嵌套存在，若存在就需要创建
            // 原来的 unzip 函数是实现了这点的，重构后的貌似没有，自己补上
            if let Some(parent) = out_path.parent() {
                fs::create_dir_all(parent)?;
            }
            
            let mut out_file = fs::File::create(&out_path)?;
            io::copy(&mut entry, &mut out_file)?;
        }
    }

    // 总结文本
    let mut summary = format!(
        "Extracted {} files to {}/\n\nContents:\n",
        names.len(),
        extract_to.display()
    );
    for name in names.iter().take(20) {
        summary.push_str(&format!("{}\n", name));
    }
    if names.len() > 20 {
        summary.push_str(&format!("  ... and {} more files\n", names.len() - 20));
    }

    Ok(summary)
}





#[async_trait::async_trait]
impl Tool for UnzipFileTool {
    fn name(&self) -> &str {
        "unzip_file"
    }

    fn description(&self) -> &str {
        "Extract a zip archive so its contents can be explored with list_files and read_file."
    }

    fn parameters(&self) -> Value {
        serde_json::to_value(schemars::schema_for!(UnzipFileArgs))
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
        let args: UnzipFileArgs = serde_json::from_str(args_json)?;
        match unzip(&args.zip_path,args.extract_to.as_deref()) {
            Ok(summary) => Ok(summary),
            // 和 delete_file 那里的一样
            Err(err) => Err(anyhow::anyhow!("Error: {err}"))
        }
    }
}


#[cfg(test)]
mod tests{
    use crate::tool::file::unzip::unzip;


    #[test]
    fn test_unzip() {
        // 自行准备数据
        let zip_file_path = r#"D:\XuStudyRust\rust-ai-agent\TEST-DATA\zipzipzip-1.zip"#;
        let result = unzip(zip_file_path, None).unwrap();
        println!("{}",result);

    }
}