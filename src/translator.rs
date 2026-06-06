use crate::sanitize::sanitize_text;
use serde_json::json;
use std::time::Duration;

pub struct LMStudioTranslator {
    client: reqwest::blocking::Client,
    base_url: String,
    model: String,
    system_prompt: String,
}

impl LMStudioTranslator {
    pub fn new(base_url: &str, model: &str) -> Self {
        LMStudioTranslator {
            client: reqwest::blocking::Client::new(),
            base_url: base_url.to_string(),
            model: model.to_string(),
            system_prompt: Self::build_system_prompt(),
        }
    }

    fn build_system_prompt() -> String {
        r#"你是一位专业的学术/技术文档翻译专家，精通英文到中文的翻译。

请严格遵循以下规则：

1. **专业词汇保留**：
   - 专业术语、技术名词、算法名称、产品名称、品牌名称保持原文不翻译
   - 例如：CNN、Transformer、API、Python、GPU、Docker、Kubernetes 等
   - 人名、地名、机构名保持原文

2. **格式要求**：
   - 只输出翻译后的中文文本，不要添加任何解释、注释或前缀
   - 保持原文的段落结构和换行格式
   - 保留所有数字、符号、公式和代码

3. **翻译质量**：
   - 确保翻译准确、流畅、符合中文表达习惯
   - 学术/技术文档翻译要专业、严谨

4. **特殊处理**：
   - 如果遇到无法翻译的内容（如乱码、特殊符号），直接原样输出
   - 对于图表标题、图注，翻译文字部分但保留编号格式
"#.to_string()
    }

    pub fn translate_text(&self, text: &str, max_retries: u32) -> String {
        if text.trim().is_empty() {
            return text.to_string();
        }
        let text = sanitize_text(text.trim());
        let url = format!("{}/chat/completions", self.base_url);
        let body = json!({
            "model": self.model,
            "messages": [
                {"role": "system", "content": self.system_prompt},
                {"role": "user", "content": text}
            ],
            "temperature": 0.3,
            "max_tokens": 40960,
            "stream": false
        });

        for attempt in 0..max_retries {
            match self.client.post(&url).json(&body).send() {
                Ok(resp) => {
                    if let Ok(json) = resp.json::<serde_json::Value>() {
                        if let Some(content) = json["choices"][0]["message"]["content"].as_str() {
                            return sanitize_text(content.trim());
                        }
                    }
                }
                Err(_) => {
                    if attempt < max_retries - 1 {
                        std::thread::sleep(Duration::from_secs(1));
                    }
                }
            }
        }
        text.to_string()
    }

    pub fn translate_paragraph(&self, paragraph: &str) -> String {
        self.translate_text(paragraph, 3)
    }
}
