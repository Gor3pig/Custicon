mod support;

use custicon::dotdirectory::{
    Edit, escape, icon_value, to_uri, to_value, unescape, with_icon, without_icon,
};
use serde_json::Value;
use support::{TestResult, decode_hex, golden_dir};

type Failure = Box<dyn std::error::Error>;

fn bytes(value: &Value) -> Result<Vec<u8>, Failure> {
    decode_hex(value.as_str().ok_or("not a text")?)
}

fn edit(value: &Value) -> Result<Edit, Failure> {
    Ok(Edit {
        text: bytes(&value[0])?,
        header_added: value[1].as_bool().ok_or("flag")?,
        changed: value[2].as_bool().ok_or("flag")?,
    })
}

fn fixtures() -> Result<Option<Value>, Failure> {
    let Some(root) = golden_dir()? else {
        return Ok(None);
    };
    let data = std::fs::read(root.join("fixtures-moteurs.json"))?;
    Ok(Some(serde_json::from_slice(&data)?))
}

#[test]
fn folder_files_are_edited_like_the_reference() -> TestResult {
    let Some(fixtures) = fixtures()? else {
        return Ok(());
    };
    let lines = fixtures["textes"].as_array().ok_or("textes")?;
    assert!(lines.len() >= 4000);
    for line in lines {
        let data = bytes(&line["data"])?;
        let shown = String::from_utf8_lossy(&data);
        let icon = match &line["icon"] {
            Value::Null => None,
            value => Some(bytes(value)?),
        };
        assert_eq!(icon_value(&data), icon, "{shown:?}");
        let value = bytes(&line["value"])?;
        assert_eq!(with_icon(&data, &value), edit(&line["with"])?, "{shown:?}");
        assert_eq!(without_icon(&data), edit(&line["without"])?, "{shown:?}");
    }
    Ok(())
}

#[test]
fn values_and_addresses_are_converted_like_the_reference() -> TestResult {
    let Some(fixtures) = fixtures()? else {
        return Ok(());
    };
    for line in fixtures["echappements"].as_array().ok_or("echappements")? {
        let value = bytes(&line[0])?;
        assert_eq!(escape(&value), bytes(&line[1])?, "{value:?}");
        assert_eq!(unescape(&value), bytes(&line[2])?, "{value:?}");
    }
    for line in fixtures["adresses"].as_array().ok_or("adresses")? {
        let uri = line[0].as_str().ok_or("uri")?;
        assert_eq!(Some(to_uri(uri.as_bytes())?.as_str()), line[1].as_str());
        assert_eq!(String::from_utf8(to_value(uri))?, line[2], "{uri}");
    }
    Ok(())
}
