//! JSON encoding that matches PHP's `json_encode` output byte for byte
//! (escaped slashes, `\uXXXX` for non-ASCII, 4-space pretty printing).

use crate::value::Value;

pub fn encode(value: &Value) -> String {
    let mut out = String::new();
    write_value(&mut out, value, false, 0);
    out
}

pub fn encode_pretty(value: &Value) -> String {
    let mut out = String::new();
    write_value(&mut out, value, true, 0);
    out
}

fn indent(out: &mut String, level: usize) {
    for _ in 0..level {
        out.push_str("    ");
    }
}

fn write_value(out: &mut String, v: &Value, pretty: bool, level: usize) {
    match v {
        Value::Null => out.push_str("null"),
        Value::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        Value::Int(i) => out.push_str(&i.to_string()),
        Value::Float(f) => out.push_str(&format_float(*f)),
        Value::String(s) => write_string(out, s),
        Value::File(f) => write_string(out, &f.path.to_string_lossy()),
        // An empty stdClass is PHP's way of spelling the JSON object `{}`.
        Value::Object(o) if o.count() == 0 && std::ptr::eq(o.class(), &crate::util::util::STD_CLASS) => out.push_str("{}"),
        Value::Object(o) => write_value(out, &o.to_array(), pretty, level),
        Value::Array(a) => {
            if a.is_empty() {
                out.push_str("[]");
                return;
            }
            out.push('[');
            for (i, item) in a.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                if pretty {
                    out.push('\n');
                    indent(out, level + 1);
                }
                write_value(out, item, pretty, level + 1);
            }
            if pretty {
                out.push('\n');
                indent(out, level);
            }
            out.push(']');
        }
        Value::Map(m) => {
            if m.is_empty() {
                // PHP has a single empty array, which encodes as a list.
                out.push_str("[]");
                return;
            }
            out.push('{');
            for (i, (k, item)) in m.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                if pretty {
                    out.push('\n');
                    indent(out, level + 1);
                }
                write_string(out, k);
                out.push(':');
                if pretty {
                    out.push(' ');
                }
                write_value(out, item, pretty, level + 1);
            }
            if pretty {
                out.push('\n');
                indent(out, level);
            }
            out.push('}');
        }
    }
}

fn format_float(f: f64) -> String {
    if !f.is_finite() {
        return "0".to_string();
    }
    if f == f.trunc() && f.abs() < 1e15 {
        format!("{:.1}", f)
    } else {
        format!("{}", f)
    }
}

fn write_string(out: &mut String, s: &str) {
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '/' => out.push_str("\\/"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{08}' => out.push_str("\\b"),
            '\u{0c}' => out.push_str("\\f"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c if (c as u32) <= 0x7f => out.push(c),
            c => {
                let mut buf = [0u16; 2];
                for unit in c.encode_utf16(&mut buf) {
                    out.push_str(&format!("\\u{:04x}", unit));
                }
            }
        }
    }
    out.push('"');
}
