//! Runs one plugin invocation and terminates. No Node, module loader, file
//! handles or native callbacks are exposed to JavaScript.
mod network;

use boa_engine::{Context, Source, module::IdleModuleLoader};
use lyric_api::Bundle;
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    io::{self, Read},
    rc::Rc,
};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Invocation {
    source: String,
    input: Value,
    #[serde(default)]
    grants: Vec<String>,
}

fn evaluate(source: &str, input: &Value) -> Result<Value> {
    if source.len() > 131072 {
        return Err("script size".into());
    }
    let mut ctx = Context::builder()
        .module_loader(Rc::new(IdleModuleLoader))
        .build()
        .map_err(|e| e.to_string())?;
    let limits = ctx.runtime_limits_mut();
    limits.set_loop_iteration_limit(300000);
    limits.set_recursion_limit(80);
    limits.set_stack_size_limit(2048);
    let raw = serde_json::to_string(&input.to_string())?;
    let program = format!(
        "'use strict';JSON.stringify((function(input){{\n{source}\n}})(JSON.parse({raw})));"
    );
    let out = ctx
        .eval(Source::from_bytes(&program))
        .map_err(|e| e.to_string())?;
    let encoded = out.as_string().ok_or("script must return an object")?;
    if encoded.len() > 2_000_000 {
        return Err("output too long".into());
    }
    Ok(serde_json::from_str(&encoded.to_std_string()?)?)
}

fn run(mut call: Invocation, kind: &str) -> Result<Value> {
    let lyrics = matches!(kind, "lyrics" | "provider");
    let provider = kind == "provider";
    let mut reply = evaluate(&call.source, &call.input)?;
    if let Some(request) = reply.get("request") {
        if matches!(kind, "lyrics" | "ui") {
            return Err("lyrics readers are always local".into());
        }
        let request: network::Request = serde_json::from_value(request.clone())?;
        if !call.grants.contains(&request.domain) {
            return Ok(json!({"message":"访问未获授权。可在设置的插件页单独允许该域名。"}));
        }
        match network::get(&request) {
            Ok(r) if r.status == 200 && (!provider || r.json) => {
                call.input["response"] = json!(r.text)
            }
            Ok(r) if provider && matches!(r.status, 429 | 503) => {
                return Ok(json!({"retry_after":r.retry_after.max(60)}));
            }
            Ok(r) if provider && r.status == 404 => return Ok(json!({"missing":true})),
            Ok(_) => return Ok(json!({"message":"来源未返回有效数据"})),
            Err(_) => return Ok(json!({"message":"请求失败，请检查网络或系统 curl。"})),
        }
        reply = evaluate(&call.source, &call.input)?;
        if reply.get("request").is_some() {
            return Err("only one request per command".into());
        }
    }
    if lyrics {
        let Some(src) = reply["lyric"].as_str() else {
            if provider {
                return Ok(json!({"missing":true}));
            }
            return Err("missing lyric".into());
        };
        let sheet = lyric_format::parse(src);
        if provider && (sheet.plain || sheet.cues.is_empty() || !sheet.valid()) {
            return Ok(json!({"missing":true}));
        }
        let translation = reply["translation"].as_str().map(lyric_format::parse);
        return Ok(serde_json::to_value(Bundle { sheet, translation })?);
    }
    if reply.to_string().len() > 8192 {
        return Err("command result too long".into());
    }
    Ok(reply)
}

fn main() -> Result<()> {
    let kind = std::env::args().nth(1).ok_or("missing operation")?;
    if !matches!(kind.as_str(), "lyrics" | "run" | "ui" | "provider") {
        return Err("operation".into());
    }
    let call: Invocation = serde_json::from_reader(io::stdin().take(8 * 1024 * 1024))?;
    let answer = run(call, &kind)?;
    serde_json::to_writer(io::stdout(), &answer)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn capability_surface_and_loop_budget() {
        let v = evaluate(
            "return [typeof fetch, typeof process, typeof require, typeof Deno, input.title];",
            &json!({"title":"鳥"}),
        )
        .unwrap();
        assert_eq!(
            v,
            json!(["undefined", "undefined", "undefined", "undefined", "鳥"])
        );
        assert!(evaluate("while(true){}", &Value::Null).is_err());
    }
    #[test]
    fn no_network_without_specific_permission() {
        let call = || Invocation {
            source: r#"return {request:{domain:'example.com',path:'/'}};"#.into(),
            input: json!({}),
            grants: vec!["other.example.com".into()],
        };
        assert!(
            run(call(), "run").unwrap()["message"]
                .as_str()
                .unwrap()
                .contains("授权")
        );
        assert!(run(call(), "lyrics").is_err());
    }
}

#[test]
fn online_matching_is_explicit_strict_and_timed() {
    let source = include_str!("../../../sdk/lrclib/main.js");
    let song = json!({"artist":"歌手","title":"夜色 & Ω","album":"空","seconds":102.0});
    let call = |response: Value| Invocation {
        source: source.into(),
        input: json!({"track":song,"response":response}),
        grants: vec![],
    };
    let off = run(call(Value::Null), "provider").unwrap();
    assert!(off["message"].as_str().unwrap().contains("授权"));
    let script = call(Value::Null);
    let r = evaluate(source, &script.input).unwrap();
    assert!(r["request"]["path"].as_str().unwrap().contains("%26"));
    for (artist, duration, text, ok) in [
        ("歌手", 102, "[00:00.00]夜色", true),
        ("歌手", 110, "[00:00.00]夜色", false),
        ("其他人", 102, "[00:00.00]夜色", false),
        ("歌手", 102, "无时间轴", false),
    ] {
        let response=json!({"trackName":"夜色 & Ω","artistName":artist,"duration":duration,"syncedLyrics":text}).to_string();
        let item = run(call(json!(response)), "provider").unwrap();
        assert_eq!(item.get("sheet").is_some(), ok);
    }
    assert!(
        run(
            Invocation {
                source: "return {request:{domain:'example.org',path:'/'}}".into(),
                input: json!({}),
                grants: vec!["example.org".into()]
            },
            "ui"
        )
        .is_err()
    );
}
