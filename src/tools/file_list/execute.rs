use std::{fs,path::Path};
use anyhow::Ok;


/// 列出目录当中的 文件/文件夹 名
pub fn list(path: &str) -> anyhow::Result<String>{

    let path = Path::new(path);

    // 不存在，就报错
    if !path.exists(){
        anyhow::bail!("Path not found: {}",path.display()); // 依旧使用 display()
    }

    // 不是目录，也要报错
    if !path.is_dir(){
        anyhow::bail!("Not a directory: {}",path.display());
    }

    // 存文件夹名
    let mut dirs = Vec::new();
    // 存文件名
    let mut files = Vec::new();

    // 使用 fs::read_dir() 函数来阅读目录当中每个文件/文件夹的名字
    for entry in fs::read_dir(path)?{
        
        // DirEntry 类型，代表目录当中的一个条目
        let entry = entry?;

        // 将条目的名称从 OsString 类型转化为 String 类型
        let name = entry.file_name().to_string_lossy().into_owned();
        
        // 判断特殊情况
        // 简化处理了其实，这只是一种特殊情况
        if name.starts_with('.'){
            continue;
        }

        // 若当前条目为目录
        if entry.file_type()?.is_dir(){
            dirs.push(format!("{name}/"));
        }else{
            // 否则
            files.push(name);
        }

    }

    dirs.sort();
    files.sort();

    let mut result = format!("Directory: {}\n",path.display());
    // chain 就是将一个迭代器和另外一个可转化为迭代器的类型链接起来了（可以说是两个可迭代类型吧）
    for item in dirs.into_iter().chain(files){
        result.push_str(&format!(". {item}\n"));
    }

    Ok(result)
    

}





#[cfg(test)]
mod tests{
    use crate::tools::file_list::execute::list;


    #[test]
    fn test_list(){
        
        let path = r"D:\";
        let result = list(path).expect("出错了");

        println!("{}",result);

    }
}