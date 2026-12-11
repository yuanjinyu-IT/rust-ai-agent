use anyhow::Context;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// 调用工具时传递的参数
#[derive(Debug,Deserialize,JsonSchema)]
pub struct WebSearchArgs{

    pub query: String,

    #[schemars(range(min=0,max=20))] // 指定生成的 JsonSchema 当中值的范围
    #[serde(default="default_max_results")] // 指定反序列化时的默认值
    pub max_results: u8,

    
    #[serde(default="default_topic")] // 指定反序列化时的默认值
    pub topic: String,

    #[serde(default)]
    pub time_range: Option<String>

}


fn default_max_results() -> u8{
    5
}


fn default_topic() -> String{
    "general".to_string()
}


/// 发送给 Tavily 平台的请求
#[derive(Debug,Serialize)]
struct TavilyRequest<'a>{
    api_key:&'a str,
    query:&'a str,
    max_results:u8,
    topic:&'a str,

    #[serde(skip_serializing_if = "Option::is_none")] // 如果为 None，不进行序列化的操作！
    time_range:Option<&'a str>,

    search_depth:&'a str,
    /// 是否包含 Tavily 平台 AI 助手的回答
    include_answer:bool,
}



/// 搜索结果，也就是 Tavily 平台的 API 调用结果的其中一条
#[derive(Debug,Clone,Serialize,Deserialize)]
pub struct SearchResult{
    pub title:String,
    pub url:String,
    pub content:String,
    // pub score:Option<f64>
}


/// Tavily 平台的 API 调用的全部结果
#[derive(Debug,Deserialize)]
struct TavilyResponse{
    results:Vec<SearchResult>,
    answer:Option<String>,
}   



/// WebSearch工具的输出
#[derive(Debug,Serialize)]
pub struct WebSearchOutput{
    #[serde(skip_serializing_if = "Option::is_none")]
    pub answer:Option<String>,
    
    pub results:Vec<SearchResult>,
}



/// 网络搜索工具
pub async fn search_web(args:WebSearchArgs) -> anyhow::Result<WebSearchOutput>{
    
    // 取得 api_key
    let api_key = std::env::var("TAVILY_API_KEY").context("TAVILY_API_KEY not found")?;

    // 设置请求体
    let body = TavilyRequest{
        api_key:&api_key,
        query:&args.query,
        max_results:args.max_results,
        topic:&args.topic,
        time_range:args.time_range.as_deref(), // .as_deref() 的方式获得 Option<&T>
        search_depth:"advanced",
        include_answer:true,
    };


    // 根据 Tavily 平台的 API 规范进行调用
    // POST 方法，因此直接传入请求体了。在请求体当中设置的 API_KEY
    let resp = reqwest::Client::new()
        .post("https://api.tavily.com/search")
        .json(&body)
        .send()
        .await
        .context("request to Tavily failed")?;

    // 判断响应状态
    if !resp.status().is_success(){
        anyhow::bail!("Tavily returned status {}",resp.status());
    }

    // 反序列化解析
    let parsed:TavilyResponse =resp
        .json()
        .await
        .context("Failed to parse Tavily response")?;

    // 返回结果
    Ok(WebSearchOutput{
        answer:parsed.answer,
        results:parsed.results
    })

}