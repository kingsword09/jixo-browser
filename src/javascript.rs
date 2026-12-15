//! Host-side result contract used by DWebViewEngine.desktop.kt.
use serde_json::Value;

pub type Outcome = Result<String, String>;

pub fn expression(code: &str) -> String {
    format!(
        r#"(async () => {{
        try {{ return "1" + String(JSON.stringify(await (
{code}
        ))); }} catch (error) {{ return "0" + String(error); }}
    }})()"#
    )
}

pub fn initialize(code: &str) -> String {
    format!("if (window === window.top) {{ (() => {{\n{code}\n}})(); }}")
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Operation {
    RetainObject,
    EnablePage,
    Install,
    Evaluate,
}

impl Operation {
    pub fn decode(self, success: bool, bytes: &[u8]) -> Outcome {
        let reply: Value =
            serde_json::from_slice(bytes).map_err(|_| "Malformed JavaScript reply")?;
        if !success {
            return Err(reply["message"]
                .as_str()
                .unwrap_or("CEF rejected the call")
                .to_owned());
        }
        if let Some(exception) = reply.get("exceptionDetails") {
            return Err(exception["exception"]["description"]
                .as_str()
                .or_else(|| exception["text"].as_str())
                .unwrap_or("JavaScript exception")
                .into());
        }
        match self {
            Self::RetainObject => reply["result"]["objectId"]
                .as_str()
                .filter(|id| !id.is_empty())
                .map(str::to_owned)
                .ok_or_else(|| "Missing renderer object".into()),
            Self::EnablePage if reply.is_object() => Ok(String::new()),
            Self::EnablePage => Err("Missing Page.enable reply".into()),
            Self::Install => reply["identifier"]
                .as_str()
                .filter(|id| !id.is_empty())
                .map(str::to_owned)
                .ok_or_else(|| "Missing document-start registration".into()),
            Self::Evaluate => {
                let value = reply["result"]["value"]
                    .as_str()
                    .ok_or("Missing expression result")?;
                if let Some(json) = value.strip_prefix('1') {
                    Ok(json.into())
                } else if let Some(error) = value.strip_prefix('0') {
                    Err(error.into())
                } else {
                    Err("Invalid expression result".into())
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Operation::*;

    #[test]
    fn distinguishes_installation_json_strings_undefined_and_rejections() {
        assert_eq!(
            Install.decode(true, br#"{"identifier":"7"}"#),
            Ok("7".into())
        );
        for (raw, expected) in [
            ("1undefined", Ok("undefined")),
            ("1null", Ok("null")),
            ("1\"你好\"", Ok("\"你好\"")),
            ("0Error: test", Err("Error: test")),
        ] {
            let value = serde_json::json!({"result":{"value":raw}});
            let got = Evaluate.decode(true, value.to_string().as_bytes());
            assert_eq!(got.as_deref().map_err(String::as_str), expected);
        }
    }

    #[test]
    fn rejects_invalid_protocol_data_and_distinguishes_syntax_errors() {
        assert_eq!(
            Evaluate.decode(
                true,
                br#"{"exceptionDetails":{"exception":{"description":"SyntaxError"}}}"#
            ),
            Err("SyntaxError".into())
        );
        assert_eq!(
            Evaluate.decode(false, br#"{"message":"No execution context"}"#),
            Err("No execution context".into())
        );
        for value in ["", "{}", "null", r#"{"result":{"value":"unknown"}}"#] {
            assert!(Evaluate.decode(true, value.as_bytes()).is_err());
        }
        assert!(Install.decode(true, br#"{"identifier":""}"#).is_err());
    }
}
