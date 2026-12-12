//! 读取电子表格文件的函数
//! 
//! xls / xlsx ... 

// calamine 只读电子表格，不能写入，只能读取
use calamine::{Data, Reader, open_workbook_auto};

/// 利用 calamine 这个库来读取电子表格
/// 拼接为 MD 表格返回
/// 
/// 还是挺方便的
pub fn read_spreadsheet(file_path: &str) -> anyhow::Result<String> {

    // 根据文件扩展名的类型，自动选择对应的 Reader
    let mut workbook = open_workbook_auto(file_path)?;

    // 一个 Excel 文件当中是存在多个表的
    // 这里就是拿到全部的表名
    // 并且转化为拥有所有权的类型
    let sheet_names = workbook.sheet_names().to_owned();

    // 结果拼接
    let mut result = String::new();

    // 遍历每个表
    for sheet_name in sheet_names {
        result.push_str(&format!("## Sheet: {sheet_name}\n"));

        // 获得表对应的行读取器        
        if let Ok(range) = workbook.worksheet_range(&sheet_name) {
            
            // 遍历每一行
            for row in range.rows() {
                // 收集每一行当中的结果
                let values: Vec<String> = row
                    .iter()
                    // Data 枚举是 calamine 这个库的设计理念
                    // 代表每一个单元格当中的数据类型
                    // 有点像 serde_json::Value 的理念吧
                    // 不管如何，转化为 String
                    .map(|cell|match cell {
                        Data::Empty => String::new(),
                        Data::String(s) => s.clone(),
                        Data::Float(n) => n.to_string(),
                        Data::Int(n) => n.to_string(),
                        Data::Bool(b) => b.to_string(),
                        Data::Error(e) => format!("[ERROR: {e:?}]"),
                        Data::DateTime(dt) => dt.to_string(),
                        Data::DateTimeIso(s) => s.clone(),
                        Data::DurationIso(s) => s.clone(),
                    })
                    .collect();
                
                // 拼接字符串
                result.push_str("| ");
                result.push_str(&values.join(" | "));
                result.push_str(" |\n");
            }
        }

        result.push('\n');
    }

    Ok(result)

}

#[cfg(test)]
mod tests {
    use crate::tool::file::read::spreadsheet::read_spreadsheet;

    #[test]
    fn test_read_spreadsheet() {
        let path = r#"C:\Users\yuanj\Desktop\新建 Microsoft Excel 工作表.xlsx"#;
        let result = read_spreadsheet(path).unwrap();
        println!("{}",result);
    }
}