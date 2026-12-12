//! 读取文本类型文件的函数

use std::fs;

pub fn read_text_file(
    file_path: &str,
    start_line: usize,
    end_line: Option<usize>,
) -> anyhow::Result<String> {

    // 读取内容
    let content = fs::read_to_string(file_path)?;
    
    // 收集每行
    let lines: Vec<&str> = content.lines().collect();

    // 安全减法
    // 数组索引是从 0 开始的，因此减一
    let start = start_line.saturating_sub(1); 
    // 如果 end 有值，一定要比 lines.len() 小
    // 如果没有值，默认读到最后
    let end = end_line.unwrap_or(lines.len()).min(lines.len()); 

    // 其实这里可以删除，因为外层函数已经检查过了
    if start >= end {
        // 这里还是和 delete_file 一样的逻辑
        return Err(anyhow::anyhow!("The start_line must be less than the end_line."));
    }

    let mut result = Vec::new();
    for (offset,line) in lines[start..end].iter().enumerate() {
        let line_number = start + offset + 1;
        result.push(format!("{:>4} | {}",line_number,line.trim_end()));
    }

    Ok(result.join("\n")) // 这个函数方便啊哈哈
}