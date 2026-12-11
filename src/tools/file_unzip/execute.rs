use std::{fs,io,path::{Path,PathBuf}};
use anyhow::Ok;

// Path 代表的路径是没有所有权的引用类型
// PathBuf 代表的路径是拥有所有权的类型
// 
// fs::create_dir_all() 可以递归创建目录，并且目录存在的时候不报错，依然返回 Ok
// fs::create_dir() 不能递归创建目录，当目录已经存在的时候，返回的是错误



/// 解压缩函数
/// zip 库的版本最好为 8.6.0 不然报错
/// 
/// zip_path: 待解压缩文件的路径
/// extract_to: 解压缩后的路径
pub fn unzip(zip_path: &str, extract_to: Option<&str>)->anyhow::Result<String>{
    
    // 构造路径
    let zip_path = Path::new(zip_path);

    // 查看路径上的文件是否存在
    if !zip_path.exists(){
        // display() 就是将路径名能够打印出来展示的方法而已
        anyhow::bail!("File not found:{}",zip_path.display());
    }

    // 根据 extract_to 是否存在构造目标路径
    // 这里需要是拥有所有权的数据类型，因而使用 PathBuf
    let extract_to: PathBuf = match extract_to{
        Some(dir) => PathBuf::from(dir),
        // zip_path.with_extension("") 是指定一个扩展名
        // 返回的是 PathBuf
        None => zip_path.with_extension("")
    };

    // 递归创建目录
    // 先把目标目录创建出来
    fs::create_dir_all(&extract_to)?;

    
    // 创建待压缩文件的句柄
    let file = fs::File::open(zip_path)?;
    // 创建 zip 文件（zip库提供的）
    let mut archive = zip::ZipArchive::new(file)?;


    let mut names = Vec::with_capacity(archive.len());

    // 遍历 zip 文件当中的条目（即为待解压缩文件夹当中的每个文件）
    for i in 0..archive.len(){
        
        let mut entry = archive.by_index(i)?;

        // 利用 .join() 来拼接路径，并且得到拼接后的路径
        // 将当前正在遍历的文件的路径 拼接 到目标目录下
        // 只能是相对路径名，不能是绝对路径名！否则的话会顶掉原来的 prefix
        // 从而导致路径穿越漏洞！
        // .join() 要求的参数是 AsRef<Path> 因此传递 &str 是可以的
        let out_path = extract_to.join(entry.name());
        
        names.push(entry.name().to_string());
        
        // 当前文件是否为目录
        if entry.is_dir(){
            // 如果是则创建
            fs::create_dir_all(&out_path)?;
        }else{
            // 如果不是则判断是否还有父目录
            // 这里还要判断是否有父目录是因为得到的 ZipFile 是原来的 zip 文件夹当中具体的一个文件
            // 相当于是把 zip 文件夹当中具体的文件给拉出来了，没有去管是否存在目录嵌套的问题，因此就需要手动处理一下了
            if let Some(parent) = out_path.parent(){
                // 如果有的话，就创建（必须是 create_dir_all ）
                fs::create_dir_all(parent)?;
            }
            // 将当前文件的内容复制到目标文件上
            let mut out_file = fs::File::create(&out_path)?;
            
            io::copy(&mut entry, &mut out_file)?;
        }
    }

    // 这部分的代码就是在进行总结而已
    let mut summary = format!("Extracted {} files to {}/\n\nContents:\n",names.len(),extract_to.display());
    // 展示前 20 个文件名
    for name in names.iter().take(20){
        summary.push_str(&format!(". - {name}\n"));
    }
    // 如果大于 20 个，就省略
    if names.len() > 20 {
        summary.push_str(&format!(" ... and {} more files\n",names.len()-20));
    }

    Ok(summary) 
}



#[cfg(test)]
mod tests{
    use crate::tools::file_unzip::execute::unzip;


    #[test]
    fn test_unzip(){
        // 使用本地文件吧，作为测试而已

        let zip_path = r"D:\TTT\test.zip"; // 要想测试，注意创建，否则运行不了
        let extract_to = Some(r"D:\TTT\tttt");
        
        unzip(zip_path, extract_to).expect("发生错误了");

    }
}