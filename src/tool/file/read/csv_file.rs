//! 读取 csv 文件的函数

pub fn read_csv(path: &str) -> anyhow::Result<String> {
    // 构建读取器
    let mut reader = csv::Reader::from_path(path)?;
    // 读取表头
    let headers = reader.headers()?.clone();

    let mut table = String::new();
    table.push_str(&format!(
        "| {} |\n",
        headers.iter().collect::<Vec<_>>().join(" | ")
    ));

    table.push_str(&format!("|{}\n", "---|".repeat(headers.len())));

    // 遍历每一行记录
    // 加入到结果当中
    for record in reader.records() {
        let record = record?;
        // 和表头的处理方式一样
        table.push_str(&format!(
            "| {} |\n",
            record.iter().collect::<Vec<_>>().join(" | ")
        ));
    }

    Ok(table)

}