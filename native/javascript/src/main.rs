//! Fresh JS context per invocation. No Node, module loader, file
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

fn run(call: Invocation, kind: &str) -> Result<Value> {
    run_with(call, kind, network::get)
}

fn run_with(
    mut call: Invocation,
    kind: &str,
    fetch: impl FnMut(&network::Request) -> Result<network::Response>,
) -> Result<Value> {
    if call.input["api"] != 2 {
        return Err("expected API 2".into());
    }
    let mut fetch = fetch;
    let lyrics = matches!(kind, "lyrics" | "provider");
    let provider = kind == "provider";
    if provider {
        if call.input["protocol"] != 2
            || !matches!(
                call.input["operation"].as_str(),
                Some("lyrics.fetch" | "lyrics.refresh")
            )
            || call.input["sourceId"].as_str().is_none_or(str::is_empty)
            || !call.input["track"].is_object()
        {
            return Err("expected track input".into());
        }
        call.input["grants"] = json!(call.grants);
    }
    let mut reply = evaluate(&call.source, &call.input)?;
    let sequence = provider && reply["sequence"] == true;
    let mut remaining = if sequence { 3 } else { 1 };
    let mut retry = 0;
    let mut blocked = Vec::new();
    while let Some(request) = reply.get("request") {
        if remaining == 0 {
            return Err("request budget exhausted".into());
        }
        remaining -= 1;
        if matches!(kind, "lyrics" | "ui") {
            return Err("lyrics readers are always local".into());
        }
        let request: network::Request = serde_json::from_value(request.clone())?;
        if !call.grants.contains(&request.domain) {
            return Ok(json!({"message":"访问未获授权。可在设置的插件页单独允许该域名。"}));
        }
        if blocked.contains(&request.domain) {
            return Ok(json!({"retry_after":retry}));
        }
        let result = fetch(&request);
        if sequence {
            call.input["state"] = reply["state"].clone();
            call.input["response"] = Value::Null;
            match result {
                Ok(r)
                    if r.status == 200
                        && (r.json || r.plain)
                        && serde_json::from_str::<Value>(&r.text).is_ok() =>
                {
                    call.input["response"] = json!(r.text);
                }
                Ok(r) if r.status == 404 => (),
                other => {
                    let delay = other.map(|r| r.retry_after).unwrap_or_default();
                    retry = retry.max(delay.clamp(60, 3600));
                    blocked.push(request.domain);
                }
            }
        } else {
            match result {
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
        }
        reply = evaluate(&call.source, &call.input)?;
    }
    if retry > 0 && !reply["lyric"].is_string() {
        return Ok(json!({"retry_after":retry}));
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

// The persistent route is deliberately offline. Only the host may perform
// a music HTTP operation. Every call goes through evaluate's fresh context.
fn session(mut input: impl Read, mut output: impl io::Write, music: bool) -> Result<()> {
    for _ in 0..256 {
        let mut header = [0u8; 8];
        if input.read(&mut header[..1])? == 0 {
            break;
        }
        input.read_exact(&mut header[1..])?;
        let size = u32::from_le_bytes(header[4..].try_into()?) as usize;
        if size == 0 || size > 8 * 1024 * 1024 {
            return Err("invalid session frame".into());
        }
        let mut raw = vec![0; size];
        input.read_exact(&mut raw)?;
        let call: Invocation = serde_json::from_slice(&raw)?;
        if !call.grants.is_empty() || call.input["api"] != 2 {
            return Err("invalid session input".into());
        }
        let list = music && call.input["op"] == "list";
        let result = evaluate(&call.source, &call.input)?;
        if result.get("request").is_some() {
            return Err("offline invocation".into());
        }
        let body = serde_json::to_vec(&result)?;
        let limit = if list && result["rows"].is_array() {
            65536
        } else {
            8192
        };
        if body.len() > limit {
            return Err("session result too long".into());
        }
        header[4..].copy_from_slice(&(body.len() as u32).to_le_bytes());
        output.write_all(&header)?;
        output.write_all(&body)?;
        output.flush()?;
    }
    Ok(())
}

fn main() -> Result<()> {
    let kind = std::env::args().nth(1).ok_or("missing operation")?;
    if matches!(kind.as_str(), "session-ui" | "session-map") {
        return session(
            io::stdin().lock(),
            io::stdout().lock(),
            kind == "session-map",
        );
    }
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
    fn frames_are_offline_and_contexts_are_fresh() {
        let frame = |source: &str, grants: Vec<&str>| {
            let body = serde_json::to_vec(
                &json!({"source":source,"grants":grants,"input":{"api":2,"op":"list"}}),
            )
            .unwrap();
            [
                7u32.to_le_bytes().as_slice(),
                &(body.len() as u32).to_le_bytes(),
                &body,
            ]
            .concat()
        };
        let probe = frame(
            "const n=globalThis.count||0;globalThis.count=n+1;return n;",
            vec![],
        );
        let mut out = vec![];
        session([probe.clone(), probe].concat().as_slice(), &mut out, false).unwrap();
        assert_eq!(out.len(), 18);
        assert_eq!(&out[..9], &out[9..]);
        assert_eq!(out[8], b'0');
        for invalid in [
            frame("return {}", vec!["example.org"]),
            frame("return {request:{}}", vec![]),
            vec![255; 8],
        ] {
            assert!(session(invalid.as_slice(), io::sink(), false).is_err());
        }
        let large = frame("return {rows:['x'.repeat(9500)]};", vec![]);
        assert!(session(large.as_slice(), io::sink(), false).is_err());
        session(large.as_slice(), io::sink(), true).unwrap();
    }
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
            input: json!({"api":2}),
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
        input: json!({"api":2,"protocol":2,"sourceId":"lrclib","operation":"lyrics.fetch","track":song,"response":response}),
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
                input: json!({"api":2}),
                grants: vec!["example.org".into()]
            },
            "ui"
        )
        .is_err()
    );
}

#[test]
fn independent_sources_and_request_limits() {
    let net = "music.163.com";
    let lrc = "lrclib.net";
    let call = |grants: Vec<&str>| Invocation {
        source: if grants[0] == net {
            include_str!("../../../sdk/netease-lyrics/main.js")
        } else {
            include_str!("../../../sdk/lrclib/main.js")
        }
        .into(),
        input: json!({"api":2,"operation":"lyrics.fetch","protocol":2,"sourceId":if grants[0]==net {"netease"}else{"lrclib"},"track":{"title":"海 & 月","artist":"鳥","seconds":128}}),
        grants: grants.into_iter().map(String::from).collect(),
    };
    let response = |body: Value| {
        Ok(network::Response {
            status: 200,
            plain: true,
            json: false,
            text: body.to_string(),
            retry_after: 0,
        })
    };
    let rows = json!({"result":{"songs":[
        {"name":"海 & 月","artists":[{"name":"鳥"}],"id":1,"duration":190000},
        {"name":"海 & 月","artists":[{"name":"鳥"}],"id":2,"duration":128000}
    ]}});
    let mut hits = vec![];
    let answer=run_with(call(vec![net]),"provider",|r|{
        assert_eq!(r.domain,net);
        hits.push(r.path.clone());
        if hits.len()==1 {response(rows.clone())} else {response(json!({"code":200,"lrc":{"lyric":"[00:12.00]月"},"tlyric":{"lyric":"[00:12.00]月亮"}}))}
    }).unwrap();
    assert!(hits[0].contains("%26") && hits[1].contains("id=2&"));
    assert_eq!(
        answer["translation"]["cues"]
            .as_array()
            .unwrap()
            .last()
            .unwrap()["text"],
        "月亮"
    );
    let failed = run_with(call(vec![net, lrc]), "provider", |r| {
        assert_eq!(r.domain, net);
        Err("offline".into())
    })
    .unwrap();
    assert!(failed.get("sheet").is_none());
    {
        let grants = vec![lrc];
        let answer=run_with(call(grants),"provider",|r|{
            if r.domain==net {return Err("offline".into())}
            assert_eq!(r.domain,lrc);
            response(json!([{"trackName":"海 & 月","artistName":"鳥","duration":128,"syncedLyrics":"[00:01.00]月"}]))
        }).unwrap();
        assert!(answer.get("sheet").is_some());
    }
    let mut bad = call(vec![net]);
    bad.source="return {sequence:true,request:{domain:input.response?'bad.example':'music.163.com',path:'/'}}".into();
    assert!(
        run_with(bad, "provider", |r| {
            assert_eq!(r.domain, net);
            response(json!({}))
        })
        .unwrap()["message"]
            .is_string()
    );
    let mut looping = call(vec![net]);
    looping.source = "return {sequence:true,request:{domain:'music.163.com',path:'/'}}".into();
    let mut count = 0;
    assert!(
        run_with(looping, "provider", |_| {
            count += 1;
            response(json!({}))
        })
        .is_err()
    );
    assert_eq!(count, 3);
}
