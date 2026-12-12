//! 读取文件的通用内容，进行顶层封装
//! 根据文件类型不同，具体实现也不同

use std::path::Path;

use schemars::JsonSchema;
use serde::Deserialize;

use crate::{
    agent::ExecutionContext,
    tool::{
        Tool,
        file::read::{
            csv_file::read_csv, spreadsheet::read_spreadsheet, text_file::read_text_file,
        },
    },
};

pub mod csv_file;
pub mod spreadsheet;
pub mod text_file;

/// 读取文件工具的参数
#[derive(Debug, Deserialize, JsonSchema)]
#[schemars(description = "Arguments for the read_file tool.")]
pub struct ReadFileArgs {
    #[schemars(
        description = "Path to the file to read. \
            Supported: common text/source/config files (returned with line numbers), \
            CSV (returned as a markdown table), and Excel xlsx/xls (returned as markdown tables, one per sheet). \
            Other file types are rejected. The file must exist."
    )]
    pub file_path: String,

    #[serde(default = "default_start")]
    #[schemars(
        description = "The line to start reading from, 1-based. Defaults to 1. \
            Only applies to text files; ignored for CSV/Excel."
    )]
    pub start_line: usize,

    #[serde(default)]
    #[schemars(
        description = "The line to stop reading at, inclusive, 1-based. \
            If omitted, reads to the end of the file. \
            Must not be less than start_line. \
            Only applies to text files; ignored for CSV/Excel."
    )]
    pub end_line: Option<usize>,
}

fn default_start() -> usize {
    1
}

pub struct ReadFileTool;

#[async_trait::async_trait]
impl Tool for ReadFileTool {
    fn name(&self) -> &str {
        "read_file"
    }

    fn description(&self) -> &str {
        "Read a file and return its contents. \
        Common text, source-code, markup and config files are returned with line numbers; \
        use start_line/end_line (1-based, inclusive) to limit the range. \
        CSV and Excel (xlsx/xls) files are returned as markdown tables, \
        and the line-range arguments are ignored for them. \
        Other file types are rejected."
    }

    fn parameters(&self) -> serde_json::Value {
        serde_json::to_value(schemars::schema_for!(ReadFileArgs))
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
        let args: ReadFileArgs = serde_json::from_str(args_json)?;
        read_file(&args.file_path, args.start_line, args.end_line)
    }
}

const TEXT_EXTENSIONS: &[&str] = &[
    // 纯文本 / 文档
    "txt",
    "md",
    "markdown",
    "rst",
    "log",
    "text",
    // 代码
    "rs",
    "py",
    "js",
    "ts",
    "jsx",
    "tsx",
    "go",
    "java",
    "kt",
    "kts",
    "c",
    "h",
    "cpp",
    "cc",
    "hpp",
    "cs",
    "rb",
    "php",
    "swift",
    "scala",
    "sh",
    "bash",
    "zsh",
    "fish",
    "ps1",
    "bat",
    // 标记 / 配置 / 数据
    "json",
    "jsonc",
    "yaml",
    "yml",
    "toml",
    "ini",
    "cfg",
    "conf",
    "xml",
    "html",
    "htm",
    "css",
    "scss",
    "sass",
    "less",
    "sql",
    "graphql",
    "proto",
    // 其他
    "lock",
    "gitignore",
    "env",
    "properties",
    "dockerfile",
    "",
];

const SPREADSHEET_EXTENSIONS: &[&str] = &["xlsx", "xls"];

pub fn read_file(
    file_path: &str,
    start_line: usize,
    end_line: Option<usize>,
) -> anyhow::Result<String> {
    let path = Path::new(file_path);

    // 若不存在，直接返回错误
    // 这里返回错误是对的，这样和 delete_file 的逻辑一样
    if !path.exists() {
        anyhow::bail!("Path does not exist: {}", path.display());
    }

    // 存在但不是普通文件（目录、设备等）→ 给出更准确的错误
    if !path.is_file() {
        anyhow::bail!("Not a regular file: {}", path.display());
    }

    // ---- 行号边界校验 ----
    
    if start_line == 0 {
        anyhow::bail!("start_line must be at least 1 (1-based)");
    }

    if let Some(end) = end_line {
        if start_line > end {
            anyhow::bail!(
                "start_line ({start_line}) must not be greater than end_line ({end})"
            );
        }
    }



    let ext = path
        .extension()
        .and_then(|ext| ext.to_str()) // 将平台相关字符串转化为 &str
        .unwrap_or("")
        .to_lowercase();

    // 根据扩展类型，走不同的函数
    if TEXT_EXTENSIONS.contains(&ext.as_str()) {
        read_text_file(file_path, start_line, end_line)
    } else if ext == "csv" {
        read_csv(file_path)
    } else if SPREADSHEET_EXTENSIONS.contains(&ext.as_str()) {
        read_spreadsheet(file_path)
    } else {
        anyhow::bail!("Unsupported file type: {}", path.display());
    }
}
