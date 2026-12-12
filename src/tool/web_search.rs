//! 网络搜索工具

use anyhow::Context;
use schemars::{JsonSchema, schema_for};
use serde::{Deserialize, Serialize};
use crate::{agent::ExecutionContext, constant::TAVILY_API_KEY_NAME, tool::Tool};

/// 网络搜索结构体
/// 实现 Tool trait
pub struct WebSearchTool;


/// 网络搜索工具需要的参数
#[derive(Debug, Deserialize, JsonSchema)]
#[schemars(description = "Input arguments for the WebSearchTool.")]
pub struct WebSearchArgs {

    /// 查询的关键字
    #[schemars(
        description = "The search query. Be specific and concise (e.g. 'latest Rust 2024 edition features')."
    )] 
    pub query: String,
    
    /// 最大返回结果
    #[schemars(
        description = "Maximum number of results to return (range: 1-20). Defaults to 2.",
        range(min = 1, max = 20) // 限定生成的 JsonSchema 当中的描述。这里表示的是值的范围
    )] 
    #[serde(default = "default_max_results")]
    pub max_results: u8,

    /// 主题
    #[serde(default = "default_topic")]
    #[schemars(
        description = "Topic category of the search. One of: general, news. Defaults to general.",
        extend("enum" = ["general", "news"]) // 依旧 (extend("enum"=["",...]))
    )]
    pub topic: String,

    /// 时间范围
    /// 这里是 Option<String>，所以没加 (extend("enum"=["",...]))
    /// 若确实想表达"要么是这 4 个值，要么是 null"，正确的 JSON Schema 是：
    /// 
    /// { "anyOf": [ { "enum": ["day", "week", "month", "year"] }, { "type": "null" } ] }
    /// 可以利用 #[schemars(schema_with = ...)] 手写这种结构
    #[serde(default)]
    #[schemars(
        description = "Restrict results to a time range. One of: day, week, month, year. Omit for no time restriction.",
    )]
    pub time_range: Option<String>,

    /// 是否包含原始内容
    #[serde(default)]
    #[schemars(
        description = "Whether to include raw page content in results. Defaults to false."
    )]
    pub include_raw_content: bool,
}

fn default_max_results() -> u8 {
    2
}

fn default_topic() -> String {
    "general".to_string()
}



/// 调用的是 Tavily 平台
/// 对应的请求结构体
/// 
/// 下面的字段都是为了符合平台 API 规范
#[derive(Debug, Serialize)]
struct TavilyRequest<'a> {

    api_key: &'a str,
    query: &'a str,
    max_results: u8,
    topic: &'a str,
    
    #[serde(skip_serializing_if = "Option::is_none")]
    time_range: Option<&'a str>,

    /// 搜索深度
    search_depth: &'a str,
    /// 是否包含AI总结的答案（Tavily平台的 AI）
    include_answer: bool,
    /// 是否包含原始内容
    include_raw_content: bool,
}

/// 搜索结果
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SearchResult {
    /// 标题
    pub title: String,
    /// url
    pub url: String,
    /// 内容
    pub content: String,
    
    // pub score: Option<f64>,
}

/// 调用 Tavily 平台的响应结构体
#[derive(Debug, Deserialize)]
struct TavilyResponse {
    results: Vec<SearchResult>,
    answer: Option<String>,
}


/// 发给大模型的网络搜索结果
/// 
/// 因为需要发给大模型的，所以要能序列化
#[derive(Debug, Serialize)]
pub struct WebSearchOutput {
    /// AI 总结的答案
    #[serde(skip_serializing_if = "Option::is_none")]
    pub answer: Option<String>,
    /// 结果
    pub results: Vec<SearchResult>,
}



/// 网络搜索函数
pub async fn search_web(args: WebSearchArgs) -> anyhow::Result<WebSearchOutput> {
    
    // 获取 api_key
    let api_key = std::env::var(TAVILY_API_KEY_NAME)
        .context(format!("{TAVILY_API_KEY_NAME} not found"))?;

    // 获取时间范围，转化为 Option<&str>
    // 并且要符合平台规范，只允许指定的值
    let time_range = args
        .time_range
        .as_deref()
        .and_then(|tr|match tr.to_lowercase().as_str() {
            "day" | "week" | "month" | "year" => Some(tr),
            _ => None,
        });
    
    
    // 同上
    let topic = match args.topic.to_lowercase().as_str() {
        "news" => "news",
        _ => "general",
    };

    // 构造请求体
    let body = TavilyRequest {
        api_key: &api_key,
        query: &args.query,
        max_results: args.max_results,
        topic,
        time_range,
        search_depth: "advanced", // 这是符合平台规范的操作
        include_answer: true,
        include_raw_content: false, // 这是符合平台规范的操作
    };

    // 获取响应
    let resp = reqwest::Client::new()
        .post("https://api.tavily.com/search")
        .json(&body) // 序列化请求体
        .send()
        .await
        .context("request to tavily failed")?;

    // 判断结果
    if !resp.status().is_success() {
        // 直接返回错误
        anyhow::bail!("Tavily returned status: {}",resp.status());
    }

    // 解析为目标结构体
    let parsed: TavilyResponse = resp
        .json() // 反序列化请求体
        .await
        .context("Failed to parse Tavily response")?;

    Ok(WebSearchOutput{
        answer: parsed.answer,
        results: parsed.results
    })

}


#[async_trait::async_trait]
impl Tool for WebSearchTool {
    fn name(&self) -> &str {
        "web_search"
    }

    fn description(&self) -> &str {
        "Search the web for current information on a given query. Default max_results is 2 (range: 1-20). Only specify max_results if you need more results."
    }

    fn parameters(&self) -> serde_json::Value {
        serde_json::to_value(schema_for!(WebSearchArgs))
            .expect("Failed to serialize WebSearchArgs schema")
    }

    fn requires_confirmation(&self) -> bool {
        false
    }

    async fn execute(
        &self,
        args_json: &str,
        _context: &ExecutionContext,
    ) -> anyhow::Result<String> {
        let args: WebSearchArgs = serde_json::from_str(args_json)?;
        match search_web(args).await {
            Ok(output) => Ok(serde_json::to_string(&output)?),
            // 和 delete_file 一样
            Err(err) => Err(anyhow::anyhow!("Error: {err}")),
        }
    }
}