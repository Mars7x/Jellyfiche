use std::ffi::OsStr;

pub(crate) fn numeric(name: &str) -> Option<(&str, usize, usize)> {
    let (base, n) = name.rsplit_once('.')?;
    if n.len() < 3 || n.len() > 6 || !n.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    Some((base, n.parse().ok()?, n.len()))
}
pub(crate) fn rar_part(name: &str) -> Option<(&str, usize, usize)> {
    let prefix = name.strip_suffix(".rar")?;
    let (base, n) = prefix.rsplit_once(".part")?;
    if n.is_empty() || !n.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    Some((base, n.parse().ok()?, n.len()))
}
pub fn base_name(name: &OsStr) -> std::borrow::Cow<'_, OsStr> {
    use std::borrow::Cow;
    let Some(s) = name.to_str() else {
        return Cow::Borrowed(name);
    };
    if let Some((base, _, _)) = numeric(s) {
        return Cow::Borrowed(OsStr::new(base));
    }
    let Some((base, ext)) = s.rsplit_once('.') else {
        return Cow::Borrowed(name);
    };
    if ext.eq_ignore_ascii_case("rar") {
        // Only multipart RAR candidates need a lowercase scan. Ordinary file
        // labels, including other archive formats, borrow their original name.
        let lower = s.to_ascii_lowercase();
        if let Some((base, _, _)) = rar_part(&lower) {
            return Cow::Owned(format!("{}.rar", &s[..base.len()]).into());
        }
    }
    if ext.len() == 3
        && matches!(ext.as_bytes()[0].to_ascii_lowercase(), b'r' | b'z')
        && ext.as_bytes()[1..].iter().all(u8::is_ascii_digit)
    {
        return Cow::Owned(
            format!(
                "{}.{}",
                base,
                if ext.as_bytes()[0].eq_ignore_ascii_case(&b'r') {
                    "rar"
                } else {
                    "zip"
                }
            )
            .into(),
        );
    }
    Cow::Borrowed(name)
}
