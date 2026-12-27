//! Exact Machines chrome store (M3).
//!
//! Owns the Contract `Machine` list for product Exact hosts. Seed matches the
//! Contract Machines grid (host-Wayland remotes). Quarantine Swift Codable stays
//! SCHEMA_ADAPTER_ONLY until dual-run M8; this path is the #67 product owner.

use super::{DataError, Value};

/// One Machines catalog row (Contract `shape Machine` field order).
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub(crate) struct ChromeMachine {
    pub id: String,
    pub name: String,
    pub subtitle: String,
    pub kind: String,
    pub scope: String,
    pub summary: String,
    pub icon: String,
    pub thumbnail: String,
    pub running: bool,
    pub pinned: bool,
    pub tag: String,
}

impl ChromeMachine {
    pub(crate) fn to_value(&self) -> Value {
        Value::record(vec![
            Value::str(&self.id),
            Value::str(&self.name),
            Value::str(&self.subtitle),
            Value::str(&self.kind),
            Value::str(&self.scope),
            Value::str(&self.summary),
            Value::str(&self.icon),
            Value::str(&self.thumbnail),
            Value::Bool(self.running),
            Value::Bool(self.pinned),
            Value::str(&self.tag),
        ])
    }
}

/// Default catalog rows (paired remotes for host-Wayland).
pub(crate) fn seed() -> Vec<ChromeMachine> {
    vec![
        #[cfg(target_os = "macos")]
        ChromeMachine {
            id: "ports-gtk".into(),
            name: "GTK Hello".into(),
            subtitle: "gtk-shm-hello".into(),
            kind: "PORT".into(),
            scope: "Local".into(),
            summary: "Native Wayland client from Wawona Ports.".into(),
            icon: "symbol:desktopcomputer".into(),
            thumbnail: String::new(),
            running: false,
            pinned: false,
            tag: "Ports".into(),
        },
        ChromeMachine {
            id: "apple-container".into(),
            name: "Apple Container".into(),
            subtitle: "Apple Container · bridge".into(),
            kind: "REMOTE".into(),
            scope: "CONTAINER".into(),
            summary: "Linux Wayland apps in Apple Container. Guest agent publishes the bridge socket; host presents toplevels.".into(),
            icon: "symbol:shippingbox".into(),
            thumbnail: "assets/thumbs/vm.png".into(),
            running: false,
            pinned: true,
            tag: "Local".into(),
        },
        ChromeMachine {
            id: "desk".into(),
            name: "Desktop Linux".into(),
            subtitle: "pairing helper · bridge".into(),
            kind: "REMOTE".into(),
            scope: "HELPER".into(),
            summary: "Trusted Linux desktop runs the pairing helper. Wayland guests stream over Wawona bridge.".into(),
            icon: "symbol:desktopcomputer".into(),
            thumbnail: "assets/thumbs/native.png".into(),
            running: false,
            pinned: true,
            tag: "Home".into(),
        },
        ChromeMachine {
            id: "laptop".into(),
            name: "Travel laptop".into(),
            subtitle: "wawona-bridge · socket".into(),
            kind: "REMOTE".into(),
            scope: "BRIDGE".into(),
            summary: "Direct bridge control socket on a remote host you already paired.".into(),
            icon: "symbol:laptopcomputer".into(),
            thumbnail: "assets/thumbs/vm.png".into(),
            running: false,
            pinned: false,
            tag: "Work".into(),
        },
        ChromeMachine {
            id: "lab".into(),
            name: "Lab box".into(),
            subtitle: "ssh · bridge advanced".into(),
            kind: "REMOTE".into(),
            scope: "SSH".into(),
            summary: "Advanced: SSH reachability then bridge tunnel. Power users only.".into(),
            icon: "symbol:link".into(),
            thumbnail: "assets/thumbs/term.png".into(),
            running: false,
            pinned: false,
            tag: "Remote".into(),
        },
    ]
}

pub(crate) fn list_value(profiles: &[ChromeMachine]) -> Value {
    Value::list(profiles.iter().map(ChromeMachine::to_value).collect())
}

pub(crate) fn ack(name: &str) -> Value {
    Value::record(vec![Value::str(name)])
}

fn text<'a>(args: &'a [Value], index: usize) -> Result<&'a str, DataError> {
    args.get(index)
        .and_then(Value::as_str)
        .ok_or_else(|| DataError::BadArguments(format!("argument {index} must be text")))
}

fn flag(args: &[Value], index: usize) -> Result<bool, DataError> {
    match args.get(index) {
        Some(Value::Bool(b)) => Ok(*b),
        Some(v) => match v.as_str() {
            Some("true") => Ok(true),
            Some("false") => Ok(false),
            _ => Err(DataError::BadArguments(format!(
                "argument {index} must be bool"
            ))),
        },
        None => Err(DataError::BadArguments(format!(
            "argument {index} must be bool"
        ))),
    }
}

fn parse_bool_text(raw: &str) -> Result<bool, DataError> {
    match raw {
        "true" => Ok(true),
        "false" => Ok(false),
        _ => Err(DataError::BadArguments(format!(
            "expected true|false, got {raw}"
        ))),
    }
}

/// `machineProfilePut(id, name, subtitle, kind, scope, summary, icon, thumbnail, running, pinned, tag)`
pub(crate) fn put(profiles: &mut Vec<ChromeMachine>, args: &[Value]) -> Result<Value, DataError> {
    let machine = ChromeMachine {
        id: text(args, 0)?.to_string(),
        name: text(args, 1)?.to_string(),
        subtitle: text(args, 2)?.to_string(),
        kind: text(args, 3)?.to_string(),
        scope: text(args, 4)?.to_string(),
        summary: text(args, 5)?.to_string(),
        icon: text(args, 6)?.to_string(),
        thumbnail: text(args, 7)?.to_string(),
        running: flag(args, 8)?,
        pinned: flag(args, 9)?,
        tag: text(args, 10)?.to_string(),
    };
    if machine.id.is_empty() || machine.name.trim().is_empty() {
        return Err(DataError::BadArguments(
            "machine id and name are required".into(),
        ));
    }
    let id = machine.id.clone();
    if machine.pinned {
        check_pin(profiles, &id)?;
    }
    if let Some(port) = profiles.iter_mut().find(|m| m.id == id && m.kind == "PORT") {
        port.name = machine.name;
        port.summary = machine.summary;
        port.tag = machine.tag;
        return Ok(ack(&id));
    }
    if let Some(slot) = profiles.iter_mut().find(|m| m.id == id) {
        slot.name = machine.name;
        slot.subtitle = machine.subtitle;
        slot.scope = machine.scope;
        slot.summary = machine.summary;
        slot.tag = machine.tag;
    } else {
        profiles.push(machine);
    }
    Ok(ack(&id))
}

/// `machineProfileDelete(id)`
pub(crate) fn delete(
    profiles: &mut Vec<ChromeMachine>,
    args: &[Value],
) -> Result<Value, DataError> {
    let id = text(args, 0)?;
    if id.is_empty() {
        return Err(DataError::BadArguments("delete id required".into()));
    }
    if profiles.iter().any(|m| m.id == id && m.kind == "PORT") {
        return Err(DataError::BadArguments("Built-in port".into()));
    }
    profiles.retain(|m| m.id != id);
    Ok(ack(id))
}

fn check_pin(profiles: &[ChromeMachine], id: &str) -> Result<(), DataError> {
    if profiles.iter().filter(|m| m.pinned && m.id != id).count() >= 6 {
        return Err(DataError::BadArguments(
            "At most six pinned machines".into(),
        ));
    }
    Ok(())
}

/// `machineProfilePatch(id, field, value)`: field is pinned|running|tag; id `*` + running patches all.
pub(crate) fn patch(profiles: &mut Vec<ChromeMachine>, args: &[Value]) -> Result<Value, DataError> {
    let id = text(args, 0)?;
    let field = text(args, 1)?;
    let value = text(args, 2)?;
    match field {
        "running" if id == "*" => {
            let on = parse_bool_text(value)?;
            for m in profiles.iter_mut() {
                m.running = on;
            }
            Ok(ack("*"))
        }
        "running" => {
            let on = parse_bool_text(value)?;
            let Some(m) = profiles.iter_mut().find(|m| m.id == id) else {
                return Err(DataError::BadArguments(format!("unknown machine {id}")));
            };
            m.running = on;
            Ok(ack(id))
        }
        "pinned" => {
            let on = parse_bool_text(value)?;
            if on {
                check_pin(profiles, id)?;
            }
            let Some(m) = profiles.iter_mut().find(|m| m.id == id) else {
                return Err(DataError::BadArguments(format!("unknown machine {id}")));
            };
            m.pinned = on;
            Ok(ack(id))
        }
        "tag" => {
            let Some(m) = profiles.iter_mut().find(|m| m.id == id) else {
                return Err(DataError::BadArguments(format!("unknown machine {id}")));
            };
            m.tag = value.to_string();
            Ok(ack(id))
        }
        other => Err(DataError::BadArguments(format!(
            "unknown patch field {other}"
        ))),
    }
}

pub(crate) fn validate(args: &[Value]) -> Result<Value, DataError> {
    let method = text(args, 0)?;
    let host = text(args, 1)?;
    let user = text(args, 2)?;
    let port = text(args, 3)?;
    let socket = text(args, 4)?;
    let tags = text(args, 5)?;
    let message = if [host, user, port, socket, tags]
        .iter()
        .any(|s| s.contains(['|', '\r', '\n']))
    {
        "Remove vertical bars and line breaks."
    } else if method == "ssh"
        && !port.is_empty()
        && (!port.bytes().all(|b| b.is_ascii_digit()) || !matches!(port.parse::<u16>(), Ok(1..)))
    {
        "Enter a port from 1 to 65535 or leave it blank."
    } else if method == "ssh"
        && [host, user]
            .iter()
            .any(|s| s.starts_with('-') || s.contains(char::is_whitespace))
    {
        "Check the SSH host and username for spaces or leading hyphens."
    } else if matches!(method, "container" | "bridge")
        && !socket.is_empty()
        && !socket.starts_with('/')
    {
        "Enter an absolute socket path or leave it blank."
    } else {
        ""
    };
    Ok(ack(message))
}

#[cfg(test)]
mod validation_tests {
    use super::*;
    fn message(method: &str, port: &str, socket: &str) -> Value {
        validate(&[method, "", "", port, socket, ""].map(Value::str)).unwrap()
    }
    #[test]
    fn inherited_fields_and_inactive_settings_are_valid() {
        assert_eq!(message("ssh", "", ""), ack(""));
        assert_eq!(message("ssh", "65535", "old"), ack(""));
        assert_eq!(message("helper", "0", "old"), ack(""));
        for port in ["0", "65536", "-1", "22abc"] {
            assert_ne!(message("ssh", port, ""), ack(""))
        }
        assert_ne!(message("bridge", "", "relative"), ack(""));
    }
}
