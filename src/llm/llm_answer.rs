//! 指定模型回答结构化数据的定义
//! 
//! 这里仅有 `文本` 类型的结构体
//! 其余的结构体不在这里定义，而是在对应模块当中直接定义了


use std::fmt;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};


/// 文本回答的结构体
#[derive(Debug, Serialize, Deserialize, JsonSchema)]
#[schemars(
    description = "A plain-text answer wrapper. Put the entire final response in the `text` field — use Markdown freely inside it (headings, lists, code blocks, tables, bold, links) to organize the answer, but do not split the content into additional JSON fields."
)]
pub struct TextAnswer {
    #[schemars(
        description = "The complete final answer as Markdown, exactly as it should be shown to the user. Everything goes here; use Markdown for formatting instead of creating extra fields."
    )]
    pub text: String,
}



/// 实现 Display trait，支持直接打印
impl fmt::Display for TextAnswer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.text)
    }
}