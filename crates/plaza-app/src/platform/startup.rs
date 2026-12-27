use std::{ffi::OsString, io};
use winreg::{
    RegKey,
    enums::{HKEY_CURRENT_USER, KEY_READ, KEY_SET_VALUE},
};

const KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const VALUE: &str = "NightwavePlazaNative";

fn command() -> io::Result<OsString> {
    let mut value = OsString::from("\"");
    value.push(std::env::current_exe()?);
    value.push("\"");
    Ok(value)
}

pub fn enabled() -> io::Result<bool> {
    let current = RegKey::predef(HKEY_CURRENT_USER);
    match current
        .open_subkey_with_flags(KEY, KEY_READ)
        .and_then(|k| k.get_value::<OsString, _>(VALUE))
    {
        Ok(value) => Ok(value == command()?),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e),
    }
}

pub fn set(enabled: bool) -> io::Result<()> {
    let current = RegKey::predef(HKEY_CURRENT_USER);
    if enabled {
        current.create_subkey(KEY)?.0.set_value(VALUE, &command()?)
    } else {
        match current
            .open_subkey_with_flags(KEY, KEY_SET_VALUE)
            .and_then(|key| key.delete_value(VALUE))
        {
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
            result => result,
        }
    }
}
