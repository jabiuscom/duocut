//! Claude API (공식 Rust SDK).
use crate::{config::Provider, vault, Ask, Choice, Res, TOO_LONG, TURNS};
use anthropic::types::beta::messages::*;
use anthropic::{types::models::ModelListParams, Client};

pub fn client() -> Res<Client> { Client::new(vault::key(Provider::Anthropic)?).map_err(|e| format!("Claude API 준비 오류: {e}")) }
fn why(e: impl std::fmt::Display) -> String { format!("Claude API 오류: {e}") }

pub async fn models(c: &Client) -> Res<Vec<String>> { Ok(c.models().list(ModelListParams::new()).await.map_err(why)?.data.iter().map(|m| m.id.to_string()).collect()) }

/// 답하기를 거절하면 다른 Claude 모델이 이어받게 할 수 있는 모델들.
fn has_fallback(m: &str) -> bool { ["claude-opus-5", "claude-fable-5", "claude-sonnet-5-5", "claude-sonnet-5-6"].iter().any(|p| m.starts_with(p)) }

pub async fn run(c: &Choice, client: &Client, history: &mut Vec<BetaMessageParam>, q: Ask<'_>) -> Res<String> {
    let model = if c.model.is_empty() { "claude-opus-5-6" } else { c.model.as_str() };
    let mut tools: Vec<BetaToolUnion> = vec![];
    for t in q.tools.list() { tools.push(BetaTool::new(t.name, BetaToolInputSchema::try_from(t.schema).map_err(|e| e.to_string())?).description(t.description).into()); }
    let start = history.len();
    history.push(BetaMessageParam::user(q.message()));
    let r = async {
        for _ in 0..TURNS {
            let mut p = MessageCreateParams::new(model, history.clone(), 32000).system(q.system).tools(tools.clone()).cache_control(BetaCacheControl::ephemeral());
            // 편집 지시는 짧은 일이 많아 보통 깊이로 생각하게 한다.
            if model.starts_with("claude-opus-5") || model.starts_with("claude-sonnet-5") || model.starts_with("claude-fable-5") { p = p.output_config(BetaOutputConfig::new().effort(BetaEffortLevel::Medium)); }
            if has_fallback(model) { p = p.add_beta("server-side-fallback-2026-07-01").fallbacks(BetaFallbacksParam::Default); }
            let mut m = client.beta().messages().create_stream(&p).accumulate().await.map_err(why)?.final_message().await.map_err(why)?;
            // 거절한 모델이 하던 생각과 도구 부름은 이어받은 모델의 것이 아니므로 뺀다.
            if let Some(i) = m.content.iter().rposition(|b| b.kind() == "fallback") {
                let mut n = 0;
                m.content.retain(|b| { n += 1; n > i || !matches!(b.kind(), "thinking" | "redacted_thinking" | "tool_use") });
            }
            m.content.retain(|b| !matches!(b, BetaContentBlock::Text(t) if t.text.is_empty()));
            match &m.stop_reason {
                Some(BetaStopReason::ToolUse) => {
                    let mut results = vec![];
                    for t in m.tool_uses() {
                        (q.on_step)(&t.name);
                        let args = serde_json::to_value(&t.input).unwrap_or_default();
                        if !args.is_object() { results.push(t.error_result("도구에 준 값이 올바르지 않습니다")); continue; }
                        let o = q.tools.call(t.name.to_string(), args).await;
                        let mut body = BetaToolResultBlockParamContent::from(o.text);
                        if let Some((mime, data)) = o.image { body.push(BetaToolResultBlockParamContentItem::from(BetaImageBlockParam::new(BetaImageBlockParamSource::from_raw(serde_json::json!({ "type": "base64", "media_type": mime, "data": data }))))); }
                        results.push(if o.error { t.error_result(body) } else { t.result(body) });
                    }
                    history.push(m.into());
                    history.push(BetaMessageParam::user(results));
                }
                Some(BetaStopReason::EndTurn) => { let t = m.text().trim().to_string(); history.push(m.into()); return Ok(t); }
                Some(BetaStopReason::Refusal) => return Err("AI가 이 요청에 답하지 않았습니다.".into()),
                Some(BetaStopReason::MaxTokens) => return Err("답이 너무 길어 끊겼습니다. 나눠서 시켜 주세요.".into()),
                o => return Err(format!("AI가 중간에 멈췄습니다 ({o:?})")),
            }
        }
        Err(format!("{TOO_LONG} 나눠서 시켜 주세요."))
    }.await;
    r.map_err(|e| crate::drop_half(history, start, e))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ToolDef, ToolOut, Tools};
    use std::sync::{Arc, Mutex};
    struct Fake(Mutex<Vec<String>>);
    impl Tools for Fake {
        fn list(&self) -> Vec<ToolDef> { vec![ToolDef { name: "cut_words".into(), description: "지운다".into(), schema: serde_json::json!({ "type": "object", "properties": {} }) }] }
        fn call(&self, name: String, args: serde_json::Value) -> std::pin::Pin<Box<dyn std::future::Future<Output = ToolOut> + Send + '_>> {
            Box::pin(async move { self.0.lock().unwrap().push(format!("{name} {args}")); ToolOut { text: "됨".into(), image: Some(("image/jpeg".into(), "AAAA".into())), ..Default::default() } })
        }
    }
    fn events(block: &str, delta: &str, stop: &str) -> Vec<(&'static str, serde_json::Value)> {
        [("message_start", r#"{"type":"message_start","message":{"id":"m","type":"message","role":"assistant","model":"claude-opus-5-6","content":[],"stop_reason":null,"stop_sequence":null,"usage":{"input_tokens":1,"output_tokens":1}}}"#.into()),
            ("content_block_start", format!(r#"{{"type":"content_block_start","index":0,"content_block":{block}}}"#)),
            ("content_block_delta", format!(r#"{{"type":"content_block_delta","index":0,"delta":{delta}}}"#)),
            ("content_block_stop", r#"{"type":"content_block_stop","index":0}"#.into()),
            ("message_delta", format!(r#"{{"type":"message_delta","delta":{{"stop_reason":"{stop}","stop_sequence":null}},"usage":{{"output_tokens":5}}}}"#)),
            ("message_stop", r#"{"type":"message_stop"}"#.to_string())].map(|(n, d): (&str, String)| (n, serde_json::from_str(&d).unwrap())).into()
    }
    #[tokio::test]
    async fn 도구를_쓰고_답한다() {
        let api = anthropic::transport::mock::MockHttpClient::new();
        api.push_events(events(r#"{"type":"tool_use","id":"t1","name":"cut_words","input":{}}"#, r#"{"type":"input_json_delta","partial_json":"{\"ranges\":[[1,2]]}"}"#, "tool_use"));
        api.push_events(events(r#"{"type":"text","text":""}"#, r#"{"type":"text_delta","text":"지웠습니다"}"#, "end_turn"));
        let (tools, steps, mut h) = (Arc::new(Fake(Default::default())), Mutex::new(vec![]), vec![]);
        let step = |s: &str| steps.lock().unwrap().push(s.to_string());
        let q = Ask { system: "편집", context: "", text: "지워 줘", tools: tools.clone(), mcp_url: "", mcp_key: "", dir: std::path::Path::new("."), on_step: &step, links: Default::default() };
        let r = run(&Choice::new(Provider::Anthropic), &api.client(), &mut h, q).await;
        assert_eq!(r.as_deref(), Ok("지웠습니다"));
        assert_eq!(*tools.0.lock().unwrap(), [r#"cut_words {"ranges":[[1,2]]}"#]);
        assert_eq!((h.len(), steps.lock().unwrap().len()), (4, 1));
    }
}
