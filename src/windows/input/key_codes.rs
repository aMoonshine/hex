//! Windows virtual key names shared by the recorder, settings and the native hook.

use color_eyre::eyre::{Result, eyre};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    MAPVK_VK_TO_CHAR, MapVirtualKeyW, VK_CAPITAL, VK_ESCAPE, VK_RETURN, VK_SPACE, VK_TAB,
    VkKeyScanW,
};

use super::NUMPAD_ENTER;
use crate::app_settings::HotkeyKey;

/// Non-modifier keys the capture scans, paired with the names
/// [`virtual_key`] accepts (letters, digits, function keys, and the
/// layout's punctuation are scanned separately). Numpad keys are named
/// `num 1`, `num *`, ...: their own keys, not the top row's.
pub(super) const CAPTURE_NAMED_KEYS: &[(u16, &str)] = &[
    (VK_SPACE, "space"),
    (VK_RETURN, "enter"),
    (VK_TAB, "tab"),
    (0x08, "backspace"),
    (0x2e, "delete"),
    (0x2d, "insert"),
    (0x24, "home"),
    (0x23, "end"),
    (0x21, "pageup"),
    (0x22, "pagedown"),
    (0x25, "left"),
    (0x26, "up"),
    (0x27, "right"),
    (0x28, "down"),
    (0x13, "pause"),
    (0x91, "scroll lock"),
    (0x90, "num lock"),
    (0x2C, "print screen"),
    (0xA6, "browser back"),
    (0xA7, "browser forward"),
    (0xA8, "browser refresh"),
    (0xA9, "browser stop"),
    (0xAA, "browser search"),
    (0xAB, "browser favorites"),
    (0xAC, "browser home"),
    (0xAD, "volume mute"),
    (0xAE, "volume down"),
    (0xAF, "volume up"),
    (0xB0, "next track"),
    (0xB1, "previous track"),
    (0xB2, "media stop"),
    (0xB3, "media play pause"),
    (0xB4, "launch mail"),
    (0xB5, "select media"),
    (0xB6, "launch app 1"),
    (0xB7, "launch app 2"),
    // The recorder reads Caps Lock from its hook, which keeps the press
    // (`chord::CAPS_LOCK_DOWN`); a shortcut on it keeps every press it fires
    // on, so the lock never flips.
    (VK_CAPITAL, "caps lock"),
    (0x5D, "menu"),
    // The punctuation keys, by their layout-independent virtual keys; the
    // keycap shows what each types on the active layout (`keycap_label`).
    (0xBA, "oem 1"),
    (0xBF, "oem 2"),
    (0xC0, "oem 3"),
    (0xDB, "oem 4"),
    (0xDC, "oem 5"),
    (0xDD, "oem 6"),
    (0xDE, "oem 7"),
    (0xDF, "oem 8"),
    (0xBB, "oem plus"),
    (0xBC, "oem comma"),
    (0xBD, "oem minus"),
    (0xBE, "oem period"),
    (0xE2, "oem 102"),
    (0x60, "num 0"),
    (0x61, "num 1"),
    (0x62, "num 2"),
    (0x63, "num 3"),
    (0x64, "num 4"),
    (0x65, "num 5"),
    (0x66, "num 6"),
    (0x67, "num 7"),
    (0x68, "num 8"),
    (0x69, "num 9"),
    (0x6A, "num *"),
    (0x6B, "num +"),
    (0x6D, "num -"),
    (0x6E, "num ."),
    (0x6F, "num /"),
];

/// The keycap for a saved key label: a punctuation key shows the character
/// it types on the active layout now (`;`, `ù`), else its name (`Oem 3`).
pub(crate) fn keycap_label(label: &str) -> String {
    let name = label.to_ascii_lowercase();
    CAPTURE_NAMED_KEYS
        .iter()
        .copied()
        .find(|&(_, named)| named == name && named.starts_with("oem "))
        .and_then(|(vk, _)| {
            // SAFETY: a pure lookup in this thread's keyboard layout.
            let mapped = unsafe { MapVirtualKeyW(u32::from(vk), MAPVK_VK_TO_CHAR) };
            char::from_u32(mapped & 0xFFFF)
                .filter(|character| !character.is_control() && !character.is_whitespace())
        })
        .map_or_else(
            || label.to_string(),
            |character| character.to_uppercase().collect(),
        )
}

/// The punctuation key that types `character` on the active layout, for a
/// shortcut written with the character (`ctrl+;`).
fn punctuation_key(character: char) -> Option<u32> {
    let mut units = [0u16; 2];
    let [unit] = character.encode_utf16(&mut units) else {
        return None;
    };
    // SAFETY: a pure lookup in this thread's keyboard layout.
    let scanned = unsafe { VkKeyScanW(*unit) };
    let vk = scanned as u16 & 0xFF;
    (scanned != -1
        && CAPTURE_NAMED_KEYS
            .iter()
            .any(|&(named, name)| named == vk && name.starts_with("oem ")))
    .then_some(u32::from(vk))
}

pub(super) const MOUSE_KEYS: [(u16, &str); 5] = [
    (0x01, "mouse1"),
    (0x02, "mouse2"),
    (0x04, "mouse3"),
    (0x05, "mouse4"),
    (0x06, "mouse5"),
];

pub(crate) fn named_key(name: &str) -> HotkeyKey {
    HotkeyKey::named(&canonical_name(name))
}

fn canonical_name(name: &str) -> String {
    let normalized = name.trim().to_lowercase();
    match normalized.as_str() {
        "backquote" | "ё" => return "oem 3".into(),
        "numplus" => return "num +".into(),
        "numenter" => return "num enter".into(),
        _ => {}
    }
    let compact = normalized.replace(' ', "");
    CAPTURE_NAMED_KEYS
        .iter()
        .find(|&&(_, name)| name.chars().filter(|&c| c != ' ').eq(compact.chars()))
        .map_or(normalized, |&(_, name)| name.into())
}

pub(crate) fn virtual_key(key: &str) -> Result<u32> {
    let normalized = canonical_name(key);
    if let Some(number) = HotkeyKey::mouse_number(&normalized) {
        return MOUSE_KEYS
            .get(usize::from(number - 1))
            .map(|&(vk, _)| u32::from(vk))
            .ok_or_else(|| eyre!("Windows supports Mouse 1 through Mouse 5"));
    }
    if let Some((vk, _)) = CAPTURE_NAMED_KEYS
        .iter()
        .copied()
        .find(|&(_, name)| name == normalized)
    {
        return Ok(u32::from(vk));
    }
    let virtual_key = match normalized.as_str() {
        "return" => u32::from(VK_RETURN),
        "escape" => u32::from(VK_ESCAPE),
        "num enter" => NUMPAD_ENTER,
        name if HotkeyKey::caps_lock_name(name) => u32::from(VK_CAPITAL),
        name if HotkeyKey::special_name(name) && name != "menu" && name != "pause" => 0x91,
        "page_up" => 0x21,
        "page_down" => 0x22,
        _ => {
            if let Some(number) = normalized
                .strip_prefix('f')
                .and_then(|number| number.parse::<u32>().ok())
                .filter(|number| (1..=24).contains(number))
            {
                0x70 + number - 1
            } else if let Some(character) = single_character(&normalized) {
                if character.is_ascii_alphanumeric() {
                    u32::from(character.to_ascii_uppercase() as u8)
                } else if let Some(vk) = punctuation_key(character) {
                    vk
                } else {
                    return Err(eyre!(
                        "{key} isn't a key on the active Windows keyboard layout"
                    ));
                }
            } else {
                return Err(eyre!("unsupported Windows shortcut key: {key}"));
            }
        }
    };
    Ok(virtual_key)
}

fn single_character(name: &str) -> Option<char> {
    let mut characters = name.chars();
    characters.next().filter(|_| characters.next().is_none())
}
