//! 将 输入/提问 和 分块后的内容 进行向量检索匹配
//! 
//! 这里的代码改了，改完的代码更简单一点

use crate::{
    constant::QWEN_3_7_TEXT_EMBEDDING,
    search::{
        embedding::{embed_text, embed_texts},
        similarity::cosine_similarity,
    },
};

/// 匹配结果
#[derive(Debug)]
pub struct SearchHit {
    pub text: String,
    pub similarity: f32,
}

pub async fn vector_search(
    query: &str,
    chunks: &[String],
    top_k: usize,
) -> anyhow::Result<Vec<SearchHit>> {


    // 将 输入/提问 向量化
    let query_embedding = embed_text(query, QWEN_3_7_TEXT_EMBEDDING).await?;
    
    // 将分块后的内容向量化
    let chunks_embedding = embed_texts(chunks, QWEN_3_7_TEXT_EMBEDDING).await?;
    
    // 将每一块文本对应的向量和 输入/提问 的向量计算相似度，并收集 （原索引，得分）
    let mut ranks: Vec<(usize, f32)> = chunks_embedding
        .iter()
        .enumerate()
        .map(|(i, ce)| (i, cosine_similarity(&query_embedding, ce)))
        .collect();

    // 依据相似度的得分进行排序
    // 依旧是 “反过来” 的
    // 大的值放在前面
    ranks.sort_by(|a, b| b.1.total_cmp(&a.1));
    
    // 收集匹配结果
    let top_chunks: Vec<SearchHit> = ranks
        .into_iter()
        .map(|(i, similarity)| SearchHit {
            text: chunks[i].clone(),
            similarity,
        })
        .take(top_k)
        .collect();

    Ok(top_chunks)
}

#[cfg(test)]
mod vector_search_tests {
    use super::*;

    #[tokio::test]
    async fn test_vector_search() -> anyhow::Result<()> {
        let documents: Vec<String> = [
            "Python is a programming language",
            "Machine learning uses Python extensively",
            "Cats are popular pets",
            "Deep learning is a subset of machine learning",
        ]
        .into_iter()
        .map(|s| s.to_owned())
        .collect();

        let results = vector_search("Artificial Intelligence", &documents, 4).await?;
        assert!(results[0].text == documents[3]);
        assert!(results[1].text == documents[1]);
        assert!(results[2].text == documents[0]);
        assert!(results[3].text == documents[2]);

        Ok(())
    }
}
