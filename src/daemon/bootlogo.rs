//! Boot Logo Customization. Acer's firmware shows `\EFI\OEM\AcerLogo.gif` (or `.jpg`) from the EFI system partition
//! at power-on; on Windows, Acer's service only copies the picked image there (no firmware call), so this does the
//! same through pkexec. The app keeps its own copy for the preview, because the ESP is readable by root only.
use super::util::{home, run, RunError};
use base64::Engine;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::time::Duration;

// NitroSense's limit (checkInputImageAvailable).
const MAX_BYTES: u64 = 35_000_000;
const KINDS: [&str; 2] = ["gif", "jpg"];

// Root part: $1 the image (empty = restore the default logo), $2 its kind. Writes every internal ESP, since which one
// the firmware reads isn't known (dual-boot laptops often have two). ESPs are found by partition type, not by name:
// Acer's Windows service looks for the volume labelled "ESP", which only Acer's factory image has; a clean Windows
// install labels it "EFI", and then NitroSense on Windows silently changes nothing. Each ESP keeps 16 MiB free so
// kernel updates still fit; a failed copy leaves no partial file.
const ROOT_SCRIPT: &str = r#"set -u
src=$1 kind=$2
esps=$(lsblk -nrpo PATH,PARTTYPE,RM,HOTPLUG | awk '$2 == "c12a7328-f81f-11d2-ba4b-00a0c93ec93b" && $3 == "0" && $4 == "0" { print $1 }')
[ -n "$esps" ] || { echo "no EFI system partition found" >&2; exit 1; }
status=0
for dev in $esps; do
  dir=$(findmnt -nfro TARGET -S "$dev")
  temp=
  if [ -z "$dir" ]; then
    temp=$(mktemp -d) && mount -t vfat "$dev" "$temp" || { echo "can't mount $dev" >&2; [ -n "$temp" ] && rmdir "$temp"; status=1; continue; }
    dir=$temp
  fi
  oem=$dir/EFI/OEM
  if [ -z "$src" ]; then
    rm -f "$oem/AcerLogo.gif" "$oem/AcerLogo.jpg"
  elif [ $(($(df -B1 --output=avail "$dir" | tail -n 1) - $(stat -c %s "$src"))) -lt 16777216 ]; then
    echo "not enough free space on $dev" >&2; status=1
  elif mkdir -p "$oem" && cp "$src" "$oem/AcerLogo.new"; then
    rm -f "$oem/AcerLogo.gif" "$oem/AcerLogo.jpg"
    mv "$oem/AcerLogo.new" "$oem/AcerLogo.$kind" || status=1
  else
    rm -f "$oem/AcerLogo.new"; echo "copy to $dev failed" >&2; status=1
  fi
  sync
  [ -n "$temp" ] && umount "$temp" && rmdir "$temp"
done
exit $status
"#;

fn stored(kind: &str) -> PathBuf {
    let config = std::env::var_os("XDG_CONFIG_HOME").filter(|dir| !dir.is_empty()).map(PathBuf::from);
    config.unwrap_or_else(|| home().join(".config")).join(format!("NitroSense/boot-logo.{kind}"))
}

fn data_url(kind: &str, bytes: &[u8]) -> String {
    let mime = if kind == "gif" { "image/gif" } else { "image/jpeg" };
    format!("data:{mime};base64,{}", base64::engine::general_purpose::STANDARD.encode(bytes))
}

/// The image's kind when NitroSense would take it: a .gif that is a GIF, or a .jpg/.jpeg that is a JPEG with at most
/// three colour components (four, CMYK, is 32-bit), within 35 MB.
pub fn kind_of(name: &str, bytes: &[u8]) -> Option<&'static str> {
    let ext = Path::new(name).extension()?.to_str()?.to_ascii_lowercase();
    if bytes.len() as u64 > MAX_BYTES {
        return None;
    }
    match ext.as_str() {
        "gif" if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") => Some("gif"),
        "jpg" | "jpeg" if bytes.starts_with(&[0xff, 0xd8, 0xff]) && jpeg_components(bytes).is_some_and(|n| n <= 3) => Some("jpg"),
        _ => None,
    }
}

// The component count from the first SOF marker.
fn jpeg_components(bytes: &[u8]) -> Option<u8> {
    let mut i = 2;
    while i + 4 <= bytes.len() {
        if bytes[i] != 0xff {
            return None;
        }
        let marker = bytes[i + 1];
        let length = usize::from(u16::from_be_bytes([bytes[i + 2], bytes[i + 3]]));
        if matches!(marker, 0xc0..=0xcf) && !matches!(marker, 0xc4 | 0xc8 | 0xcc) {
            return bytes.get(i + 9).copied();
        }
        i += 2 + length;
    }
    None
}

fn load(path: &str) -> Result<(&'static str, Vec<u8>), String> {
    let wrong = "The file format is not compatible or exceeded the maximum supported size.".to_string();
    let size = std::fs::metadata(path).map_err(|error| format!("Can't open {path}: {error}"))?.len();
    if size > MAX_BYTES {
        return Err(wrong);
    }
    let bytes = std::fs::read(path).map_err(|error| format!("Can't open {path}: {error}"))?;
    kind_of(path, &bytes).map(|kind| (kind, bytes)).ok_or(wrong)
}

/// The custom logo set from this app, as a data URL, or null.
pub fn read() -> Value {
    KINDS.iter().find_map(|kind| std::fs::read(stored(kind)).ok().map(|bytes| json!(data_url(kind, &bytes)))).unwrap_or(Value::Null)
}

/// A picked file: its preview, or why NitroSense would refuse it. Null when the dialog was cancelled.
pub fn check(picked: Option<&str>) -> Result<Value, String> {
    let Some(path) = picked.filter(|path| !path.is_empty()) else { return Ok(Value::Null) };
    let (kind, bytes) = load(path)?;
    Ok(json!({ "path": path, "image": data_url(kind, &bytes) }))
}

fn write_esp(image: Option<(&Path, &str)>) -> Result<(), String> {
    let (src, kind) = image.map(|(src, kind)| (src.to_string_lossy().into_owned(), kind)).unwrap_or_default();
    match run("pkexec", &["sh", "-c", ROOT_SCRIPT, "sh", &src, kind], Duration::from_secs(300)) {
        Ok(output) if output.success => Ok(()),
        // pkexec: 126 = the password dialog was dismissed, 127 = not authorized.
        Ok(output) if output.stderr.trim().is_empty() => Err("The boot logo wasn't changed: no permission".to_string()),
        Ok(output) => Err(format!("The boot logo wasn't changed: {}", output.stderr.trim())),
        Err(RunError::NotFound) => Err("The boot logo wasn't changed: pkexec is not installed".to_string()),
        Err(RunError::Failed(reason)) => Err(format!("The boot logo wasn't changed: {reason}")),
    }
}

/// Saves the image as the boot logo (checked again here: the window's word isn't enough for a root write).
pub fn apply(path: &str) -> Result<(), String> {
    let (kind, bytes) = load(path)?;
    let copy = stored(kind);
    if let Some(dir) = copy.parent() {
        std::fs::create_dir_all(dir).map_err(|error| error.to_string())?;
    }
    std::fs::write(&copy, &bytes).map_err(|error| error.to_string())?;
    for other in KINDS.iter().filter(|other| **other != kind) {
        let _ = std::fs::remove_file(stored(other));
    }
    write_esp(Some((&copy, kind)))
}

/// Back to Acer's logo: the firmware shows its own once no custom file is left.
pub fn restore() -> Result<(), String> {
    write_esp(None)?;
    for kind in KINDS {
        let _ = std::fs::remove_file(stored(kind));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn jpeg(components: u8) -> Vec<u8> {
        // SOI, an APP0 segment, then SOF0 with `components`.
        let mut bytes = vec![0xff, 0xd8, 0xff, 0xe0, 0x00, 0x04, 0x00, 0x00];
        bytes.extend([0xff, 0xc0, 0x00, 0x11, 0x08, 0x02, 0x40, 0x04, 0x00, components]);
        bytes
    }

    #[test]
    fn takes_what_nitrosense_takes() {
        assert_eq!(kind_of("a.gif", b"GIF89a...."), Some("gif"));
        assert_eq!(kind_of("a.GIF", b"GIF87a...."), Some("gif"));
        assert_eq!(kind_of("a.jpeg", &jpeg(3)), Some("jpg"));
        assert_eq!(kind_of("a.jpg", &jpeg(1)), Some("jpg"));
        assert_eq!(kind_of("a.jpg", &jpeg(4)), None, "CMYK is 32-bit");
        assert_eq!(kind_of("a.png", b"GIF89a...."), None, "wrong extension");
        assert_eq!(kind_of("a.gif", &jpeg(3)), None, "content doesn't match");
        assert_eq!(kind_of("a.jpg", b"\xff\xd8\xff"), None, "no frame header");
    }
}
