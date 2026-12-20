use crate::{bridge::Reply, request::*, state::*};
use serde_json::json;
use std::sync::Arc;

type Scene = (&'static str, fn(&mut State));
pub const SCENES: &[Scene] = &[
    ("welcome", init),
    ("connect", |s| {
        init(s);
        s.screen = Screen::Connect;
    }),
    ("login", |s| {
        init(s);
        s.screen = Screen::Login;
    }),
    ("manage", |s| {
        workspace(s);
        s.screen = Screen::Manage;
    }),
    ("workbench", workspace),
    ("nested", |s| {
        workspace(s);
        s.select(4);
        s.output = None;
    }),
    ("light", |s| {
        workspace(s);
        s.dark = Some(false);
    }),
    ("json", |s| {
        workspace(s);
        s.draft.switch(true).unwrap();
    }),
    ("palette", |s| {
        workspace(s);
        s.palette.open();
    }),
    ("logs", |s| {
        workspace(s);
        s.inspect(4);
    }),
    ("schema", |s| {
        workspace(s);
        s.request_tab = 2;
    }),
    ("error", |s| {
        workspace(s);
        s.error = Some("Choose a listed value for unit.".into());
    }),
];

fn init(s: &mut State) {
    s.offline = true;
    s.loaded = true;
    s.dark = Some(true);
    s.wrap = true;
    s.sidebar.set_width(214.);
}

fn workspace(s: &mut State) {
    init(s);
    s.session = "@mcpui-lab".into();
    s.sessions = vec![json!({"name":s.session,"status":"live","server":{"command":"node"}})];
    let lab = json!([
        {"name":"convert_temperature","description":"Convert a temperature between Celsius and Fahrenheit. Returns the converted value and its unit.","annotations":{"readOnlyHint":true},"inputSchema":{"properties":{"value":{"type":"number","description":"Temperature to convert.","default":21},"unit":{"type":"string","enum":["C","F"],"description":"Unit of the input temperature.","default":"C"}},"required":["value","unit"]}},
        {"name":"echo","description":"Inspect a round trip with text and nested JSON."},
        {"name":"slow_response","description":"Wait five seconds before returning a result."},
        {"name":"return_error","description":"Return a tool error to test the inspector."},
        {"name":"dispatch","description":"Send a request to a service.","inputSchema":{
            "type":"object","properties":{
                "method":{"type":"string","default":"search"},
                "payload":{"type":"object","description":"The input for this method.","properties":{
                    "query":{"type":"string"},
                    "includeArchived":{"type":"boolean"},
                    "limit":{"type":"integer"},
                    "sort":{"type":"string","enum":["ascending","descending"]}
                },"default":{"query":"telemetry","limit":10}}
            },"required":["method","payload"]
        }}
    ]);
    s.catalog.insert(
        Group::Tools,
        lab.as_array()
            .unwrap()
            .iter()
            .cloned()
            .filter_map(|v| Item::from_list(Group::Tools, v))
            .collect(),
    );
    s.go(Group::Tools);
    s.output = Some(Arc::new(Output::new(
        Reply {
            data: json!({"content":[{"type":"text","text":"{\"value\":69.8,\"unit\":\"F\"}"}],"structuredContent":{"value":69.8,"unit":"F"}}),
            error: None,
            stderr: String::new(),
        },
        178,
        s.draft.build(&s.session).unwrap().command_line(),
    )));
}
