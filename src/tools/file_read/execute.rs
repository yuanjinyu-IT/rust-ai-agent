use std::{fs, path::Path};
use anyhow::Ok;
use crate::tools::file_read::r#impl::ReadFileArgs;


/// 读取文件内容的执行函数
pub fn read(args: &ReadFileArgs) -> anyhow::Result<String>{

    // 首先得到文件的路径
    let path = Path::new(&args.file_path);

    // 判断是否存在
    if !path.exists(){
        anyhow::bail!("File not found: {}",args.file_path);
    }

    // 提取文件路径上的扩展名
    // 扩展名就是 .rs / .txt 这样的内容
    match path.extension().and_then(|ext|ext.to_str()) { // extension() 返回的是 OsStr 转为 &str
        Some("csv") => read_csv_as_markdown(path), // csv 文件单独处理
        _ => read_text_with_line_numbers(path, args.start_line, args.end_line), // 其余文件都当作文本来阅读了
    }
}


fn read_text_with_line_numbers(path: &Path, start_line: usize, end_line: i64) -> anyhow::Result<String>{

    // 文件当中的内容转为 String
    let content = fs::read_to_string(path)?;

    // 收集每行的结果
    let lines: Vec<&str> = content.lines().collect(); // 应该是 .lines() 迭代的就是 &str 类型吧 
    
    // 确定起始索引
    // start_line 和 end_line 是从 1 开始的
    // 但是在数组当中存储的时候是从 0 开始的
    // 因此需要减一，这里用的是不溢出的减一（牵扯到补码的知识了）
    // 就将其理解为安全减一就行了，usize 类型最小只能减到 0 
    let start_index = start_line.saturating_sub(1);
    
    // 确定最后索引
    let end_index = if end_line < 0 {
        // 如果小于 0 代表读到文件末尾
        lines.len()
    }else{
        // 如果大于 0 则最多读到文件末尾
        // 防御性编程
        (end_line as usize).min(lines.len())
    };


    let mut result = String::new();
    
    // 这里的 get() 是 [T] 切片的方法，很方便啊，可以传入一个 position，也可以传入一个 range，得到的结果还是一个切片
    // 返回值如果为 None 那么传入默认的 &[] 那么循环就不会进行了，返回一个空值，函数结束
    // .iter() 和 .enumerate() 我就不解释了 
    for (offset, line) in lines.get(start_index..end_index).unwrap_or(&[]).iter().enumerate(){
        // 将文本内容和行号拼在一起
        // {:>4} 右对齐四个宽度的意思
        result.push_str(&format!("{:>4} | {}\n",start_index + offset + 1 ,line)); // 这里用 start_index + offset + 1 是对的，因为 start_index 可能不是从 1 开始的
    }

    Ok(result)

}



fn read_csv_as_markdown(path: &Path) -> anyhow::Result<String>{

    // 构造一个读取器
    let mut reader = csv::Reader::from_path(path)?;

    // 得到 csv 文件表头
    let headers = reader.headers()?.clone();

    // 开始拼内容
    let mut table = String::new();
    // 按照 markdown 当中表格的语法来拼接，方便大模型阅读
    // 先拼表头部分
    table.push_str(&format!("| {} |\n",headers.iter().collect::<Vec<_>>().join(" | "))); // 迭代一个一个单元格
    table.push_str(&format!("| {}\n", "---|".repeat(headers.len()))); // 哎呦我擦，真小巧啊哈哈哈
    
    // 再拼表格当中具体的记录
    // 应该是按行迭代了，因为一行代表一个记录嘛
    for record in reader.records(){
        let record = record?;
        table.push_str(&format!("| {} | \n",record.iter().collect::<Vec<_>>().join(" | "))); // 迭代一个一个单元格
    }   

    Ok(table)

}


#[cfg(test)]
mod tests{

    use std::path::Path;
    use crate::tools::file_read::execute::read_csv_as_markdown;

use super::read_text_with_line_numbers;

    #[test]
    fn test_read_txt(){
        let path = r"D:\AAA\test.txt";
        let path = Path::new(path);

        let result = read_text_with_line_numbers(path,1, -1).expect("发生错误了");

        println!("{result}");
    }

    #[test]
    fn test_read_csv(){
        
        let path = r"D:\AAA\test.csv";
        let path = Path::new(path);

        let result = read_csv_as_markdown(path).expect("发生错误了");

        println!("{result}");
    }

}